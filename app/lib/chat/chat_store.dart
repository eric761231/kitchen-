import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:uuid/uuid.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import '../api.dart';
import '../catalog/catalog.dart';
import '../push/push.dart';
import 'models.dart';

const kOfflineMessage = '連不上伺服器，請確認網路後重試';

/// 401 代表續期時連不上（真的失效會直接登出），對使用者來說同樣是連線問題
String describeError(Object e) => e is ApiException && e.status != 401 ? e.message : kOfflineMessage;

/// 聊天資料與連線。訊息以 HTTP 送出，WebSocket 接收即時事件；
/// 斷線重連後從最後收齊的位置補訊息。
class ChatStore extends ChangeNotifier with WidgetsBindingObserver {
  ChatStore(this._session, {WebSocketChannel Function(Uri)? connect}) : _open = connect ?? WebSocketChannel.connect;

  static const _heartbeat = Duration(seconds: 15);
  static const _deadAfter = Duration(seconds: 35);

  final Session _session;
  final WebSocketChannel Function(Uri) _open;

  List<ChatRoom> rooms = [];
  String? roomsError;

  /// 即時連線是否正常
  bool online = false;

  WebSocketChannel? _ws;
  StreamSubscription<dynamic>? _wsSub;
  Timer? _retryTimer;
  Timer? _heartbeatTimer;
  DateTime _lastHeard = DateTime.now();
  int _attempts = 0;
  bool _connecting = false;
  bool _disposed = false;
  bool _syncing = false;

  /// 同步聊天室清單期間收到的事件，等清單套用後再處理，避免未讀數被舊資料蓋掉
  final List<Map<String, dynamic>> _held = [];

  /// 對話是否正顯示在畫面上（聊天分頁被選取）
  bool _reading = false;

  String get me => _session.user?.id ?? '';

  /// 目前唯一的對話：全員群組，小助手也在裡面發言
  ChatRoom? get group => rooms.firstOrNull;

  bool get _onScreen {
    final s = WidgetsBinding.instance.lifecycleState;
    return s == null || s == AppLifecycleState.resumed;
  }

  void start() {
    WidgetsBinding.instance.addObserver(this);
    _heartbeatTimer = Timer.periodic(_heartbeat, (_) => _beat());
    _connect();
  }

  @override
  void dispose() {
    _disposed = true;
    WidgetsBinding.instance.removeObserver(this);
    _heartbeatTimer?.cancel();
    _retryTimer?.cancel();
    _wsSub?.cancel();
    _ws?.sink.close();
    super.dispose();
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  ChatRoom? room(String id) => rooms.where((r) => r.id == id).firstOrNull;

  // ---------- 連線 ----------

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _sendVisible();
    if (!_onScreen) return;
    if (_ws == null) {
      _attempts = 0;
      _connect();
    } else {
      _beat();
    }
    _markActiveRead();
  }

  void _sendVisible() {
    if (online) _ws?.sink.add(jsonEncode({'type': 'visible', 'visible': _onScreen}));
  }

  void _beat() {
    if (_ws == null || !_onScreen) return;
    if (online && DateTime.now().difference(_lastHeard) > _deadAfter) {
      _dropped(); // 手機換網路時連線可能無聲中斷，瀏覽器不會通知
    } else {
      _sendVisible();
    }
  }

  Future<void> _connect() async {
    if (_connecting || _disposed || _ws != null) return;
    _connecting = true;
    _retryTimer?.cancel();
    WebSocketChannel? ws;
    try {
      ws = _open(_session.wsUri);
      await ws.ready.timeout(const Duration(seconds: 15));
      if (_disposed) {
        unawaited(ws.sink.close());
        return;
      }
      _ws = ws;
      _lastHeard = DateTime.now();
      final current = ws;
      _wsSub = ws.stream.listen(
        (data) => _onData(data as String),
        onError: (_) {},
        onDone: () => _dropped(code: current.closeCode),
      );
      ws.sink.add(jsonEncode({'type': 'auth', 'token': _session.accessToken ?? ''}));
    } catch (_) {
      unawaited(ws?.sink.close().catchError((_) => null));
      _scheduleRetry();
    } finally {
      _connecting = false;
    }
  }

