import 'dart:async';
import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart';

import '../api.dart';
import '../theme.dart';
import '../chat/chat_store.dart';
import '../push/push.dart';
import '../push/push_controller.dart';
import 'calendar_page.dart';
import 'chat_page.dart';
import 'fridge_page.dart';
import 'settings_page.dart';
import 'widgets.dart';
import 'report_page.dart';
import 'todo_page.dart';

/// 主畫面：聊天是首頁；冰箱、耗材、行程、待辦收在左上角的漢堡選單。
class HomePage extends StatefulWidget {
  const HomePage({super.key, required this.session});
  final Session session;

  @override
  State<HomePage> createState() => _HomePageState();
}

class _Dest {
  const _Dest(this.icon, this.label);
  final IconData icon;
  final String label;
}

class _HomePageState extends State<HomePage> {
  late final _store = ChatStore(widget.session);
  late final _push = PushController(widget.session);
  final _scaffold = GlobalKey<ScaffoldState>();
  int _index = 0;

  // 順序＝IndexedStack 的順序
  static const _dests = [
    _Dest(Icons.chat_bubble_outline, '聊天'),
    _Dest(Icons.kitchen_outlined, '冰箱'),
    _Dest(Icons.inventory_2_outlined, '耗材'),
    _Dest(Icons.calendar_month_outlined, '行程'),
    _Dest(Icons.checklist, '待辦'),
    _Dest(Icons.settings_outlined, '設定'),
  ];

