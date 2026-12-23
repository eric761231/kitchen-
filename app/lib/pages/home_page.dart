import 'package:flutter/material.dart';

import '../api.dart';
import '../theme.dart';

/// 主畫面：下方分頁切換。各分頁內容依計畫在 W2 之後逐步完成。
class HomePage extends StatefulWidget {
  const HomePage({super.key, required this.session});
  final Session session;

  @override
  State<HomePage> createState() => _HomePageState();
}

class _HomePageState extends State<HomePage> {
  int _index = 0;

  static const _tabs = [
    (icon: Icons.chat_bubble_outline, label: '聊天', note: '群組與小助手私訊（W2）'),
    (icon: Icons.checklist, label: '待辦', note: '未結案的耗材、冰箱、點心事項（W4）'),
    (icon: Icons.add_a_photo_outlined, label: '回報', note: '一鍵缺貨與異常回報（W4）'),
    (icon: Icons.kitchen_outlined, label: '冰箱', note: '物品登記與到期提醒（W5）'),
    (icon: Icons.person_outline, label: '我的', note: ''),
  ];

  @override
  Widget build(BuildContext context) {
    final tab = _tabs[_index];
    return Scaffold(
      appBar: AppBar(title: Text(tab.label)),
      body: _index == _tabs.length - 1 ? _MePage(session: widget.session) : _Placeholder(note: tab.note),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _index,
        onDestinationSelected: (i) => setState(() => _index = i),
        destinations: [for (final t in _tabs) NavigationDestination(icon: Icon(t.icon), label: t.label)],
      ),
    );
  }
}

class _Placeholder extends StatelessWidget {
  const _Placeholder({required this.note});
  final String note;

  @override
  Widget build(BuildContext context) => Center(
        child: Padding(
          padding: const EdgeInsets.all(Space.xl),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Icon(Icons.construction_outlined, size: 40, color: Theme.of(context).colorScheme.onSurfaceVariant),
            const SizedBox(height: Space.md),
            Text('開發中', style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: Space.xs),
            Text(note, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant), textAlign: TextAlign.center),
          ]),
        ),
      );
}

class _MePage extends StatelessWidget {
  const _MePage({required this.session});
  final Session session;

  static const _roleNames = {'admin': '管理者', 'buyer': '採買', 'member': '同事'};

  @override
  Widget build(BuildContext context) {
    final u = session.user!;
    return ListView(
      children: [
        ListTile(
          leading: const CircleAvatar(child: Icon(Icons.person)),
          title: Text(u.displayName),
          subtitle: Text('${u.username}・${_roleNames[u.role] ?? u.role}'),
        ),
        const Divider(),
        ListTile(
          leading: const Icon(Icons.logout),
          title: const Text('登出這台裝置'),
          onTap: () => session.logout(),
        ),
      ],
    );
  }
}
