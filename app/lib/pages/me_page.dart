import 'package:flutter/material.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../push/push_controller.dart';
import '../theme.dart';
import 'calendar_page.dart';
import 'widgets.dart';

class MePage extends StatelessWidget {
  const MePage({super.key, required this.session, required this.push});
  final Session session;
  final PushController push;

  static const _roleNames = {'admin': '管理者', 'buyer': '採買', 'member': '同事'};

  static const _pushNotes = {
    PushStatus.checking: '檢查中…',
    PushStatus.unsupported: '這個瀏覽器不支援通知',
    PushStatus.needsInstall: '先用 Safari「分享」→「加入主畫面」，再從圖示開啟 App',
    PushStatus.blocked: '通知被封鎖了，請到手機設定允許「廚房」的通知',
    PushStatus.off: '已關閉',
    PushStatus.on: '已開啟，App 關著也收得到',
  };

  @override
  Widget build(BuildContext context) {
    final u = session.user;
    if (u == null) return const SizedBox.shrink();
    return ContentWidth(
      child: ListenableBuilder(
        listenable: push,
        builder: (context, _) {
          final canToggle = push.status == PushStatus.on || push.status == PushStatus.off;
          return ListView(
            children: [
              ListTile(
                leading: const CircleAvatar(child: Icon(Icons.person)),
                title: Text(u.displayName),
                subtitle: Text('${u.username}・${_roleNames[u.role] ?? u.role}'),
              ),
              const SizedBox(height: Space.lg),
              ListTile(
                leading: const Icon(Icons.calendar_month_outlined),
                title: const Text('月曆'),
                subtitle: const Text('休假、在班人數、點心日'),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CalendarPage(session: session))),
              ),
              SwitchListTile(
                secondary: const Icon(Icons.notifications_outlined),
                title: const Text('通知'),
                subtitle: Text(_pushNotes[push.status]!),
                value: push.status == PushStatus.on,
                onChanged: !canToggle || push.busy ? null : (on) => runWithFeedback(context, on ? push.enable : push.disable, describe: describeError),
              ),
              if (push.status == PushStatus.on)
                ListTile(
                  leading: const Icon(Icons.send_to_mobile_outlined),
                  title: const Text('傳送測試通知'),
                  enabled: !push.busy,
                  onTap: () => runWithFeedback(context, push.test, success: '已送出，幾秒內會出現通知', describe: describeError),
                ),
              const SizedBox(height: Space.lg),
              ListTile(leading: const Icon(Icons.logout), title: const Text('登出這台裝置'), onTap: session.logout),
            ],
          );
        },
      ),
    );
  }
}
