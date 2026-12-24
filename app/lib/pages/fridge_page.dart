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
      final items = store.fridgeItems;
      return ContentWidth(
        child: BottomAction(
          action: FilledButton.icon(onPressed: _register, icon: const Icon(Icons.add), label: const Text('登記物品')),
          child: RefreshIndicator(
            onRefresh: store.loadFridge,
            child: items.isEmpty
                ? ListView(
                    children: const [
                      SizedBox(height: Space.xxl),
                      StateMessageBody(icon: Icons.kitchen_outlined, title: '還沒有登記物品', note: '按下方「登記物品」加入冰箱'),
                    ],
                  )
                : ListView(
                    padding: const EdgeInsets.all(Space.lg),
                    children: [
                      if (store.fridgeError != null)
                        Padding(
                          padding: const EdgeInsets.only(bottom: Space.md),
                          child: Text(
                            '目前顯示的可能不是最新的：${store.fridgeError}',
                            style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: Theme.of(context).colorScheme.error),
                          ),
                        ),
                      for (final item in items) ...[_ItemTile(store: store, item: item, onTap: () => _open(item)), const SizedBox(height: Space.sm)],
                    ],
                  ),
          ),
        ),
      );
    },
  );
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
