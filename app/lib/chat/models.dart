import 'package:flutter/foundation.dart' show ValueNotifier;
import 'dart:typed_data';

/// 已上傳的照片；寬高用來在載入前先保留版面
class ChatImage {
  const ChatImage(this.id, this.width, this.height);
  final String id;
  final int width;
  final int height;

  String get path => '/api/images/$id';
  String get thumbPath => '$path?thumb=true';
}

/// 缺貨通報
class SupplyTask {
  SupplyTask({
    required this.id,
    required this.item,
    required this.no,
    required this.icon,
    required this.reporterNo,
    required this.status,
    required this.reporterId,
    required this.reporterName,
    required this.createdAt,
    required this.updatedAt,
    this.image,
    this.handlerName,
    this.updatedBy,
  });

  factory SupplyTask.fromJson(Map<String, dynamic> j) => SupplyTask(
    id: j['id'] as String,
    item: j['item'] as String,
    no: j['no'] as int,
    icon: j['icon'] as String,
    reporterNo: j['reporter_no'] as String,
    status: j['status'] as String,
    reporterId: j['reporter_id'] as String,
    reporterName: j['reporter_name'] as String,
    createdAt: DateTime.parse(j['created_at'] as String).toLocal(),
    updatedAt: DateTime.parse(j['updated_at'] as String).toLocal(),
    image: j['image_id'] == null ? null : ChatImage(j['image_id'] as String, j['image_width'] as int, j['image_height'] as int),
    handlerName: j['handler_name'] as String?,
    updatedBy: j['updated_by'] as String?,
  );

  final String id;
  final String item;

  /// 流水編號、圖示、回報者的員工編號
  final int no;
  final String icon;
  final String reporterNo;

  /// pending（待處理）／ordered（已叫貨）／arrived（已到貨）
  final String status;
  final String reporterId;
  final String reporterName;
  final DateTime createdAt;
  final DateTime updatedAt;
  final ChatImage? image;
  final String? handlerName;
  final String? updatedBy;

  bool get isOpen => status != 'arrived';
}

/// 標籤辨識的結果（只有草稿與待確認的物品有）
class DateSuggestion {
  const DateSuggestion({required this.state, this.date, this.confident = false, this.candidates = const []});

  factory DateSuggestion.fromJson(Map<String, dynamic> j) => DateSuggestion(
    state: j['state'] as String,
    date: parseDay(j['date'] as String?),
    confident: j['confident'] as bool,
    candidates: [for (final d in j['candidates'] as List<dynamic>) parseDay(d as String)!],
  );

  /// off（沒有辨識功能）／failed（辨識失敗）／ok
  final String state;
  final DateTime? date;

  /// 標示明確、唯一時才為 true，才會預填
  final bool confident;
  final List<DateTime> candidates;
}

/// "2026-12-31" → 當地的日期（沒有時間）
DateTime? parseDay(String? s) {
  if (s == null) return null;
  final p = s.split('-').map(int.parse).toList();
  return DateTime(p[0], p[1], p[2]);
}

String formatDay(DateTime d) => '${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}';

DateTime today() {
  final n = DateTime.now();
  return DateTime(n.year, n.month, n.day);
}

/// 冰箱物品
class FridgeItem {
  FridgeItem({
    required this.id,
    required this.ownerId,
    required this.ownerName,
    required this.name,
    required this.zone,
    required this.status,
    this.image,
    required this.updatedAt,
    this.expireOn,
    this.suggestion,
    this.endedBy,
    this.endedByName,
  });

  factory FridgeItem.fromJson(Map<String, dynamic> j) => FridgeItem(
    id: j['id'] as String,
    ownerId: j['owner_id'] as String,
    ownerName: j['owner_name'] as String,
    name: j['name'] as String,
    zone: j['zone'] as String,
    status: j['status'] as String,
    expireOn: parseDay(j['expire_on'] as String?),
    image: j['image_id'] == null ? null : ChatImage(j['image_id'] as String, j['image_width'] as int, j['image_height'] as int),
    suggestion: j['suggestion'] == null ? null : DateSuggestion.fromJson(j['suggestion'] as Map<String, dynamic>),
    endedBy: j['ended_by'] as String?,
    endedByName: j['ended_by_name'] as String?,
    updatedAt: DateTime.parse(j['updated_at'] as String).toLocal(),
  );

  final String id;
  final String ownerId;
  final String ownerName;
  final String name;

  /// fridge（冷藏）／freezer（冷凍）
  final String zone;

  /// draft（還沒確認）／review（到期日待確認）／active／taken／discarded
  final String status;
  final DateTime? expireOn;
  final ChatImage? image;
  final DateSuggestion? suggestion;
  final String? endedBy;
  final String? endedByName;
  final DateTime updatedAt;

  bool get isOpen => status == 'review' || status == 'active';
  bool get isDraft => status == 'draft';
  String get zoneLabel => zone == 'freezer' ? '冷凍' : '冷藏';

  /// 距離到期還有幾天；已過期為負數。沒有到期日為 null
  int? daysLeft([DateTime? now]) => expireOn?.difference(now ?? today()).inDays;
  bool get isExpired => (daysLeft() ?? 0) < 0;
}

class ChatMessage {
  ChatMessage({
    required this.seq,
    required this.clientId,
    required this.senderId,
    required this.senderName,
    required this.body,
    required this.createdAt,
    this.image,
    this.task,
    this.fridgeItem,
    this.upload,
    this.error,
    this.recalled = false,
  });

