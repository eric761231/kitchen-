import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';

import '../api.dart';
import '../chat/chat_store.dart' show describeError;
import '../pages/widgets.dart';
import '../theme.dart';

/// 下拉選單的一個選項（名稱＋表情符號圖示）
class CatalogItem {
  const CatalogItem(this.name, this.icon);
  factory CatalogItem.fromJson(Map<String, dynamic> j) => CatalogItem(j['name'] as String, j['icon'] as String);
  final String name;
  final String icon;
}

/// 使用者最後選定的項目。`isNew` 代表選單裡還沒有，登記時會一併加入選單。
class PickedItem {
  const PickedItem(this.name, this.icon, {required this.isNew});
  final String name;

  /// 新項目沒選圖示時為 null，由伺服器依名稱決定
  final String? icon;
  final bool isNew;
}

/// 辨識結果：`match` 為 null 代表認不出來
class Recognition {
  const Recognition(this.state, this.match, this.known);
  final String state; // ok / off / failed
  final CatalogItem? match;
  final bool known;
}

Future<List<CatalogItem>> loadCatalog(Session session, String kind) async {
  final res = await session.send('GET', '/api/catalog/$kind') as Map<String, dynamic>;
  return [for (final i in res['items'] as List<dynamic>) CatalogItem.fromJson(i as Map<String, dynamic>)];
}

Future<Recognition> recognize(Session session, String kind, Uint8List photo) async {
  final res = await session.upload('/api/recognize/$kind', photo) as Map<String, dynamic>;
  final m = res['match'] as Map<String, dynamic>?;
  return Recognition(res['state'] as String, m == null ? null : CatalogItem(m['name'] as String, m['icon'] as String), m?['known'] as bool? ?? false);
}

/// 開相機拍一張；取消或失敗回 null（失敗會提示）
Future<Uint8List?> takePhoto(BuildContext context) async {
  final messenger = ScaffoldMessenger.of(context);
  try {
    final photo = await ImagePicker().pickImage(source: ImageSource.camera, maxWidth: 1600, maxHeight: 1600, imageQuality: 85);
    return photo == null ? null : await photo.readAsBytes();
  } catch (_) {
    messenger.showSnackBar(const SnackBar(content: Text('無法開啟相機，請確認已允許使用相機')));
    return null;
  }
}

/// 辨識後給使用者看的一句話
String recognitionHint(Recognition r) {
  if (r.state == 'off') return '尚未啟用辨識，請從選單挑選';
  final m = r.match;
  if (m == null) return '認不出來，請從選單挑選或新增';
  return r.known ? '辨識為「${m.name}」，請確認' : '辨識為「${m.name}」，選單沒有，確認後會加入';
}

/// 可挑選的表情符號（像 LINE 貼圖選擇：點一下就選）
const foodEmojis = [
  '🍰',
  '🎂',
  '🧁',
  '🍩',
  '🍪',
  '🍫',
  '🍬',
  '🍞',
  '🥐',
  '🥪',
  '🍔',
  '🍕',
  '🌭',
  '🌮',
  '🍙',
  '🍚',
  '🍜',
  '🍝',
  '🍱',
  '🥟',
  '🍡',
  '🍍',
  '🍎',
  '🍌',
  '🍓',
  '🍇',
  '🍊',
  '🍉',
  '🥭',
  '🥤',
  '🧋',
  '☕',
  '🍵',
  '🧃',
  '🥛',
  '🍦',
  '🍮',
  '🍿',
  '🥜',
  '🍽️',
];
const supplyEmojis = [
  '🧻',
  '📄',
  '🧴',
  '🧼',
  '🧽',
  '🗑️',
  '🥤',
  '🥢',
  '🍴',
  '🔋',
  '💡',
  '🧹',
  '🧺',
  '🪣',
  '📦',
  '🧊',
  '🫘',
  '☕',
  '🍵',
  '🧂',
  '🧯',
  '🩹',
  '✏️',
  '📎',
];

