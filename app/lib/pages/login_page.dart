import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../api.dart';
import '../theme.dart';

class LoginPage extends StatefulWidget {
  const LoginPage({super.key, required this.session});
  final Session session;

  @override
  State<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends State<LoginPage> {
  static const _kUser = 'remembered_username';
  final _username = TextEditingController();
  final _password = TextEditingController();
  bool _remember = true;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    SharedPreferences.getInstance().then((p) {
      final u = p.getString(_kUser);
      if (u != null && mounted) setState(() => _username.text = u);
    });
  }

  @override
  void dispose() {
    for (final c in [_username, _password]) {
      c.dispose();
    }
    super.dispose();
  }

  /// 裝置名稱自動帶入，不再讓使用者填
  String get _device => switch (currentPlatform()) {
    'android' => 'Android 手機',
    'ios' => 'iPhone',
    _ => '網頁',
  };

  Future<void> _submit() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final prefs = await SharedPreferences.getInstance();
      await widget.session.login(username: _username.text.trim(), password: _password.text, deviceName: _device);
      if (_remember) {
        await prefs.setString(_kUser, _username.text.trim());
      } else {
        await prefs.remove(_kUser);
      }
      TextInput.finishAutofillContext(); // 讓瀏覽器／手機詢問是否儲存密碼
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
                    // 品牌區：橘底圓角方塊＋圖示＋站名
                    Builder(
                      builder: (context) {
                        final cs = Theme.of(context).colorScheme;
                        return DecoratedBox(
                          decoration: BoxDecoration(color: cs.primary, borderRadius: BorderRadius.circular(Radii.lg)),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(vertical: Space.xl),
                            child: Column(
                              children: [
                                Container(
                                  padding: const EdgeInsets.all(Space.md),
                                  decoration: BoxDecoration(color: cs.onPrimary.withValues(alpha: 0.18), shape: BoxShape.circle),
                                  child: Icon(Icons.ramen_dining, size: Space.xxl + Space.sm, color: cs.onPrimary),
                                ),
                                const SizedBox(height: Space.md),
                                Text(
                                  '飽胃站',
                                  style: Theme.of(context).textTheme.headlineMedium?.copyWith(color: cs.onPrimary, fontWeight: FontWeight.w700),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                    const SizedBox(height: Space.xl),
                    TextField(
                      controller: _username,
                      autofillHints: const [AutofillHints.username],
                      textInputAction: TextInputAction.next,
                      decoration: const InputDecoration(hintText: '帳號', prefixIcon: Icon(Icons.person_outline)),
                    ),
                    const SizedBox(height: Space.md),
                    TextField(
                      controller: _password,
                      obscureText: true,
                      autofillHints: const [AutofillHints.password],
                      decoration: const InputDecoration(hintText: '密碼', prefixIcon: Icon(Icons.lock_outline)),
                      onSubmitted: (_) => _submit(),
                    ),
                    CheckboxListTile(
                      value: _remember,
                      onChanged: (v) => setState(() => _remember = v ?? false),
                      title: const Text('記住帳號'),
                      controlAffinity: ListTileControlAffinity.leading,
                      contentPadding: EdgeInsets.zero,
                      dense: true,
                    ),
                    if (_error != null) ...[const SizedBox(height: Space.md), Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.error))],
                    const SizedBox(height: Space.lg),
                    Tooltip(
                      message: '登入',
                      child: FilledButton(
                        onPressed: _busy ? null : _submit,
                        child: _busy ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2)) : const Icon(Icons.login),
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
