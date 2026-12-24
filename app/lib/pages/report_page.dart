import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../catalog/catalog.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'tasks.dart';
import 'widgets.dart';

/// 耗材：點圖示 → 按「確定回報」（照片可附可不附）。已有通報的品項直接顯示進度，不會重複建單。
/// 右上角相機：先拍照，由辨識挑出品項（認不出就請使用者挑或新增）。
class ReportPage extends StatefulWidget {
  const ReportPage({super.key, required this.store});
  final ChatStore store;

  @override
  State<ReportPage> createState() => _ReportPageState();
}

class _ReportPageState extends State<ReportPage> {
  String? _busyItem;
  bool _scanning = false;

  @override
  void initState() {
    super.initState();
    if (!widget.store.tasksLoaded) widget.store.loadTasks();
  }

  Future<void> _send(String item, Uint8List? photo, {bool isNew = false, String? icon}) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _busyItem = item);
    try {
      await widget.store.reportSupply(item, photo, isNew: isNew, icon: icon);
      messenger.showSnackBar(SnackBar(content: Text('已通報$item，採買人員會收到通知')));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
    } finally {
      if (mounted) setState(() => _busyItem = null);
    }
  }

  /// 按「確定回報」才送出；照片是選填
  Future<void> _report(String item) async {
    Uint8List? photo;
    final ok = await showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => StatefulBuilder(
        builder: (context, setSheet) => SafeArea(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text('$item快用完了？', style: Theme.of(context).textTheme.titleLarge),
                const SizedBox(height: Space.md),
                if (photo != null) ...[
                  ClipRRect(
                    borderRadius: BorderRadius.circular(Radii.md),
                    child: Image.memory(photo!, height: 160, fit: BoxFit.cover, semanticLabel: '附上的照片'),
                  ),
                  const SizedBox(height: Space.sm),
                ],
                TextButton.icon(
                  onPressed: () async {
                    final shot = await takePhoto(context);
                    if (shot != null && context.mounted) setSheet(() => photo = shot);
                  },
                  icon: const Icon(Icons.photo_camera_outlined),
                  label: Text(photo == null ? '附照片（可不附）' : '重拍'),
                ),
                const SizedBox(height: Space.sm),
                FilledButton.icon(onPressed: () => Navigator.pop(context, true), icon: const Icon(Icons.check), label: const Text('確定回報')),
              ],
            ),
          ),
        ),
      ),
    );
    if (ok != true || !mounted) return;
    await _send(item, photo);
  }

  /// 新增耗材：名稱＋圖示，按確定就通報（辨識用過的照片一併附上）
  Future<void> _addNew({Uint8List? photo, String name = '', String? icon}) async {
    var n = name;
    var i = icon;
    final ok = await showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => SafeArea(
        child: SingleChildScrollView(
          padding: EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg + MediaQuery.viewInsetsOf(context).bottom),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              NewItemForm(
                kind: 'supply',
                initialName: name,
                initialIcon: icon,
                onChanged: (a, b) {
                  n = a;
                  i = b;
                },
              ),
              const SizedBox(height: Space.lg),
              FilledButton.icon(onPressed: () => Navigator.pop(context, true), icon: const Icon(Icons.check), label: const Text('確定回報')),
            ],
          ),
        ),
      ),
    );
    if (ok != true || n.isEmpty || !mounted) return;
    await _send(n, photo, isNew: true, icon: i);
  }

  Future<void> _scan() async {
    final photo = await takePhoto(context);
    if (photo == null || !mounted) return;
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _scanning = true);
    try {
      final r = await recognize(widget.store.session, 'supply', photo);
      if (!mounted) return;
      messenger.showSnackBar(SnackBar(content: Text(recognitionHint(r))));
      final m = r.match;
      if (m != null && r.known) {
        if (widget.store.openTaskFor(m.name) != null) {
          _showProgress(m.name);
        } else {
          await _send(m.name, photo);
        }
      } else if (m != null) {
        await _addNew(photo: photo, name: m.name, icon: m.icon);
      } else {
        await _addNew(photo: photo);
      }
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(describeError(e))));
    } finally {
      if (mounted) setState(() => _scanning = false);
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
      if (!store.tasksLoaded) {
        return store.tasksError == null
            ? const ContentWidth(child: SkeletonList())
            : StateMessage(icon: Icons.cloud_off_outlined, title: store.tasksError!, actionLabel: '重試', onAction: store.loadTasks);
      }
      final log = store.tasks.values.toList()..sort((a, b) => b.no.compareTo(a.no));
      return ContentWidth(
        child: ListView(
          padding: const EdgeInsets.all(Space.lg),
          children: [
            Row(
              children: [
                Expanded(child: SectionTitle('缺什麼？')),
                if (_scanning)
                  const Padding(
                    padding: EdgeInsets.all(Space.md),
                    child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2)),
                  )
                else
                  IconButton.filledTonal(tooltip: '拍照辨識耗材', onPressed: _busyItem != null ? null : _scan, icon: const Icon(Icons.photo_camera_outlined)),
              ],
            ),
            const SizedBox(height: Space.md),
            Wrap(
              spacing: Space.sm,
              runSpacing: Space.sm,
              children: [
                for (final i in store.supplyItems)
                  ItemTile(
                    icon: i.icon,
                    name: i.name,
                    busy: _busyItem == i.name,
                    tooltip: store.openTaskFor(i.name) == null ? '${i.name}：回報缺貨' : '${i.name}：查看進度',
                    badge: store.openTaskFor(i.name) == null ? null : _StatusDot(status: store.openTaskFor(i.name)!.status),
                    onTap: _busyItem != null ? null : () => store.openTaskFor(i.name) == null ? _report(i.name) : _showProgress(i.name),
                  ),
                AddTile(tooltip: '新增耗材', onTap: _busyItem != null ? null : () => _addNew()),
              ],
            ),
            const SizedBox(height: Space.xl),
            const SectionTitle('回報紀錄'),
            const SizedBox(height: Space.md),
            if (log.isEmpty)
              Padding(
                padding: const EdgeInsets.all(Space.xl),
                child: Icon(Icons.inventory_2_outlined, size: kStateIconSize, color: theme.colorScheme.onSurfaceVariant),
              )
            else
              RecordTable(
                itemLabel: '耗材',
                rows: [
                  for (final t in log)
                    RecordRow(
                      no: t.no,
                      icon: t.icon,
                      item: t.item,
                      employeeNo: t.reporterNo,
                      person: t.reporterName,
                      date: '${t.createdAt.month}/${t.createdAt.day}',
                      ref: t,
                      onTap: t.isOpen ? () => _showProgress(t.item) : null,
                    ),
                ],
                trailingFor: (r) => StatusDotIcon(status: (r.ref! as SupplyTask).status),
              ),
          ],
        ),
      );
    },
  );
}

/// 圖示方塊右上角的進度點（顏色＋圖示，tooltip 說明）
class _StatusDot extends StatelessWidget {
  const _StatusDot({required this.status});
  final String status;

  @override
  Widget build(BuildContext context) => StatusDotIcon(status: status);
}

class StatusDotIcon extends StatelessWidget {
  const StatusDotIcon({super.key, required this.status});
  final String status;

  @override
  Widget build(BuildContext context) {
    final tone = switch (status) {
      'pending' => context.status.pending,
      'ordered' => context.status.ordered,
      _ => context.status.done,
    };
    final (icon, label) = switch (status) {
      'pending' => (Icons.hourglass_empty, '待處理'),
      'ordered' => (Icons.local_shipping_outlined, '已叫貨'),
      _ => (Icons.check_circle_outline, '已到貨'),
    };
    return Tooltip(
      message: label,
      child: DecoratedBox(
        decoration: BoxDecoration(color: tone.background, shape: BoxShape.circle),
        child: Padding(
          padding: const EdgeInsets.all(Space.xs),
          child: Icon(icon, size: Space.lg, color: tone.foreground),
        ),
      ),
    );
  }
}
