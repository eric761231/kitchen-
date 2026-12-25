import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../push/push_controller.dart';
import '../theme.dart';
import 'photo.dart';
import 'fridge_card.dart';
import 'tasks.dart';
import 'widgets.dart';

String _two(int n) => n.toString().padLeft(2, '0');
String _clock(DateTime t) => '${_two(t.hour)}:${_two(t.minute)}';
bool _sameDay(DateTime a, DateTime b) => a.year == b.year && a.month == b.month && a.day == b.day;

/// 聊天分頁：全員群組，小助手的提醒也在同一個對話裡。
class ChatView extends StatefulWidget {
  const ChatView({super.key, required this.store, required this.push});
  final ChatStore store;
  final PushController push;

  @override
  State<ChatView> createState() => _ChatViewState();
}

class _ChatViewState extends State<ChatView> {
  static const double _photoEdge = 1600;
  final _input = TextEditingController();

  @override
  void dispose() {
    _input.dispose();
    super.dispose();
  }

  Future<void> _recall(ChatRoom room, ChatMessage message) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(Icons.undo),
        title: const Text('收回這則訊息？'),
        content: const Text('收回後，其他人只會看到「已收回」。'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('取消')),
          FilledButton(style: dangerActionStyle(Theme.of(context).colorScheme), onPressed: () => Navigator.pop(context, true), child: const Text('收回')),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    await runWithFeedback(context, () => widget.store.recall(room, message), success: '已收回', describe: describeError);
  }

  void _send(ChatRoom room) {
    final text = _input.text.trim();
    if (text.isEmpty) return;
    _input.clear();
    widget.store.send(room, text);
  }

  /// 照片按鈕：拍照，或從相簿選（可一次多張）。
  Future<void> _pickPhoto(ChatRoom room) async {
    final source = await showModalBottomSheet<ImageSource>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(leading: const Icon(Icons.photo_camera_outlined), title: const Text('拍照'), onTap: () => Navigator.pop(context, ImageSource.camera)),
            ListTile(leading: const Icon(Icons.photo_library_outlined), title: const Text('從相簿選照片'), onTap: () => Navigator.pop(context, ImageSource.gallery)),
            const SizedBox(height: Space.lg),
          ],
        ),
      ),
    );
    if (source == null || !mounted) return;
    await runWithFeedback(context, () async {
      final picker = ImagePicker();
      // 先在手機縮小再上傳，節省流量
      final photos = source == ImageSource.camera
          ? [await picker.pickImage(source: source, maxWidth: _photoEdge, maxHeight: _photoEdge, imageQuality: 85)]
          : await picker.pickMultiImage(maxWidth: _photoEdge, maxHeight: _photoEdge, imageQuality: 85);
      for (final photo in photos.nonNulls) {
        widget.store.sendImage(room, await photo.readAsBytes()).ignore();
      }
    }, describe: (_) => '無法讀取照片，請確認已允許使用相機與照片');
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([widget.store, widget.push]),
    builder: (context, _) {
      final store = widget.store;
      final room = store.group;
      if (room == null) {
        return store.roomsError == null
            ? const ContentWidth(child: SkeletonList(count: 4))
            : StateMessage(icon: Icons.cloud_off_outlined, title: store.roomsError!, actionLabel: '重試', onAction: store.retryNow);
      }
      final status = widget.push.status;
      return ContentWidth(
        child: Column(
          children: [
            if (!store.online) const ConnectionBanner(),
            if (status == PushStatus.off || status == PushStatus.needsInstall) _PushPrompt(push: widget.push),
            Expanded(child: _body(room)),
            _composer(room),
          ],
        ),
      );
    },
  );

  Widget _body(ChatRoom room) {
    if (!room.loaded) {
      return room.loadError == null
          ? const SkeletonList(count: 4)
          : StateMessage(icon: Icons.cloud_off_outlined, title: room.loadError!, actionLabel: '重試', onAction: widget.store.load);
    }
    final items = [...room.messages, ...room.outbox];
    if (items.isEmpty) {
      return const SizedBox.expand();
    }
    // 用 SelectionArea 而非 SelectableText：文字可選取，手機報讀功能也讀得到內容
    return SelectionArea(
      child: NotificationListener<ScrollNotification>(
        onNotification: (n) {
          // 列表反向排列，extentAfter 是距離最舊訊息的長度
          if (n.metrics.extentAfter < n.metrics.viewportDimension) widget.store.loadOlder(room);
          return false;
        },
        child: ListView.builder(
          reverse: true,
          padding: const EdgeInsets.all(Space.lg),
          itemCount: items.length + (room.hasMore ? 1 : 0),
          itemBuilder: (context, i) {
            if (i == items.length) {
              return const Padding(
                padding: EdgeInsets.all(Space.lg),
                child: Center(child: CircularProgressIndicator()),
              );
            }
            final index = items.length - 1 - i;
            final m = items[index];
            final prev = index > 0 ? items[index - 1] : null;
            final newDay = prev == null || !_sameDay(prev.createdAt, m.createdAt);
            return Column(
              key: ValueKey(m.clientId ?? m.seq),
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (newDay) _DayLabel(m.createdAt),
                _Bubble(
                  store: widget.store,
                  message: m,
                  mine: m.senderId == widget.store.me,
                  showName: newDay || prev.senderId != m.senderId,
                  room: room,
                  onRetry: () => widget.store.retry(room, m),
                  onDiscard: () => widget.store.discard(room, m),
                  onRecall: () => _recall(room, m),
                ),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _composer(ChatRoom room) => DecoratedBox(
    decoration: BoxDecoration(color: Theme.of(context).colorScheme.surfaceContainerLow),
    child: Padding(
      padding: const EdgeInsets.all(Space.sm),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          IconButton(
            tooltip: '傳送照片',
            constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
            onPressed: () => _pickPhoto(room),
            icon: const Icon(Icons.photo_camera_outlined),
          ),
          const SizedBox(width: Space.xs),
          Expanded(
            child: TextField(
              controller: _input,
              minLines: 1,
              maxLines: 5,
              keyboardType: TextInputType.multiline,
              decoration: const InputDecoration(hintText: '輸入訊息'),
            ),
          ),
          const SizedBox(width: Space.sm),
          IconButton.filled(
            tooltip: '送出',
            constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
            onPressed: () => _send(room),
            icon: const Icon(Icons.send),
          ),
        ],
      ),
    ),
  );
}

class _DayLabel extends StatelessWidget {
  const _DayLabel(this.day);
  final DateTime day;

  @override
  Widget build(BuildContext context) {
    final now = DateTime.now();
    final label = _sameDay(day, now)
        ? '今天'
        : _sameDay(day, DateTime(now.year, now.month, now.day - 1))
        ? '昨天'
        : '${day.year == now.year ? '' : '${day.year} 年 '}${day.month} 月 ${day.day} 日';
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: Space.lg),
      child: Text(
        label,
        textAlign: TextAlign.center,
        style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
      ),
    );
  }
}

class _Bubble extends StatelessWidget {
  const _Bubble({
    required this.store,
    required this.message,
    required this.mine,
    required this.showName,
    required this.room,
    required this.onRetry,
    required this.onDiscard,
    required this.onRecall,
  });
  final ChatStore store;
  final ChatMessage message;
  final bool mine;
  final bool showName;
  final ChatRoom room;
  final VoidCallback onRetry;
  final VoidCallback onDiscard;
  final VoidCallback onRecall;

  Widget _meta(TextStyle? style) {
    if (message.seq == null) return Text('傳送中…', style: style);
    return Column(
      crossAxisAlignment: mine ? CrossAxisAlignment.end : CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (mine)
          ValueListenableBuilder<int>(
            valueListenable: room.readsVersion,
            builder: (context, _, _) {
              final n = room.readCount(message.seq!, store.me);
              return n == 0
                  ? const SizedBox.shrink()
                  : Tooltip(
                      message: '$n 人已讀',
                      child: Text('已讀 $n', style: style?.copyWith(fontWeight: FontWeight.w600)),
                    );
            },
          ),
        Text(_clock(message.createdAt), style: style),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final cs = theme.colorScheme;
    final label = theme.textTheme.labelMedium?.copyWith(color: cs.onSurfaceVariant);
    final failed = message.error != null;
    final assistant = message.senderId == null;
    final (background, foreground) = mine
        ? (cs.primary, cs.onPrimary)
        : assistant
        ? (cs.tertiaryContainer, cs.onTertiaryContainer)
        : (kSurfaceMid.withValues(alpha: 0.9), cs.onSurface);
    // 不對稱圓角：靠發話者那一側的下角收小，像對話框的尖角
    final radius = BorderRadius.only(
      topLeft: const Radius.circular(Radii.lg),
      topRight: const Radius.circular(Radii.lg),
      bottomLeft: Radius.circular(mine ? Radii.lg : Radii.sm),
      bottomRight: Radius.circular(mine ? Radii.sm : Radii.lg),
    );
    return Padding(
      padding: EdgeInsets.only(top: showName ? Space.md : Space.xs),
      child: Column(
        crossAxisAlignment: mine ? CrossAxisAlignment.end : CrossAxisAlignment.start,
        children: [
          if (showName && !mine)
            Padding(
              padding: const EdgeInsets.only(bottom: Space.xs),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (assistant) ...[Icon(Icons.support_agent, size: Space.lg, color: cs.onSurfaceVariant), const SizedBox(width: Space.xs)],
                  Text(message.senderName, style: label),
                ],
              ),
            ),
          FractionallySizedBox(
            widthFactor: 0.92,
            alignment: mine ? Alignment.centerRight : Alignment.centerLeft,
            child: Row(
              mainAxisAlignment: mine ? MainAxisAlignment.end : MainAxisAlignment.start,
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                // LINE 的做法：自己的訊息，「已讀 N」與時間在氣泡左下角
                if (mine && !failed) _meta(label),
                const SizedBox(width: Space.xs),
                Flexible(
                  child: Align(
                    widthFactor: 1,
                    alignment: mine ? Alignment.centerRight : Alignment.centerLeft,
                    child: Align(
                      widthFactor: 1,
                      alignment: mine ? Alignment.centerRight : Alignment.centerLeft,
                      child: message.recalled
                          ? _Glass(
                              glass: !mine && !assistant,
                              color: background,
                              radius: radius,
                              child: Padding(
                                padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.sm),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Icon(Icons.undo, color: foreground),
                                    const SizedBox(width: Space.xs),
                                    Text('已收回', style: theme.textTheme.bodyLarge?.copyWith(color: foreground)),
                                  ],
                                ),
                              ),
                            )
                          : message.task != null
                          ? TaskCard(store: store, task: message.task!)
                          : message.fridgeItem != null
                          ? FridgeCard(store: store, item: message.fridgeItem!)
                          : message.image != null || message.upload != null
                          ? PhotoBubble(store: store, message: message)
                          : _Glass(
                              glass: !mine && !assistant,
                              color: background,
                              radius: radius,
                              child: Padding(
                                padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.sm),
                                child: Text(message.body, style: theme.textTheme.bodyLarge?.copyWith(color: foreground)),
                              ),
                            ),
                    ),
                  ),
                ),
                const SizedBox(width: Space.xs),
                if (!mine && !failed) _meta(label),
              ],
            ),
          ),
          if (mine && !failed && !message.recalled && message.seq != null)
            TextButton(onPressed: onRecall, child: const Text('收回')),
          if (failed)
            Wrap(
              alignment: WrapAlignment.end,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Icon(Icons.error_outline, color: cs.error),
                const SizedBox(width: Space.xs),
                Text(message.error == kOfflineMessage ? '沒有送出' : '沒有送出：${message.error}', style: label?.copyWith(color: cs.error)),
                TextButton(onPressed: onRetry, child: const Text('重試')),
                TextButton(onPressed: onDiscard, child: const Text('捨棄')),
              ],
            ),
        ],
      ),
    );
  }
}

