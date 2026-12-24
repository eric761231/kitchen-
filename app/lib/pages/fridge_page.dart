import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'fridge_card.dart';
import 'fridge_register.dart';
import 'widgets.dart';

/// 冰箱：看誰的東西快到期；右下角拍照登記新物品。點物品在底部面板處理（拿走／保留／丟掉）。
class FridgePage extends StatefulWidget {
  const FridgePage({super.key, required this.store});
  final ChatStore store;

  @override
  State<FridgePage> createState() => _FridgePageState();
}

class _FridgePageState extends State<FridgePage> {
  String _view = 'all';

  @override
  void initState() {
    super.initState();
    widget.store.loadFridge();
  }

  Future<void> _register() async {
    final messenger = ScaffoldMessenger.of(context);
    final saved = await showRegisterSheet(context, widget.store);
    if (saved == true) messenger.showSnackBar(const SnackBar(content: Text('已登記')));
  }

  Future<void> _confirmClear(ChatStore store) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const Icon(Icons.delete_sweep_outlined),
        title: const Text('清除歸檔？'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('先不要')),
          FilledButton(style: dangerActionStyle(Theme.of(context).colorScheme), onPressed: () => Navigator.pop(context, true), child: const Text('清除')),
        ],
      ),
    );
    if (ok != true || !mounted) return;
    await runWithFeedback(context, store.clearArchive, success: '已清除', describe: describeError);
  }

  void _open(FridgeItem item) {
    showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg),
          child: ListenableBuilder(
            listenable: widget.store,
            builder: (context, _) {
              final current = widget.store.fridge[item.id] ?? item;
              // 處理完（拿走／丟掉）就關掉面板，結果以提示告知
              if (!current.isOpen) {
                WidgetsBinding.instance.addPostFrameCallback((_) {
                  if (context.mounted && Navigator.canPop(context)) Navigator.pop(context);
                });
              }
              return FridgeCard(store: widget.store, item: current);
            },
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.store,
    builder: (context, _) {
      final store = widget.store;
      if (!store.fridgeLoaded) {
        return store.fridgeError == null
            ? const SkeletonList()
            : StateMessage(icon: Icons.cloud_off_outlined, title: '載入失敗', note: store.fridgeError, actionLabel: '重試', onAction: store.loadFridge);
      }
      final all = store.fridgeItems;
      final items = all;
      final theme = Theme.of(context);
      return ContentWidth(
        child: RefreshIndicator(
          onRefresh: store.loadFridge,
          child: ListView(
            padding: const EdgeInsets.all(Space.lg),
            children: [
              // 唯一的主要動作放在最上面：點一下就開相機（提示訊息也不會蓋住它）
              Row(
                children: [
                  Expanded(
                    child: FilledButton.icon(onPressed: _register, icon: const Icon(Icons.add), label: const Text('登記')),
                  ),
                  const SizedBox(width: Space.sm),
                  IconButton.filledTonal(
                    tooltip: _view == 'archive' ? '回到冰箱物品' : '歸檔：已拿走或丟掉',
                    isSelected: _view == 'archive',
                    onPressed: () {
                      setState(() => _view = _view == 'archive' ? 'all' : 'archive');
                      if (_view == 'archive') store.loadArchive();
                    },
                    icon: const Icon(Icons.inventory_2_outlined),
                    selectedIcon: const Icon(Icons.kitchen_outlined),
                  ),
                ],
              ),
              const SizedBox(height: Space.lg),
              if (store.fridgeError != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: Space.md),
                  child: Text('目前顯示的可能不是最新的：${store.fridgeError}', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error)),
                ),
              if (_view == 'archive') ...[
                if (!store.archiveLoaded)
                  store.archiveError == null
                      ? const Padding(
                          padding: EdgeInsets.all(Space.xl),
                          child: Center(child: CircularProgressIndicator(strokeWidth: 2)),
                        )
                      : StateMessageBody(icon: Icons.cloud_off_outlined, title: '載入失敗', note: store.archiveError)
                else if (store.fridgeArchive.isEmpty)
                  const SizedBox.shrink()
                else ...[
                  Align(
                    alignment: Alignment.centerRight,
                    child: IconButton(tooltip: '全部清除', onPressed: () => _confirmClear(store), icon: const Icon(Icons.delete_sweep_outlined)),
                  ),
                  for (final item in store.fridgeArchive) ...[
                    _ArchiveTile(
                      store: store,
                      item: item,
                      onClear: () => runWithFeedback(context, () => store.clearArchive(item), success: '已清除', describe: describeError),
                    ),
                    const SizedBox(height: Space.sm),
                  ],
                ],
              ] else ...[
                for (final item in items) ...[_ItemTile(store: store, item: item, onTap: () => _open(item)), const SizedBox(height: Space.sm)],
              ],
            ],
          ),
        ),
      );
    },
  );
}

class _ArchiveTile extends StatelessWidget {
  const _ArchiveTile({required this.store, required this.item, required this.onClear});
  final ChatStore store;
  final FridgeItem item;
  final VoidCallback onClear;

  @override
  Widget build(BuildContext context) {
    final theme = darkCardTheme(Theme.of(context));
    final taken = item.status == 'taken';
    final tone = taken ? context.status.done : context.status.ordered;
    return DarkCard(
      child: Padding(
        padding: const EdgeInsets.all(Space.md),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(item.name.isEmpty ? '（未命名）' : item.name, style: theme.textTheme.titleMedium),
                  const SizedBox(height: Space.xs),
                  Text(
                    '${item.zoneLabel}・${item.ownerName}放入${item.endedByName == null ? '' : '・${item.endedByName}處理'}',
                    style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                  ),
                  Text(
                    '${item.updatedAt.month}/${item.updatedAt.day}',
                    style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                  ),
                ],
              ),
            ),
            Tooltip(
              message: taken ? '已拿走' : '已丟掉',
              child: DecoratedBox(
                decoration: BoxDecoration(color: tone.background, shape: BoxShape.circle),
                child: Padding(
                  padding: const EdgeInsets.all(Space.sm),
                  child: Icon(taken ? Icons.check_circle_outline : Icons.delete_outline, color: tone.foreground),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _ItemTile extends StatelessWidget {
  const _ItemTile({required this.store, required this.item, required this.onTap});
  final ChatStore store;
  final FridgeItem item;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = darkCardTheme(Theme.of(context));
    return AccentCard(
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.all(Space.md),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(item.name.isEmpty ? '（未命名）' : item.name, style: theme.textTheme.titleMedium),
                  Text(
                    [item.ownerName, if (item.expireOn != null) shortDay(item.expireOn!)].join('・'),
                    style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                  ),
                ],
              ),
            ),
            ExpiryChip(item: item),
          ],
        ),
      ),
    );
  }
}
