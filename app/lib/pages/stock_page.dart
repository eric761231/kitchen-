import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../catalog/catalog.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'widgets.dart';

/// 耗材：每個品項的實際數量，＋／－直接改；低於提醒值時數字標紅。
class StockPage extends StatefulWidget {
  const StockPage({super.key, required this.store});
  final ChatStore store;

  @override
  State<StockPage> createState() => _StockPageState();
}

class _StockPageState extends State<StockPage> {
  @override
  void initState() {
    super.initState();
    if (!widget.store.stockLoaded) widget.store.loadStock();
  }

  Future<void> _save(String name, {int? qty, int? delta, int? minQty, bool isNew = false, String? icon}) => runWithFeedback(
    context,
    () => widget.store.saveStock(name, qty: qty, delta: delta, minQty: minQty, isNew: isNew, icon: icon),
    describe: describeError,
  );

  /// 新增（item 為 null）或修改：名稱、數量、提醒值
  Future<void> _edit([StockItem? item]) async {
    var name = item?.name ?? '';
    String? icon;
    final qty = TextEditingController(text: '${item?.qty ?? ''}');
    final min = TextEditingController(text: '${item?.minQty ?? 1}');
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
              if (item == null)
                NewItemForm(
                  kind: 'supply',
                  onChanged: (n, i) {
                    name = n;
                    icon = i;
                  },
                )
              else
                Text('${item.icon} ${item.name}', style: Theme.of(context).textTheme.titleLarge),
              const SizedBox(height: Space.md),
              Row(
                children: [
                  Expanded(child: _number(qty, '數量')),
                  const SizedBox(width: Space.md),
                  Expanded(child: _number(min, '剩幾個提醒')),
                ],
              ),
              const SizedBox(height: Space.lg),
              FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('儲存')),
            ],
          ),
        ),
      ),
    );
    if (ok != true || name.isEmpty || !mounted) return;
    await _save(name, qty: int.tryParse(qty.text), minQty: int.tryParse(min.text), isNew: item == null, icon: icon);
  }

  Widget _number(TextEditingController c, String label) => TextField(
    controller: c,
    keyboardType: TextInputType.number,
    inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(4)],
    decoration: InputDecoration(labelText: label),
  );

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.store,
    builder: (context, _) {
      final store = widget.store;
      if (!store.stockLoaded) {
        return store.stockError == null
            ? const ContentWidth(child: SkeletonList())
            : StateMessage(icon: Icons.cloud_off_outlined, title: store.stockError!, actionLabel: '重試', onAction: store.loadStock);
      }
      return ContentWidth(
        child: BottomAction(
          action: FilledButton.icon(onPressed: _edit, icon: const Icon(Icons.add), label: const Text('新增耗材')),
          child: RefreshIndicator(
            onRefresh: store.loadStock,
            child: store.stock.isEmpty
                ? ListView(
                    children: const [
                      SizedBox(height: Space.xxl),
                      StateMessageBody(icon: Icons.inventory_2_outlined, title: '還沒有耗材', note: '按下方「新增耗材」加入清單'),
                    ],
                  )
                : ListView(
                    padding: const EdgeInsets.all(Space.lg),
                    children: [
                      for (final i in store.stock) ...[
                        _StockTile(
                          item: i,
                          onTap: () => _edit(i),
                          onStep: (d) => _save(i.name, delta: d),
                        ),
                        const SizedBox(height: Space.sm),
                      ],
                    ],
                  ),
          ),
        ),
      );
    },
  );
}

class _StockTile extends StatelessWidget {
  const _StockTile({required this.item, required this.onTap, required this.onStep});
  final StockItem item;
  final VoidCallback onTap;
  final ValueChanged<int> onStep;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final qty = item.qty;
    return AccentCard(
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.sm),
        child: Row(
          children: [
            Text(item.icon, style: theme.textTheme.headlineSmall),
            const SizedBox(width: Space.md),
            Expanded(
              child: Text(item.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: theme.textTheme.titleMedium),
            ),
            IconButton.filledTonal(tooltip: '${item.name}減 1', onPressed: (qty ?? 0) > 0 ? () => onStep(-1) : null, icon: const Icon(Icons.remove)),
            SizedBox(
              width: 56,
              child: Text(
                qty == null ? '—' : '$qty',
                textAlign: TextAlign.center,
                style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.w700, color: item.low ? context.status.danger.foreground : null),
              ),
            ),
            IconButton.filledTonal(tooltip: '${item.name}加 1', onPressed: () => onStep(1), icon: const Icon(Icons.add)),
          ],
        ),
      ),
    );
  }
}