/// 新增選項：名稱＋圖示。圖示可以不選，由伺服器依名稱決定。
class NewItemForm extends StatefulWidget {
  const NewItemForm({super.key, required this.kind, required this.onChanged, this.initialName = '', this.initialIcon, this.autofocus = true});
  final String kind;
  final String initialName;
  final String? initialIcon;
  final bool autofocus;
  final void Function(String name, String? icon) onChanged;

  @override
  State<NewItemForm> createState() => _NewItemFormState();
}

class _NewItemFormState extends State<NewItemForm> {
  late final _name = TextEditingController(text: widget.initialName);
  late String? _icon = widget.initialIcon;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _notify() => widget.onChanged(_name.text.trim(), _icon);

  @override
  Widget build(BuildContext context) {
    final emojis = widget.kind == 'supply' ? supplyEmojis : foodEmojis;
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        TextField(
          controller: _name,
          autofocus: widget.autofocus,
          maxLength: 20,
          onChanged: (_) {
            setState(() {});
            _notify();
          },
          decoration: InputDecoration(
            hintText: widget.kind == 'supply' ? '新耗材名稱，例如：洗碗精' : '新餐點名稱，例如：蛋糕',
            counterText: '',
            prefixIcon: Padding(
              padding: const EdgeInsets.all(Space.md),
              child: Text(_icon ?? (widget.kind == 'supply' ? '📦' : '🍽️'), style: theme.textTheme.titleLarge),
            ),
          ),
        ),
        const SizedBox(height: Space.sm),
        Wrap(
          spacing: Space.xs,
          runSpacing: Space.xs,
          children: [
            for (final e in emojis)
              _EmojiButton(
                emoji: e,
                selected: e == _icon,
                onTap: () {
                  setState(() => _icon = e == _icon ? null : e);
                  _notify();
                },
              ),
          ],
        ),
      ],
    );
  }
}

class _EmojiButton extends StatelessWidget {
  const _EmojiButton({required this.emoji, required this.selected, required this.onTap});
  final String emoji;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Semantics(
      button: true,
      selected: selected,
      label: '圖示 $emoji',
      excludeSemantics: true,
      child: Material(
        color: selected ? cs.primaryContainer : Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Radii.md),
          side: BorderSide(color: selected ? cs.primary : Colors.transparent, width: 2),
        ),
        child: InkWell(
          borderRadius: BorderRadius.circular(Radii.md),
          onTap: onTap,
          child: SizedBox.square(
            dimension: 44,
            child: Center(child: Text(emoji, style: Theme.of(context).textTheme.titleLarge)),
          ),
        ),
      ),
    );
  }
}

/// 一個可點選的圖示方塊：表情符號＋名稱，hover 與選取都有回饋
class ItemTile extends StatelessWidget {
  const ItemTile({super.key, required this.icon, required this.name, required this.onTap, this.selected = false, this.badge, this.tooltip, this.busy = false});
  final String icon;
  final String name;
  final VoidCallback? onTap;
  final bool selected;

