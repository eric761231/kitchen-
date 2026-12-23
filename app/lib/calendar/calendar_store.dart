import 'package:flutter/foundation.dart';

import '../api.dart';
import '../chat/chat_store.dart';
import '../chat/models.dart';

class LeaveEntry {
  LeaveEntry.fromJson(Map<String, dynamic> j)
    : leaveId = j['leave_id'] as String,
      userId = j['user_id'] as String,
      userName = j['user_name'] as String,
      part = j['part'] as String,
      repeating = j['repeating'] as bool,
      multiDay = j['start_on'] != j['end_on'];

  final String leaveId;
  final String userId;
  final String userName;

  /// full／am／pm
  final String part;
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
      assigneeId = j['assignee_id'] as String,
      assigneeName = j['assignee_name'] as String,
      createdBy = j['created_by'] as String,
      note = j['note'] as String,
      status = j['status'] as String,
      assigneeAway = j['assignee_away'] as bool? ?? false;

  final String id;
  final String assigneeId;
  final String assigneeName;
  final String createdBy;
  final String note;

  /// planned／bought
  final String status;
  final bool assigneeAway;
  bool get bought => status == 'bought';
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
  const Member(this.id, this.name);
  final String id;
  final String name;
}

String monthKey(DateTime m) => '${m.year.toString().padLeft(4, '0')}-${m.month.toString().padLeft(2, '0')}';

/// 月曆資料：一次載入一個月。休假與點心沒有即時推送，操作後與每次開啟都會重新載入。
class CalendarStore extends ChangeNotifier {
  CalendarStore(this._session);
  final Session _session;

  final Map<String, List<CalDay>> _months = {};
  final Map<String, int> _staff = {};
  List<Member> members = [];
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
      error = null;
    } catch (e) {
      error = describeError(e);
    }
    loading = false;
    _changed();
  }

  Future<void> loadMembers() async {
    if (members.isNotEmpty) return;
    try {
      final res = await _session.send('GET', '/api/members') as Map<String, dynamic>;
      members = [for (final m in res['members'] as List<dynamic>) Member((m as Map<String, dynamic>)['id'] as String, m['name'] as String)];
      _changed();
    } catch (_) {
      // 只影響「指定別人」的選單；預設仍是自己
    }
  }

  /// 動作成功後重新載入有關的月份
  Future<T> _then<T>(Future<T> action, Iterable<DateTime> months) async {
    final result = await action;
    for (final m in {for (final d in months) DateTime(d.year, d.month)}) {
      await load(m);
    }
    return result;
  }

  Future<void> createLeave({required DateTime start, DateTime? end, required String part, DateTime? repeatUntil}) => _then(
    _session.send(
      'POST',
      '/api/leaves',
      body: {'start_on': formatDay(start), 'end_on': end == null ? null : formatDay(end), 'part': part, 'repeat_until': repeatUntil == null ? null : formatDay(repeatUntil)},
    ),
    [start, ?end, ?repeatUntil],
  );

  /// [day] 不是 null 時只取消那一天，否則取消整筆
  Future<void> cancelLeave(LeaveEntry l, DateTime viewed, {required bool onlyThisDay}) =>
      _then(_session.send('DELETE', '/api/leaves/${l.leaveId}${onlyThisDay ? '?day=${formatDay(viewed)}' : ''}'), [viewed, DateTime(viewed.year, viewed.month + 1), DateTime(viewed.year, viewed.month - 1)]);

  Future<void> createSnack(DateTime day, {String? assigneeId, String note = ''}) =>
      _then(_session.send('POST', '/api/snacks', body: {'day': formatDay(day), 'assignee_id': assigneeId, 'note': note}), [day]);

  Future<void> snackBought(SnackDay s, DateTime day) => _then(_session.send('POST', '/api/snacks/${s.id}/bought'), [day]);

  Future<void> cancelSnack(SnackDay s, DateTime day) => _then(_session.send('DELETE', '/api/snacks/${s.id}'), [day]);
}
