import 'package:flutter/material.dart';

import '../calendar/calendar_store.dart';
import '../catalog/catalog.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'widgets.dart';

String _dayText(DateTime d) => '${d.month}/${d.day}（${d.weekdayName}）';

Widget _sheetBody(Widget child) => SafeArea(
  child: SingleChildScrollView(
    padding: const EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg),
    child: ContentWidth(child: child),
  ),
);

class _ErrorLine extends StatelessWidget {
  const _ErrorLine(this.text);
  final String text;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.error;
    return Padding(
      padding: const EdgeInsets.only(top: Space.md),
      child: Row(
        children: [
          Icon(Icons.error_outline, color: color),
          const SizedBox(width: Space.sm),
          Expanded(
            child: Text(text, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: color)),
          ),
        ],
      ),
    );
  }
}

Widget _busyOr(bool busy, String label) => busy ? const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2)) : Text(label);

// ---------- 某一天 ----------

/// 某一天：在班人數、誰休假、誰在班、點心日。
void showDaySheet(BuildContext context, CalendarStore store, DateTime date) => showModalBottomSheet<void>(
  context: context,
  showDragHandle: true,
  isScrollControlled: true,
  builder: (_) => _sheetBody(_DaySheet(store: store, date: date)),
);

class _DaySheet extends StatelessWidget {
  const _DaySheet({required this.store, required this.date});
  final CalendarStore store;
  final DateTime date;

