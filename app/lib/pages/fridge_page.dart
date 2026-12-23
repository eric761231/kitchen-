import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'fridge_card.dart';
import 'fridge_register.dart';
import 'photo.dart';
import 'widgets.dart';

/// 冰箱：看誰的東西快到期；右下角拍照登記新物品。點物品在底部面板處理（拿走／保留／丟掉）。
class FridgePage extends StatefulWidget {
  const FridgePage({super.key, required this.store});
  final ChatStore store;

  @override
  State<FridgePage> createState() => _FridgePageState();
}

class _FridgePageState extends State<FridgePage> {
  static const double _photoEdge = 1600;
  bool _mine = true;

  @override
  void initState() {
    super.initState();
    widget.store.loadFridge();
  }

  Future<void> _register() async {
    final messenger = ScaffoldMessenger.of(context);
    final XFile? photo;
    try {
      photo = await ImagePicker().pickImage(
        source: ImageSource.camera,
        maxWidth: _photoEdge,
        maxHeight: _photoEdge,
        imageQuality: 85,
      );
    } catch (_) {
      messenger.showSnackBar(
        const SnackBar(content: Text('無法開啟相機，請確認已允許使用相機')),
      );
      return;
    }
    if (photo == null || !mounted) return; // 使用者取消
    final bytes = await photo.readAsBytes();
    if (!mounted) return;
    final saved = await showRegisterSheet(context, widget.store, photo: bytes);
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
            : StateMessage(
                icon: Icons.cloud_off_outlined,
                title: '載入失敗',
                note: store.fridgeError,
                actionLabel: '重試',
                onAction: store.loadFridge,
              );
      }
      final all = store.fridgeItems;
      final items = _mine
          ? all.where((i) => i.ownerId == store.me).toList()
          : all;
      final theme = Theme.of(context);
      return ContentWidth(
        child: RefreshIndicator(
          onRefresh: store.loadFridge,
          child: ListView(
            padding: const EdgeInsets.all(Space.lg),
            children: [
              // 唯一的主要動作放在最上面：點一下就開相機（提示訊息也不會蓋住它）
              FilledButton.icon(
                onPressed: _register,
                icon: const Icon(Icons.add_a_photo_outlined),
                label: const Text('登記物品'),
              ),
              const SizedBox(height: Space.lg),
              SegmentedButton<bool>(
                segments: const [
                  ButtonSegment(
                    value: true,
                    icon: Icon(Icons.person_outline),
                    label: Text('我的物品'),
                  ),
                  ButtonSegment(
                    value: false,
                    icon: Icon(Icons.groups_outlined),
                    label: Text('全部物品'),
                  ),
                ],
                selected: {_mine},
                onSelectionChanged: (s) => setState(() => _mine = s.first),
              ),
              const SizedBox(height: Space.lg),
              if (store.fridgeError != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: Space.md),
                  child: Text(
                    '目前顯示的可能不是最新的：${store.fridgeError}',
                    style: theme.textTheme.bodyMedium?.copyWith(
                      color: theme.colorScheme.error,
                    ),
                  ),
                ),
              if (items.isEmpty)
                StateMessageBody(
                  icon: Icons.kitchen_outlined,
                  title: _mine ? '你還沒有登記物品' : '冰箱裡還沒有登記的物品',
                  note: '把東西放進冰箱時，點上方「登記物品」拍下標籤，快到期會提醒你',
                ),
              for (final item in items) ...[
                _ItemTile(store: store, item: item, onTap: () => _open(item)),
                const SizedBox(height: Space.sm),
              ],
            ],
          ),
        ),
      );
    },
  );
}

class _ItemTile extends StatelessWidget {
  const _ItemTile({
    required this.store,
    required this.item,
    required this.onTap,
  });
  final ChatStore store;
  final FridgeItem item;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.all(Space.md),
          child: Row(
            children: [
              SizedBox.square(
                dimension: kTaskThumbSize,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(Radii.sm),
                  child: RemotePhoto(store: store, path: item.image.thumbPath),
                ),
              ),
              const SizedBox(width: Space.md),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      item.name.isEmpty ? '（未命名）' : item.name,
                      style: theme.textTheme.titleMedium,
                    ),
                    const SizedBox(height: Space.xs),
                    ExpiryChip(item: item),
                    const SizedBox(height: Space.xs),
                    Text(
                      itemSubtitle(item),
                      style: theme.textTheme.labelMedium?.copyWith(
                        color: theme.colorScheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              const Icon(Icons.chevron_right),
            ],
          ),
        ),
      ),
    );
  }
}