  /// 右上角的小標記（例如進行中的通報）
  final Widget? badge;
  final String? tooltip;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final cs = theme.colorScheme;
    return Tooltip(
      message: tooltip ?? name,
      child: Semantics(
        button: true,
        selected: selected,
        label: name,
        excludeSemantics: true,
        child: Material(
          color: selected ? cs.primaryContainer : cs.surfaceContainerLowest,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.lg),
            side: BorderSide(color: selected ? cs.primary : cs.outlineVariant.withValues(alpha: 0.6), width: selected ? 2 : 1),
          ),
          child: InkWell(
            borderRadius: BorderRadius.circular(Radii.lg),
            onTap: onTap,
            child: SizedBox(
              width: 84,
              height: 84,
              child: Stack(
                alignment: Alignment.center,
                children: [
                  Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      busy
                          ? const SizedBox.square(dimension: 28, child: CircularProgressIndicator(strokeWidth: 2))
                          : Text(icon, style: theme.textTheme.headlineMedium),
                      const SizedBox(height: Space.xs),
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: Space.xs),
                        child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: theme.textTheme.labelMedium),
                      ),
                    ],
                  ),
                  if (badge != null) Positioned(top: Space.xs, right: Space.xs, child: badge!),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// 「＋」方塊：新增選項
class AddTile extends StatelessWidget {
  const AddTile({super.key, required this.onTap, this.selected = false, this.tooltip = '新增'});
  final VoidCallback? onTap;
  final bool selected;
  final String tooltip;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: selected ? cs.primaryContainer : Colors.transparent,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.lg),
            side: BorderSide(color: cs.outline.withValues(alpha: 0.6), width: selected ? 2 : 1, style: BorderStyle.solid),
          ),
          child: InkWell(
            borderRadius: BorderRadius.circular(Radii.lg),
            onTap: onTap,
            child: SizedBox.square(dimension: 84, child: Icon(Icons.add, size: 32, color: cs.primary)),
          ),
        ),
      ),
    );
  }
}

/// 選單：載入目錄，點選項目，或「＋」輸入新名稱；右上角相機可拍照辨識。
class ItemChooser extends StatefulWidget {
  const ItemChooser({super.key, required this.session, required this.kind, required this.onChanged});
  final Session session;
  final String kind;
  final ValueChanged<PickedItem?> onChanged;

  @override
  State<ItemChooser> createState() => _ItemChooserState();
}

class _ItemChooserState extends State<ItemChooser> {
  List<CatalogItem>? _items;
  String? _error;
  String? _selected; // 選單中選定的名稱
  bool _adding = false;
  String _newName = '';
  String? _newIcon;
  String? _hint;
  bool _recognizing = false;
  int _formKey = 0;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final items = await loadCatalog(widget.session, widget.kind);
      if (mounted) {
        setState(() {
          _items = items;
          _error = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _error = describeError(e));
    }
  }

  void _emit() {
    if (_adding) {
      widget.onChanged(_newName.isEmpty ? null : PickedItem(_newName, _newIcon, isNew: !(_items?.any((i) => i.name == _newName) ?? false)));
    } else {
      final i = _items?.where((i) => i.name == _selected).firstOrNull;
      widget.onChanged(i == null ? null : PickedItem(i.name, i.icon, isNew: false));
    }
  }

  void _select(CatalogItem i) {
    setState(() {
      _adding = false;
      _selected = i.name;
      _hint = null;
    });
    _emit();
  }

  void _startAdd({String name = '', String? icon}) {
    setState(() {
      _adding = true;
      _selected = null;
      _newName = name;
      _newIcon = icon;
      _formKey++;
    });
    _emit();
  }