  void _dropped({int? code}) {
    if (_ws == null) return;
    _wsSub?.cancel();
    unawaited(_ws!.sink.close().catchError((_) => null));
    _ws = null;
    online = false;
    _changed();
    if (_disposed) return;
    if (code == 4401) {
      // Access Token 過期或裝置被撤銷：呼叫一次 API 觸發續期，撤銷時 Session 會自動登出
      _session.send('GET', '/api/me').then((_) => _scheduleRetry(), onError: (_) => _scheduleRetry());
    } else {
      _scheduleRetry();
    }
  }

  void _scheduleRetry() {
    if (_disposed || !_session.loggedIn) return;
    if (rooms.isEmpty && roomsError == null) {
      roomsError = kOfflineMessage;
      _changed();
    }
    final seconds = min(30, 1 << min(_attempts++, 5));
    _retryTimer?.cancel();
    _retryTimer = Timer(Duration(seconds: seconds), _connect);
  }

  /// 使用者按「重試」
  void retryNow() {
    _attempts = 0;
    if (_ws == null) {
      _connect();
    } else {
      _sync();
    }
  }

  // ---------- 事件 ----------

  void _onData(String text) {
    _lastHeard = DateTime.now();
    final e = jsonDecode(text) as Map<String, dynamic>;
    if (e['type'] == 'ready') {
      online = true;
      _attempts = 0;
      _sendVisible();
      _changed();
      _sync();
    } else if (_syncing) {
      _held.add(e);
    } else {
      _apply(e);
    }
  }

  void _apply(Map<String, dynamic> e) {
    switch (e['type']) {
      case 'message_recalled':
        final r = room(e['room_id'] as String);
        if (r == null) return;
        final seq = e['seq'] as int;
        final i = r.messages.indexWhere((m) => m.seq == seq);
        if (i >= 0) r.messages[i] = r.messages[i].asRecalled();
      case 'message':
        final raw = e['message'] as Map<String, dynamic>;
        final r = room(raw['room_id'] as String);
        if (r == null) return;
        final m = _msg(raw);
        if (r.loaded) {
          _deliver(r, m);
          if (!r.catchingUp) r.synced = max(r.synced, m.seq!);
        }
        if (m.seq! > r.counted) {
          r.counted = m.seq!;
          if (m.senderId != me) r.unread++;
        }
        _markActiveRead();
      case 'stock':
        if (stockLoaded) unawaited(loadStock());
      case 'announcement':
        if (announcementsLoaded) unawaited(loadAnnouncements());
      case 'todo':
        if (todosLoaded) unawaited(loadTodos());
      case 'task':
        _putTask(SupplyTask.fromJson(e['task'] as Map<String, dynamic>));
      case 'fridge':
        _putFridge(FridgeItem.fromJson(e['item'] as Map<String, dynamic>));
      case 'read':
        final r = room(e['room_id'] as String);
        if (r == null) return;
        final user = e['user_id'] as String;
        final seq = e['last_read_seq'] as int;
        final before = r.reads[user] ?? 0;
        r.reads[user] = max(before, seq);
        if (user == me && seq >= r.counted) {
          r.unread = 0; // 在另一台裝置讀過
        } else {
          // 別人讀了：只更新已讀數，不重畫訊息列表
          if (seq > before) r.readsVersion.value++;
          return;
        }
    }
    _changed();
  }

  /// 重新取得聊天室清單，並替已開啟過的聊天室補訊息。
  Future<void> _sync() async {
    if (_syncing) return;
    _syncing = true;
    try {
      final list = await _session.send('GET', '/api/rooms') as List<dynamic>;
      rooms = [for (final j in list.cast<Map<String, dynamic>>()) _mergeRoom(j)];
      roomsError = null;
    } catch (e) {
      roomsError = describeError(e);
    }
    _syncing = false;
    if (_disposed) return;
    final held = List.of(_held);
    _held.clear();
    held.forEach(_apply);
    _changed();
    unawaited(loadTasks());
    unawaited(loadStock());
    unawaited(loadAnnouncements());
    unawaited(loadTodos());
    if (fridgeLoaded) unawaited(loadFridge());
    for (final r in rooms) {
      if (r.loaded) unawaited(_catchUp(r));
      for (final m in List.of(r.outbox)) {
        if (m.error == kOfflineMessage) unawaited(retry(r, m)); // 因斷線而失敗的自動重送
      }
    }
    if (_reading) unawaited(load());
    _markActiveRead();
  }

