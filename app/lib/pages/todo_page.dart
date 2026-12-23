import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../theme.dart';
import 'tasks.dart';
import 'widgets.dart';

/// 待辦：所有未結案的通報，最急的在最上面。
class TodoPage extends StatelessWidget {
  const TodoPage({super.key, required this.store});
  final ChatStore store;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: store,
    builder: (context, _) {
      if (!store.tasksLoaded) {
        return store.tasksError == null
            ? const ContentWidth(child: SkeletonList())
            : StateMessage(icon: Icons.cloud_off_outlined, title: store.tasksError!, actionLabel: '重試', onAction: store.loadTasks);
      }
      final open = store.openTasks;
      final done = store.recentDoneTasks;
      final theme = Theme.of(context);
      Widget heading(String text) => Padding(
        padding: const EdgeInsets.only(top: Space.xl, bottom: Space.sm),
        child: Text(text, style: theme.textTheme.titleMedium),
      );
      return RefreshIndicator(
        onRefresh: store.loadTasks,
        child: ContentWidth(
          child: open.isEmpty && done.isEmpty
              ? ListView(
                  children: const [
                    SizedBox(height: Space.xxl),
                    StateMessageBody(icon: Icons.check_circle_outline, title: '目前沒有待辦事項', note: '同事回報缺貨時，會出現在這裡'),
                  ],
                )
              : ListView(
                  padding: const EdgeInsets.all(Space.lg),
                  children: [
                    StatBand(
                      tiles: [
                        StatTile(icon: Icons.schedule, label: '待處理', value: open.where((t) => t.status == 'pending').length, tone: context.status.pending),
                        StatTile(
                          icon: Icons.local_shipping_outlined,
                          label: '已叫貨',
                          value: open.where((t) => t.status == 'ordered').length,
                          tone: context.status.ordered,
                        ),
                        StatTile(icon: Icons.check_circle_outline, label: '已完成', value: done.length, tone: context.status.done),
                      ],
                    ),
                    const SizedBox(height: Space.lg),
                    if (open.isEmpty) const StateMessageBody(icon: Icons.check_circle_outline, title: '目前沒有待辦事項', note: '所有通報都處理完了'),
                    for (final t in open) ...[TaskCard(store: store, task: t), const SizedBox(height: Space.sm)],
                    if (done.isNotEmpty) ...[
                      heading('最近完成'),
                      for (final t in done) ...[TaskCard(store: store, task: t), const SizedBox(height: Space.sm)],
                    ],
                  ],
                ),
        ),
      );
    },
  );
}
