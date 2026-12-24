import 'package:flutter/foundation.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';

class LeaveEntry {
  LeaveEntry.fromJson(Map<String, dynamic> j)
    : leaveId = j['leave_id'] as String,
      userId = j['user_id'] as String,
      userName = j['user_name'] as String,
      role = j['role'] as String? ?? '',
      part = j['part'] as String,
      repeating = j['repeating'] as bool,
      multiDay = j['start_on'] != j['end_on'];

  final String leaveId;
  final String userId;
  final String userName;
  final String role;

  /// full／am／pm
  final String part;

  bool get isAdmin => role == 'admin';
  final bool repeating;

  /// 連續多天的休假
  final bool multiDay;

  String get partLabel => switch (part) {
    'am' => '上午',
    'pm' => '下午',
    _ => '全天',
  };

  /// 取消時要不要問「只取消這天」
  bool get isSeries => repeating || multiDay;
}

class SnackDay {
  SnackDay.fromJson(Map<String, dynamic> j)
    : id = j['id'] as String,
      day = parseDay(j['day'] as String)!,
      providerId = j['provider_id'] as String,
      providerName = j['provider_name'] as String,
      item = j['item'] as String,
      no = j['no'] as int,
      icon = j['icon'] as String,
      providerNo = j['provider_no'] as String,
      providerAway = j['provider_away'] as bool? ?? false;

  final String id;
  final DateTime day;
  final String providerId;
  final String providerName;

  /// 餐點名稱（提供者自己輸入）
  final String item;
  final int no;
  final String icon;

  /// 提供者的員工編號
  final String providerNo;

  /// 提供者那天有休假
  final bool providerAway;
}

/// 點心日建議：某天的在班人數
class SnackSuggestion {
  SnackSuggestion.fromJson(Map<String, dynamic> j)
    : date = parseDay(j['date'] as String)!,
      presentAm = j['present_am'] as int,
      presentPm = j['present_pm'] as int,
      staff = j['staff'] as int;

  final DateTime date;
  final int presentAm;
  final int presentPm;
  final int staff;

  /// 全天都在班的人數（取上午、下午較少的）
  int get present => presentAm < presentPm ? presentAm : presentPm;
}

class CalDay {
  CalDay.fromJson(Map<String, dynamic> j)
    : date = parseDay(j['date'] as String)!,
      leaves = [for (final l in j['leaves'] as List<dynamic>) LeaveEntry.fromJson(l as Map<String, dynamic>)],
      presentAm = j['present_am'] as int,
      presentPm = j['present_pm'] as int,
      snack = j['snack'] == null ? null : SnackDay.fromJson(j['snack'] as Map<String, dynamic>);

  final DateTime date;
  final List<LeaveEntry> leaves;
  final int presentAm;
  final int presentPm;
  final SnackDay? snack;

  /// 「在班 4 人」或「上午 4／下午 3」
  String get presentText => presentAm == presentPm ? '在班 $presentAm 人' : '上午 $presentAm 人、下午 $presentPm 人在班';
}

class Member {
  const Member(this.id, this.name, [this.role = '']);
  final String id;
  final String name;
  final String role;
}

extension DayText on DateTime {
  String get weekdayName => const ['一', '二', '三', '四', '五', '六', '日'][weekday - 1];
  String get md => '$month/$day';
}

String monthKey(DateTime m) => '${m.year.toString().padLeft(4, '0')}-${m.month.toString().padLeft(2, '0')}';

/// 月曆資料：一次載入一個月。休假與點心沒有即時推送，操作後與每次開啟都會重新載入。
class CalendarStore extends ChangeNotifier {
  CalendarStore(this._session);
  final Session _session;

  final Map<String, List<CalDay>> _months = {};
  final Map<String, int> _staff = {};
  List<Member> members = [];
  List<SnackSuggestion> suggestions = [];
  List<SnackDay> scheduled = [];
  bool snacksLoaded = false;
  String? snacksError;
  String? error;
  bool loading = false;
  bool _disposed = false;