  @override
  void initState() {
    super.initState();
    _store.start();
    _store.setReading(true);
    unawaited(_push.init());
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => listenOpenRoom((_) {
        if (mounted) _select(0); // 目前只有一個對話，點通知就到聊天
      }),
    );
  }

  @override
  void dispose() {
    _store.dispose();
    _push.dispose();
    super.dispose();
  }

  void _select(int index) {
    setState(() => _index = index);
    _store.setReading(index == 0);
  }

  /// 各項目的徽章數字
  List<int> _badges() {
    final todo = _store.isHandler ? _store.openTasks.length : 0; // 只有採買人要處理通報
    return [_store.group?.unread ?? 0, _store.fridgeAttention, 0, 0, todo, 0];
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable: _store,
      builder: (context, _) {
        final badges = _badges();
        // 漢堡上顯示選單內項目（不含聊天本身）的未處理總數
        final menuTotal = [1, 2, 3, 4].fold<int>(0, (a, i) => a + badges[i]);
        return Scaffold(
          key: _scaffold,
          appBar: AppBar(
            flexibleSpace: ClipRect(
              child: BackdropFilter(
                filter: ImageFilter.blur(sigmaX: 16, sigmaY: 16),
                child: ColoredBox(color: kInk.withValues(alpha: 0.9)),
              ),
            ),
            leading: Tooltip(
              message: '選單',
              child: IconButton(
                onPressed: () => _scaffold.currentState?.openDrawer(),
                icon: Badge.count(count: menuTotal, isLabelVisible: menuTotal > 0, child: const Icon(Icons.menu)),
              ),
            ),
            title: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(_dests[_index].icon, size: 22, color: theme.colorScheme.onPrimary),
                const SizedBox(width: 8),
                Text(_dests[_index].label),
              ],
            ),
            actions: [
              if (_index != 0)
                IconButton(
                  tooltip: '回到聊天',
                  onPressed: () => _select(0),
                  icon: Badge.count(count: badges[0], isLabelVisible: badges[0] > 0, child: const Icon(Icons.chat_bubble_outline)),
                ),
              IconButton(
                tooltip: '設定',
                isSelected: _index == 5,
                onPressed: () => _select(5),
                icon: const Icon(Icons.settings_outlined),
                selectedIcon: const Icon(Icons.settings),
              ),
              const SizedBox(width: 4),
            ],
          ),
          drawer: NavigationDrawer(
            selectedIndex: _index >= 1 && _index <= 4 ? _index - 1 : null,
            onDestinationSelected: (i) {
              _scaffold.currentState?.closeDrawer();
              _select(i + 1);
            },
            children: [
              // 品牌區：橘底，顯示站名與目前登入的人
              Builder(
                builder: (context) {
                  final cs = theme.colorScheme;
                  final u = widget.session.user;
                  return Container(
                    color: cs.primary,
                    padding: const EdgeInsets.fromLTRB(Space.xl, Space.xxl + Space.lg, Space.xl, Space.lg),
                    margin: const EdgeInsets.only(bottom: Space.sm),
                    child: Row(
                      children: [
                        const AppLogo(size: Space.xxl + Space.md),
                        const SizedBox(width: Space.md),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text('飽胃站', style: theme.textTheme.titleLarge?.copyWith(color: cs.onPrimary)),
                              if (u != null) Text(u.displayName, style: theme.textTheme.bodyMedium?.copyWith(color: cs.onPrimary.withValues(alpha: 0.85))),
                            ],
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
              for (var i = 1; i <= 4; i++)
                NavigationDrawerDestination(
                  icon: Badge.count(count: badges[i], isLabelVisible: badges[i] > 0, child: Icon(_dests[i].icon)),
                  label: Text(_dests[i].label),
                ),
            ],
          ),
          body: GlassBackdrop(
            child: SafeArea(
              child: Column(
                children: [
                  // 常用入口：聊天／冰箱／耗材隨時可見，冰箱登記與缺貨回報只要點 2 下就能開相機
                  _QuickNav(
                    selected: _index,
                    badges: badges,
                    items: const [(0, Icons.chat_bubble_outline, '聊天'), (1, Icons.kitchen_outlined, '冰箱'), (2, Icons.inventory_2_outlined, '耗材')],
                    onSelect: _select,
                  ),
                  Expanded(
                    child: IndexedStack(
                      index: _index,
                      children: [
                        ChatView(store: _store, push: _push),
                        FridgePage(store: _store),
                        ReportPage(store: _store),
                        CalendarPage(session: widget.session),
                        TodoPage(store: _store),
                        SettingsPage(session: widget.session, push: _push),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

/// 頂部常用入口：圖示＋短文字，目前頁面用深黑實心標示
class _QuickNav extends StatelessWidget {
  const _QuickNav({required this.selected, required this.badges, required this.items, required this.onSelect});
  final int selected;
  final List<int> badges;
  final List<(int, IconData, String)> items;
  final ValueChanged<int> onSelect;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(Space.lg, Space.sm, Space.lg, Space.xs),
      child: Row(
        children: [
          for (var i = 0; i < items.length; i++) ...[
            if (i > 0) const SizedBox(width: Space.sm),
            Expanded(
              child: Builder(
                builder: (context) {
                  final (index, icon, label) = items[i];
                  final on = selected == index;
                  final fg = on ? theme.colorScheme.onPrimary : theme.colorScheme.onSurface;
                  return Semantics(
                    button: true,
                    selected: on,
                    label: label,
                    excludeSemantics: true,
                    child: Material(
                      color: on ? theme.colorScheme.primary : Colors.white.withValues(alpha: 0.55),
                      shape: RoundedRectangleBorder(
                        borderRadius: BorderRadius.circular(Radii.md),
                        side: BorderSide(color: on ? Colors.transparent : Colors.white.withValues(alpha: 0.75)),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: InkWell(
                        onTap: () => onSelect(index),
                        child: SizedBox(
                          height: 44,
                          child: Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              Badge.count(
                                count: badges[index],
                                isLabelVisible: badges[index] > 0,
                                child: Icon(icon, size: 20, color: fg),
                              ),
                              const SizedBox(width: Space.sm),
                              Text(
                                label,
                                style: theme.textTheme.labelLarge?.copyWith(color: fg, fontWeight: FontWeight.w600),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  );
                },
              ),
            ),
          ],
        ],
      ),
    );
  }
}
