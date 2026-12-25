//! 點心日：某天由某位同事提供某樣點心。
//!
//! - 提供者自己輸入「要準備什麼」（餐點名稱），登記後大家都看得到由誰提供。
//! - 系統依班表（誰休假）排出「最多人上班」的日期當建議（`suggest`），讓點心剛好有人吃。
//! - 同一天只能有一個點心日（資料庫唯一索引保證，同時登記也只會成功一個）。
//! - 當天早上小助手在群組公布一次；負責人（提供者）或管理者可取消。

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{delete, get, post},
};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, Timelike, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::AuthUser,
    chat,
    error::{AppError, AppResult},
    leaves,
};

const MAX_ITEM_CHARS: usize = 40;
/// 建議最多看幾天後
const SUGGEST_DAYS: u64 = 60;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/snacks", post(create)).route("/api/snacks/suggest", get(suggest)).route("/api/snacks/{id}", delete(cancel))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SnackView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    #[sqlx(try_from = "crate::db::DbDate")]
    pub day: NaiveDate,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub provider_id: Uuid,
    pub provider_name: String,
    /// 餐點名稱
    pub item: String,
    /// 流水編號
    pub no: i64,
    pub icon: String,
    /// 提供者的員工編號（沒設定就用帳號）
    pub provider_no: String,
}

const SELECT_SNACK: &str = "SELECT s.id, s.day, s.assignee_id AS provider_id, u.display_name AS provider_name, s.note AS item, s.no, s.icon, COALESCE(u.employee_no, u.username) AS provider_no
     FROM snack_days s JOIN users u ON u.id = s.assignee_id";

async fn view(db: &Db, id: Uuid) -> AppResult<SnackView> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SNACK} WHERE s.id = ?"))).bind(crate::db::id(id)).fetch_optional(db).await?.ok_or(AppError::NotFound)
}

/// `from`～`to` 的點心日（不含已取消），以日期為鍵
pub async fn in_range(db: &Db, from: NaiveDate, to: NaiveDate) -> AppResult<HashMap<NaiveDate, SnackView>> {
    let rows: Vec<SnackView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SNACK} WHERE s.status <> 'cancelled' AND s.day BETWEEN ? AND ?")))
        .bind(crate::db::day(from))
        .bind(crate::db::day(to))
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|s| (s.day, s)).collect())
}

#[derive(Deserialize)]
struct CreateReq {
    day: NaiveDate,
    /// 餐點名稱（必填）
    item: String,
    /// 圖示（emoji）；沒給就依名稱或選單決定
    icon: Option<String>,
}

async fn create(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateReq>) -> AppResult<Json<SnackView>> {
    let today = leaves::today();
    if req.day < today || req.day > today + Days::new(365) {
        return Err(AppError::BadRequest("點心日要在今天到一年內".into()));
    }
    let item = req.item.trim();
    if item.is_empty() || item.chars().count() > MAX_ITEM_CHARS {
        return Err(AppError::BadRequest(format!("請輸入要準備的餐點（1～{MAX_ITEM_CHARS} 字）")));
    }
    let taken: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM snack_days WHERE day = ? AND status <> 'cancelled'")
        .bind(crate::db::day(req.day))
        .fetch_optional(&state.db)
        .await?;
    if taken.is_some() {
        return Err(AppError::Conflict("這天已經有人提供點心了".into()));
    }
    let id = Uuid::new_v4();
    let now = Utc::now();
    let icon = crate::catalog::ensure_and_bump(&state.db, "snack", item, req.icon.as_deref(), user.user_id).await?;
    let inserted = sqlx::query(
        "INSERT INTO snack_days (id, day, assignee_id, note, status, created_by, created_at, updated_at, no, icon)
         VALUES (?, ?, ?, ?, 'planned', ?, ?, ?, (SELECT n FROM (SELECT COALESCE(MAX(no), 0) + 1 AS n FROM snack_days) AS seq), ?)",
    )
    .bind(crate::db::id(id))
    .bind(crate::db::day(req.day))
    .bind(crate::db::id(user.user_id))
    .bind(item)
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .bind(&icon)
    .execute(&state.db)
    .await;
    match inserted {
        Ok(_) => {}
        Err(e) if e.as_database_error().is_some_and(|d| d.is_unique_violation()) => {
            return Err(AppError::Conflict("這天已經有人提供點心了".into()));
        }
        Err(e) => return Err(e.into()),
    }
    Ok(Json(view(&state.db, id).await?))
}

