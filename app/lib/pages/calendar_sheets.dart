import 'package:flutter/material.dart';

import '../calendar/calendar_store.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'widgets.dart';

String _dayText(DateTime d) => '${d.month}/${d.day}（${const ['一', '二', '三', '四', '五', '六', '日'][d.weekday - 1]}）';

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
          Expanded(child: Text(text, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: color))),
        ],
      ),
    );
  }
}

// ---------- 某一天 ----------

/// 某一天：在班人數、誰休假、點心日。休假與點心都在這裡處理。
void showDaySheet(BuildContext context, CalendarStore store, DateTime date) {
  store.loadMembers();
  showModalBottomSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => _sheetBody(_DaySheet(store: store, date: date)),
  );
}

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
            FilledButton(style: FilledButton.styleFrom(minimumSize: const Size(96, 48)), onPressed: () => Navigator.pop(context, false), child: Text(l.repeating ? '取消之後全部' : '取消整筆')),
          ],
        ),
      );
      if (choice == null) return;
      onlyThisDay = choice;
    }
    if (!context.mounted) return;
    await runWithFeedback(context, () => store.cancelLeave(l, date, onlyThisDay: onlyThisDay), success: '已取消休假', describe: describeError);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: store,
    builder: (context, _) {
      final theme = Theme.of(context);
      final muted = theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
      final day = store.day(date);
      if (day == null) return const SizedBox.shrink();
      final future = !date.isBefore(today());
      final snack = day.snack;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(_dayText(date), style: theme.textTheme.titleLarge),
          const SizedBox(height: Space.xs),
          Row(
            children: [
              Icon(Icons.groups_outlined, size: Space.xl, color: theme.colorScheme.onSurfaceVariant),
              const SizedBox(width: Space.sm),
              Text(day.presentText, style: theme.textTheme.titleMedium),
            ],
          ),
          const SizedBox(height: Space.lg),
          Text('休假', style: theme.textTheme.titleSmall),
          const SizedBox(height: Space.xs),
          if (day.leaves.isEmpty) Text('沒有人休假', style: muted),
          for (final l in day.leaves)
            ListTile(
              contentPadding: EdgeInsets.zero,
              leading: const Icon(Icons.event_busy_outlined),
              title: Text(l.userName),
              subtitle: Text('${l.partLabel}${l.repeating ? '・每週重複' : ''}${l.multiDay ? '・連續多天' : ''}'),
              trailing: future && (l.userId == store.me || store.isAdmin) ? TextButton(onPressed: () => _cancelLeave(context, l), child: const Text('取消休假')) : null,
            ),
          if (future && !day.leaves.any((l) => l.userId == store.me && l.part == 'full'))
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton.icon(onPressed: () => showLeaveSheet(context, store, initial: date), icon: const Icon(Icons.add), label: const Text('這天我要休假')),
            ),
          const SizedBox(height: Space.lg),
          Text('點心', style: theme.textTheme.titleSmall),
          const SizedBox(height: Space.xs),
          if (snack == null) ...[
            Text('這天還沒有安排點心', style: muted),
            if (future) Align(alignment: Alignment.centerLeft, child: TextButton.icon(onPressed: () => showSnackSheet(context, store, date), icon: const Icon(Icons.cake_outlined), label: const Text('安排點心'))),
          ] else
            _SnackCard(store: store, day: day, date: date, future: future),
        ],
      );
    },
  );
}