  ChatRoom _mergeRoom(Map<String, dynamic> j) {
    final r = room(j['id'] as String) ?? ChatRoom(id: j['id'] as String, name: j['name'] as String);
    final last = j['last_message'] as Map<String, dynamic>?;
    if (last != null) r.counted = last['seq'] as int;
    r.unread = j['unread'] as int;
    for (final x in (j['reads'] as List<dynamic>).cast<Map<String, dynamic>>()) {
      r.reads[x['user_id'] as String] = x['last_read_seq'] as int;
    }
    return r;
  }

  // ---------- 缺貨通報 ----------

  /// 通報（含最近完成的），以 id 為鍵；卡片、待辦、回報頁都從這裡讀
  final Map<String, SupplyTask> tasks = {};
  List<CatalogItem> supplyItems = const [];
  bool tasksLoaded = false;
  String? tasksError;

  bool get isAdmin => _session.user?.role == 'admin';

  bool get isHandler => const ['buyer', 'admin'].contains(_session.user?.role);

  /// 未結案，急迫的在前（待處理比已叫貨急，同狀態等越久越急）
  List<SupplyTask> get openTasks => tasks.values.where((t) => t.isOpen).toList()
    ..sort((a, b) {
      final byStatus = (a.status == 'pending' ? 0 : 1).compareTo(b.status == 'pending' ? 0 : 1);
      return byStatus != 0 ? byStatus : a.createdAt.compareTo(b.createdAt);
    });

  /// 最近 7 天完成的（與伺服器待辦清單的保留期一致；更早的只留在對話裡）
  List<SupplyTask> get recentDoneTasks {
    final cutoff = DateTime.now().subtract(const Duration(days: 7));
    return tasks.values.where((t) => !t.isOpen && t.updatedAt.isAfter(cutoff)).toList()..sort((a, b) => b.updatedAt.compareTo(a.updatedAt));
  }

  /// 這個品項目前未結案的通報
  SupplyTask? openTaskFor(String item) => tasks.values.where((t) => t.isOpen && t.item == item).firstOrNull;

  /// 剪掉過舊的資料：只保留較新的版本，避免晚到的舊事件蓋掉新狀態
  void _putTask(SupplyTask t) {
    final old = tasks[t.id];
    if (old == null || !t.updatedAt.isBefore(old.updatedAt)) tasks[t.id] = t;
    _changed();
  }

  ChatMessage _msg(Map<String, dynamic> json) {
    final m = ChatMessage.fromJson(json);
    if (m.task != null) _putTask(m.task!);
    if (m.fridgeItem != null) _putFridge(m.fridgeItem!);
    return m;
  }

  // ---------- 冰箱 ----------

  /// 冰箱物品（含已取走、已丟掉的），以 id 為鍵；卡片與冰箱頁都從這裡讀
  final Map<String, FridgeItem> fridge = {};
  bool fridgeLoaded = false;
  String? fridgeError;

  /// 伺服器有沒有標籤辨識功能
  bool ocrAvailable = false;

  /// 正在登記中的草稿（面板開著）；其餘的草稿是上次沒做完留下的，載入時會清掉
  final Set<String> _draftsInUse = {};
  int _creatingDrafts = 0;

  /// 還在冰箱裡的物品，快過期的在前，沒有到期日的最後
  List<FridgeItem> get fridgeItems => fridge.values.where((i) => i.isOpen).toList()
    ..sort((a, b) {
      final x = a.expireOn, y = b.expireOn;
      if (x == null || y == null) return x == y ? 0 : (x == null ? 1 : -1);
      return x.compareTo(y);
    });

  /// 自己快到期或已過期的物品數（冰箱分頁的徽章）
  int get fridgeAttention => fridgeItems.where((i) => i.isOpen && i.ownerId == me && (i.daysLeft() ?? 99) <= 1).length;

