import 'package:flutter/material.dart';

import '../api.dart';
import '../calendar/calendar_store.dart';
import '../catalog/catalog.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';
import 'widgets.dart';

/// 行事曆與供餐同一頁：上半部看每天上班人數，下半部看誰供餐。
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

  Future<void> _addMeal({DateTime? day}) async {
    final now = today();
    final date =
        day ?? await showDatePicker(context: context, initialDate: now, firstDate: now, lastDate: now.add(const Duration(days: 365)), helpText: '選擇供餐日期');
    if (date == null || !mounted) return;
    await showMealSheet(context, _store, date);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _store,
    builder: (context, _) {
      final days = _store.month(_month);
      if (days == null) {
        return _store.error == null
            ? const SkeletonList()
            : StateMessage(icon: Icons.cloud_off_outlined, title: '載入失敗', note: _store.error, actionLabel: '重試', onAction: () => _store.load(_month));
      }
      final theme = Theme.of(context);
      return ContentWidth(
        child: BottomAction(
          action: FilledButton.icon(onPressed: _addMeal, icon: const Icon(Icons.add), label: const Text('登記供餐')),
          child: RefreshIndicator(
            onRefresh: _refresh,
            child: ListView(
              padding: const EdgeInsets.all(Space.lg),
              children: [
                DarkCard(
                  child: Padding(
                    padding: const EdgeInsets.all(Space.md),
                    child: Column(
                      children: [
                        Row(
                          children: [
                            IconButton(tooltip: '上個月', onPressed: () => _go(-1), icon: const Icon(Icons.chevron_left)),
                            Expanded(
                              child: Text('${_month.year} 年 ${_month.month} 月', style: darkCardTheme(theme).textTheme.titleMedium, textAlign: TextAlign.center),
                            ),
                            IconButton(tooltip: '下個月', onPressed: () => _go(1), icon: const Icon(Icons.chevron_right)),
                          ],
                        ),
                        const SizedBox(height: Space.sm),
                        if (_store.error != null)
                          Padding(
                            padding: const EdgeInsets.only(bottom: Space.sm),
                            child: Text('目前顯示的可能不是最新的：${_store.error}', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error)),
                          ),
                        Theme(
                          data: theme,
                          child: _Grid(
                            month: _month,
                            days: days,
                            me: _store.me,
                            onDayDoubleTap: (d) {
                              if (d.date.isBefore(today())) return;
                              if (d.snack != null) {
                                ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('${d.date.md} 已有供餐')));
                                return;
                              }
                              _addMeal(day: d.date);
                            },
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: Space.sm),
                Text('數字是上班人數。你休假的日子會標出來', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
                const SizedBox(height: Space.xl),
                const SectionTitle('供餐'),
                const SizedBox(height: Space.md),
                _MealSection(store: _store, days: days),
              ],
            ),
          ),
        ),
      );
    },
  );
}

class _MealSection extends StatelessWidget {
  const _MealSection({required this.store, required this.days});
  final CalendarStore store;
  final List<CalDay> days;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final meals = [
      for (final d in days)
        if (d.snack != null) d.snack!,
    ];
    if (meals.isEmpty) {
      return const StateMessageBody(icon: Icons.restaurant_outlined, title: '這個月還沒有供餐');
    }
    final cs = theme.colorScheme;
    Widget cell(String text, {TextStyle? style, int flex = 1}) => Expanded(
      flex: flex,
      child: Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: style),
    );
    return DarkCard(
      clipBehavior: Clip.antiAlias,
      child: Column(
        children: [
          for (final (n, sn) in meals.indexed)
            Container(
              constraints: const BoxConstraints(minHeight: 48),
              padding: const EdgeInsets.symmetric(horizontal: Space.md),
              color: n.isOdd ? cs.surfaceContainer : null,
              child: Row(
                children: [
                  cell(sn.day.md, style: theme.textTheme.bodyMedium, flex: 2),
                  cell(sn.item, style: theme.textTheme.bodyMedium, flex: 2),
                  cell(sn.providerName, style: theme.textTheme.bodyMedium, flex: 3),
                  Expanded(
                    flex: 2,
                    child: Text(
                      sn.day.isBefore(today()) ? '完成' : '未完',
                      style: theme.textTheme.bodyMedium?.copyWith(
                        color: sn.day.isBefore(today()) ? context.status.done.foreground : cs.onSurfaceVariant,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  if (!sn.day.isBefore(today()) && (sn.providerId == store.me || store.isAdmin))
                    IconButton(tooltip: '取消供餐', onPressed: () => _cancelMeal(context, store, sn), icon: const Icon(Icons.close))
                  else
                    const SizedBox(width: 48),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

int _present(CalDay day) => day.presentAm < day.presentPm ? day.presentAm : day.presentPm;

class _Grid extends StatelessWidget {
  const _Grid({required this.month, required this.days, required this.me, required this.onDayDoubleTap});
  final DateTime month;
  final List<CalDay> days;
  final String me;
  final void Function(CalDay) onDayDoubleTap;

  static const _weekdays = ['日', '一', '二', '三', '四', '五', '六'];

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final lead = month.weekday % 7; // 週日排第一欄
    final working = days.where((d) => _present(d) > 0);
    final maxPresent = working.fold<int>(0, (m, d) => _present(d) > m ? _present(d) : m);
    final minWorking = working.fold<int>(maxPresent, (m, d) => _present(d) < m ? _present(d) : m);
    // 休假造成的 0 人不算人數落差；上班日人數都一樣時不標「最多」
    final markBusy = maxPresent > 0 && maxPresent > minWorking;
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
          childAspectRatio: 0.92,
          children: [
            for (var i = 0; i < lead; i++) const SizedBox.shrink(),
            for (final d in days) _Cell(day: d, me: me, busy: markBusy && _present(d) == maxPresent, onDoubleTap: () => onDayDoubleTap(d)),
          ],
        ),
      ],
    );
  }
}

class _Cell extends StatefulWidget {
  const _Cell({required this.day, required this.me, required this.busy, required this.onDoubleTap});
  final CalDay day;
  final String me;
  final bool busy;
  final VoidCallback onDoubleTap;

  @override
  State<_Cell> createState() => _CellState();
}

class _CellState extends State<_Cell> {
  DateTime? _lastTap;

  /// 語意層與格子本身可能各送一次點擊；太近的第二次略過，間隔內的第二次才算連點。
  void _tap() {
    final now = DateTime.now();
    final last = _lastTap;
    if (last != null && now.difference(last) < const Duration(milliseconds: 40)) return;
    _lastTap = now;
    if (last != null && now.difference(last) < const Duration(milliseconds: 600)) {
      _lastTap = null;
      widget.onDoubleTap();
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final day = widget.day;
    final isToday = day.date == today();
    final present = _present(day);
    final busy = widget.busy;
    final myLeave = day.leaves.any((l) => l.userId == widget.me);
    final tone = myLeave ? context.status.ordered : (busy ? context.status.done : null);
    final fg = isToday ? kInk : theme.colorScheme.onSurface;
    final sub = tone?.foreground ?? theme.colorScheme.onSurfaceVariant;
    final canPlan = !day.date.isBefore(today());
    final leaveText = myLeave ? '，你休假' : '';
    final busyText = busy ? '，上班人數最多' : '';
    return Semantics(
      button: canPlan,
      label: '${day.date.month}月${day.date.day}日，上班 $present 人$busyText$leaveText${canPlan ? '，連點兩下可登記供餐' : ''}',
      onTap: canPlan ? _tap : null,
      excludeSemantics: true,
      child: Material(
        color: tone?.background ?? theme.colorScheme.surfaceContainer,
        borderRadius: BorderRadius.circular(Radii.md),
        child: InkWell(
          borderRadius: BorderRadius.circular(Radii.md),
          onTap: canPlan ? _tap : null,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: Space.xs),
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  SizedBox.square(
                    dimension: Space.xl,
                    child: DecoratedBox(
                      decoration: BoxDecoration(color: isToday ? theme.colorScheme.primary : null, shape: BoxShape.circle),
                      child: Center(
                        child: Text(
                          '${day.date.day}',
                          style: theme.textTheme.labelLarge?.copyWith(color: fg, fontWeight: FontWeight.w600),
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(height: Space.xs),
                  Text(
                    busy ? '最多 $present人' : '$present人',
                    style: theme.textTheme.labelMedium?.copyWith(color: sub, fontWeight: FontWeight.w600),
                  ),
                  if (myLeave)
                    Text(
                      '休假',
                      textAlign: TextAlign.center,
                      style: theme.textTheme.labelMedium?.copyWith(color: context.status.ordered.foreground, fontWeight: FontWeight.w600),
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

Future<void> showMealSheet(BuildContext context, CalendarStore store, DateTime date) async {
  if (store.day(date) == null) await store.load(DateTime(date.year, date.month));
  if (!context.mounted) return;
  final done = await showModalBottomSheet<bool>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => SafeArea(
      child: SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg + MediaQuery.viewInsetsOf(context).bottom),
        child: ContentWidth(
          child: _MealSheet(store: store, date: date),
        ),
      ),
    ),
  );
  if (done == true && context.mounted) {
    ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已登記供餐')));
  }
}

class _MealSheet extends StatefulWidget {
  const _MealSheet({required this.store, required this.date});
  final CalendarStore store;
  final DateTime date;

  @override
  State<_MealSheet> createState() => _MealSheetState();
}

class _MealSheetState extends State<_MealSheet> {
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
    final present = widget.store.day(widget.date);
    final count = present == null ? null : (present.presentAm < present.presentPm ? present.presentAm : present.presentPm);
    final dayLeave = present?.leaves ?? const <LeaveEntry>[];
    final meAway = dayLeave.any((l) => l.userId == widget.store.me);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text('${widget.date.month}/${widget.date.day}（${widget.date.weekdayName}）供餐', style: theme.textTheme.titleLarge),
        if (count != null) ...[
          const SizedBox(height: Space.sm),
          Text('當天上班 $count 人', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
        ],
        if (meAway) ...[
          const SizedBox(height: Space.sm),
          Text('你這天休假，可能無法供餐', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error)),
        ] else if (dayLeave.isNotEmpty) ...[
          const SizedBox(height: Space.sm),
          Text('當天休假', style: theme.textTheme.bodyMedium?.copyWith(color: context.status.pending.foreground)),
        ],
        const SizedBox(height: Space.lg),
        ItemChooser(
          session: widget.store.session,
          kind: 'snack',
          onChanged: (p) => setState(() {
            _picked = p;
            _error = null;
          }),
        ),
        if (_error != null) ...[const SizedBox(height: Space.md), Text(_error!, style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.error))],
        const SizedBox(height: Space.lg),
        FilledButton(
          onPressed: _busy ? null : _save,
          child: _busy ? const SizedBox.square(dimension: Space.xl, child: CircularProgressIndicator(strokeWidth: 2)) : const Text('登記供餐'),
        ),
      ],
    );
  }
}

Future<void> _cancelMeal(BuildContext context, CalendarStore store, SnackDay snack) async {
  final ok = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: const Icon(Icons.restaurant_outlined),
      title: Text('取消 ${snack.day.month}/${snack.day.day} 的供餐？'),
      content: Text('「${snack.item}」會從供餐列表移除，這天可以讓別人登記。'),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('先不要')),
        FilledButton(style: dangerActionStyle(Theme.of(context).colorScheme), onPressed: () => Navigator.pop(context, true), child: const Text('取消供餐')),
      ],
    ),
  );
  if (ok != true || !context.mounted) return;
  await runWithFeedback(context, () => store.cancelSnack(snack), success: '已取消供餐', describe: describeError);
}
