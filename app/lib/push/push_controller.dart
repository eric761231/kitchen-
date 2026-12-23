import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../api.dart';
import 'push.dart';

enum PushStatus {
  checking,

  /// 瀏覽器不支援
  unsupported,

  /// iPhone 尚未加入主畫面
  needsInstall,

  /// 使用者封鎖了通知，只能到系統設定重新允許
  blocked,
  off,
  on,
}

/// 這台裝置的推播開關。
class PushController extends ChangeNotifier {
  PushController(this._session);
  final Session _session;

  PushStatus status = PushStatus.checking;
  bool busy = false;
  bool _disposed = false;

  void _set(PushStatus s) {
    status = s;
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  /// 啟動時檢查；已開啟過就把目前的訂閱重新登記（瀏覽器可能換過，或換人登入）。
  Future<void> init() async {
    switch (pushPermission()) {
      case 'needs-install':
        return _set(PushStatus.needsInstall);
      case 'denied':
        return _set(PushStatus.blocked);
      case 'default':
        return _set(PushStatus.off);
      case 'granted':
        try {
          if ((await currentSubscription()).isEmpty) return _set(PushStatus.off);
          await _register();
          _set(PushStatus.on);
        } catch (e) {
          debugPrint('push init failed: $e');
          _set(PushStatus.off);
        }
      default:
        return _set(PushStatus.unsupported);
    }
  }

  Future<void> _register() async {
    final config = await _session.send('GET', '/api/push/config');
    final sub = await subscribePush(config['public_key'] as String);
    await _session.send('PUT', '/api/me/push-subscription', body: {'subscription': jsonDecode(sub)});
  }

  Future<T> _whileBusy<T>(Future<T> Function() action) async {
    busy = true;
    notifyListeners();
    try {
      return await action();
    } finally {
      busy = false;
      if (!_disposed) notifyListeners();
    }
  }

  /// 必須直接從按鈕點擊呼叫。
  Future<void> enable() {
    final permission = requestPushPermission(); // 先詢問再做其他事，否則 iOS 會拒絕
    return _whileBusy(() async {
      switch (await permission) {
        case 'granted':
          await _register();
          _set(PushStatus.on);
        case 'denied':
          _set(PushStatus.blocked);
      }
    });
  }

  Future<void> disable() => _whileBusy(() async {
        await _session.send('PUT', '/api/me/push-subscription', body: {'subscription': null});
        await unsubscribePush();
        _set(PushStatus.off);
      });

  Future<void> test() => _whileBusy(() => _session.send('POST', '/api/me/push-test'));
}
