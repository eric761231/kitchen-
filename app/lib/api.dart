import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;
import 'package:shared_preferences/shared_preferences.dart';

/// 後端位址：預設與網頁同源（正式環境由 Caddy 同時提供 PWA 與 /api）。
/// 開發時可用 `--dart-define=API_BASE=http://localhost:8080` 指定。
const _apiBase = String.fromEnvironment('API_BASE');

/// 每個請求都帶的標頭。`ngrok-skip-browser-warning` 讓 ngrok 免費方案不插入瀏覽器警告頁。
const _baseHeaders = {'content-type': 'application/json', 'ngrok-skip-browser-warning': '1'};

Uri apiUri(String path) => _apiBase.isEmpty ? Uri.base.resolve(path) : Uri.parse('$_apiBase$path');

class ApiException implements Exception {
  ApiException(this.status, this.message);
  final int status;
  final String message;
  @override
  String toString() => message;
}

class User {
  User({required this.id, required this.username, required this.displayName, required this.role});
  factory User.fromJson(Map<String, dynamic> j) =>
      User(id: j['id'], username: j['username'], displayName: j['display_name'], role: j['role']);
  final String id;
  final String username;
  final String displayName;
  final String role;
  bool get isAdmin => role == 'admin';
}

String currentPlatform() {
  switch (defaultTargetPlatform) {
    case TargetPlatform.iOS:
      return 'ios';
    case TargetPlatform.android:
      return 'android';
    default:
      return 'web';
  }
}

/// 管理登入狀態與 API 呼叫。Access Token 過期時自動用 Refresh Token 續期。
class Session extends ChangeNotifier {
  static const _kRefresh = 'refresh_token';

  String? _access;
  String? _refresh;
  User? user;
  bool ready = false;
  Future<bool>? _refreshing;

  bool get loggedIn => user != null;

  /// 啟動時用已存的 Refresh Token 恢復登入。
  Future<void> restore() async {
    final prefs = await SharedPreferences.getInstance();
    _refresh = prefs.getString(_kRefresh);
    if (_refresh != null) await _doRefresh();
    ready = true;
    notifyListeners();
  }

  Future<void> redeem({required String code, required String password, required String deviceName}) =>
      _auth('/api/auth/redeem', {'code': code, 'password': password, 'device_name': deviceName, 'platform': currentPlatform()});

  Future<void> login({required String username, required String password, required String deviceName}) =>
      _auth('/api/auth/login', {'username': username, 'password': password, 'device_name': deviceName, 'platform': currentPlatform()});

  Future<void> logout() async {
    try {
      await send('POST', '/api/auth/logout');
    } catch (_) {
      // 離線也要能登出本機
    }
    await _clear();
  }

  Future<void> _auth(String path, Map<String, dynamic> body) async {
    final res = await http.post(apiUri(path), headers: _baseHeaders, body: jsonEncode(body));
    final data = _decode(res);
    await _store(data);
  }

  Future<void> _store(Map<String, dynamic> data) async {
    _access = data['access_token'];
    _refresh = data['refresh_token'];
    user = User.fromJson(data['user']);
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_kRefresh, _refresh!);
    notifyListeners();
  }

  Future<void> _clear() async {
    _access = null;
    _refresh = null;
    user = null;
    final prefs = await SharedPreferences.getInstance();
    await prefs.remove(_kRefresh);
    notifyListeners();
  }

  /// 同時只跑一個續期請求，避免輪替後的舊 Token 被重複使用而觸發撤銷。
  Future<bool> _doRefresh() => _refreshing ??= () async {
        try {
          final res = await http.post(apiUri('/api/auth/refresh'),
              headers: _baseHeaders, body: jsonEncode({'refresh_token': _refresh}));
          if (res.statusCode == 401) {
            await _clear();
            return false;
          }
          await _store(_decode(res));
          return true;
        } catch (_) {
          return false; // 網路錯誤：保留 Token，之後再試
        } finally {
          _refreshing = null;
        }
      }();

  /// 帶 Token 呼叫 API；401 時續期一次再重試。
  Future<dynamic> send(String method, String path, {Object? body}) async {
    Future<http.Response> go() {
      final req = http.Request(method, apiUri(path));
      req.headers.addAll(_baseHeaders);
      if (_access != null) req.headers['authorization'] = 'Bearer $_access';
      if (body != null) req.body = jsonEncode(body);
      return req.send().then(http.Response.fromStream);
    }

    var res = await go();
    if (res.statusCode == 401 && _refresh != null && await _doRefresh()) {
      res = await go();
    }
    if (res.statusCode == 401) await _clear();
    return _decode(res);
  }

  dynamic _decode(http.Response res) {
    final text = utf8.decode(res.bodyBytes);
    final data = text.isEmpty ? null : jsonDecode(text);
    if (res.statusCode >= 400) {
      final msg = data is Map && data['message'] is String ? data['message'] as String : '連線錯誤（${res.statusCode}）';
      throw ApiException(res.statusCode, msg);
    }
    return data;
  }
}
