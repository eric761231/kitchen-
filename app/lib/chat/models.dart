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

class ChatMessage {
  ChatMessage({
    required this.seq,
    required this.clientId,
    required this.senderId,
    required this.senderName,
    required this.body,
    required this.createdAt,
    this.image,
    this.upload,
    this.error,
  });

  factory ChatMessage.fromJson(Map<String, dynamic> j) => ChatMessage(
        seq: j['seq'] as int,
        clientId: j['client_id'] as String?,
        senderId: j['sender_id'] as String?,
        senderName: j['sender_name'] as String,
        body: j['body'] as String,
        createdAt: DateTime.parse(j['created_at'] as String).toLocal(),
        image: j['image_id'] == null ? null : ChatImage(j['image_id'] as String, j['image_width'] as int, j['image_height'] as int),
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

  /// 等待上傳的照片內容
  final Uint8List? upload;

  /// 送出失敗的原因；null 代表正在送出或已送達
  String? error;
}

class ChatRoom {
  ChatRoom({required this.id, required this.name});

  final String id;
  final String name;
  int unread = 0;

  /// 使用者 → 讀到的 seq
  final Map<String, int> reads = {};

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
