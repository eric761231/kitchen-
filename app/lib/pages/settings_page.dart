import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../push/push_controller.dart';
import '../theme.dart';
import 'install_sheet.dart';
import 'widgets.dart';

/// 設定：個人資料（名稱、員工編號）、密碼、通知、登出。
class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.session, required this.push});
  final Session session;
  final PushController push;

  static const _roleNames = {'admin': '管理者', 'buyer': '採買', 'member': '同事'};

  static const _pushNotes = {
    PushStatus.checking: '檢查中…',
    PushStatus.unsupported: kIsWeb ? '這個瀏覽器不支援通知' : '這台裝置目前無法開啟通知',
    PushStatus.needsInstall: '先用 Safari「分享」→「加入主畫面」，再從圖示開啟 App',
    PushStatus.blocked: '通知被封鎖了，請到手機設定允許「飽胃站」的通知',
    PushStatus.off: '已關閉',
    PushStatus.on: '已開啟，App 關著也收得到',
  };

  Future<void> _editProfile(BuildContext context) async {
    final saved = await showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (_) => _ProfileSheet(session: session),
    );
    if (saved == true && context.mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已儲存')));
  }

  Future<void> _changePassword(BuildContext context) async {
    final saved = await showModalBottomSheet<bool>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (_) => _PasswordSheet(session: session),
    );
    if (saved == true && context.mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('密碼已更新，其他裝置已登出')));
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([session, push]),
    builder: (context, _) {
      final u = session.user;
      if (u == null) return const SizedBox.shrink();
      final canToggle = push.status == PushStatus.on || push.status == PushStatus.off;
      final theme = Theme.of(context);
      final dk = darkCardTheme(theme);
      final muted = dk.textTheme.bodyMedium?.copyWith(color: dk.colorScheme.onSurfaceVariant);
      return ContentWidth(
        child: ListView(
          padding: const EdgeInsets.all(Space.lg),
          children: [
            // 身分卡
            DarkCard(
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
                          Text(u.displayName, style: dk.textTheme.titleLarge),
                          Text('${u.employeeNo ?? u.username}・帳號 ${u.username}', style: muted),
                        ],
                      ),
                    ),
                    Tooltip(
                      message: _roleNames[u.role] ?? u.role,
                      child: IconBadge(
                        icon: switch (u.role) {
                          'admin' => Icons.admin_panel_settings_outlined,
                          'buyer' => Icons.shopping_cart_outlined,
                          _ => Icons.person_outline,
                        },
                        size: 40,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: Space.lg),
            DarkCard(
              clipBehavior: Clip.antiAlias,
              child: Column(
                children: [
                  Tooltip(
                    message: '顯示名稱',
                    child: ListTile(
                      leading: const Icon(Icons.badge_outlined),
                      title: Text(u.displayName),
                      trailing: const Icon(Icons.edit_outlined),
                      onTap: () => _editProfile(context),
                    ),
                  ),
                  Tooltip(
                    message: '員工編號',
                    child: ListTile(
                      leading: const Icon(Icons.numbers),
                      title: Text(u.employeeNo ?? u.username),
                      trailing: const Icon(Icons.edit_outlined),
                      onTap: () => _editProfile(context),
                    ),
                  ),
                  Tooltip(
                    message: '改密碼',
                    child: ListTile(
                      leading: const Icon(Icons.lock_outline),
                      title: const Text('更改密碼'),
                      trailing: const Icon(Icons.edit_outlined),
                      onTap: () => _changePassword(context),
                    ),
                  ),
                ],
              ),
            ),
            if (showInstallButton) ...[
              const SizedBox(height: Space.lg),
              DarkCard(
                clipBehavior: Clip.antiAlias,
                child: ListTile(
                  leading: const InstallGlyph(),
                  title: const Text('安裝到手機'),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: () => openInstallHelp(context),
                ),
              ),
            ],
            const SizedBox(height: Space.lg),
            DarkCard(
              clipBehavior: Clip.antiAlias,
              child: Tooltip(
                message: '推播通知：${_pushNotes[push.status]!}',
                child: ListTile(
                  leading: Icon(switch (push.status) {
                    PushStatus.on => Icons.notifications_active_outlined,
                    PushStatus.blocked || PushStatus.unsupported => Icons.notifications_off_outlined,
                    _ => Icons.notifications_outlined,
                  }),
                  // 只有需要使用者動手處理的狀態才顯示說明文字
                  title: push.status == PushStatus.needsInstall || push.status == PushStatus.blocked || push.status == PushStatus.unsupported
                      ? Text(_pushNotes[push.status]!, style: muted)
                      : const Text('推播通知'),
                  trailing: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (push.status == PushStatus.on)
                        IconButton(
                          tooltip: '傳送測試通知',
                          onPressed: push.busy ? null : () => runWithFeedback(context, push.test, success: '已送出，幾秒內會出現通知', describe: describeError),
                          icon: const Icon(Icons.send_to_mobile_outlined),
                        ),
                      Switch(
                        value: push.status == PushStatus.on,
                        onChanged: !canToggle || push.busy ? null : (on) => runWithFeedback(context, on ? push.enable : push.disable, describe: describeError),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            const SizedBox(height: Space.xl),
            Center(
              child: FilledButton.tonalIcon(
                style: FilledButton.styleFrom(foregroundColor: theme.colorScheme.error, minimumSize: const Size(0, 48)),
                onPressed: session.logout,
                icon: const Icon(Icons.logout),
                label: const Text('登出'),
              ),
            ),
          ],
        ),
      );
    },
  );
}

Widget _sheet(Widget child) => SafeArea(
  child: SingleChildScrollView(padding: EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.lg), child: child),
);

