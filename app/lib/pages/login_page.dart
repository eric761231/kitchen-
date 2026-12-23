import 'package:flutter/material.dart';

import '../api.dart';
import '../theme.dart';

class LoginPage extends StatefulWidget {
  const LoginPage({super.key, required this.session});
  final Session session;

  @override
  State<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends State<LoginPage> {
  final _code = TextEditingController();
  final _username = TextEditingController();
  final _password = TextEditingController();
  final _device = TextEditingController(text: '我的手機');
  bool _firstTime = true;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    for (final c in [_code, _username, _password, _device]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _submit() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      if (_firstTime) {
        await widget.session.redeem(code: _code.text, password: _password.text, deviceName: _device.text);
      } else {
        await widget.session.login(username: _username.text, password: _password.text, deviceName: _device.text);
      }
    } on ApiException catch (e) {
      setState(() => _error = e.message);
    } catch (_) {
      setState(() => _error = '無法連線到伺服器');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(Space.xl),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 400),
              child: AutofillGroup(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text('辦公室廚房', style: Theme.of(context).textTheme.headlineMedium, textAlign: TextAlign.center),
                    const SizedBox(height: Space.xl),
                    SegmentedButton<bool>(
                      segments: const [
                        ButtonSegment(value: true, label: Text('首次啟用')),
                        ButtonSegment(value: false, label: Text('登入')),
                      ],
                      selected: {_firstTime},
                      onSelectionChanged: (s) => setState(() {
                        _firstTime = s.first;
                        _error = null;
                      }),
                    ),
                    const SizedBox(height: Space.lg),
                    if (_firstTime)
                      TextField(
                        controller: _code,
                        textCapitalization: TextCapitalization.characters,
                        decoration: const InputDecoration(labelText: '邀請碼', hintText: 'XXXX-XXXX'),
                      )
                    else
                      TextField(
                        controller: _username,
                        autofillHints: const [AutofillHints.username],
                        decoration: const InputDecoration(labelText: '帳號'),
                      ),
                    const SizedBox(height: Space.md),
                    TextField(
                      controller: _password,
                      obscureText: true,
                      autofillHints: [_firstTime ? AutofillHints.newPassword : AutofillHints.password],
                      decoration: InputDecoration(
                        labelText: _firstTime ? '設定密碼（至少 8 字）' : '密碼',
                                      ),
                      onSubmitted: (_) => _submit(),
                    ),
                    const SizedBox(height: Space.md),
                    TextField(
                      controller: _device,
                      decoration: const InputDecoration(labelText: '裝置名稱', helperText: '方便管理者辨識，例如「小明的 iPhone」'),
                    ),
                    if (_error != null) ...[
                      const SizedBox(height: Space.md),
                      Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
                    ],
                    const SizedBox(height: Space.xl),
                    FilledButton(
                      onPressed: _busy ? null : _submit,
                      child: _busy
                          ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
                          : Text(_firstTime ? '啟用並登入' : '登入'),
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
