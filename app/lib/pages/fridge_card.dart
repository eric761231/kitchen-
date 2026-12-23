import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'fridge_register.dart';
import 'photo.dart';
import 'widgets.dart';

/// 卡片左側色條的顏色：與 [ExpiryChip] 同一套判斷
StatusTone expiryTone(BuildContext context, FridgeItem item) {
  final colors = context.status;
  final d = item.daysLeft();
  if (item.status == 'taken') return colors.done;
  if (item.status == 'discarded' || item.status == 'draft' || d == null) return colors.ordered;
  if (d < 0) return colors.danger;
  if (d <= 3) return colors.pending;
  return colors.done;
}

/// 到期狀態標籤：圖示＋文字＋顏色，不只靠顏色
class ExpiryChip extends StatelessWidget {
  const ExpiryChip({super.key, required this.item});
  final FridgeItem item;

  @override
  Widget build(BuildContext context) {
    final colors = context.status;
    final d = item.daysLeft();
    final (StatusTone tone, IconData icon, String label) = switch (item.status) {
      'taken' => (colors.done, Icons.check_circle_outline, '已拿走'),
      'discarded' => (colors.ordered, Icons.delete_outline, '已丟掉'),
      'draft' => (colors.ordered, Icons.edit_outlined, '尚未確認'),
      _ when d == null => (colors.ordered, Icons.help_outline, '到期日待確認'),
      _ when d < 0 => (colors.danger, Icons.error_outline, '已過期${-d}天'),
      _ when d == 0 => (colors.pending, Icons.schedule, '今天到期'),
      _ when d == 1 => (colors.pending, Icons.schedule, '明天到期'),
      _ when d <= 3 => (colors.pending, Icons.schedule, '$d天後到期'),
      _ => (colors.done, Icons.check_circle_outline, '$d天後到期'),
    };
    return Tooltip(
      message: label,
      child: Semantics(
        label: label,
        excludeSemantics: true,
        child: DecoratedBox(
          decoration: BoxDecoration(color: tone.background, borderRadius: BorderRadius.circular(Radii.sm)),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: Space.lg, color: tone.foreground),
                ...[
                  const SizedBox(width: Space.xs),
                  Text(
                    label,
                    style: Theme.of(context).textTheme.labelMedium?.copyWith(color: tone.foreground, fontWeight: FontWeight.w600),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

String shortDay(DateTime d) => d.year == today().year ? '${d.month}/${d.day}' : '${d.year}/${d.month}/${d.day}';

/// 物品說明：「小明・冷藏・到期 12/31」
String itemSubtitle(FridgeItem i) => [i.ownerName, i.zoneLabel, if (i.expireOn != null) '到期 ${shortDay(i.expireOn!)}'].join('・');

/// 冰箱物品卡片：對話裡的到期提醒與冰箱頁共用。狀態以 store 為準，別人處理後會即時更新。
/// 物主在卡片上就能「我拿走了／保留到…／丟掉」；其他人只能丟掉已過期的。
class FridgeCard extends StatelessWidget {
  const FridgeCard({super.key, required this.store, required this.item});
  final ChatStore store;
  final FridgeItem item;

  Future<void> _run(
    BuildContext context,
    Future<FridgeItem> Function() action, {
    String Function(FridgeItem)? done,
    SnackBarAction? Function(FridgeItem)? undo,
  }) async {
    final messenger = ScaffoldMessenger.of(context);
    await InFlight.run('fridge:${item.id}', () async {
      try {
        final updated = await action();
        if (done != null) {
          messenger
            ..hideCurrentSnackBar()
            ..showSnackBar(SnackBar(content: Text(done(updated)), duration: const Duration(seconds: 5), action: undo?.call(updated)));
        }
      } catch (e) {
        messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
      }
    });
  }

  Future<void> _keep(BuildContext context, FridgeItem i) async {
    final now = today();
    final current = i.expireOn;
    final picked = await showDatePicker(
      context: context,
      initialDate: current != null && !current.isBefore(now) ? current.add(const Duration(days: 7)) : now.add(const Duration(days: 7)),
      firstDate: now,
      lastDate: now.add(const Duration(days: 3650)),
      helpText: '保留到哪一天？',
    );
    if (picked == null || !context.mounted) return;
    await _run(context, () => store.keepItem(i, picked), done: (u) => '已保留到${shortDay(picked)}');
  }

  Future<void> _discard(BuildContext context, FridgeItem i) async {
    final mine = i.ownerId == store.me;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(Icons.delete_outline),
        title: Text('丟掉「${i.name}」？'),
        content: Text(mine ? '丟掉後無法復原。' : '丟掉後無法復原，物主${i.ownerName}會收到通知。'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('取消')),
          FilledButton(style: dangerActionStyle(Theme.of(context).colorScheme), onPressed: () => Navigator.pop(context, true), child: const Text('丟掉')),
        ],
      ),
    );
    if (ok != true || !context.mounted) return;
    await _run(context, () => store.discardItem(i), done: (_) => '已丟掉「${i.name}」');
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([store, InFlight.listenable]),
    builder: (context, _) {
      final busy = InFlight.has('fridge:${item.id}');
      final i = store.fridge[item.id] ?? item;
      final theme = darkCardTheme(Theme.of(context));
      final muted = theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
      final mine = i.ownerId == store.me;
      final admin = store.isAdmin;
      final canManage = mine || admin;
      final canDiscardOthers = i.status == 'active' && i.isExpired;
      return DarkCard(
        child: Padding(
          padding: const EdgeInsets.all(Space.md),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  SizedBox.square(
                    dimension: kTaskThumbSize,
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(Radii.sm),
                      child: Stack(
                        fit: StackFit.expand,
                        children: [
                          RemotePhoto(store: store, path: i.image.thumbPath),
                          Material(
                            type: MaterialType.transparency,
                            child: Semantics(
                              button: true,
                              label: '看${i.name}的照片',
                              child: InkWell(
                                onTap: () => Navigator.of(context).push(
                                  MaterialPageRoute<void>(
                                    fullscreenDialog: true,
                                    builder: (_) => PhotoPage(store: store, image: i.image),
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
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(i.name.isEmpty ? '（未命名）' : i.name, style: theme.textTheme.titleMedium),
                        const SizedBox(height: Space.xs),
                        ExpiryChip(item: i),
                        const SizedBox(height: Space.xs),
                        Text(itemSubtitle(i), style: muted),
                        if (!i.isOpen && !i.isDraft && i.endedByName != null) Text('${i.endedByName}處理', style: muted),
                      ],
                    ),
                  ),
                ],
              ),
              if (i.isOpen) ...[
                const SizedBox(height: Space.md),
                if (canManage)
                  Wrap(
                    alignment: WrapAlignment.end,
                    spacing: Space.sm,
                    runSpacing: Space.sm,
                    children: [
                      TextButton.icon(
                        style: TextButton.styleFrom(foregroundColor: theme.colorScheme.error),
                        onPressed: busy ? null : () => _discard(context, i),
                        icon: const Icon(Icons.delete_outline),
                        label: const Text('丟掉'),
                      ),
                      if (i.status == 'review')
                        TextButton.icon(
                          onPressed: busy
                              ? null
                              : () async {
                                  await showRegisterSheet(context, store, item: i);
                                },
                          icon: const Icon(Icons.edit_calendar_outlined),
                          label: const Text('補日期'),
                        )
                      else
                        TextButton.icon(
                          onPressed: busy ? null : () => _keep(context, i),
                          icon: const Icon(Icons.event_repeat_outlined),
                          label: const Text('保留到…'),
                        ),
                      FilledButton.icon(
                        style: primaryActionStyle(),
                        onPressed: busy
                            ? null
                            : () => _run(
                                context,
                                () => store.takeItem(i),
                                done: (_) => '已標記為拿走「${i.name}」',
                                undo: (u) => SnackBarAction(label: '復原', onPressed: () => _run(context, () => store.undoTake(u))),
                              ),
                        icon: const Icon(Icons.shopping_basket_outlined),
                        label: const Text('我拿走了'),
                      ),
                    ],
                  )
                else if (canDiscardOthers)
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton.icon(
                      style: FilledButton.styleFrom(
                        backgroundColor: theme.colorScheme.error,
                        foregroundColor: theme.colorScheme.onError,
                        minimumSize: const Size(0, 48),
                      ),
                      onPressed: busy ? null : () => _discard(context, i),
                      icon: const Icon(Icons.delete_outline),
                      label: const Text('已過期，丟掉'),
                    ),
                  )
                else
                  Text('物主：${i.ownerName}', style: muted),
              ],
            ],
          ),
        ),
      );
    },
  );
}
