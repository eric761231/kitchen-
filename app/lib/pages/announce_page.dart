import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'widgets.dart';

/// 佈達：看待佈達事項、手動新增，佈達完自己標成完成。
class AnnouncePage extends StatefulWidget {
  const AnnouncePage({super.key, required this.store});
  final ChatStore store;

  @override
  State<AnnouncePage> createState() => _AnnouncePageState();
}

class _AnnouncePageState extends State<AnnouncePage> {
  @override
  void initState() {
    super.initState();
    if (!widget.store.announcementsLoaded) widget.store.loadAnnouncements();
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
                  decoration: InputDecoration(labelText: '佈達內容', errorText: error),
                ),
                const SizedBox(height: Space.lg),
                FilledButton(
                  onPressed: () {
                    if (text.text.trim().isEmpty) {
                      setSheet(() => error = '請輸入佈達內容');
                      return;
                    }
                    Navigator.pop(context, true);
                  },
                  child: const Text('新增佈達'),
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
    await runWithFeedback(context, () => widget.store.createAnnouncement(body), success: '已新增佈達', describe: describeError);
  }

  Future<void> _markDone(Announcement item) async {
    final messenger = ScaffoldMessenger.of(context);
    await InFlight.run('announce:${item.id}', () async {
      try {
        await widget.store.setAnnouncementDone(item, done: true);
        messenger
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: const Text('已標成佈達完成'),
              duration: const Duration(seconds: 5),
              persist: false,
              action: SnackBarAction(
                label: '復原',
                onPressed: () async {
                  try {
                    await widget.store.setAnnouncementDone(item, done: false);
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
      if (!store.announcementsLoaded) {
        return store.announcementsError == null
            ? const ContentWidth(child: SkeletonList())
            : StateMessage(icon: Icons.cloud_off_outlined, title: store.announcementsError!, actionLabel: '重試', onAction: store.loadAnnouncements);
      }
      final pending = store.announcements.where((a) => a.isPending).toList();
      final done = store.announcements.where((a) => !a.isPending).toList();
      final theme = Theme.of(context);
      Widget heading(String text) => Padding(
        padding: const EdgeInsets.only(top: Space.xl, bottom: Space.sm),
        child: Text(text, style: theme.textTheme.titleMedium),
      );
      return ContentWidth(
        child: BottomAction(
          action: FilledButton.icon(onPressed: _add, icon: const Icon(Icons.add), label: const Text('新增佈達')),
          child: RefreshIndicator(
            onRefresh: store.loadAnnouncements,
            child: pending.isEmpty && done.isEmpty
                ? ListView(
                    children: const [
                      SizedBox(height: Space.xxl),
                      StateMessageBody(icon: Icons.campaign_outlined, title: '目前沒有待佈達事項', note: '可手動新增，或在聊天用 # 開頭寫要交代的事'),
                    ],
                  )
                : ListView(
                    padding: const EdgeInsets.all(Space.lg),
                    children: [
                      if (store.announcementsError != null)
                        Padding(
                          padding: const EdgeInsets.only(bottom: Space.md),
                          child: Text('目前顯示的可能不是最新的：${store.announcementsError}', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error)),
                        ),
                      if (pending.isEmpty) const StateMessageBody(icon: Icons.check_circle_outline, title: '目前沒有待佈達事項', note: '完成的事項會留在下面'),
                      for (final item in pending) ...[_AnnounceTile(item: item, onDone: () => _markDone(item)), const SizedBox(height: Space.sm)],
                      if (done.isNotEmpty) ...[
                        heading('已完成'),
                        for (final item in done) ...[
                          _AnnounceTile(
                            item: item,
                            onReopen: () =>
                                runWithFeedback(context, () => store.setAnnouncementDone(item, done: false), success: '已改回待佈達', describe: describeError),
                          ),
                          const SizedBox(height: Space.sm),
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

class _AnnounceTile extends StatelessWidget {
  const _AnnounceTile({required this.item, this.onDone, this.onReopen});
  final Announcement item;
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
                          pending ? '待佈達' : '佈達完成',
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
                  TextButton(onPressed: onReopen, child: const Text('改回待佈達')),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
