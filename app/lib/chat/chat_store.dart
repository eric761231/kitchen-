import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:uuid/uuid.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import '../api.dart';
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
      case 'message':
        final raw = e['message'] as Map<String, dynamic>;
        final r = room(raw['room_id'] as String);
        if (r == null) return;
        final m = ChatMessage.fromJson(raw);
        if (r.loaded) {
          _deliver(r, m);
          if (!r.catchingUp) r.synced = max(r.synced, m.seq!);
        }
        if (m.seq! > r.counted) {
          r.counted = m.seq!;
          if (m.senderId != me) r.unread++;
        }
        _markActiveRead();
      case 'read':
        final r = room(e['room_id'] as String);
        if (r == null) return;
        final user = e['user_id'] as String;
        final seq = e['last_read_seq'] as int;
        r.reads[user] = max(r.reads[user] ?? 0, seq);
        if (user == me && seq >= r.counted) r.unread = 0; // 在另一台裝置讀過
    }
    _changed();
  }

  /// 重新取得聊天室清單，並替已開啟過的聊天室補訊息。
  Future<void> _sync() async {
    if (_syncing) return;
    _syncing = true;
    try {
      final list = await _session.send('GET', '/api/rooms') as List<dynamic>;
      rooms = [
        for (final j in list.cast<Map<String, dynamic>>()) _mergeRoom(j),
      ];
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

  // ---------- 讀取訊息 ----------

  Future<({List<ChatMessage> messages, bool hasMore})> _fetch(ChatRoom r, String query) async {
    final page = await _session.send('GET', '/api/rooms/${r.id}/messages$query') as Map<String, dynamic>;
    return (
      messages: [for (final m in page['messages'] as List<dynamic>) ChatMessage.fromJson(m as Map<String, dynamic>)],
      hasMore: page['has_more'] as bool,
    );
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
      _deliver(r, ChatMessage.fromJson(res as Map<String, dynamic>));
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