  void _putFridge(FridgeItem i) {
    final old = fridge[i.id];
    if (old == null || !i.updatedAt.isBefore(old.updatedAt)) fridge[i.id] = i;
    _changed();
  }

  /// 已拿走／丟掉的物品（歸檔），進歸檔頁時載入
  List<FridgeItem> fridgeArchive = const [];
  bool archiveLoaded = false;
  String? archiveError;

  Future<void> loadArchive() async {
    try {
      final res = await _session.send('GET', '/api/fridge/archive') as Map<String, dynamic>;
      fridgeArchive = [for (final j in res['items'] as List<dynamic>) FridgeItem.fromJson(j as Map<String, dynamic>)];
      archiveError = null;
      archiveLoaded = true;
    } catch (e) {
      archiveError = describeError(e);
    }
    _changed();
  }

  /// 清除歸檔（只是從歸檔清單移除）；[item] 為 null 代表全部清除
  Future<void> clearArchive([FridgeItem? item]) async {
    await _session.send('POST', item == null ? '/api/fridge/archive/clear' : '/api/fridge/${item.id}/clear');
    await loadArchive();
  }

  Future<void> loadFridge() async {
    try {
      final res = await _session.send('GET', '/api/fridge') as Map<String, dynamic>;
      final items = [for (final j in res['items'] as List<dynamic>) FridgeItem.fromJson(j as Map<String, dynamic>)];
      // 伺服器清單沒有的未結案物品（離線期間被處理或清除）不再顯示
      final ids = {for (final i in items) i.id};
      fridge.removeWhere((id, i) => (i.isOpen || i.isDraft) && !ids.contains(id));
      items.forEach(_putFridge);
      _dropStaleDrafts(items);
      ocrAvailable = res['ocr'] as bool;
      fridgeError = null;
      fridgeLoaded = true;
    } catch (e) {
      fridgeError = describeError(e);
    }
    _changed();
  }

  /// 上次沒做完（App 被關掉）而留下的草稿直接取消，不佔用名額、也不出現在清單
  void _dropStaleDrafts(List<FridgeItem> items) {
    if (_creatingDrafts > 0) return;
    for (final i in items.where((i) => i.isDraft && i.ownerId == me && !_draftsInUse.contains(i.id))) {
      unawaited(cancelDraft(i));
    }
  }

  /// 建立草稿；有照片就順便辨識標籤（可能要幾秒），照片可以不附
  Future<FridgeItem> createDraft(Uint8List? photo, String zone) async {
    _creatingDrafts++;
    try {
      final res = await _session.upload('/api/fridge/draft?zone=$zone', photo ?? Uint8List(0));
      final item = FridgeItem.fromJson(res as Map<String, dynamic>);
      _draftsInUse.add(item.id);
      _putFridge(item);
      return item;
    } finally {
      _creatingDrafts--;
    }
  }

  /// 確認登記（或修改）。沒有到期日就進「待確認」。
  Future<FridgeItem> saveFridge(FridgeItem item, {required String name, required String zone, DateTime? expireOn}) =>
      _fridgeCall('PUT', item.id, '', {'name': name, 'zone': zone, 'expire_on': expireOn == null ? null : formatDay(expireOn)});

  Future<void> cancelDraft(FridgeItem item) async {
    _draftsInUse.remove(item.id);
    fridge.remove(item.id);
    _changed();
    try {
      await _session.send('DELETE', '/api/fridge/${item.id}');
    } catch (_) {
      // 失敗也沒關係：草稿一天後伺服器會自動清掉
    }
  }

  Future<FridgeItem> takeItem(FridgeItem i) => _fridgeCall('POST', i.id, '/take');
  Future<FridgeItem> undoTake(FridgeItem i) => _fridgeCall('POST', i.id, '/undo');
  Future<FridgeItem> discardItem(FridgeItem i) => _fridgeCall('POST', i.id, '/discard');
  Future<FridgeItem> keepItem(FridgeItem i, DateTime until) => _fridgeCall('POST', i.id, '/keep', {'until': formatDay(until)});

