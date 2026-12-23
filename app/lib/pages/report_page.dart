import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'tasks.dart';
import 'widgets.dart';

const _itemIcons = {'餐巾紙': Icons.layers_outlined, '擦手紙': Icons.water_drop_outlined, '酒精': Icons.sanitizer_outlined};

/// 回報：點品項 → 拍照 → 自動送出。已有通報的品項直接顯示進度，不會重複建單。
class ReportPage extends StatefulWidget {
  const ReportPage({super.key, required this.store});
  final ChatStore store;

  @override
  State<ReportPage> createState() => _ReportPageState();
}

class _ReportPageState extends State<ReportPage> {
  static const double _photoEdge = 1600;
  String? _busyItem;

  Future<void> _report(String item) async {
    final messenger = ScaffoldMessenger.of(context);
    final XFile? photo;
    try {
      photo = await ImagePicker().pickImage(source: ImageSource.camera, maxWidth: _photoEdge, maxHeight: _photoEdge, imageQuality: 85);
    } catch (_) {
      messenger.showSnackBar(const SnackBar(content: Text('無法開啟相機，請確認已允許使用相機')));
      return;
    }
    if (photo == null) return; // 使用者取消
    setState(() => _busyItem = item);
    try {
      await widget.store.reportSupply(item, await photo.readAsBytes());
      messenger.showSnackBar(SnackBar(content: Text('已通報$item，採買人員會收到通知')));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
    } finally {
      if (mounted) setState(() => _busyItem = null);
    }
  }

  void _showProgress(String item) => showModalBottomSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (context) => SafeArea(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg),
        child: ListenableBuilder(
          listenable: widget.store,
          builder: (context, _) {
            final t = widget.store.openTaskFor(item);
            return t == null ? const Text('這筆通報已經完成') : TaskCard(store: widget.store, task: t);
          },
        ),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.store,
    builder: (context, _) {
      final store = widget.store;
      final theme = Theme.of(context);
      return ContentWidth(
        child: ListView(
          padding: const EdgeInsets.all(Space.lg),
          children: [
            Text('缺什麼？點一下拍照，就會通知採買', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
            const SizedBox(height: Space.lg),
            for (final item in store.supplyItems) ...[
              _ItemTile(
                item: item,
                task: store.openTaskFor(item),
                busy: _busyItem == item,
                disabled: _busyItem != null,
                onReport: () => _report(item),
                onProgress: () => _showProgress(item),
              ),
              const SizedBox(height: Space.sm),
            ],
          ],
        ),
      );
    },
  );
}

class _ItemTile extends StatelessWidget {
  const _ItemTile({required this.item, required this.task, required this.busy, required this.disabled, required this.onReport, required this.onProgress});
  final String item;
  final SupplyTask? task;
  final bool busy;
  final bool disabled;
  final VoidCallback onReport;
  final VoidCallback onProgress;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final open = task != null;
    return Card(
      child: InkWell(
        borderRadius: BorderRadius.circular(Radii.md),
        onTap: disabled ? null : (open ? onProgress : onReport),
        child: Padding(
          padding: const EdgeInsets.all(Space.lg),
          child: Row(
            children: [
              Icon(_itemIcons[item] ?? Icons.inventory_2_outlined, size: kStateIconSize),
              const SizedBox(width: Space.lg),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(item, style: theme.textTheme.titleMedium),
                    const SizedBox(height: Space.xs),
                    if (task case final t?) ...[
                      StatusChip(status: t.status),
                      const SizedBox(height: Space.xs),
                      Text(progressText(t), style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
                    ] else
                      Text('點一下拍照回報缺貨', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
                  ],
                ),
              ),
              if (busy)
                const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2))
              else
                Icon(open ? Icons.chevron_right : Icons.photo_camera_outlined),
            ],
          ),
        ),
      ),
    );
  }
}
