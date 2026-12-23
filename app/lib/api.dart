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
  User({required this.id, required this.username, required this.displayName, required this.role, this.employeeNo});
  factory User.fromJson(Map<String, dynamic> j) =>
      User(id: j['id'], username: j['username'], displayName: j['display_name'], role: j['role'], employeeNo: j['employee_no'] as String?);
  final String id;
  final String username;
  final String displayName;
  final String role;

  /// 員工編號；沒設定時紀錄表顯示帳號
  final String? employeeNo;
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

  /// 本機仍有登入憑證，只是連不上伺服器，不需要重新輸入密碼
  bool get offline => ready && !loggedIn && _refresh != null;

  String? get accessToken => _access;

  Uri get wsUri {
    final u = apiUri('/ws');
    return u.replace(scheme: u.scheme == 'https' ? 'wss' : 'ws');
  }

  /// 啟動時用已存的 Refresh Token 恢復登入。
  Future<void> restore() async {
    final prefs = await SharedPreferences.getInstance();
    _refresh = prefs.getString(_kRefresh);
    if (_refresh != null) await _doRefresh();
    ready = true;
    notifyListeners();
  }

  Future<void> login({required String username, required String password, required String deviceName}) =>
      _auth('/api/auth/login', {'username': username, 'password': password, 'device_name': deviceName, 'platform': currentPlatform()});

  /// 修改自己的顯示名稱與員工編號（員工編號留空代表清除）
  Future<void> updateProfile({required String displayName, required String employeeNo}) async {
    final res = await send('POST', '/api/me/profile', body: {'display_name': displayName, 'employee_no': employeeNo}) as Map<String, dynamic>;
    user = User.fromJson(res['user'] as Map<String, dynamic>);
    notifyListeners();
  }

  /// 修改自己的密碼；成功後其他裝置會被登出
  Future<void> changePassword({required String oldPassword, required String newPassword}) =>
      send('POST', '/api/me/password', body: {'old_password': oldPassword, 'new_password': newPassword});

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
      // 另一個分頁可能已經換過 Token；用舊的會被當成外洩而撤銷裝置
      final prefs = await SharedPreferences.getInstance();
      await prefs.reload();
      _refresh = prefs.getString(_kRefresh);
      if (_refresh == null) {
        await _clear();
        return false;
      }
      final res = await http.post(apiUri('/api/auth/refresh'), headers: _baseHeaders, body: jsonEncode({'refresh_token': _refresh}));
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
  Future<dynamic> send(String method, String path, {Object? body}) async =>
      _decode(await _request(method, path, body: body == null ? null : utf8.encode(jsonEncode(body))));

  /// 上傳檔案內容。行動網路較慢，給較長的時間。
  Future<dynamic> upload(String path, Uint8List bytes) async =>
      _decode(await _request('POST', path, body: bytes, contentType: 'application/octet-stream', timeout: const Duration(seconds: 90)));

  /// 下載需登入的檔案。
  Future<Uint8List> download(String path) async {
    final res = await _request('GET', path, timeout: const Duration(seconds: 60));
    if (res.statusCode >= 400) _decode(res);
    return res.bodyBytes;
  }

  Future<http.Response> _request(
    String method,
    String path, {
    List<int>? body,
    String contentType = 'application/json',
    Duration timeout = const Duration(seconds: 20),
  }) async {
    Future<http.Response> go() {
      final req = http.Request(method, apiUri(path));
      req.headers.addAll({..._baseHeaders, 'content-type': contentType});
      if (_access != null) req.headers['authorization'] = 'Bearer $_access';
      if (body != null) req.bodyBytes = body;
      return req.send().then(http.Response.fromStream).timeout(timeout);
    }

    final res = await go();
    // 續期時若只是連不上，保留登入狀態；確定失效時 _doRefresh 已經登出
    if (res.statusCode == 401 && _refresh != null && await _doRefresh()) return go();
    return res;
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