/// 取消點心日：提供者本人或管理者
async fn cancel(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let changed = sqlx::query("UPDATE snack_days SET status = 'cancelled', updated_at = ? WHERE id = ? AND status <> 'cancelled' AND (assignee_id = ? OR ? = 1)")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(id))
        .bind(crate::db::id(user.user_id))
        .bind(user.role == "admin")
        .execute(&state.db)
        .await?
        .rows_affected();
    if changed == 0 {
        let snack = view(&state.db, id).await?;
        return Err(if snack.provider_id == user.user_id || user.role == "admin" { AppError::NotFound } else { AppError::Forbidden });
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Suggestion {
    pub date: NaiveDate,
    pub present_am: i64,
    pub present_pm: i64,
    pub staff: i64,
}

/// 依在班人數由多到少排序；人數相同日期近的在前。週末不排；已有點心的日子不列。
pub fn rank(days: &[(NaiveDate, i64, i64)], staff: i64, taken: &dyn Fn(NaiveDate) -> bool) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = days
        .iter()
        .filter(|(d, ..)| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) && !taken(*d))
        .map(|&(date, present_am, present_pm)| Suggestion { date, present_am, present_pm, staff })
        .collect();
    out.sort_by_key(|s| (-(s.present_am + s.present_pm), s.date));
    out
}

/// 點心日建議：未來幾週哪幾天上班的人最多，以及已經安排的點心日
async fn suggest(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let today = leaves::today();
    let last = today + Days::new(SUGGEST_DAYS);
    let staff = leaves::staff_count(&state.db).await?;
    let by_day = leaves::leaves_by_day(&state.db, today, last).await?;
    let taken = in_range(&state.db, today, last).await?;
    // 從明天開始：當天才決定來不及準備
    let days: Vec<(NaiveDate, i64, i64)> = (1..=SUGGEST_DAYS)
        .map(|i| today + Days::new(i))
        .map(|d| {
            let (am, pm) = leaves::presence(staff, by_day.get(&d).map_or(&[][..], Vec::as_slice));
            (d, am, pm)
        })
        .collect();
    let ranked = rank(&days, staff, &|d| taken.contains_key(&d));
    let mut scheduled: Vec<&SnackView> = taken.values().collect();
    scheduled.sort_by_key(|s| s.day);
    Ok(Json(json!({ "staff": staff, "suggestions": ranked.into_iter().take(10).collect::<Vec<_>>(), "scheduled": scheduled })))
}

/// 點心當天早上（`reminder_hour` 之後）在群組公布一次。回傳這次發出幾則。
pub async fn sweep(state: &AppState, now: DateTime<Local>) -> AppResult<usize> {
    if now.hour() < state.config.reminder_hour {
        return Ok(0);
    }
    let today = now.date_naive();
    let due: Vec<(crate::db::DbUuid, String, String)> = sqlx::query_as(
        "SELECT s.id, u.display_name, s.note FROM snack_days s JOIN users u ON u.id = s.assignee_id
         WHERE s.status = 'planned' AND s.day = ? AND s.notified_stage IS NULL",
    )
    .bind(crate::db::day(today))
    .fetch_all(&state.db)
    .await?;
    let mut sent = 0;
    for (id, name, item) in due {
        // 先認領再發：重複執行、同時執行都只會公布一次
        let claimed = sqlx::query("UPDATE snack_days SET notified_stage = 'day' WHERE id = ? AND status = 'planned' AND notified_stage IS NULL").bind(crate::db::id(id.into())).execute(&state.db).await?.rows_affected();
        if claimed == 0 {
            continue;
        }
        let (_, am, pm) = leaves::presence_on(&state.db, today).await?;
        let people = if am == pm { format!("{am} 人") } else { format!("上午 {am} 人、下午 {pm} 人") };
        let body = format!("今天有點心：{item}（{name}提供）。今天在班 {people}");
        match chat::post_assistant_message(state, &body, None).await {
            Ok(_) => sent += 1,
            Err(e) => {
                tracing::error!("snack announcement failed: {e}");
                sqlx::query("UPDATE snack_days SET notified_stage = NULL WHERE id = ?").bind(crate::db::id(id.into())).execute(&state.db).await?;
            }
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, day).unwrap() // 2027-01-04 是星期一
    }

    #[test]
    fn ranks_by_headcount_then_date_and_skips_weekends_and_taken_days() {
        let days = [(d(4), 3, 3), (d(5), 5, 5), (d(6), 5, 4), (d(7), 5, 5), (d(9), 5, 5), (d(10), 5, 5)];
        let ranked = rank(&days, 5, &|day| day == d(7));
        let order: Vec<NaiveDate> = ranked.iter().map(|s| s.date).collect();
        // 1/7 已有點心、1/9（週六）與 1/10（週日）不排；5 號人數最多且最早
        assert_eq!(order, vec![d(5), d(6), d(4)]);
    }
}
