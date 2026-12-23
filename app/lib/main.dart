import 'package:flutter/material.dart';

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
      title: '辦公室廚房',
      debugShowCheckedModeBanner: false,
      theme: buildTheme(),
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
