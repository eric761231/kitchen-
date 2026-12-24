import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'photo.dart';
import 'widgets.dart';

/// 登記底部面板：拍照 → 辨識標籤 → 確認名稱與到期日。
/// 傳入 [photo] 是新登記；傳入 [item] 是繼續未完成的草稿，或替「到期日待確認」的物品補上日期。
/// 回傳 true 代表已儲存。
Future<bool?> showRegisterSheet(BuildContext context, ChatStore store, {Uint8List? photo, FridgeItem? item, String zone = 'fridge'}) =>
    showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (_) => _RegisterSheet(store: store, photo: photo, item: item, zone: zone),
    );

class _RegisterSheet extends StatefulWidget {
  const _RegisterSheet({required this.store, required this.photo, required this.item, required this.zone});
  final ChatStore store;
  final Uint8List? photo;
  final FridgeItem? item;
  final String zone;

  @override
  State<_RegisterSheet> createState() => _RegisterSheetState();
}

/// 冰箱常見品項
const _commonNames = ['便當', '剩菜', '優格', '牛奶', '豆漿', '飲料', '起司', '雞蛋', '麵包', '蛋糕', '水果', '蔬菜', '醬料'];

class _RegisterSheetState extends State<_RegisterSheet> {
  final _name = TextEditingController();
  FridgeItem? _item;
  String _zone = 'fridge';
  DateTime? _date;
  String? _error;
  bool _saving = false;
  bool _done = false;

  @override
  void initState() {
    super.initState();
    _zone = widget.zone;
    final item = widget.item;
    if (item != null) {
      _fill(item);
    } else {
      _create();
    }
  }

  @override
  void dispose() {
    _name.dispose();
    // 沒有按「登記」就離開：草稿不留著
    final draft = _item;
    if (!_done && draft != null && draft.isDraft) widget.store.cancelDraft(draft);
    super.dispose();
  }

  void _fill(FridgeItem item) {
    _item = item;
    _zone = item.zone;
    _name.text = item.name;
    // 標示明確的才預填；不確定的只當候選，讓人自己選
    final s = item.suggestion;
    _date = item.expireOn ?? (s != null && s.confident ? s.date : null);
  }

  Future<void> _create() async {
    setState(() => _error = null);
    try {
      final item = await widget.store.createDraft(widget.photo!, _zone);
      if (!mounted) {
        widget.store.cancelDraft(item);
        return;
      }
      setState(() => _fill(item));
    } catch (e) {
      if (mounted) setState(() => _error = describeError(e));
    }
  }

  Future<void> _pickDate() async {
    final now = today();
    final picked = await showDatePicker(
      context: context,
      initialDate: _date ?? now.add(const Duration(days: 7)),
      firstDate: now.subtract(const Duration(days: 365)),
      lastDate: now.add(const Duration(days: 3650)),
      helpText: '選擇到期日',
    );
    if (picked != null) setState(() => _date = picked);
  }

  Future<void> _save() async {
    final item = _item!;
    final name = _name.text.trim();
    if (name.isEmpty) {
      setState(() => _error = '請輸入物品名稱');
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.store.saveFridge(item, name: name, zone: _zone, expireOn: _date);
      _done = true;
      if (mounted) Navigator.pop(context, true);
    } catch (e) {
      if (mounted) {
        setState(() {
          _saving = false;
          _error = describeError(e);
        });
      }
    }
  }

  List<String> _nameOptions() =>
      {...widget.store.fridgeItems.map((i) => i.name), ...widget.store.fridgeArchive.map((i) => i.name), ..._commonNames}.where((n) => n.isNotEmpty).toList();