  Future<FridgeItem> _fridgeCall(String method, String id, String action, [Object? body]) async {
    try {
      final res = await _session.send(method, '/api/fridge/$id$action', body: body);
      final updated = FridgeItem.fromJson(res as Map<String, dynamic>);
      _draftsInUse.remove(id);
      _putFridge(updated);
      return updated;
    } on ApiException catch (e) {
      if (e.status == 409 || e.status == 404) unawaited(loadFridge()); // 別人先處理了：換成最新狀態
      rethrow;
    }
  }

  Session get session => _session;

  List<StockItem> stock = const [];
  bool stockLoaded = false;
  String? stockError;

  int get lowStockCount => stock.where((i) => i.low).length;

  Future<void> loadStock() async {
    try {
      final res = await _session.send('GET', '/api/stock') as Map<String, dynamic>;
      stock = [for (final j in res['items'] as List<dynamic>) StockItem.fromJson(j as Map<String, dynamic>)];
      stockError = null;
      stockLoaded = true;
    } catch (e) {
      stockError = describeError(e);
    }
    _changed();
  }

  Future<void> saveStock(String name, {int? qty, int? delta, int? minQty, bool isNew = false, String? icon}) async {
    final res = await _session.send(
      'PUT',
      '/api/stock/${Uri.encodeComponent(name)}',
      body: {'qty': ?qty, 'delta': ?delta, 'min_qty': ?minQty, 'new': isNew, 'icon': ?icon},
    );
    final item = StockItem.fromJson(res as Map<String, dynamic>);
    final at = stock.indexWhere((i) => i.name == item.name);
    stock = at < 0 ? [...stock, item] : ([...stock]..[at] = item);
    _changed();
  }

  List<Announcement> announcements = const [];
  bool announcementsLoaded = false;
  String? announcementsError;

  int get pendingAnnouncementCount => announcements.where((a) => a.isPending).length;

  Future<void> loadAnnouncements() async {
    try {
      final res = await _session.send('GET', '/api/announcements') as Map<String, dynamic>;
      announcements = [for (final j in res['items'] as List<dynamic>) Announcement.fromJson(j as Map<String, dynamic>)];
      announcementsError = null;
      announcementsLoaded = true;
    } catch (e) {
      announcementsError = describeError(e);
    }
    _changed();
  }

  Future<Announcement> createAnnouncement(String body) async {
    final res = await _session.send('POST', '/api/announcements', body: {'body': body});
    final item = Announcement.fromJson(res as Map<String, dynamic>);
    announcements = [item, ...announcements.where((a) => a.id != item.id)];
    announcementsLoaded = true;
    announcementsError = null;
    _changed();
    return item;
  }

  Future<Announcement> setAnnouncementDone(Announcement item, {required bool done}) async {
    final res = await _session.send('POST', '/api/announcements/${item.id}/${done ? 'done' : 'reopen'}');
    final updated = Announcement.fromJson(res as Map<String, dynamic>);
    announcements = [
      for (final a in announcements)
        if (a.id == updated.id) updated else a,
    ];
    _changed();
    return updated;
  }

  List<TodoItem> todos = const [];
  bool todosLoaded = false;
  String? todosError;

  int get pendingTodoCount => todos.where((t) => t.isPending).length;

  Future<void> loadTodos() async {
    try {
      final res = await _session.send('GET', '/api/todos') as Map<String, dynamic>;
      todos = [for (final j in res['items'] as List<dynamic>) TodoItem.fromJson(j as Map<String, dynamic>)];
      todosError = null;
      todosLoaded = true;
    } catch (e) {
      todosError = describeError(e);
    }
    _changed();
  }

  Future<TodoItem> createTodo(String body) async {
    final res = await _session.send('POST', '/api/todos', body: {'body': body});
    final item = TodoItem.fromJson(res as Map<String, dynamic>);
    todos = [item, ...todos.where((t) => t.id != item.id)];
    todosLoaded = true;
    todosError = null;
    _changed();
    return item;
  }