  Future<void> _scan() async {
    final photo = await takePhoto(context);
    if (photo == null || !mounted) return;
    setState(() => _recognizing = true);
    try {
      final r = await recognize(widget.session, widget.kind, photo);
      if (!mounted) return;
      final m = r.match;
      if (m != null && r.known) {
        _select(CatalogItem(m.name, m.icon));
      } else if (m != null) {
        _startAdd(name: m.name, icon: m.icon);
      }
      setState(() => _hint = recognitionHint(r));
    } catch (e) {
      if (mounted) setState(() => _hint = describeError(e));
    } finally {
      if (mounted) setState(() => _recognizing = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final items = _items;
    if (items == null) {
      return SizedBox(
        height: 96,
        child: Center(
          child: _error == null
              ? const CircularProgressIndicator(strokeWidth: 2)
              : IconButton.filledTonal(tooltip: '載入失敗，點一下重試', onPressed: _load, icon: const Icon(Icons.refresh)),
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(_hint ?? '', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
            ),
            if (_recognizing)
              const Padding(
                padding: EdgeInsets.all(Space.md),
                child: SizedBox.square(dimension: 24, child: CircularProgressIndicator(strokeWidth: 2)),
              )
            else
              IconButton.filledTonal(tooltip: '拍照辨識', onPressed: _scan, icon: const Icon(Icons.photo_camera_outlined)),
          ],
        ),
        const SizedBox(height: Space.sm),
        Wrap(
          spacing: Space.sm,
          runSpacing: Space.sm,
          children: [
            for (final i in items) ItemTile(icon: i.icon, name: i.name, selected: !_adding && _selected == i.name, onTap: () => _select(i)),
            AddTile(selected: _adding, tooltip: '新增選項', onTap: () => _startAdd()),
          ],
        ),
        if (_adding) ...[
          const SizedBox(height: Space.md),
          NewItemForm(
            key: ValueKey(_formKey),
            kind: widget.kind,
            initialName: _newName,
            initialIcon: _newIcon,
            onChanged: (n, icon) {
              _newName = n;
              _newIcon = icon;
              _emit();
            },
          ),
        ],
      ],
    );
  }
}

/// 紀錄表：編號／項目／員工編號／日期
class RecordTable extends StatelessWidget {
  const RecordTable({super.key, required this.itemLabel, required this.rows, this.trailingFor});
  final String itemLabel;
  final List<RecordRow> rows;

  /// 每列右側的動作（例如取消）
  final Widget? Function(RecordRow row)? trailingFor;

  @override
  Widget build(BuildContext context) {
    final theme = darkCardTheme(Theme.of(context));
    final cs = theme.colorScheme;
    final head = theme.textTheme.labelMedium?.copyWith(color: cs.onSurfaceVariant, fontWeight: FontWeight.w600);
    Widget cell(String text, {TextStyle? style, int flex = 1}) => Expanded(
      flex: flex,
      child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: style),
    );
    return DarkCard(
      clipBehavior: Clip.antiAlias,
      child: Column(
        children: [
          Container(
            color: cs.surfaceContainerLow,
            padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.sm),
            child: Row(
              children: [
                cell('編號', style: head),
                cell(itemLabel, style: head, flex: 3),
                cell('員工編號', style: head, flex: 2),
                cell('日期', style: head, flex: 2),
                const SizedBox(width: 48),
              ],
            ),
          ),
          for (final r in rows)
            InkWell(
              onTap: r.onTap,
              child: Container(
                constraints: const BoxConstraints(minHeight: 48),
                padding: const EdgeInsets.symmetric(horizontal: Space.md),
                decoration: BoxDecoration(
                  border: Border(top: BorderSide(color: cs.outlineVariant.withValues(alpha: 0.5))),
                ),
                child: Row(
                  children: [
                    cell('${r.no}', style: theme.textTheme.bodyMedium?.copyWith(color: cs.onSurfaceVariant)),
                    Expanded(
                      flex: 3,
                      child: Tooltip(
                        message: r.item,
                        child: Text(
                          '${r.icon} ${r.item}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.titleSmall?.copyWith(color: cs.onSurface),
                        ),
                      ),
                    ),
                    Expanded(
                      flex: 2,
                      child: Tooltip(
                        message: r.person,
                        child: Text(r.employeeNo, maxLines: 1, overflow: TextOverflow.ellipsis, style: theme.textTheme.bodyMedium),
                      ),
                    ),
                    cell(r.date, style: theme.textTheme.bodyMedium, flex: 2),
                    SizedBox(width: 48, child: trailingFor?.call(r)),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class RecordRow {
  const RecordRow({
    required this.no,
    required this.icon,
    required this.item,
    required this.employeeNo,
    required this.person,
    required this.date,
    this.onTap,
    this.ref,
  });
  final int no;
  final String icon;
  final String item;
  final String employeeNo;

  /// 提示用的姓名
  final String person;
  final String date;
  final VoidCallback? onTap;
  final Object? ref;
}