  Future<void> _cancelLeave(BuildContext context, LeaveEntry l) async {
    // 單日休假直接整筆取消；連續或重複的才問要取消哪一部分
    var onlyThisDay = false;
    if (l.isSeries) {
      final choice = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text('取消${l.userName}的休假'),
          content: Text(l.repeating ? '這筆是每週重複的休假。' : '這筆是連續多天的休假。'),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context), child: const Text('先不要')),
            OutlinedButton(onPressed: () => Navigator.pop(context, true), child: Text('只取消 ${_dayText(date)}')),
            FilledButton(
              style: FilledButton.styleFrom(minimumSize: const Size(96, 48)),
              onPressed: () => Navigator.pop(context, false),
              child: Text(l.repeating ? '取消之後全部' : '取消整筆'),
            ),
          ],
        ),
      );
      if (choice == null) return;
      onlyThisDay = choice;
    }
    if (!context.mounted) return;
    await runWithFeedback(
      context,
      () => store.cancelLeave(l, date, onlyThisDay: onlyThisDay),
      success: '已取消休假',
      describe: describeError,
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: store,
    builder: (context, _) {
      final theme = Theme.of(context);
      final muted = theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
      final dk = darkCardTheme(theme);
      final day = store.day(date);
      if (day == null) return const SizedBox.shrink();
      final future = !date.isBefore(today());
      final snack = day.snack;
      final awayFull = {for (final l in day.leaves.where((l) => l.part == 'full')) l.userId};
      final present = [
        for (final m in store.members)
          if (!awayFull.contains(m.id)) m,
      ];
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(child: Text(_dayText(date), style: theme.textTheme.titleLarge)),
              DecoratedBox(
                decoration: BoxDecoration(color: theme.colorScheme.primaryContainer, borderRadius: BorderRadius.circular(Radii.md)),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.sm),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Icons.groups_outlined, size: Space.xl, color: theme.colorScheme.onPrimaryContainer),
                      const SizedBox(width: Space.sm),
                      Text(day.presentText, style: theme.textTheme.titleSmall?.copyWith(color: theme.colorScheme.onPrimaryContainer)),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: Space.xl),
          Text('休假', style: theme.textTheme.titleSmall),
          const SizedBox(height: Space.sm),
          if (day.leaves.isEmpty) Text('沒有人休假', style: muted),
          for (final l in day.leaves)
            Padding(
              padding: const EdgeInsets.only(bottom: Space.sm),
              child: Row(
                children: [
                  PersonAvatar(l.userName),
                  const SizedBox(width: Space.md),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(l.userName, style: theme.textTheme.bodyLarge),
                        Text(
                          '${l.partLabel}${l.repeating ? '・每週重複' : ''}${l.multiDay ? '・連續多天' : ''}',
                          style: theme.textTheme.labelMedium?.copyWith(color: context.status.pending.foreground),
                        ),
                      ],
                    ),
                  ),
                  if (future && (l.userId == store.me || store.isAdmin)) TextButton(onPressed: () => _cancelLeave(context, l), child: const Text('取消休假')),
                ],
              ),
            ),
          if (future && !day.leaves.any((l) => l.userId == store.me && l.part == 'full'))
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton.icon(
                onPressed: () => showLeaveSheet(context, store, initial: date),
                icon: const Icon(Icons.add),
                label: const Text('這天我要休假'),
              ),
            ),
          if (present.isNotEmpty) ...[
            const SizedBox(height: Space.lg),
            Text('在班', style: theme.textTheme.titleSmall),
            const SizedBox(height: Space.sm),
            Wrap(
              spacing: Space.md,
              runSpacing: Space.sm,
              children: [
                for (final m in present)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      PersonAvatar(m.name, size: Space.xl),
                      const SizedBox(width: Space.xs),
                      Text(m.name, style: theme.textTheme.bodyMedium),
                    ],
                  ),
              ],
            ),
          ],
          const SizedBox(height: Space.xl),
          Text('點心', style: theme.textTheme.titleSmall),
          const SizedBox(height: Space.sm),
          if (snack == null) ...[
            Text('這天還沒有人提供點心', style: muted),
            if (future)
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  onPressed: () => showSnackSheet(context, store, date),
                  icon: const Icon(Icons.local_dining_outlined),
                  label: const Text('我來提供點心'),
                ),
              ),
          ] else
            DarkCard(
              child: Padding(
                padding: const EdgeInsets.all(Space.md),
                child: Row(
                  children: [
                    DecoratedBox(
                      decoration: BoxDecoration(color: dk.colorScheme.tertiaryContainer, shape: BoxShape.circle),
                      child: SizedBox.square(dimension: 44, child: Icon(Icons.local_dining_outlined, color: dk.colorScheme.onTertiaryContainer)),
                    ),
                    const SizedBox(width: Space.md),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(snack.item, style: dk.textTheme.titleMedium),
                          Text(
                            '${snack.providerId == store.me ? '你' : snack.providerName}提供',
                            style: dk.textTheme.bodyMedium?.copyWith(color: dk.colorScheme.onSurfaceVariant),
                          ),
                          if (snack.providerAway) Text('提供者這天休假', style: dk.textTheme.labelMedium?.copyWith(color: context.status.danger.foreground)),
                        ],
                      ),
                    ),
                    if (future && (snack.providerId == store.me || store.isAdmin))
                      IconButton(
                        tooltip: '取消這個點心日',
                        onPressed: () => runWithFeedback(context, () => store.cancelSnack(snack), success: '已取消點心日', describe: describeError),
                        icon: const Icon(Icons.delete_outline),
                      ),
                  ],
                ),
              ),
            ),
        ],
      );
    },
  );
}

// ---------- 登記休假 ----------

Future<void> showLeaveSheet(BuildContext context, CalendarStore store, {required DateTime initial}) async {
  final done = await showModalBottomSheet<bool>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => _sheetBody(_LeaveSheet(store: store, initial: initial)),
  );
  if (done == true && context.mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已登記休假')));
}

class _LeaveSheet extends StatefulWidget {
  const _LeaveSheet({required this.store, required this.initial});
  final CalendarStore store;
  final DateTime initial;

  @override
  State<_LeaveSheet> createState() => _LeaveSheetState();
}

class _LeaveSheetState extends State<_LeaveSheet> {
  late DateTime _start = widget.initial;
  DateTime? _end; // 連續多天
  DateTime? _repeatUntil; // 每週重複
  String _part = 'full';
  late String _who = widget.store.me;
  bool _busy = false;
  String? _error;