  String? _hint() {
    final s = _item?.suggestion;
    // 已經填了日期：只有「從標籤辨識出來」的才需要提醒使用者確認
    if (_date != null) return s != null && s.confident && _date == s.date ? '已從標籤辨識到期日，請確認是否正確' : null;
    if (s == null) return null;
    if (s.state == 'off') return '請輸入標籤上的到期日';
    if (s.state == 'failed') return '標籤辨識失敗，請輸入標籤上的到期日';
    return s.candidates.isNotEmpty ? '標籤上有幾個日期，請點選有效日期' : '沒辨識到日期，請輸入標籤上的到期日';
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final muted = theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final item = _item;
    final editing = item != null && !item.isDraft;
    return SafeArea(
      child: SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg + MediaQuery.viewInsetsOf(context).bottom),
        child: ContentWidth(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(editing ? '補上到期日' : '登記物品', style: theme.textTheme.titleLarge),
              const SizedBox(height: Space.md),
              SizedBox(
                height: kFridgePreviewHeight,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(Radii.md),
                  child: item == null
                      ? Stack(
                          fit: StackFit.expand,
                          children: [
                            if (widget.photo != null) Image.memory(widget.photo!, fit: BoxFit.cover, semanticLabel: '剛拍的標籤照片'),
                            if (_error == null)
                              ColoredBox(
                                color: theme.colorScheme.scrim.withValues(alpha: 0.45),
                                child: Center(
                                  child: Column(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      CircularProgressIndicator(color: theme.colorScheme.onInverseSurface),
                                      const SizedBox(height: Space.md),
                                      Text('正在辨識標籤…', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onInverseSurface)),
                                    ],
                                  ),
                                ),
                              ),
                          ],
                        )
                      : Semantics(
                          label: '標籤照片',
                          child: RemotePhoto(store: widget.store, path: item.image.thumbPath),
                        ),
                ),
              ),
              const SizedBox(height: Space.lg),
              if (item == null) ...[
                if (_error != null) ...[_ErrorLine(text: _error!), const SizedBox(height: Space.md), FilledButton(onPressed: _create, child: const Text('重試'))],
                TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('取消')),
              ] else ...[
                // 下拉挑常見品項或登記過的名稱；清單沒有的直接打字
                DropdownMenu<String>(
                  controller: _name,
                  expandedInsets: EdgeInsets.zero,
                  menuHeight: 240,
                  enableFilter: true,
                  requestFocusOnTap: true,
                  inputFormatters: [LengthLimitingTextInputFormatter(30)],
                  label: const Text('物品名稱'),
                  hintText: '點選或自行輸入',
                  dropdownMenuEntries: [for (final n in _nameOptions()) DropdownMenuEntry(value: n, label: n)],
                ),
                const SizedBox(height: Space.md),
                if (!editing)
                  SegmentedButton<String>(
                    segments: const [
                      ButtonSegment(value: 'fridge', icon: Icon(Icons.kitchen_outlined), label: Text('冷藏')),
                      ButtonSegment(value: 'freezer', icon: Icon(Icons.ac_unit), label: Text('冷凍')),
                    ],
                    selected: {_zone},
                    onSelectionChanged: (s) => setState(() => _zone = s.first),
                  ),
                if (!editing) const SizedBox(height: Space.md),
                Semantics(
                  button: true,
                  label: '到期日，${_date == null ? '尚未設定' : formatDay(_date!)}',
                  excludeSemantics: true,
                  child: InkWell(
                    borderRadius: BorderRadius.circular(Radii.md),
                    onTap: _pickDate,
                    child: InputDecorator(
                      decoration: InputDecoration(
                        labelText: '到期日',
                        suffixIcon: _date != null && item.status != 'active'
                            ? IconButton(tooltip: '清除日期', icon: const Icon(Icons.close), onPressed: () => setState(() => _date = null))
                            : const Icon(Icons.calendar_today_outlined),
                      ),
                      child: Text(_date == null ? '尚未設定' : formatDay(_date!), style: theme.textTheme.bodyLarge),
                    ),
                  ),
                ),
                if (_hint() case final hint?) ...[const SizedBox(height: Space.sm), Text(hint, style: muted)],
                if (item.suggestion != null && item.suggestion!.candidates.isNotEmpty) ...[
                  const SizedBox(height: Space.sm),
                  Wrap(
                    spacing: Space.sm,
                    children: [
                      for (final d in item.suggestion!.candidates)
                        ChoiceChip(label: Text('${d.year}/${d.month}/${d.day}'), selected: _date == d, onSelected: (_) => setState(() => _date = d)),
                    ],
                  ),
                ],
                if (_date == null) ...[const SizedBox(height: Space.sm), Text('沒有日期也可以先登記，補上日期之前不會提醒', style: muted)],
                if (_error != null) ...[const SizedBox(height: Space.md), _ErrorLine(text: _error!)],
                const SizedBox(height: Space.lg),
                FilledButton(
                  onPressed: _saving ? null : _save,
                  child: _saving
                      ? const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2))
                      : Text(editing ? '儲存' : (_date == null ? '先登記（到期日待確認）' : '登記')),
                ),
                if (!editing) TextButton(onPressed: _saving ? null : () => Navigator.pop(context, false), child: const Text('取消')),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _ErrorLine extends StatelessWidget {
  const _ErrorLine({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.error;
    return Row(
      children: [
        Icon(Icons.error_outline, color: color),
        const SizedBox(width: Space.sm),
        Expanded(
          child: Text(text, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: color)),
        ),
      ],
    );
  }
}
