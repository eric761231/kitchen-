import 'dart:async';
import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart';

import '../api.dart';
import '../theme.dart';
import '../chat/chat_store.dart';
import '../push/push.dart';
import '../push/push_controller.dart';
import 'announce_page.dart';
import 'calendar_page.dart';
import 'chat_page.dart';
import 'fridge_page.dart';
import 'settings_page.dart';
import 'widgets.dart';
import 'stock_page.dart';
import 'todo_page.dart';

/// 主畫面：聊天是首頁；冰箱、耗材、行事曆、待辦、佈達收在左上角的漢堡選單。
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
  int _beforeSettings = 0;

  // 順序＝IndexedStack 的順序
  static const _dests = [
    _Dest(Icons.chat_bubble_outline, '聊天'),
    _Dest(Icons.kitchen_outlined, '冰箱'),
    _Dest(Icons.inventory_2_outlined, '耗材'),
    _Dest(Icons.calendar_month_outlined, '行事曆'),
    _Dest(Icons.checklist, '待辦'),
    _Dest(Icons.campaign_outlined, '佈達'),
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

  void _toggleSettings() {
    if (_index == 6) {
      _select(_beforeSettings);
    } else {
      _beforeSettings = _index;
      _select(6);
    }
  }

  /// 各項目的徽章數字
  List<int> _badges() {
    final supply = _store.isHandler ? _store.openTasks.length : 0; // 只有採買人要處理通報
    final todo = _store.pendingTodoCount + supply;
    return [_store.group?.unread ?? 0, _store.fridgeAttention, _store.lowStockCount, 0, todo, _store.pendingAnnouncementCount, 0];
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable: _store,
      builder: (context, _) {
        final badges = _badges();
        // 漢堡上顯示選單內各頁未處理總數（含聊天未讀）
        final menuTotal = [0, 1, 2, 3, 4, 5].fold<int>(0, (a, i) => a + badges[i]);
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
            title: _index == 0 ? null : Text(_dests[_index].label, maxLines: 1, overflow: TextOverflow.ellipsis),
            actions: [
              if (_index != 0)
                IconButton(
                  tooltip: '回到聊天',
                  onPressed: () => _select(0),
                  icon: Badge.count(count: badges[0], isLabelVisible: badges[0] > 0, child: const Icon(Icons.chat_bubble_outline)),
                ),
              IconButton(
                tooltip: _index == 6 ? '關閉設定' : '設定',
                isSelected: _index == 6,
                onPressed: _toggleSettings,
                icon: const Icon(Icons.settings_outlined),
                selectedIcon: const Icon(Icons.settings),
              ),
              const SizedBox(width: Space.xs),
            ],
          ),
          drawer: Drawer(
            width: kDrawerWidth,
            child: SafeArea(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Padding(
                    padding: const EdgeInsets.fromLTRB(Space.sm, Space.xs, Space.xs, 0),
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: IconButton(tooltip: '收回選單', onPressed: () => _scaffold.currentState?.closeDrawer(), icon: const Icon(Icons.chevron_left)),
                    ),
                  ),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(Space.md, Space.sm, Space.md, Space.md),
                    child: Row(
                      children: [
                        const AppLogo(size: Space.xxl),
                        const SizedBox(width: Space.sm),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text('飽胃站', style: theme.textTheme.titleMedium),
                              if (widget.session.user != null)
                                Text(
                                  widget.session.user!.displayName,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                                ),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                  for (var i = 0; i <= 5; i++)
                    _DrawerItem(
                      icon: _dests[i].icon,
                      label: _dests[i].label,
                      badge: badges[i],
                      selected: _index == i,
                      onTap: () {
                        _scaffold.currentState?.closeDrawer();
                        _select(i);
                      },
                    ),
                ],
              ),
            ),
          ),
          body: GlassBackdrop(
            child: SafeArea(
              child: IndexedStack(
                index: _index,
                children: [
                  ChatView(store: _store, push: _push),
                  FridgePage(store: _store),
                  StockPage(store: _store),
                  CalendarPage(session: widget.session),
                  TodoPage(store: _store),
                  AnnouncePage(store: _store),
                  SettingsPage(session: widget.session, push: _push),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

/// 側邊選單項目：圖示＋文字，選取時整列變亮
class _DrawerItem extends StatelessWidget {
  const _DrawerItem({required this.icon, required this.label, required this.badge, required this.selected, required this.onTap});
  final IconData icon;
  final String label;
  final int badge;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final fg = theme.colorScheme.onSurface;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Space.sm, 0, Space.sm, Space.xs),
      child: Semantics(
        button: true,
        selected: selected,
        label: label,
        excludeSemantics: true,
        child: Material(
          color: selected ? kPanelRaised : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.md),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            child: SizedBox(
              height: kMinTapSize,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: Space.sm),
                child: Row(
                  children: [
                    Badge.count(
                      count: badge,
                      isLabelVisible: badge > 0,
                      child: Icon(icon, color: fg),
                    ),
                    const SizedBox(width: Space.sm),
                    Expanded(
                      child: Text(
                        label,
                        style: theme.textTheme.titleSmall?.copyWith(color: fg, fontWeight: selected ? FontWeight.w700 : FontWeight.w600),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