  Future<DateTime?> _pick(DateTime initial, DateTime first, String help) =>
      showDatePicker(context: context, initialDate: initial, firstDate: first, lastDate: first.add(const Duration(days: 366)), helpText: help);

  Future<void> _save() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.store.createLeave(start: _start, end: _end, part: _part, repeatUntil: _repeatUntil, userId: _who == widget.store.me ? null : _who);
      if (mounted) Navigator.pop(context, true);
    } catch (e) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = describeError(e);
        });
      }
    }
  }

  Widget _dateField(String label, DateTime? value, VoidCallback onTap, {VoidCallback? onClear}) => Semantics(
    button: true,
    label: '$label，${value == null ? '未設定' : _dayText(value)}',
    excludeSemantics: true,
    child: InkWell(
      borderRadius: BorderRadius.circular(Radii.md),
      onTap: _busy ? null : onTap,
      child: InputDecorator(
        decoration: InputDecoration(
          labelText: label,
          suffixIcon: onClear != null && value != null
              ? IconButton(tooltip: '清除', icon: const Icon(Icons.close), onPressed: onClear)
              : const Icon(Icons.calendar_today_outlined),
        ),
        child: Text(value == null ? '未設定' : _dayText(value), style: Theme.of(context).textTheme.bodyLarge),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final muted = theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final now = today();
    final members = widget.store.members;
    return Padding(
      padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('登記休假', style: theme.textTheme.titleLarge),
          const SizedBox(height: Space.lg),
          // 管理者可以替同事登記整份班表
          if (widget.store.isAdmin && members.isNotEmpty) ...[
            DropdownButtonFormField<String>(
              initialValue: _who,
              decoration: const InputDecoration(labelText: '替誰登記'),
              items: [for (final m in members) DropdownMenuItem(value: m.id, child: Text(m.id == widget.store.me ? '${m.name}（我）' : m.name))],
              onChanged: _busy ? null : (v) => setState(() => _who = v ?? _who),
            ),
            const SizedBox(height: Space.md),
          ],
          SegmentedButton<String>(
            segments: const [
              ButtonSegment(value: 'full', label: Text('全天')),
              ButtonSegment(value: 'am', label: Text('上午')),
              ButtonSegment(value: 'pm', label: Text('下午')),
            ],
            selected: {_part},
            onSelectionChanged: (s) => setState(() => _part = s.first),
          ),
          const SizedBox(height: Space.md),
          _dateField('日期', _start, () async {
            final d = await _pick(_start.isBefore(now) ? now : _start, now, '休假日期');
            if (d != null) {
              setState(() {
                _start = d;
                if (_end != null && _end!.isBefore(d)) _end = null;
                if (_repeatUntil != null && _repeatUntil!.isBefore(d.add(const Duration(days: 7)))) _repeatUntil = null;
              });
            }
          }),
          const SizedBox(height: Space.md),
          if (_repeatUntil == null)
            _dateField('連續到（選填，連休多天）', _end, () async {
              final d = await _pick(_end ?? _start, _start, '最後一天');
              if (d != null) setState(() => _end = d);
            }, onClear: () => setState(() => _end = null)),
          if (_repeatUntil == null && _end == null) const SizedBox(height: Space.md),
          if (_end == null)
            _dateField('每週重複到（選填，例如固定每週三下午）', _repeatUntil, () async {
              final d = await _pick(_repeatUntil ?? _start.add(const Duration(days: 28)), _start.add(const Duration(days: 7)), '重複到哪一天');
              if (d != null) setState(() => _repeatUntil = d);
            }, onClear: () => setState(() => _repeatUntil = null)),
          if (_repeatUntil != null) ...[const SizedBox(height: Space.sm), Text('每週${_start.weekdayName}都休假，到 ${_dayText(_repeatUntil!)}', style: muted)],
          if (_error != null) _ErrorLine(_error!),
          const SizedBox(height: Space.lg),
          FilledButton(onPressed: _busy ? null : _save, child: _busyOr(_busy, '登記休假')),
          TextButton(onPressed: _busy ? null : () => Navigator.pop(context, false), child: const Text('取消')),
        ],
      ),
    );
  }
}

