import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'tasks.dart';
import 'widgets.dart';

/// 待辦：一般待辦與缺貨通報分開列出。聊天用 @ 開頭可新增一般待辦。
class TodoPage extends StatefulWidget {
  const TodoPage({super.key, required this.store});
  final ChatStore store;

  @override
  State<TodoPage> createState() => _TodoPageState();
}

class _TodoPageState extends State<TodoPage> {
  @override
  void initState() {
    super.initState();
    if (!widget.store.todosLoaded) widget.store.loadTodos();
    if (!widget.store.tasksLoaded) widget.store.loadTasks();
  }

  Future<void> _reload() async {
    await Future.wait([widget.store.loadTodos(), widget.store.loadTasks()]);
  }

  Future<void> _add() async {
    final text = TextEditingController();
    String? error;
    final ok = await showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => StatefulBuilder(
        builder: (context, setSheet) => SafeArea(
          child: Padding(
            padding: EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg + MediaQuery.viewInsetsOf(context).bottom),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                TextField(
                  controller: text,
                  autofocus: true,
                  minLines: 2,
                  maxLines: 6,
                  decoration: InputDecoration(labelText: '待辦內容', errorText: error),
                ),
                const SizedBox(height: Space.lg),
                FilledButton(
                  onPressed: () {
                    if (text.text.trim().isEmpty) {
                      setSheet(() => error = '請輸入待辦內容');
                      return;
                    }
                    Navigator.pop(context, true);
                  },
                  child: const Text('新增待辦'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    final body = text.text.trim();
    text.dispose();
    if (ok != true || body.isEmpty || !mounted) return;
    await runWithFeedback(context, () => widget.store.createTodo(body), success: '已新增待辦', describe: describeError);
  }

  Future<void> _markDone(TodoItem item) async {
    final messenger = ScaffoldMessenger.of(context);
    await InFlight.run('todo:${item.id}', () async {
      try {
        await widget.store.setTodoDone(item, done: true);
        messenger
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: const Text('已標成完成'),
              duration: const Duration(seconds: 5),
              persist: false,
              action: SnackBarAction(
                label: '復原',
                onPressed: () async {
                  try {
                    await widget.store.setTodoDone(item, done: false);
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
    listenable: widget.store,
    builder: (context, _) {
      final store = widget.store;
      final ready = store.todosLoaded && store.tasksLoaded;
      if (!ready) {
        final error = store.todosError ?? store.tasksError;
        return error == null
            ? const ContentWidth(child: SkeletonList())
            : StateMessage(icon: Icons.cloud_off_outlined, title: error, actionLabel: '重試', onAction: _reload);
      }
      final pending = store.todos.where((t) => t.isPending).toList();
      final done = store.todos.where((t) => !t.isPending).toList();
      final open = store.openTasks;
      final recent = store.recentDoneTasks;
      final theme = Theme.of(context);
      Widget heading(String text) => Padding(
        padding: const EdgeInsets.only(top: Space.xl, bottom: Space.sm),
        child: Text(text, style: theme.textTheme.titleMedium),
      );
      final empty = pending.isEmpty && done.isEmpty && open.isEmpty && recent.isEmpty;
      return ContentWidth(
        child: BottomAction(
          action: FilledButton.icon(onPressed: _add, icon: const Icon(Icons.add), label: const Text('新增待辦')),
          child: RefreshIndicator(
            onRefresh: _reload,
            child: empty
                ? ListView(
                    children: const [
                      SizedBox(height: Space.xxl),
                      StateMessageBody(icon: Icons.check_circle_outline, title: '目前沒有待辦事項', note: '可手動新增，或在聊天用 @ 開頭寫要做的事'),
                    ],
                  )
                : ListView(
                    padding: const EdgeInsets.all(Space.lg),
                    children: [
                      if (store.todosError != null || store.tasksError != null)
                        Padding(
                          padding: const EdgeInsets.only(bottom: Space.md),
                          child: Text(
                            '目前顯示的可能不是最新的：${store.todosError ?? store.tasksError}',
                            style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error),
                          ),
                        ),
                      if (pending.isEmpty && done.isEmpty)
                        const StateMessageBody(icon: Icons.checklist, title: '目前沒有一般待辦', note: '可手動新增，或在聊天用 @ 開頭寫要做的事')
                      else ...[
                        if (pending.isEmpty) const StateMessageBody(icon: Icons.check_circle_outline, title: '目前沒有待辦事項', note: '完成的事項會留在下面'),
                        for (final item in pending) ...[_TodoTile(item: item, onDone: () => _markDone(item)), const SizedBox(height: Space.sm)],
                        if (done.isNotEmpty) ...[
                          heading('已完成'),
                          for (final item in done) ...[
                            _TodoTile(
                              item: item,
                              onReopen: () => runWithFeedback(context, () => store.setTodoDone(item, done: false), success: '已改回待辦', describe: describeError),
                            ),
                            const SizedBox(height: Space.sm),
                          ],
                        ],
                      ],
                      if (open.isNotEmpty || recent.isNotEmpty) ...[
                        heading('缺貨通報'),
                        StatBand(
                          tiles: [
                            StatTile(icon: Icons.schedule, label: '待處理', value: open.where((t) => t.status == 'pending').length, tone: context.status.pending),
                            StatTile(
                              icon: Icons.local_shipping_outlined,
                              label: '已叫貨',
                              value: open.where((t) => t.status == 'ordered').length,
                              tone: context.status.ordered,
                            ),
                            StatTile(icon: Icons.check_circle_outline, label: '已完成', value: recent.length, tone: context.status.done),
                          ],
                        ),
                        const SizedBox(height: Space.lg),
                        for (final t in open) ...[TaskCard(store: store, task: t), const SizedBox(height: Space.sm)],
                        if (recent.isNotEmpty) ...[
                          heading('最近完成'),
                          for (final t in recent) ...[TaskCard(store: store, task: t), const SizedBox(height: Space.sm)],
                        ],
                      ],
                    ],
                  ),
          ),
        ),
      );
    },
  );
}

class _TodoTile extends StatelessWidget {
  const _TodoTile({required this.item, this.onDone, this.onReopen});
  final TodoItem item;
  final VoidCallback? onDone;
  final VoidCallback? onReopen;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final pending = item.isPending;
    final tone = pending ? context.status.pending : context.status.done;
    return AccentCard(
      child: Padding(
        padding: const EdgeInsets.all(Space.md),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(item.body, style: theme.textTheme.bodyLarge),
            const SizedBox(height: Space.sm),
            Text(
              pending ? '${item.createdByName}・${ago(item.createdAt)}' : '${item.doneByName ?? item.createdByName}・${ago(item.doneAt ?? item.createdAt)}',
              style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
            ),
            const SizedBox(height: Space.sm),
            Row(
              children: [
                DecoratedBox(
                  decoration: BoxDecoration(color: tone.background, borderRadius: BorderRadius.circular(Radii.sm)),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(pending ? Icons.schedule : Icons.check_circle, size: Space.lg, color: tone.foreground),
                        const SizedBox(width: Space.xs),
                        Text(
                          pending ? '待辦' : '已完成',
                          style: theme.textTheme.labelMedium?.copyWith(color: tone.foreground, fontWeight: FontWeight.w600),
                        ),
                      ],
                    ),
                  ),
                ),
                const Spacer(),
                if (pending)
                  FilledButton(
                    style: FilledButton.styleFrom(minimumSize: const Size(0, kMinTapSize)),
                    onPressed: onDone,
                    child: const Text('標成完成'),
                  )
                else
                  TextButton(onPressed: onReopen, child: const Text('改回待辦')),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