  Future<TodoItem> setTodoDone(TodoItem item, {required bool done}) async {
    final res = await _session.send('POST', '/api/todos/${item.id}/${done ? 'done' : 'reopen'}');
    final updated = TodoItem.fromJson(res as Map<String, dynamic>);
    todos = [
      for (final t in todos)
        if (t.id == updated.id) updated else t,
    ];
    _changed();
    return updated;
  }

  Future<void> loadTasks() async {
    try {
      final res = await _session.send('GET', '/api/tasks') as Map<String, dynamic>;
      final list = [for (final j in res['tasks'] as List<dynamic>) SupplyTask.fromJson(j as Map<String, dynamic>)];
      supplyItems = [for (final i in res['items'] as List<dynamic>) CatalogItem.fromJson(i as Map<String, dynamic>)];
      list.forEach(_putTask);
      tasksError = null;
      tasksLoaded = true;
    } catch (e) {
      tasksError = describeError(e);
    }
    _changed();
  }

  /// 回報缺貨。同一品項已有通報時伺服器會拒絕，並說明目前狀態。
  Future<SupplyTask> reportSupply(String item, Uint8List? photo, {bool isNew = false, String? icon}) async {
    try {
      final q = isNew ? '?new=true${icon == null ? '' : '&icon=${Uri.encodeQueryComponent(icon)}'}' : '';
      final res = await _session.upload('/api/supplies/${Uri.encodeComponent(item)}/report$q', photo ?? Uint8List(0));
      final t = SupplyTask.fromJson(res as Map<String, dynamic>);
      _putTask(t);
      return t;
    } on ApiException catch (e) {
      if (e.status == 409) unawaited(loadTasks()); // 別人剛通報了：更新畫面讓使用者看到進度
      rethrow;
    }
  }

  /// 採買人推進一步：待處理 → 已叫貨 → 已到貨。
  Future<SupplyTask> advanceTask(SupplyTask t) => _transition(t, t.status == 'pending' ? 'ordered' : 'arrived');

  Future<SupplyTask> undoTask(SupplyTask t) => _transition(t, 'undo');

  Future<SupplyTask> _transition(SupplyTask t, String action) async {
    try {
      final res = await _session.send('POST', '/api/tasks/${t.id}/$action');
      final updated = SupplyTask.fromJson(res as Map<String, dynamic>);
      // 復原後的 updatedAt 是新的，會正常覆蓋
      _putTask(updated);
      return updated;
    } on ApiException catch (e) {
      if (e.status == 409) unawaited(loadTasks()); // 別人先按了：換成最新狀態
      rethrow;
    }
  }

  // ---------- 讀取訊息 ----------

  Future<({List<ChatMessage> messages, bool hasMore})> _fetch(ChatRoom r, String query) async {
    final page = await _session.send('GET', '/api/rooms/${r.id}/messages$query') as Map<String, dynamic>;
    return (messages: [for (final m in page['messages'] as List<dynamic>) _msg(m as Map<String, dynamic>)], hasMore: page['has_more'] as bool);
  }

  /// 第一次打開對話：載入最新一頁。
  Future<void> load() async {
    final r = group;
    if (r == null || r.loaded || r.loading) return;
    r.loading = true;
    r.loadError = null;
    _changed();
    try {
      final page = await _fetch(r, '');
      r.hasMore = page.hasMore;
      page.messages.forEach(r.add);
      r.synced = page.messages.lastOrNull?.seq ?? 0;
      r.loaded = true;
      if (r.counted > r.synced) unawaited(_catchUp(r)); // 載入途中又有新訊息
    } catch (e) {
      r.loadError = describeError(e);
    }
    r.loading = false;
    _changed();
    _markActiveRead();
  }

  /// 往上捲：載入更早的訊息。
  Future<void> loadOlder(ChatRoom r) async {
    if (!r.loaded || !r.hasMore || r.loading || r.messages.isEmpty) return;
    r.loading = true;
    _changed();
    try {
      final page = await _fetch(r, '?before=${r.messages.first.seq}');
      r.hasMore = page.hasMore;
      page.messages.forEach(r.add);
    } catch (_) {
      // 保留 hasMore，再捲一次就會重試
    }
    r.loading = false;
    _changed();
  }

