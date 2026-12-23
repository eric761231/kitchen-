import 'package:flutter/material.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../push/push_controller.dart';
import '../theme.dart';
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
    PushStatus.blocked: '通知被封鎖了，請到手機設定允許「飽胃站」的通知',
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
          final theme = Theme.of(context);
          return ListView(
            padding: const EdgeInsets.all(Space.lg),
            children: [
              // 身分卡
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(Space.lg),
                  child: Row(
                    children: [
                      PersonAvatar(u.displayName, size: 56),
                      const SizedBox(width: Space.lg),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(u.displayName, style: theme.textTheme.titleLarge),
                            Text('帳號 ${u.username}', style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
                          ],
                        ),
                      ),
                      DecoratedBox(
                        decoration: BoxDecoration(color: theme.colorScheme.secondaryContainer, borderRadius: BorderRadius.circular(Radii.sm)),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
                          child: Text(
                            _roleNames[u.role] ?? u.role,
                            style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSecondaryContainer, fontWeight: FontWeight.w600),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(height: Space.xl),
              const SectionTitle('設定'),
              const SizedBox(height: Space.sm),
              Card(
                clipBehavior: Clip.antiAlias,
                child: Column(
                  children: [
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
                  ],
                ),
              ),
              const SizedBox(height: Space.xl),
              Card(
                clipBehavior: Clip.antiAlias,
                child: ListTile(
                  leading: Icon(Icons.logout, color: theme.colorScheme.error),
                  title: Text('登出這台裝置', style: TextStyle(color: theme.colorScheme.error)),
                  onTap: session.logout,
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}
