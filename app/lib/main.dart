import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'api.dart';
import 'pages/home_page.dart';
import 'pages/login_page.dart';
import 'pages/widgets.dart';
import 'theme.dart';

void main() {
  final session = Session()..restore();
  runApp(KitchenApp(session: session));
}

class KitchenApp extends StatelessWidget {
  const KitchenApp({super.key, required this.session});
  final Session session;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: '飽胃站',
      debugShowCheckedModeBanner: false,
      theme: buildTheme(),
      // 日期選擇器等內建元件顯示繁體中文
      locale: const Locale('zh', 'TW'),
      supportedLocales: const [Locale('zh', 'TW')],
      localizationsDelegates: GlobalMaterialLocalizations.delegates,
      builder: (context, child) => TouchCursor(child: child ?? const SizedBox.shrink()),
      home: ListenableBuilder(
        listenable: session,
        builder: (context, _) {
          if (!session.ready) return const Scaffold(body: Center(child: CircularProgressIndicator()));
          if (session.offline) return OfflinePage(onRetry: session.restore);
          return session.loggedIn ? HomePage(session: session) : LoginPage(session: session);
        },
      ),
    );
  }
}
