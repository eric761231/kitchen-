//! 休假與在班人數。
//!
//! - 一筆休假是一段日期（`start_on`～`end_on`，每天套用同一個時段：全日、上午或下午）；
//!   也可以是「每週重複」：單一天，之後每隔 7 天到 `repeat_until`。
//! - 「取消」有兩種：取消某一天（記在 `leave_skips`），或取消整筆。整筆休假已經開始時，
//!   只砍掉今天以後的部分，已經過去的日子保留紀錄。
//! - 在班人數 = 未停用的帳號數 − 當天請假的人（全日請假上下午都不在；半日只影響那半天）。

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{delete, get, post},
};
use chrono::{Datelike, Days, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::AuthUser,
    error::{AppError, AppResult},
    snacks,
};

/// 一筆休假最長連續天數
const MAX_SPAN_DAYS: u64 = 31;
/// 每週重複最遠排到幾天後
const MAX_REPEAT_DAYS: u64 = 366;
/// 每人同時有效的休假筆數上限
const MAX_ACTIVE_LEAVES: i64 = 100;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/calendar", get(calendar)).route("/api/leaves", post(create)).route("/api/leaves/{id}", delete(cancel))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Full,
    Am,
    Pm,
}

impl Part {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "full" => Some(Part::Full),
            "am" => Some(Part::Am),
            "pm" => Some(Part::Pm),
            _ => None,
        }
    }

    /// 上午不在
    fn away_am(self) -> bool {
        self != Part::Pm
    }

    fn away_pm(self) -> bool {
        self != Part::Am
    }

    /// 兩個時段有重疊（全日與任何時段都重疊）
    fn overlaps(self, other: Part) -> bool {
        self == Part::Full || other == Part::Full || self == other
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LeaveRow {
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub user_id: Uuid,
    pub user_name: String,
    pub role: String,
    #[sqlx(try_from = "crate::db::DbDate")]
    pub start_on: NaiveDate,
    #[sqlx(try_from = "crate::db::DbDate")]
    pub end_on: NaiveDate,
    pub part: String,
        pub repeat_until: Option<crate::db::DbDate>,
}

impl LeaveRow {
    fn part(&self) -> Part {
        Part::parse(&self.part).unwrap_or(Part::Full)
    }

    /// 最後一天（含）
    fn last_day(&self) -> NaiveDate {
        self.repeat_until.map(NaiveDate::from).unwrap_or(self.end_on)
    }
}

/// 這筆休假在 `from`～`to`（含）之間實際發生的日子（已扣掉被取消的單日）。
pub fn occurrences(row: &LeaveRow, skips: &HashSet<NaiveDate>, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let (lo, hi) = (row.start_on.max(from), row.last_day().min(to));
    let mut out = Vec::new();
    if lo > hi {
        return out;
    }
    let mut day = lo;
    let step = if row.repeat_until.is_some() {
        // 對齊到開始日之後每隔 7 天的日子
        let weeks = (lo - row.start_on).num_days().div_euclid(7) + i64::from((lo - row.start_on).num_days().rem_euclid(7) != 0);
        day = row.start_on + Days::new(weeks as u64 * 7);
        7
    } else {
        1
    };
    while day <= hi {
        if !skips.contains(&day) {
            out.push(day);
        }
        day = day + Days::new(step);
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct LeaveDay {
    pub leave_id: Uuid,
    pub user_id: Uuid,
    pub user_name: String,
    /// admin／buyer／member
    pub role: String,
    /// full／am／pm
    pub part: String,
    pub repeating: bool,
    /// 整筆休假的範圍（App 用來判斷取消時要不要問「只取消這天」）
    pub start_on: NaiveDate,
    pub end_on: NaiveDate,
}

/// 當天的在班人數：(上午, 下午)。同一人重複計入也只算一次。
pub fn presence(staff: i64, leaves: &[LeaveDay]) -> (i64, i64) {
    let mut am = HashSet::new();
    let mut pm = HashSet::new();
    for l in leaves {
        let part = Part::parse(&l.part).unwrap_or(Part::Full);
        if part.away_am() {
            am.insert(l.user_id);
        }
        if part.away_pm() {
            pm.insert(l.user_id);
        }
    }
    ((staff - am.len() as i64).max(0), (staff - pm.len() as i64).max(0))
}

pub async fn staff_count(db: &Db) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE disabled_at IS NULL").fetch_one(db).await?;
    Ok(n)
}

async fn load(db: &Db, from: NaiveDate, to: NaiveDate) -> AppResult<(Vec<LeaveRow>, HashMap<Uuid, HashSet<NaiveDate>>)> {
    let rows: Vec<LeaveRow> = sqlx::query_as(
        "SELECT l.id, l.user_id, u.display_name AS user_name, u.role, l.start_on, l.end_on, l.part, l.repeat_until
         FROM leaves l JOIN users u ON u.id = l.user_id
         WHERE l.cancelled_at IS NULL AND u.disabled_at IS NULL AND l.start_on <= ? AND COALESCE(l.repeat_until, l.end_on) >= ?
         ORDER BY l.start_on, u.display_name",
    )
    .bind(crate::db::day(to))
    .bind(crate::db::day(from))
    .fetch_all(db)
    .await?;
    let skipped: Vec<(crate::db::DbUuid, crate::db::DbDate)> = sqlx::query_as("SELECT leave_id, day FROM leave_skips WHERE day BETWEEN ? AND ?").bind(crate::db::day(from)).bind(crate::db::day(to)).fetch_all(db).await?;
    let mut skips: HashMap<Uuid, HashSet<NaiveDate>> = HashMap::new();
    for (id, day) in skipped {
        skips.entry(id.into()).or_default().insert(day.into());
    }
    Ok((rows, skips))
}

/// `from`～`to` 每天有誰休假
pub async fn leaves_by_day(db: &Db, from: NaiveDate, to: NaiveDate) -> AppResult<BTreeMap<NaiveDate, Vec<LeaveDay>>> {
    let (rows, skips) = load(db, from, to).await?;
    let none = HashSet::new();
    let mut days: BTreeMap<NaiveDate, Vec<LeaveDay>> = BTreeMap::new();
    for row in &rows {
        for day in occurrences(row, skips.get(&row.id).unwrap_or(&none), from, to) {
            days.entry(day).or_default().push(LeaveDay {
                leave_id: row.id,
                user_id: row.user_id,
                user_name: row.user_name.clone(),
                role: row.role.clone(),
                part: row.part.clone(),
                repeating: row.repeat_until.is_some(),
                start_on: row.start_on,
                end_on: row.end_on,
            });
        }
    }
    Ok(days)
}

/// 某天的在班人數：(總人數, 上午, 下午)
pub async fn presence_on(db: &Db, day: NaiveDate) -> AppResult<(i64, i64, i64)> {
    let staff = staff_count(db).await?;
    let leaves = leaves_by_day(db, day, day).await?;
    let (am, pm) = presence(staff, leaves.get(&day).map_or(&[][..], Vec::as_slice));
    Ok((staff, am, pm))
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[derive(Deserialize)]
struct MonthQuery {
    /// yyyy-mm；預設本月
    month: Option<String>,
}

fn month_range(month: Option<&str>) -> AppResult<(NaiveDate, NaiveDate)> {
    let first = match month {
        None => today().with_day(1).expect("day 1"),
        Some(m) => NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").map_err(|_| AppError::BadRequest("月份格式應為 yyyy-mm".into()))?,
    };
    if !(2000..=2100).contains(&first.year()) {
        return Err(AppError::BadRequest("月份超出範圍".into()));
    }
    let next = first.checked_add_months(chrono::Months::new(1)).expect("in range");
    Ok((first, next.pred_opt().expect("not min")))
}

/// 一個月的月曆：每天誰休假、在班人數、點心日。
async fn calendar(State(state): State<AppState>, _user: AuthUser, Query(q): Query<MonthQuery>) -> AppResult<Json<Value>> {
    let (first, last) = month_range(q.month.as_deref())?;
    let staff = staff_count(&state.db).await?;
    let mut by_day = leaves_by_day(&state.db, first, last).await?;
    let mut snacks = snacks::in_range(&state.db, first, last).await?;
    let mut days = Vec::new();
    let mut day = first;
    while day <= last {
        let leaves = by_day.remove(&day).unwrap_or_default();
        let (am, pm) = presence(staff, &leaves);
        let snack = snacks.remove(&day).map(|s| {
            let away = leaves.iter().any(|l| l.user_id == s.provider_id);
            json!({ "id": s.id, "day": s.day, "provider_id": s.provider_id, "provider_name": s.provider_name, "item": s.item, "no": s.no, "icon": s.icon, "provider_no": s.provider_no, "provider_away": away })
        });
        days.push(json!({ "date": day, "leaves": leaves, "present_am": am, "present_pm": pm, "snack": snack }));
        day = day.succ_opt().expect("in range");
    }
    let members: Vec<(crate::db::DbUuid, String, String)> =
        sqlx::query_as("SELECT id, display_name, role FROM users WHERE disabled_at IS NULL ORDER BY display_name").fetch_all(&state.db).await?;
    let members: Vec<Value> = members.into_iter().map(|(id, name, role)| json!({ "id": Uuid::from(id), "name": name, "role": role })).collect();
    Ok(Json(json!({ "month": format!("{:04}-{:02}", first.year(), first.month()), "staff": staff, "members": members, "today": today(), "days": days })))
}

#[derive(Deserialize)]
struct CreateReq {
    start_on: NaiveDate,
    end_on: Option<NaiveDate>,
    part: String,
    /// 每週重複到這天（含）；只能搭配單一天的休假
    repeat_until: Option<NaiveDate>,
    /// 管理者替同事登記班表時指定；一般同事只能登記自己的
    user_id: Option<Uuid>,
}

async fn create(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateReq>) -> AppResult<Json<Value>> {
    let today = today();
    let for_user = match req.user_id {
        Some(id) if id != user.user_id => {
            if user.role != "admin" {
                return Err(AppError::Forbidden);
            }
            let exists: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM users WHERE id = ? AND disabled_at IS NULL").bind(crate::db::id(id)).fetch_optional(&state.db).await?;
            exists.ok_or_else(|| AppError::BadRequest("找不到這位同事".into()))?;
            id
        }
        _ => user.user_id,
    };
    let part = Part::parse(&req.part).ok_or_else(|| AppError::BadRequest("時段只能是全天、上午或下午".into()))?;
    let end_on = req.end_on.unwrap_or(req.start_on);
    if req.start_on < today {
        return Err(AppError::BadRequest("不能登記過去的日期".into()));
    }
    if end_on < req.start_on {
        return Err(AppError::BadRequest("結束日不能早於開始日".into()));
    }
    if end_on > req.start_on + Days::new(MAX_SPAN_DAYS - 1) {
        return Err(AppError::BadRequest(format!("一筆休假最多連續 {MAX_SPAN_DAYS} 天")));
    }
    if let Some(until) = req.repeat_until {
        if end_on != req.start_on {
            return Err(AppError::BadRequest("每週重複只能用在單一天的休假".into()));
        }
        if until < req.start_on + Days::new(7) {
            return Err(AppError::BadRequest("重複的結束日至少要在一週以後".into()));
        }
        if until > today + Days::new(MAX_REPEAT_DAYS) {
            return Err(AppError::BadRequest("每週重複最多排到一年內".into()));
        }
    }
    let (active,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM leaves WHERE user_id = ? AND cancelled_at IS NULL AND COALESCE(repeat_until, end_on) >= ?")
        .bind(crate::db::id(for_user))
        .bind(crate::db::day(today))
        .fetch_one(&state.db)
        .await?;
    if active >= MAX_ACTIVE_LEAVES {
        return Err(AppError::Conflict("有效的休假太多了，請先取消不需要的".into()));
    }

    // 自己同一天已經有重疊時段的休假就不能再登記（全日與任何時段重疊；上午加下午可以並存）
    let new = LeaveRow {
        id: Uuid::new_v4(),
        user_id: for_user,
        user_name: String::new(),
        role: String::new(),
        start_on: req.start_on,
        end_on,
        part: req.part.clone(),
        repeat_until: req.repeat_until.map(crate::db::day),
    };
    let last = new.last_day();
    let wanted = occurrences(&new, &HashSet::new(), req.start_on, last);
    let (rows, skips) = load(&state.db, req.start_on, last).await?;
    let none = HashSet::new();
    for existing in rows.iter().filter(|r| r.user_id == for_user) {
        let days: HashSet<NaiveDate> = occurrences(existing, skips.get(&existing.id).unwrap_or(&none), req.start_on, last).into_iter().collect();
        if let Some(day) = wanted.iter().find(|d| days.contains(d) && existing.part().overlaps(part)) {
            return Err(AppError::Conflict(format!("{} 已經有休假了", day.format("%-m/%-d"))));
        }
    }

    sqlx::query("INSERT INTO leaves (id, user_id, start_on, end_on, part, repeat_until, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(crate::db::id(new.id))
        .bind(crate::db::id(for_user))
        .bind(crate::db::day(req.start_on))
        .bind(crate::db::day(end_on))
        .bind(&req.part)
        .bind(crate::db::opt_day(req.repeat_until))
        .bind(crate::db::ts(Utc::now()))
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "id": new.id, "days": wanted.len() })))
}

#[derive(Deserialize)]
struct CancelQuery {
    /// 只取消這一天；不帶就是整筆
    day: Option<NaiveDate>,
}

async fn cancel(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Query(q): Query<CancelQuery>) -> AppResult<Json<Value>> {
    let today = today();
    let row: Option<LeaveRow> = sqlx::query_as(
        "SELECT l.id, l.user_id, u.display_name AS user_name, u.role, l.start_on, l.end_on, l.part, l.repeat_until
         FROM leaves l JOIN users u ON u.id = l.user_id WHERE l.id = ? AND l.cancelled_at IS NULL",
    )
    .bind(crate::db::id(id))
    .fetch_optional(&state.db)
    .await?;
    let row = row.ok_or(AppError::NotFound)?;
    if row.user_id != user.user_id && user.role != "admin" {
        return Err(AppError::Forbidden);
    }
    let skipped: Vec<(crate::db::DbDate,)> = sqlx::query_as("SELECT day FROM leave_skips WHERE leave_id = ?").bind(crate::db::id(id)).fetch_all(&state.db).await?;
    let skips: HashSet<NaiveDate> = skipped.into_iter().map(|(d,)| d.into()).collect();
    let upcoming = occurrences(&row, &skips, today, row.last_day());
    if upcoming.is_empty() {
        return Err(AppError::Conflict("這筆休假已經結束了".into()));
    }

    match q.day {
        Some(day) => {
            if !upcoming.contains(&day) {
                return Err(AppError::BadRequest("這天沒有這筆休假，或已經過去了".into()));
            }
            sqlx::query("INSERT IGNORE INTO leave_skips (leave_id, day) VALUES (?, ?)").bind(crate::db::id(id)).bind(crate::db::day(day)).execute(&state.db).await?;
        }
        None if row.start_on >= today => {
            sqlx::query("UPDATE leaves SET cancelled_at = ?, cancelled_by = ? WHERE id = ?").bind(crate::db::ts(Utc::now())).bind(crate::db::id(user.user_id)).bind(crate::db::id(id)).execute(&state.db).await?;
        }
        None => {
            // 已經開始：只取消今天以後，過去的日子保留
            let yesterday = today.pred_opt().expect("not min");
            if row.repeat_until.is_some() {
                let weeks = (yesterday - row.start_on).num_days().div_euclid(7) as u64;
                sqlx::query("UPDATE leaves SET repeat_until = ? WHERE id = ?").bind(crate::db::day(row.start_on + Days::new(weeks * 7))).bind(crate::db::id(id)).execute(&state.db).await?;
            } else {
                sqlx::query("UPDATE leaves SET end_on = ? WHERE id = ?").bind(crate::db::day(yesterday)).bind(crate::db::id(id)).execute(&state.db).await?;
            }
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, day).unwrap()
    }

    fn row(start: NaiveDate, end: NaiveDate, part: &str, repeat: Option<NaiveDate>) -> LeaveRow {
        LeaveRow {
            id: Uuid::nil(),
            user_id: Uuid::nil(),
            user_name: "x".into(),
            role: "member".into(),
            start_on: start,
            end_on: end,
            part: part.into(),
            repeat_until: repeat.map(crate::db::day),
        }
    }

    #[test]
    fn range_is_clipped_to_the_window() {
        let r = row(d(1, 28), d(2, 3), "full", None);
        assert_eq!(occurrences(&r, &HashSet::new(), d(1, 1), d(1, 31)), vec![d(1, 28), d(1, 29), d(1, 30), d(1, 31)]);
        assert_eq!(occurrences(&r, &HashSet::new(), d(2, 1), d(2, 28)), vec![d(2, 1), d(2, 2), d(2, 3)]);
        assert!(occurrences(&r, &HashSet::new(), d(3, 1), d(3, 31)).is_empty());
    }

    #[test]
    fn weekly_repeat_lands_on_the_same_weekday_across_month_boundaries() {
        // 2027-01-06 是星期三，每週重複到 2/3
        let r = row(d(1, 6), d(1, 6), "pm", Some(d(2, 3)));
        assert_eq!(occurrences(&r, &HashSet::new(), d(1, 1), d(1, 31)), vec![d(1, 6), d(1, 13), d(1, 20), d(1, 27)]);
        // 視窗從重複的中間開始，仍要對齊到星期三
        assert_eq!(occurrences(&r, &HashSet::new(), d(1, 14), d(2, 28)), vec![d(1, 20), d(1, 27), d(2, 3)]);
        // 結束日之後不再出現
        assert!(occurrences(&r, &HashSet::new(), d(2, 4), d(3, 31)).is_empty());
    }

    #[test]
    fn skipped_days_are_removed() {
        let r = row(d(1, 6), d(1, 6), "full", Some(d(1, 27)));
        let skips: HashSet<_> = [d(1, 13)].into();
        assert_eq!(occurrences(&r, &skips, d(1, 1), d(1, 31)), vec![d(1, 6), d(1, 20), d(1, 27)]);
        let range = row(d(1, 4), d(1, 6), "full", None);
        let skips: HashSet<_> = [d(1, 5)].into();
        assert_eq!(occurrences(&range, &skips, d(1, 1), d(1, 31)), vec![d(1, 4), d(1, 6)]);
    }

    fn leave(user: u128, part: &str) -> LeaveDay {
        LeaveDay {
            leave_id: Uuid::nil(),
            user_id: Uuid::from_u128(user),
            user_name: String::new(),
            role: "member".into(),
            part: part.into(),
            repeating: false,
            start_on: NaiveDate::MIN,
            end_on: NaiveDate::MIN,
        }
    }

    #[test]
    fn presence_counts_half_days_per_session() {
        assert_eq!(presence(5, &[]), (5, 5));
        assert_eq!(presence(5, &[leave(1, "full")]), (4, 4));
        assert_eq!(presence(5, &[leave(1, "am")]), (4, 5));
        assert_eq!(presence(5, &[leave(1, "pm")]), (5, 4));
        // 一人上午＋下午各請半天 = 全天不在
        assert_eq!(presence(5, &[leave(1, "am"), leave(1, "pm")]), (4, 4));
        // 不同人
        assert_eq!(presence(5, &[leave(1, "full"), leave(2, "am"), leave(3, "pm")]), (3, 3));
        // 同一人重複計入只算一次；不會變成負數
        assert_eq!(presence(1, &[leave(1, "full"), leave(1, "full"), leave(2, "full")]), (0, 0));
    }

    #[test]
    fn half_days_overlap_rules() {
        assert!(Part::Full.overlaps(Part::Am));
        assert!(Part::Am.overlaps(Part::Am));
        assert!(!Part::Am.overlaps(Part::Pm));
    }
}