// ---------- 提供點心 ----------

/// 挑好日期後：輸入要準備的餐點，登記後大家都看得到「誰提供什麼」。
Future<void> showSnackSheet(BuildContext context, CalendarStore store, DateTime date) async {
  // 月曆還沒載入那個月就先載入，才能顯示那天的在班人數
  if (store.day(date) == null) await store.load(DateTime(date.year, date.month));
  if (!context.mounted) return;
  final done = await showModalBottomSheet<bool>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => _sheetBody(_SnackSheet(store: store, date: date)),
  );
  if (done == true && context.mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已登記點心')));
}

class _SnackSheet extends StatefulWidget {
  const _SnackSheet({required this.store, required this.date});
  final CalendarStore store;
  final DateTime date;

  @override
  State<_SnackSheet> createState() => _SnackSheetState();
}

class _SnackSheetState extends State<_SnackSheet> {
  PickedItem? _picked;
  bool _busy = false;
  String? _error;

  Future<void> _save() async {
    final picked = _picked;
    if (picked == null) {
      setState(() => _error = '請選一個餐點，或按＋輸入新的');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.store.createSnack(widget.date, picked.name, icon: picked.icon);
      if (mounted) Navigator.pop(context, true);
    } catch (e) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = describeError(e);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final dk = darkCardTheme(theme);
    final presence = widget.store.presenceOn(widget.date);
    final name = widget.store.members.where((m) => m.id == widget.store.me).firstOrNull?.name ?? '你';
    final picked = _picked;
    return Padding(
      padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(child: Text(_dayText(widget.date), style: theme.textTheme.titleLarge)),
              if (presence != null) ...[
                Tooltip(
                  message: presence.presentAm == presence.presentPm
                      ? '那天在班 ${presence.present} 人'
                      : '那天上午 ${presence.presentAm} 人、下午 ${presence.presentPm} 人在班',
                  child: Row(
                    children: [
                      Icon(Icons.groups_outlined, size: Space.xl, color: theme.colorScheme.onSurfaceVariant),
                      const SizedBox(width: Space.xs),
                      Text(
                        presence.presentAm == presence.presentPm ? '${presence.present}' : '${presence.presentAm}/${presence.presentPm}',
                        style: theme.textTheme.titleMedium,
                      ),
                    ],
                  ),
                ),
              ],
            ],
          ),
          const SizedBox(height: Space.md),
          ItemChooser(
            session: widget.store.session,
            kind: 'snack',
            onChanged: (p) => setState(() {
              _picked = p;
              _error = null;
            }),
          ),
          const SizedBox(height: Space.md),
          // 登記前先預覽大家會看到什麼：圖示、餐點、誰提供
          DarkCard(
            child: Padding(
              padding: const EdgeInsets.all(Space.md),
              child: Row(
                children: [
                  PersonAvatar(name),
                  const SizedBox(width: Space.md),
                  Expanded(
                    child: Text(
                      picked == null ? '選一個餐點' : '${picked.icon ?? '🍽️'} ${picked.name}',
                      style: dk.textTheme.titleMedium?.copyWith(color: picked == null ? dk.colorScheme.onSurfaceVariant : null),
                    ),
                  ),
                  Tooltip(
                    message: '$name 提供',
                    child: Text(name, style: dk.textTheme.bodyMedium?.copyWith(color: dk.colorScheme.onSurfaceVariant)),
                  ),
                ],
              ),
            ),
          ),
          if (_error != null) _ErrorLine(_error!),
          const SizedBox(height: Space.lg),
          Tooltip(
            message: '登記點心',
            child: FilledButton(
              onPressed: _busy ? null : _save,
              child: _busy ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.check),
            ),
          ),
        ],
      ),
    );
  }
}
