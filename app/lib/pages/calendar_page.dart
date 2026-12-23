import 'package:flutter/material.dart';

import '../api.dart';
import '../calendar/calendar_store.dart';
import '../catalog/catalog.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'calendar_sheets.dart';
import 'widgets.dart';

/// 月曆與點心：
/// - 「月曆」分頁：誰哪天休假、每天在班人數，登記休假。
/// - 「點心」分頁：依班表排出最多人上班的日子，挑一天、輸入要帶的餐點，大家看得到由誰提供。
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
    _store.loadSnacks();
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

  Future<void> _refresh() => Future.wait([_store.load(_month), _store.loadSnacks()]);

  @override
  Widget build(BuildContext context) => DefaultTabController(
    length: 2,
    child: Column(
      children: [
        const TabBar(
          tabs: [
            Tab(
              icon: Tooltip(message: '月曆', child: Icon(Icons.calendar_month_outlined)),
            ),
            Tab(
              icon: Tooltip(message: '點心', child: Icon(Icons.local_dining_outlined)),
            ),
          ],
        ),
        Expanded(
          child: ListenableBuilder(
            listenable: _store,
            builder: (context, _) => TabBarView(
              children: [
                _MonthTab(store: _store, month: _month, onMove: _go, onRefresh: _refresh),
                _SnackTab(store: _store, onRefresh: _refresh),
              ],
            ),
          ),
        ),
      ],
    ),
  );
}

// ---------- 月曆分頁 ----------

class _MonthTab extends StatelessWidget {
  const _MonthTab({required this.store, required this.month, required this.onMove, required this.onRefresh});
  final CalendarStore store;
  final DateTime month;
  final void Function(int) onMove;
  final Future<void> Function() onRefresh;