class ConnectionBanner extends StatelessWidget {
  const ConnectionBanner({super.key});

  @override
  Widget build(BuildContext context) {
    final tone = context.status.pending;
    return Semantics(
      liveRegion: true,
      child: Container(
        color: tone.background,
        padding: const EdgeInsets.symmetric(horizontal: Space.lg, vertical: Space.sm),
        child: Row(
          children: [
            Icon(Icons.sync_problem, color: tone.foreground),
            const SizedBox(width: Space.sm),
            Expanded(
              child: Text('連線中斷，正在重新連線…', style: TextStyle(color: tone.foreground)),
            ),
          ],
        ),
      ),
    );
  }
}

class _PushPrompt extends StatelessWidget {
  const _PushPrompt({required this.push});
  final PushController push;

  @override
  Widget build(BuildContext context) {
    final install = push.status == PushStatus.needsInstall;
    return Container(
      color: Theme.of(context).colorScheme.secondaryContainer,
      padding: const EdgeInsets.symmetric(horizontal: Space.lg, vertical: Space.sm),
      child: Row(
        children: [
          const Icon(Icons.notifications_active_outlined),
          const SizedBox(width: Space.md),
          Expanded(child: Text(install ? '想收到通知，先點 Safari 的「分享」→「加入主畫面」，再從圖示開啟' : '開啟通知，才不會漏掉訊息')),
          if (!install)
            TextButton(
              onPressed: push.busy ? null : () => runWithFeedback(context, push.enable, describe: describeError),
              child: Text(push.busy ? '開啟中…' : '開啟'),
            ),
        ],
      ),
    );
  }
}

/// 別人的氣泡用毛玻璃，自己的深黑實心
class _Glass extends StatelessWidget {
  const _Glass({required this.glass, required this.color, required this.radius, required this.child});
  final bool glass;
  final Color color;
  final BorderRadius radius;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final box = DecoratedBox(
      decoration: BoxDecoration(color: color, borderRadius: radius),
      child: child,
    );
    if (!glass) return box;
    return ClipRRect(
      borderRadius: radius,
      child: BackdropFilter(filter: ImageFilter.blur(sigmaX: 14, sigmaY: 14), child: box),
    );
  }
}