  factory ChatMessage.fromJson(Map<String, dynamic> j) => ChatMessage(
    seq: j['seq'] as int,
    clientId: j['client_id'] as String?,
    senderId: j['sender_id'] as String?,
    senderName: j['sender_name'] as String,
    body: j['body'] as String,
    createdAt: DateTime.parse(j['created_at'] as String).toLocal(),
    image: j['image_id'] == null ? null : ChatImage(j['image_id'] as String, j['image_width'] as int, j['image_height'] as int),
    task: j['task'] == null ? null : SupplyTask.fromJson(j['task'] as Map<String, dynamic>),
    fridgeItem: j['fridge_item'] == null ? null : FridgeItem.fromJson(j['fridge_item'] as Map<String, dynamic>),
    recalled: j['recalled'] == true,
  );

  /// null 代表還沒送達伺服器
  final int? seq;
  final String? clientId;

  /// null 代表小助手
  final String? senderId;
  final String senderName;
  final String body;
  final DateTime createdAt;
  final ChatImage? image;

  /// 小助手的缺貨通報卡片；狀態以 [ChatStore.tasks] 為準（會即時更新）
  final SupplyTask? task;

  /// 小助手的冰箱到期卡片；狀態以 [ChatStore.fridge] 為準（會即時更新）
  final FridgeItem? fridgeItem;

  /// 等待上傳的照片內容
  final Uint8List? upload;

  /// 送出失敗的原因；null 代表正在送出或已送達
  String? error;

  /// 發送者已收回，畫面只顯示「已收回」
  final bool recalled;

  ChatMessage asRecalled() => ChatMessage(
    seq: seq,
    clientId: clientId,
    senderId: senderId,
    senderName: senderName,
    body: '',
    createdAt: createdAt,
    recalled: true,
  );
}

class ChatRoom {
  ChatRoom({required this.id, required this.name});

  final String id;
  final String name;
  int unread = 0;

  /// 使用者 → 讀到的 seq
  final Map<String, int> reads = {};

  /// 有人讀過新訊息時加一。只有氣泡上的「已讀 N」監聽它，不會重畫整個對話
  final ValueNotifier<int> readsVersion = ValueNotifier(0);

  /// 已送達的訊息，由舊到新
  final List<ChatMessage> messages = [];

  /// 還沒送達（傳送中或失敗），由舊到新
  final List<ChatMessage> outbox = [];

  bool loaded = false;
  bool hasMore = false;
  bool loading = false;
  String? loadError;

  /// 這個 seq 以前的訊息都已確實收齊，斷線後從這裡開始補
  int synced = 0;
  bool catchingUp = false;

  /// 已計入 unread 的最後一則
  int counted = 0;

  /// 除了 [me] 以外有幾人讀過 [seq]
  int readCount(int seq, String me) => reads.entries.where((e) => e.key != me && e.value >= seq).length;

  /// 依 seq 插入並去除重複；同時移除已送達的待送訊息。
  void add(ChatMessage m) {
    if (m.clientId != null) outbox.removeWhere((o) => o.clientId == m.clientId);
    var i = messages.length;
    while (i > 0 && messages[i - 1].seq! > m.seq!) {
      i--;
    }
    if (i > 0 && messages[i - 1].seq == m.seq) return;
    messages.insert(i, m);
  }
}

/// 耗材庫存；qty 為 null 代表還沒盤點
class StockItem {
  StockItem.fromJson(Map<String, dynamic> j) : name = j['name'] as String, icon = j['icon'] as String, qty = j['qty'] as int?, minQty = j['min_qty'] as int;

  final String name;
  final String icon;
  final int? qty;
  final int minQty;

  bool get low => qty != null && qty! <= minQty;
}

/// 佈達事項；status 為 pending（待佈達）或 done（佈達完成）
class Announcement {
  Announcement.fromJson(Map<String, dynamic> j)
    : id = j['id'] as String,
      body = j['body'] as String,
      status = j['status'] as String,
      createdByName = j['created_by_name'] as String,
      source = j['source'] as String,
      doneByName = j['done_by_name'] as String?,
      createdAt = DateTime.parse(j['created_at'] as String).toLocal(),
      doneAt = j['done_at'] == null ? null : DateTime.parse(j['done_at'] as String).toLocal();

  final String id;
  final String body;
  final String status;
  final String createdByName;
  final String source;
  final String? doneByName;
  final DateTime createdAt;
  final DateTime? doneAt;

  bool get isPending => status == 'pending';
}

/// 一般待辦；status 為 pending（待辦）或 done（完成）。與缺貨通報、佈達分開。
class TodoItem {
  TodoItem.fromJson(Map<String, dynamic> j)
    : id = j['id'] as String,
      body = j['body'] as String,
      status = j['status'] as String,
      createdByName = j['created_by_name'] as String,
      source = j['source'] as String,
      doneByName = j['done_by_name'] as String?,
      createdAt = DateTime.parse(j['created_at'] as String).toLocal(),
      doneAt = j['done_at'] == null ? null : DateTime.parse(j['done_at'] as String).toLocal();

  final String id;
  final String body;
  final String status;
  final String createdByName;
  final String source;
  final String? doneByName;
  final DateTime createdAt;
  final DateTime? doneAt;

  bool get isPending => status == 'pending';
}