  Future<void> _catchUp(ChatRoom r) async {
    if (r.catchingUp) return;
    r.catchingUp = true;
    try {
      while (true) {
        final page = await _fetch(r, '?after=${r.synced}');
        page.messages.forEach(r.add);
        r.synced = max(r.synced, page.messages.lastOrNull?.seq ?? 0);
        if (!page.hasMore) break;
      }
      r.synced = max(r.synced, r.counted);
    } catch (_) {
      // synced 沒有前進，下次重連會從同一個位置再補
    }
    r.catchingUp = false;
    _changed();
  }

  // ---------- 照片 ----------

  static const _maxCachedImages = 60;
  final Map<String, Future<Uint8List>> _images = {};

  /// 下載照片（需登入），並在記憶體保留最近看過的。
  Future<Uint8List> image(String path) {
    final hit = _images.remove(path) ?? _session.download(path);
    _images[path] = hit; // 重新放到最後，代表最近使用
    if (_images.length > _maxCachedImages) _images.remove(_images.keys.first);
    return hit;
  }

  /// 加入已送達的訊息；自己剛傳的照片直接用手機上的內容顯示，不必再下載。
  void _deliver(ChatRoom r, ChatMessage m) {
    final upload = m.clientId == null ? null : r.outbox.where((o) => o.clientId == m.clientId).firstOrNull?.upload;
    if (upload != null && m.image != null) _images[m.image!.thumbPath] = Future.value(upload);
    r.add(m);
  }

  /// 下載失敗時丟掉快取，下次會重新下載
  void forgetImage(String path) => _images.remove(path);

  // ---------- 送出 ----------

  /// 收回自己已送達的訊息。成功後先改本機畫面，其他人由即時事件更新。
  Future<void> recall(ChatRoom r, ChatMessage m) async {
    final seq = m.seq;
    if (seq == null || m.senderId != me || m.recalled) return;
    await _session.send('POST', '/api/rooms/${r.id}/messages/$seq/recall');
    final i = r.messages.indexWhere((x) => x.seq == seq);
    if (i >= 0) r.messages[i] = r.messages[i].asRecalled();
    _changed();
  }

  Future<void> send(ChatRoom r, String body) => _enqueue(r, body: body);

  Future<void> sendImage(ChatRoom r, Uint8List bytes) => _enqueue(r, upload: bytes);

  Future<void> _enqueue(ChatRoom r, {String body = '', Uint8List? upload}) {
    final m = ChatMessage(
      seq: null,
      clientId: const Uuid().v4(),
      senderId: me,
      senderName: _session.user!.displayName,
      body: body,
      upload: upload,
      createdAt: DateTime.now(),
    );
    r.outbox.add(m);
    return _post(r, m);
  }

  /// 重送時沿用同一個 clientId，伺服器不會重複建立。
  Future<void> retry(ChatRoom r, ChatMessage m) => _post(r, m);

  void discard(ChatRoom r, ChatMessage m) {
    r.outbox.remove(m);
    _changed();
  }

  Future<void> _post(ChatRoom r, ChatMessage m) async {
    m.error = null;
    _changed();
    try {
      final upload = m.upload;
      final res = upload == null
          ? await _session.send('POST', '/api/rooms/${r.id}/messages', body: {'client_id': m.clientId, 'body': m.body})
          : await _session.upload('/api/rooms/${r.id}/images?client_id=${m.clientId}', upload);
      _deliver(r, _msg(res as Map<String, dynamic>));
    } catch (e) {
      m.error = describeError(e);
    }
    _changed();
  }

  // ---------- 已讀 ----------

  /// 切換到聊天分頁時設為 true，離開時設為 false
  void setReading(bool reading) {
    _reading = reading;
    if (!reading) return;
    load();
    _markActiveRead();
  }

  void _markActiveRead() {
    final r = _reading ? group : null;
    if (r == null || !r.loaded || !_onScreen || r.unread == 0) return;
    r.unread = 0;
    clearNotifications(r.id).ignore();
    _session.send('POST', '/api/rooms/${r.id}/read', body: {'seq': r.counted}).then((_) {}, onError: (_) {});
    _changed();
  }
}