  @override
  Widget build(BuildContext context) {
    final days = store.month(month);
    if (days == null) {
      return store.error == null
          ? const SkeletonList()
          : StateMessage(icon: Icons.cloud_off_outlined, title: '載入失敗', note: store.error, actionLabel: '重試', onAction: () => store.load(month));
    }
    final theme = Theme.of(context);
    return ContentWidth(
      child: RefreshIndicator(
        onRefresh: onRefresh,
        child: ListView(
          padding: const EdgeInsets.all(Space.lg),
          children: [
            Align(
              alignment: Alignment.centerRight,
              child: IconButton.filled(
                tooltip: '登記休假',
                onPressed: () => showLeaveSheet(context, store, initial: today()),
                icon: const Icon(Icons.event_busy_outlined),
              ),
            ),
            const SizedBox(height: Space.xl),
            DarkCard(
              child: Padding(
                padding: const EdgeInsets.all(Space.md),
                child: Column(
                  children: [
                    Row(
                      children: [
                        IconButton(tooltip: '上個月', onPressed: () => onMove(-1), icon: const Icon(Icons.chevron_left)),
                        Expanded(
                          child: Text('${month.year} 年 ${month.month} 月', style: darkCardTheme(theme).textTheme.titleMedium, textAlign: TextAlign.center),
                        ),
                        IconButton(tooltip: '下個月', onPressed: () => onMove(1), icon: const Icon(Icons.chevron_right)),
                      ],
                    ),
                    const SizedBox(height: Space.sm),
                    if (store.error != null)
                      Padding(
                        padding: const EdgeInsets.only(bottom: Space.sm),
                        child: Text('目前顯示的可能不是最新的：${store.error}', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error)),
                      ),
                    // 日期格子用原本的淺色主題，深灰卡片上才有對比
                    Theme(
                      data: theme,
                      child: _Grid(month: month, days: days, me: store.me, staff: store.staff(month) ?? 0, onTap: (d) => showDaySheet(context, store, d.date)),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: Space.lg),
            const _Legend(),
          ],
        ),
      ),
    );
  }
}

class _Grid extends StatelessWidget {
  const _Grid({required this.month, required this.days, required this.me, required this.staff, required this.onTap});
  final DateTime month;
  final List<CalDay> days;
  final String me;
  final int staff;
  final void Function(CalDay) onTap;

  static const _weekdays = ['日', '一', '二', '三', '四', '五', '六'];

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final lead = month.weekday % 7; // 週日排第一欄
    return Column(
      children: [
        Row(
          children: [
            for (final w in _weekdays)
              Expanded(
                child: Padding(
                  padding: const EdgeInsets.only(bottom: Space.xs),
                  child: Center(
                    child: Text(w, style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
                  ),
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
          childAspectRatio: 0.78,
          children: [
            for (var i = 0; i < lead; i++) const SizedBox.shrink(),
            for (final d in days) _Cell(day: d, me: me, staff: staff, onTap: () => onTap(d)),
          ],
        ),
      ],
    );
  }
}

/// 月曆格：有人休假的日子底色變暖，一眼看出哪幾天人少；點心日有蛋糕圖示。
class _Cell extends StatelessWidget {
  const _Cell({required this.day, required this.me, required this.staff, required this.onTap});
  final CalDay day;
  final String me;
  final int staff;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = context.status;
    final isToday = day.date == today();
    final past = day.date.isBefore(today());
    final weekend = day.date.weekday >= 6;
    final mine = day.leaves.where((l) => l.userId == me).firstOrNull;
    final present = day.presentAm < day.presentPm ? day.presentAm : day.presentPm;
    final someoneAway = day.leaves.isNotEmpty;
    final snack = day.snack;
    final fg = isToday ? theme.colorScheme.onPrimary : theme.colorScheme.onSurface;
    final semantics = [
      '${day.date.month}月${day.date.day}日',
      day.presentText,
      if (mine != null) '你${mine.partLabel}休假',
      if (day.leaves.isNotEmpty) '${day.leaves.length}人休假',
      if (snack != null) '${snack.providerName}提供${snack.item}',
    ].join('，');
    return Semantics(
      button: true,
      label: semantics,
      excludeSemantics: true,
      child: Opacity(
        opacity: past ? 0.5 : 1,
        child: Material(
          color: someoneAway && !weekend ? colors.pending.background : (weekend ? theme.colorScheme.surfaceContainerLow : theme.colorScheme.surface),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.md),
            side: isToday ? BorderSide(color: theme.colorScheme.primary, width: 2) : BorderSide.none,
          ),
          child: InkWell(
            customBorder: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.md)),
            onTap: onTap,
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: Space.xs),
              child: Column(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  DecoratedBox(
                    decoration: BoxDecoration(color: isToday ? theme.colorScheme.primary : Colors.transparent, shape: BoxShape.circle),
                    child: SizedBox.square(
                      dimension: Space.xl,
                      child: Center(
                        child: Text(
                          '${day.date.day}',
                          style: theme.textTheme.labelLarge?.copyWith(color: fg, fontWeight: FontWeight.w600),
                        ),
                      ),
                    ),
                  ),
                  if (!weekend)
                    Text(
                      '$present/$staff',
                      style: theme.textTheme.labelSmall?.copyWith(
                        color: someoneAway ? colors.pending.foreground : theme.colorScheme.onSurfaceVariant,
                        fontWeight: someoneAway ? FontWeight.w700 : null,
                      ),
                    ),
                  SizedBox(
                    height: Space.lg,
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        if (mine != null) Icon(Icons.person_off_outlined, size: Space.lg, color: colors.pending.foreground),
                        if (snack != null) Icon(Icons.local_dining, size: Space.lg, color: theme.colorScheme.tertiary),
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
    Widget item(Widget mark, String text) => Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        mark,
        const SizedBox(width: Space.xs),
        Text(text, style: style),
      ],
    );
    return Wrap(
      spacing: Space.lg,
      runSpacing: Space.xs,
      children: [
        item(
          DecoratedBox(
            decoration: BoxDecoration(color: context.status.pending.background, borderRadius: BorderRadius.circular(Radii.sm)),
            child: const SizedBox.square(dimension: Space.lg),
          ),
          '有人休假',
        ),
        item(Text('4/5', style: style?.copyWith(fontWeight: FontWeight.w700)), '在班人數／全部人數'),
        item(Icon(Icons.person_off_outlined, size: Space.lg, color: context.status.pending.foreground), '你休假'),
        item(Icon(Icons.local_dining, size: Space.lg, color: theme.colorScheme.tertiary), '點心日'),
      ],
    );
  }
}

// ---------- 點心分頁 ----------

class _SnackTab extends StatelessWidget {
  const _SnackTab({required this.store, required this.onRefresh});
  final CalendarStore store;
  final Future<void> Function() onRefresh;

  @override
  Widget build(BuildContext context) {
    if (!store.snacksLoaded) {
      return store.snacksError == null
          ? const SkeletonList()
          : StateMessage(icon: Icons.cloud_off_outlined, title: '載入失敗', note: store.snacksError, actionLabel: '重試', onAction: store.loadSnacks);
    }
    final theme = Theme.of(context);
    final muted = theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final top = store.suggestions.take(4).toList();
    return ContentWidth(
      child: RefreshIndicator(
        onRefresh: onRefresh,
        child: ListView(
          padding: const EdgeInsets.all(Space.lg),
          children: [
            const SectionTitle('最多人上班的日子'),
            const SizedBox(height: Space.md),
            if (top.isEmpty) Text('近期沒有可以安排的日子', style: muted),
            // 只有第一名確實比後面的人多時才標「人最多」，全部一樣就不強調
            for (final (i, s) in top.indexed) ...[
              _SuggestionCard(store: store, s: s, best: i == 0 && top.length > 1 && s.present > top.last.present),
              const SizedBox(height: Space.sm),
            ],
            const SizedBox(height: Space.xs),
            Align(
              alignment: Alignment.centerLeft,
              child: Tooltip(
                message: '選其他日期',
                child: OutlinedButton(
                  onPressed: () async {
                    final now = today();
                    final d = await showDatePicker(
                      context: context,
                      initialDate: now.add(const Duration(days: 1)),
                      firstDate: now,
                      lastDate: now.add(const Duration(days: 365)),
                      helpText: '選擇點心日',
                    );
                    if (d != null && context.mounted) showSnackSheet(context, store, d);
                  },
                  child: const Icon(Icons.edit_calendar_outlined),
                ),
              ),
            ),
            const SizedBox(height: Space.xl),
            const SectionTitle('已安排的點心'),
            const SizedBox(height: Space.md),
            if (store.scheduled.isEmpty)
              Padding(
                padding: const EdgeInsets.all(Space.xl),
                child: Column(
                  children: [
                    Icon(Icons.local_dining_outlined, size: kStateIconSize, color: theme.colorScheme.onSurfaceVariant),
                    const SizedBox(height: Space.sm),
                    Text('還沒有人安排點心', style: muted),
                  ],
                ),
              )
            else
              RecordTable(
                itemLabel: '餐點',
                rows: [
                  for (final sn in store.scheduled)
                    RecordRow(
                      no: sn.no,
                      icon: sn.icon,
                      item: sn.item,
                      employeeNo: sn.providerNo,
                      person: sn.providerName,
                      date: '${sn.day.month}/${sn.day.day}',
                      ref: sn,
                    ),
                ],
                trailingFor: (r) {
                  final sn = r.ref! as SnackDay;
                  return sn.providerId == store.me || store.isAdmin
                      ? IconButton(tooltip: '取消這個點心日', onPressed: () => _cancelSnack(context, store, sn), icon: const Icon(Icons.delete_outline))
                      : null;
                },
              ),
          ],
        ),
      ),
    );
  }
}

class _SuggestionCard extends StatelessWidget {
  const _SuggestionCard({required this.store, required this.s, required this.best});
  final CalendarStore store;
  final SnackSuggestion s;
  final bool best;

  @override
  Widget build(BuildContext context) {
    final theme = darkCardTheme(Theme.of(context));
    final colors = context.status;
    final full = s.present == s.staff;
    return DarkCard(
      color: best ? const Color(0xFF3A3D44) : null,
      child: Padding(
        padding: const EdgeInsets.all(Space.md),
        child: Row(
          children: [
            _DateBadge(date: s.date, highlight: best),
            const SizedBox(width: Space.md),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text('週${s.date.weekdayName}', style: theme.textTheme.titleMedium),
                      if (best) ...[
                        const SizedBox(width: Space.sm),
                        DecoratedBox(
                          decoration: BoxDecoration(color: colors.done.background, borderRadius: BorderRadius.circular(Radii.sm)),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(Icons.star_outline, size: Space.lg, color: colors.done.foreground),
                                const SizedBox(width: Space.xs),
                                Text(
                                  '人最多',
                                  style: theme.textTheme.labelMedium?.copyWith(color: colors.done.foreground, fontWeight: FontWeight.w600),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: Space.xs),
                  Row(
                    children: [
                      Icon(Icons.groups_outlined, size: Space.lg, color: theme.colorScheme.onSurfaceVariant),
                      const SizedBox(width: Space.xs),
                      Text(
                        full ? '全員到齊 ${s.staff} 人' : '在班 ${s.present} / ${s.staff} 人',
                        style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            IconButton.filled(
              tooltip: '提供這天的點心',
              style: IconButton.styleFrom(backgroundColor: kCursorCream, foregroundColor: kInk),
              onPressed: () => showSnackSheet(context, store, s.date),
              icon: const Icon(Icons.add),
            ),
          ],
        ),
      ),
    );
  }
}

/// 日期方塊：月份小字、日期大字
class _DateBadge extends StatelessWidget {
  const _DateBadge({required this.date, this.highlight = false});
  final DateTime date;
  final bool highlight;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final bg = highlight ? theme.colorScheme.primary : theme.colorScheme.surfaceContainerHigh;
    final fg = highlight ? theme.colorScheme.onPrimary : theme.colorScheme.onSurface;
    return Semantics(
      label: '${date.month}月${date.day}日',
      excludeSemantics: true,
      child: DecoratedBox(
        decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(Radii.md)),
        child: SizedBox(
          width: 56,
          height: 56,
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Text('${date.month}月', style: theme.textTheme.labelSmall?.copyWith(color: fg)),
              Text('${date.day}', style: theme.textTheme.titleLarge?.copyWith(color: fg, height: 1.1)),
            ],
          ),
        ),
      ),
    );
  }
}

Future<void> _cancelSnack(BuildContext context, CalendarStore store, SnackDay snack) async {
  final ok = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: const Icon(Icons.local_dining_outlined),
      title: Text('取消 ${snack.day.md} 的點心？'),
      content: Text('「${snack.item}」會從月曆移除，這天可以讓別人提供。'),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('先不要')),
        FilledButton(
          style: FilledButton.styleFrom(minimumSize: const Size(96, 48)),
          onPressed: () => Navigator.pop(context, true),
          child: const Text('取消點心'),
        ),
      ],
    ),
  );
  if (ok != true || !context.mounted) return;
  await runWithFeedback(context, () => store.cancelSnack(snack), success: '已取消', describe: describeError);
}