class _SnackCard extends StatelessWidget {
  const _SnackCard({required this.store, required this.day, required this.date, required this.future});
  final CalendarStore store;
  final CalDay day;
  final DateTime date;
  final bool future;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final s = day.snack!;
    final canAct = s.assigneeId == store.me || store.isAdmin;
    final canCancel = canAct || s.createdBy == store.me;
    final tone = s.bought ? context.status.done : context.status.pending;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(Space.md),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Icon(s.bought ? Icons.cake : Icons.cake_outlined, color: tone.foreground),
                const SizedBox(width: Space.sm),
                Expanded(child: Text('${s.assigneeName}負責${s.note.isEmpty ? '' : '：${s.note}'}', style: theme.textTheme.titleMedium)),
              ],
            ),
            const SizedBox(height: Space.xs),
            Text(s.bought ? '已買好' : '還沒買好', style: theme.textTheme.labelMedium?.copyWith(color: tone.foreground, fontWeight: FontWeight.w600)),
            if (s.assigneeAway && !s.bought)
              Padding(
                padding: const EdgeInsets.only(top: Space.xs),
                child: Row(
                  children: [
                    Icon(Icons.warning_amber_outlined, size: Space.lg, color: context.status.danger.foreground),
                    const SizedBox(width: Space.xs),
                    Expanded(child: Text('${s.assigneeName}這天整天休假，可能需要換人', style: theme.textTheme.labelMedium?.copyWith(color: context.status.danger.foreground))),
                  ],
                ),
              ),
            if (!s.bought && canAct) ...[
              const SizedBox(height: Space.md),
              FilledButton(onPressed: () => runWithFeedback(context, () => store.snackBought(s, date), success: '已通知大家點心買好了', describe: describeError), child: const Text('買好了')),
            ],
            if (!s.bought && canCancel && future)
              TextButton(
                style: TextButton.styleFrom(foregroundColor: theme.colorScheme.error),
                onPressed: () => runWithFeedback(context, () => store.cancelSnack(s, date), success: '已取消點心日', describe: describeError),
                child: const Text('取消這個點心日'),
              ),
          ],
        ),
      ),
    );
  }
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
      await widget.store.createLeave(start: _start, end: _end, part: _part, repeatUntil: _repeatUntil);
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
          suffixIcon: onClear != null && value != null ? IconButton(tooltip: '清除', icon: const Icon(Icons.close), onPressed: onClear) : const Icon(Icons.calendar_today_outlined),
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
    return Padding(
      padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('登記休假', style: theme.textTheme.titleLarge),
          const SizedBox(height: Space.lg),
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
          if (_repeatUntil != null) ...[const SizedBox(height: Space.sm), Text('每週${const ['一', '二', '三', '四', '五', '六', '日'][_start.weekday - 1]}都休假，到 ${_dayText(_repeatUntil!)}', style: muted)],
          if (_error != null) _ErrorLine(_error!),
          const SizedBox(height: Space.lg),
          FilledButton(
            onPressed: _busy ? null : _save,
            child: _busy ? const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2)) : const Text('登記休假'),
          ),
          TextButton(onPressed: _busy ? null : () => Navigator.pop(context, false), child: const Text('取消')),
        ],
      ),
    );
  }
}

// ---------- 安排點心 ----------

Future<void> showSnackSheet(BuildContext context, CalendarStore store, DateTime date) async {
  final done = await showModalBottomSheet<bool>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => _sheetBody(_SnackSheet(store: store, date: date)),
  );
  if (done == true && context.mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已安排點心')));
}

class _SnackSheet extends StatefulWidget {
  const _SnackSheet({required this.store, required this.date});
  final CalendarStore store;
  final DateTime date;

  @override
  State<_SnackSheet> createState() => _SnackSheetState();
}

class _SnackSheetState extends State<_SnackSheet> {
  final _note = TextEditingController();
  late String _assignee = widget.store.me;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _note.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.store.createSnack(widget.date, assigneeId: _assignee == widget.store.me ? null : _assignee, note: _note.text.trim());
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
    return ListenableBuilder(
      listenable: widget.store,
      builder: (context, _) {
        final members = widget.store.members;
        return Padding(
          padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('安排 ${_dayText(widget.date)} 的點心', style: theme.textTheme.titleLarge),
              const SizedBox(height: Space.lg),
              if (members.isNotEmpty)
                DropdownButtonFormField<String>(
                  initialValue: _assignee,
                  decoration: const InputDecoration(labelText: '負責人'),
                  items: [for (final m in members) DropdownMenuItem(value: m.id, child: Text(m.id == widget.store.me ? '${m.name}（我）' : m.name))],
                  onChanged: _busy ? null : (v) => setState(() => _assignee = v ?? _assignee),
                ),
              const SizedBox(height: Space.md),
              TextField(
                controller: _note,
                maxLength: 60,
                decoration: const InputDecoration(labelText: '備註（選填）', hintText: '例如：雞蛋糕', counterText: ''),
              ),
              if (_error != null) _ErrorLine(_error!),
              const SizedBox(height: Space.lg),
              FilledButton(
                onPressed: _busy ? null : _save,
                child: _busy ? const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2)) : const Text('安排點心'),
              ),
              TextButton(onPressed: _busy ? null : () => Navigator.pop(context, false), child: const Text('取消')),
            ],
          ),
        );
      },
    );
  }
}
