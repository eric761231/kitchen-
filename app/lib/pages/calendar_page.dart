import 'package:flutter/material.dart';

import '../api.dart';
import '../calendar/calendar_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'calendar_sheets.dart';
import 'widgets.dart';

/// 月曆：每天在班人數、誰休假、點心日。點某一天看細節並處理；上方按鈕登記休假。
class CalendarPage extends StatefulWidget {
  const CalendarPage({super.key, required this.session});
  final Session session;

  @override
  State<CalendarPage> createState() => _CalendarPageState();
}

class _CalendarPageState extends State<CalendarPage> {
  late final _store = CalendarStore(widget.session);
  late DateTime _month = DateTime(today().year, today().month);

  @override
  void initState() {
    super.initState();
    _store.load(_month);
  }

  @override
  void dispose() {
    _store.dispose();
    super.dispose();
  }

  void _go(int delta) {
    setState(() => _month = DateTime(_month.year, _month.month + delta));
    _store.load(_month);
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('月曆')),
    body: ListenableBuilder(
      listenable: _store,
      builder: (context, _) {
        final days = _store.month(_month);
        if (days == null) {
          return _store.error == null
              ? const SkeletonList()
              : StateMessage(icon: Icons.cloud_off_outlined, title: '載入失敗', note: _store.error, actionLabel: '重試', onAction: () => _store.load(_month));
        }
        return ContentWidth(
          child: RefreshIndicator(
            onRefresh: () => _store.load(_month),
            child: ListView(
              padding: const EdgeInsets.all(Space.lg),
              children: [
                FilledButton.icon(
                  onPressed: () => showLeaveSheet(context, _store, initial: today()),
                  icon: const Icon(Icons.event_busy_outlined),
                  label: const Text('登記休假'),
                ),
                const SizedBox(height: Space.lg),
                _MonthHeader(month: _month, onPrev: () => _go(-1), onNext: () => _go(1)),
                const SizedBox(height: Space.sm),
                if (_store.error != null)
                  Padding(
                    padding: const EdgeInsets.only(bottom: Space.sm),
                    child: Text('目前顯示的可能不是最新的：${_store.error}', style: TextStyle(color: Theme.of(context).colorScheme.error)),
                  ),
                _Grid(month: _month, days: days, me: _store.me, onTap: (d) => showDaySheet(context, _store, d.date)),
                const SizedBox(height: Space.lg),
                const _Legend(),
              ],
            ),
          ),
        );
      },
    ),
  );
}

class _MonthHeader extends StatelessWidget {
  const _MonthHeader({required this.month, required this.onPrev, required this.onNext});
  final DateTime month;
  final VoidCallback onPrev;
  final VoidCallback onNext;

  @override
  Widget build(BuildContext context) => Row(
    children: [
      IconButton(tooltip: '上個月', onPressed: onPrev, icon: const Icon(Icons.chevron_left)),
      Expanded(
        child: Text('${month.year} 年 ${month.month} 月', style: Theme.of(context).textTheme.titleMedium, textAlign: TextAlign.center),
      ),
      IconButton(tooltip: '下個月', onPressed: onNext, icon: const Icon(Icons.chevron_right)),
    ],
  );
}

class _Grid extends StatelessWidget {
  const _Grid({required this.month, required this.days, required this.me, required this.onTap});
  final DateTime month;
  final List<CalDay> days;
  final String me;
  final void Function(CalDay) onTap;

  static const _weekdays = ['日', '一', '二', '三', '四', '五', '六'];

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final lead = month.weekday % 7; // 週日排第一欄
    final cells = <Widget>[
      for (var i = 0; i < lead; i++) const SizedBox.shrink(),
      for (final d in days) _Cell(day: d, me: me, onTap: () => onTap(d)),
    ];
    return Column(
      children: [
        Row(
          children: [
            for (final w in _weekdays)
              Expanded(
                child: Padding(
                  padding: const EdgeInsets.only(bottom: Space.xs),
                  child: Center(child: Text(w, style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant))),
                ),
              ),
          ],
        ),
        GridView.count(
          crossAxisCount: 7,
          shrinkWrap: true,
          physics: const NeverScrollableScrollPhysics(),
          mainAxisSpacing: Space.xs,
          crossAxisSpacing: Space.xs,
          childAspectRatio: 0.72,
          children: cells,
        ),
      ],
    );
  }
}

class _Cell extends StatelessWidget {
  const _Cell({required this.day, required this.me, required this.onTap});
  final CalDay day;
  final String me;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final isToday = day.date == today();
    final mine = day.leaves.where((l) => l.userId == me).firstOrNull;
    final past = day.date.isBefore(today());
    final snack = day.snack;
    final muted = theme.textTheme.labelSmall?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final semantics = [
      '${day.date.month}月${day.date.day}日',
      day.presentText,
      if (mine != null) '你${mine.partLabel}休假',
      if (day.leaves.isNotEmpty) '${day.leaves.length}人休假',
      if (snack != null) '${snack.assigneeName}負責點心',
    ].join('，');
    return Semantics(
      button: true,
      label: semantics,
      excludeSemantics: true,
      child: Material(
        color: isToday ? theme.colorScheme.primaryContainer : theme.colorScheme.surfaceContainerLow,
        borderRadius: BorderRadius.circular(Radii.sm),
        child: InkWell(
          borderRadius: BorderRadius.circular(Radii.sm),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: Space.xs),
            child: Opacity(
              opacity: past ? 0.55 : 1,
              child: Column(
                mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                children: [
                  Text('${day.date.day}', style: theme.textTheme.labelLarge?.copyWith(fontWeight: isToday ? FontWeight.w700 : null)),
                  // 在班人數：每天最重要的數字
                  Text('${day.presentAm < day.presentPm ? day.presentAm : day.presentPm}人', style: muted),
                  SizedBox(
                    height: Space.lg,
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        if (mine != null) Icon(Icons.event_busy_outlined, size: Space.lg, color: context.status.pending.foreground),
                        if (snack != null) Icon(snack.bought ? Icons.cake : Icons.cake_outlined, size: Space.lg, color: context.status.done.foreground),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Legend extends StatelessWidget {
  const _Legend();

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final style = theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    Widget item(IconData icon, Color color, String text) => Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: Space.lg, color: color),
        const SizedBox(width: Space.xs),
        Text(text, style: style),
      ],
    );
    return Wrap(
      spacing: Space.lg,
      runSpacing: Space.xs,
      children: [
        Text('數字＝當天在班人數（取上午、下午較少的）', style: style),
        item(Icons.event_busy_outlined, context.status.pending.foreground, '你休假'),
        item(Icons.cake_outlined, context.status.done.foreground, '點心日'),
      ],
    );
  }
}