  String get me => _session.user?.id ?? '';
  bool get isAdmin => _session.user?.role == 'admin';

  List<CalDay>? month(DateTime m) => _months[monthKey(m)];
  int? staff(DateTime m) => _staff[monthKey(m)];

  CalDay? day(DateTime d) => month(d)?.where((x) => x.date == d).firstOrNull;

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  Future<void> load(DateTime m) async {
    loading = true;
    _changed();
    try {
      final res = await _session.send('GET', '/api/calendar?month=${monthKey(m)}') as Map<String, dynamic>;
      _months[monthKey(m)] = [for (final d in res['days'] as List<dynamic>) CalDay.fromJson(d as Map<String, dynamic>)];
      _staff[monthKey(m)] = res['staff'] as int;
      members = [
        for (final x in res['members'] as List<dynamic>) Member((x as Map<String, dynamic>)['id'] as String, x['name'] as String, x['role'] as String? ?? ''),
      ];
      error = null;
    } catch (e) {
      error = describeError(e);
    }
    loading = false;
    _changed();
  }

  /// 點心日建議（最多人上班的日子）與已安排的點心
  Future<void> loadSnacks() async {
    try {
      final res = await _session.send('GET', '/api/snacks/suggest') as Map<String, dynamic>;
      suggestions = [for (final j in res['suggestions'] as List<dynamic>) SnackSuggestion.fromJson(j as Map<String, dynamic>)];
      scheduled = [for (final j in res['scheduled'] as List<dynamic>) SnackDay.fromJson(j as Map<String, dynamic>)];
      snacksError = null;
      snacksLoaded = true;
    } catch (e) {
      snacksError = describeError(e);
    }
    _changed();
  }

  /// 某天的在班人數（用已載入的月曆；沒載入就是 null）
  SnackSuggestion? presenceOn(DateTime d) {
    final day = this.day(d);
    final staff = this.staff(d);
    return day == null || staff == null
        ? null
        : SnackSuggestion.fromJson({'date': formatDay(d), 'present_am': day.presentAm, 'present_pm': day.presentPm, 'staff': staff});
  }

  /// 動作成功後重新載入有關的月份
  Future<T> _then<T>(Future<T> action, Iterable<DateTime> months) async {
    final result = await action;
    for (final m in {for (final d in months) DateTime(d.year, d.month)}) {
      await load(m);
    }
    return result;
  }

  Future<void> createLeave({required DateTime start, DateTime? end, required String part, DateTime? repeatUntil, String? userId}) => _then(
    _session.send(
      'POST',
      '/api/leaves',
      body: {
        'start_on': formatDay(start),
        'end_on': end == null ? null : formatDay(end),
        'part': part,
        'repeat_until': repeatUntil == null ? null : formatDay(repeatUntil),
        'user_id': userId,
      },
    ),
    [start, ?end, ?repeatUntil],
  );

  /// [day] 不是 null 時只取消那一天，否則取消整筆
  Future<void> cancelLeave(LeaveEntry l, DateTime viewed, {required bool onlyThisDay}) => _then(
    _session.send('DELETE', '/api/leaves/${l.leaveId}${onlyThisDay ? '?day=${formatDay(viewed)}' : ''}'),
    [viewed, DateTime(viewed.year, viewed.month + 1), DateTime(viewed.year, viewed.month - 1)],
  );

  Session get session => _session;

  Future<void> createSnack(DateTime day, String item, {String? icon}) async {
    try {
      await _then(_session.send('POST', '/api/snacks', body: {'day': formatDay(day), 'item': item, 'icon': ?icon}), [day]);
    } finally {
      await loadSnacks(); // 失敗（例如被別人先登記）時也要更新建議
    }
  }

  Future<void> cancelSnack(SnackDay s) async {
    await _then(_session.send('DELETE', '/api/snacks/${s.id}'), [s.day]);
    await loadSnacks();
  }
}
