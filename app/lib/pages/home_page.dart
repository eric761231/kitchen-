import 'dart:async';

import 'package:flutter/material.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../push/push.dart';
import '../push/push_controller.dart';
import 'chat_page.dart';
import 'me_page.dart';
import 'report_page.dart';
import 'todo_page.dart';
import 'widgets.dart';

/// 主畫面：上方分頁切換。未完成的分頁依計畫逐步加入。
class HomePage extends StatefulWidget {
  const HomePage({super.key, required this.session});
  final Session session;

  @override
  State<HomePage> createState() => _HomePageState();
}

class _HomePageState extends State<HomePage> {
  late final _store = ChatStore(widget.session);
  late final _push = PushController(widget.session);
  int _index = 0;

  static const _tabs = [
    (icon: Icons.chat_bubble_outline, label: '聊天', note: ''),
    (icon: Icons.checklist, label: '待辦', note: ''),
    (icon: Icons.add_a_photo_outlined, label: '回報', note: ''),
    (icon: Icons.kitchen_outlined, label: '冰箱', note: '物品登記與到期提醒（W5）'),
    (icon: Icons.person_outline, label: '我的', note: ''),
  ];

  @override
  void initState() {
    super.initState();
    _store.start();
    _store.setReading(true);
    unawaited(_push.init());
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => listenOpenRoom((_) {
        if (mounted) _select(0); // 目前只有一個對話，點通知就到聊天分頁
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

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: Column(
          children: [
            // 分頁放上方，下方留給聊天輸入列
            ListenableBuilder(
              listenable: _store,
              builder: (context, _) {
                final unread = _store.group?.unread ?? 0;
                // 待辦的徽章：只對採買人顯示，數字是需要他處理的通報數
                final todo = _store.isHandler ? _store.openTasks.length : 0;
                final badges = [unread, todo, 0, 0, 0];
                return NavigationBar(
                  selectedIndex: _index,
                  onDestinationSelected: _select,
                  destinations: [
                    for (final (i, t) in _tabs.indexed)
                      NavigationDestination(
                        icon: Badge.count(count: badges[i], isLabelVisible: badges[i] > 0, child: Icon(t.icon)),
                        label: t.label,
                      ),
                  ],
                );
              },
            ),
            Expanded(
              child: IndexedStack(
                index: _index,
                children: [
                  ChatView(store: _store, push: _push),
                  TodoPage(store: _store),
                  ReportPage(store: _store),
                  for (final t in _tabs.sublist(3, _tabs.length - 1)) StateMessage(icon: Icons.construction_outlined, title: '開發中', note: t.note),
                  MePage(session: widget.session, push: _push),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
