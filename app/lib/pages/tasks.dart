import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'photo.dart';
import 'widgets.dart';

const _statusLabels = {'pending': '待處理', 'ordered': '已叫貨', 'arrived': '已到貨'};
const _statusIcons = {'pending': Icons.schedule, 'ordered': Icons.local_shipping_outlined, 'arrived': Icons.check_circle_outline};

String statusLabel(String status) => _statusLabels[status] ?? status;

/// 狀態標籤：圖示＋文字＋顏色，不只靠顏色
class StatusChip extends StatelessWidget {
  const StatusChip({super.key, required this.status});
  final String status;

  @override
  Widget build(BuildContext context) {
    final colors = context.status;
    final tone = switch (status) {
      'pending' => colors.pending,
      'ordered' => colors.ordered,
      _ => colors.done,
    };
    return Tooltip(
      message: statusLabel(status),
      child: Semantics(
        label: statusLabel(status),
        excludeSemantics: true,
        child: DecoratedBox(
          decoration: BoxDecoration(color: tone.background, borderRadius: BorderRadius.circular(Radii.sm)),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(_statusIcons[status], size: Space.lg, color: tone.foreground),
                const SizedBox(width: Space.xs),
                Text(
                  statusLabel(status),
                  style: Theme.of(context).textTheme.labelMedium?.copyWith(color: tone.foreground, fontWeight: FontWeight.w600),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// 狀態標籤旁的補充說明，例如「小明處理中」（標籤本身已經寫了狀態，這裡不重複）
String progressText(SupplyTask t) => switch (t.status) {
  'pending' => '等採買人員處理',
  'ordered' => '${t.handlerName ?? '採買'}處理中',
  _ => '已到貨',
};

/// 通報卡片：對話、待辦、回報頁共用。狀態以 store 為準，別人按了按鈕會即時更新。
/// 採買人在卡片上就能完成動作（已叫貨／已到貨），完成後可在 5 秒內復原。
class TaskCard extends StatelessWidget {
  const TaskCard({super.key, required this.store, required this.task});
  final ChatStore store;
  final SupplyTask task;

  Future<void> _advance(BuildContext context, SupplyTask t) async {
    final messenger = ScaffoldMessenger.of(context);
    await InFlight.run('task:${t.id}', () async {
      try {
        final updated = await store.advanceTask(t);
        messenger
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: Text('已標記為${statusLabel(updated.status)}'),
              duration: const Duration(seconds: 5),
              action: SnackBarAction(
                label: '復原',
                onPressed: () async {
                  // 卡片可能已經不在畫面上，所以用先取好的 messenger
                  try {
                    await store.undoTask(updated);
                  } catch (e) {
                    messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
                  }
                },
              ),
            ),
          );
      } catch (e) {
        messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
      }
    });
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([store, InFlight.listenable]),
    builder: (context, _) {
      final t = store.tasks[task.id] ?? task;
      final busy = InFlight.has('task:${task.id}');
      final theme = darkCardTheme(Theme.of(context));
      final muted = theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
      final image = t.image;
      final action = t.status == 'pending' ? '已叫貨' : '已到貨';
      final colors = context.status;
      final tone = switch (t.status) {
        'pending' => colors.pending,
        'ordered' => colors.ordered,
        _ => colors.done,
      };
      return AccentCard(
        tone: tone,
        child: Padding(
          padding: const EdgeInsets.all(Space.md),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (image != null) ...[
                    SizedBox.square(
                      dimension: kTaskThumbSize,
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(Radii.sm),
                        child: Stack(
                          fit: StackFit.expand,
                          children: [
                            RemotePhoto(store: store, path: image.thumbPath),
                            Material(
                              type: MaterialType.transparency,
                              child: Semantics(
                                button: true,
                                label: '看${t.item}的照片',
                                child: InkWell(
                                  onTap: () => Navigator.of(context).push(
                                    MaterialPageRoute<void>(
                                      fullscreenDialog: true,
                                      builder: (_) => PhotoPage(store: store, image: image),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(width: Space.md),
                  ] else ...[
                    IconBadge(icon: Icons.inventory_2_outlined, size: kTaskThumbSize * 0.7, tone: tone),
                    const SizedBox(width: Space.md),
                  ],
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('${t.item}缺貨', style: theme.textTheme.titleMedium),
                        const SizedBox(height: Space.xs),
                        StatusChip(status: t.status),
                        const SizedBox(height: Space.xs),
                        Text('${t.reporterName}・${ago(t.createdAt)}', style: muted),
                        if (t.status != 'pending') Text(t.status == 'ordered' ? '${t.handlerName ?? '採買'}已叫貨' : '${ago(t.updatedAt)}到貨', style: muted),
                      ],
                    ),
                  ),
                ],
              ),
              if (t.isOpen) ...[
                const SizedBox(height: Space.md),
                if (store.isHandler)
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton.icon(
                      style: primaryActionStyle(),
                      onPressed: busy ? null : () => _advance(context, t),
                      icon: Icon(t.status == 'pending' ? Icons.local_shipping_outlined : Icons.inventory_outlined),
                      label: Text(action),
                    ),
                  )
                else
                  Align(
                    alignment: Alignment.centerRight,
                    child: Tooltip(
                      message: t.status == 'pending' ? '等採買人員處理' : '採買人員已叫貨，到貨後會通知',
                      child: Icon(t.status == 'pending' ? Icons.hourglass_empty : Icons.local_shipping_outlined, color: theme.colorScheme.onSurfaceVariant),
                    ),
                  ),
              ],
            ],
          ),
        ),
      );
    },
  );
}