class _ProfileSheet extends StatefulWidget {
  const _ProfileSheet({required this.session});
  final Session session;

  @override
  State<_ProfileSheet> createState() => _ProfileSheetState();
}

class _ProfileSheetState extends State<_ProfileSheet> {
  late final _name = TextEditingController(text: widget.session.user?.displayName);
  late final _no = TextEditingController(text: widget.session.user?.employeeNo ?? '');
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _name.dispose();
    _no.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    if (_name.text.trim().isEmpty) {
      setState(() => _error = '請輸入顯示名稱');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.session.updateProfile(displayName: _name.text.trim(), employeeNo: _no.text.trim());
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
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
    child: _sheet(
      Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TextField(
            controller: _name,
            autofocus: true,
            maxLength: 50,
            textInputAction: TextInputAction.next,
            decoration: const InputDecoration(labelText: '顯示名稱', prefixIcon: Icon(Icons.badge_outlined), counterText: ''),
          ),
          const SizedBox(height: Space.md),
          TextField(
            controller: _no,
            maxLength: 20,
            onSubmitted: (_) => _save(),
            decoration: const InputDecoration(labelText: '員工編號（可留空）', prefixIcon: Icon(Icons.numbers), counterText: ''),
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.only(top: Space.md),
              child: Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
            ),
          const SizedBox(height: Space.lg),
          FilledButton(
            onPressed: _busy ? null : _save,
            child: _busy ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2)) : const Text('儲存'),
          ),
        ],
      ),
    ),
  );
}

class _PasswordSheet extends StatefulWidget {
  const _PasswordSheet({required this.session});
  final Session session;

  @override
  State<_PasswordSheet> createState() => _PasswordSheetState();
}

class _PasswordSheetState extends State<_PasswordSheet> {
  final _old = TextEditingController();
  final _new = TextEditingController();
  final _again = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    for (final c in [_old, _new, _again]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _save() async {
    if (_new.text.length < 8) {
      setState(() => _error = '新密碼至少 8 個字元');
      return;
    }
    if (_new.text != _again.text) {
      setState(() => _error = '兩次輸入的新密碼不一樣');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.session.changePassword(oldPassword: _old.text, newPassword: _new.text);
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
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
    child: _sheet(
      Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TextField(
            controller: _old,
            obscureText: true,
            autofocus: true,
            textInputAction: TextInputAction.next,
            decoration: const InputDecoration(labelText: '舊密碼', prefixIcon: Icon(Icons.lock_outline)),
          ),
          const SizedBox(height: Space.md),
          TextField(
            controller: _new,
            obscureText: true,
            textInputAction: TextInputAction.next,
            decoration: const InputDecoration(labelText: '新密碼（至少 8 字）', prefixIcon: Icon(Icons.lock_reset)),
          ),
          const SizedBox(height: Space.md),
          TextField(
            controller: _again,
            obscureText: true,
            onSubmitted: (_) => _save(),
            decoration: const InputDecoration(labelText: '再輸入一次新密碼', prefixIcon: Icon(Icons.lock_reset)),
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.only(top: Space.md),
              child: Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
            ),
          const SizedBox(height: Space.lg),
          FilledButton(
            onPressed: _busy ? null : _save,
            child: _busy ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2)) : const Text('更新密碼'),
          ),
        ],
      ),
    ),
  );
}
