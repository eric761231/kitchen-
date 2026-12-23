//! 點心日：某天由某人負責準備點心。
//!
//! - 同一天只能有一個點心日（資料庫唯一索引保證，同時登記也只會成功一個）。
//! - 前一天與當天各提醒負責人一次（當天只有還沒買好時才提醒）；負責人按「買好了」後通知所有人。
//! - 提醒與通知都是小助手在群組的訊息；月曆會標示負責人當天是否整天休假。

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{delete, get, post},
};
use chrono::{DateTime, Days, Local, NaiveDate, Timelike, Utc};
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

const MAX_NOTE_CHARS: usize = 60;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/members", get(members)).route("/api/snacks", post(create)).route("/api/snacks/{id}", delete(cancel)).route("/api/snacks/{id}/bought", post(bought))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SnackView {
    pub id: Uuid,
    pub day: NaiveDate,
    pub assignee_id: Uuid,
    pub assignee_name: String,
    pub note: String,
    /// planned／bought
    pub status: String,
    pub created_by: Uuid,
}

const SELECT_SNACK: &str = "SELECT s.id, s.day, s.assignee_id, u.display_name AS assignee_name, s.note, s.status, s.created_by
     FROM snack_days s JOIN users u ON u.id = s.assignee_id";

async fn view(db: &Db, id: Uuid) -> AppResult<SnackView> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SNACK} WHERE s.id = ?1"))).bind(id).fetch_optional(db).await?.ok_or(AppError::NotFound)
}

/// `from`～`to` 的點心日（不含已取消），以日期為鍵
pub async fn in_range(db: &Db, from: NaiveDate, to: NaiveDate) -> AppResult<HashMap<NaiveDate, SnackView>> {
    let rows: Vec<SnackView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SNACK} WHERE s.status <> 'cancelled' AND s.day BETWEEN ?1 AND ?2")))
        .bind(from)
        .bind(to)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|s| (s.day, s)).collect())
}

/// 同事名單（指定點心負責人用）
async fn members(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, display_name FROM users WHERE disabled_at IS NULL ORDER BY display_name").fetch_all(&state.db).await?;
    Ok(Json(json!({ "members": rows.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
struct CreateReq {
    day: NaiveDate,
    /// 負責人；不帶就是自己
    assignee_id: Option<Uuid>,
    #[serde(default)]
    note: String,
}

async fn create(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateReq>) -> AppResult<Json<SnackView>> {
    let today = leaves::today();
    if req.day < today || req.day > today + Days::new(365) {
        return Err(AppError::BadRequest("點心日要在今天到一年內".into()));
    }
    let note = req.note.trim();
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(AppError::BadRequest(format!("備註最多 {MAX_NOTE_CHARS} 字")));
    }
    let assignee = req.assignee_id.unwrap_or(user.user_id);
    let exists: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM users WHERE id = ?1 AND disabled_at IS NULL").bind(assignee).fetch_optional(&state.db).await?;
    if exists.is_none() {
        return Err(AppError::BadRequest("找不到這位同事".into()));
    }
    let id = Uuid::new_v4();
    let now = Utc::now();
    let inserted: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO snack_days (id, day, assignee_id, note, status, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'planned', ?5, ?6, ?6) ON CONFLICT (day) WHERE status <> 'cancelled' DO NOTHING RETURNING id",
    )
    .bind(id)
    .bind(req.day)
    .bind(assignee)
    .bind(note)
    .bind(user.user_id)
    .bind(now)
    .fetch_optional(&state.db)
    .await?;
    if inserted.is_none() {
        return Err(AppError::Conflict("這天已經有人負責點心了".into()));
    }
    let snack = view(&state.db, id).await?;
    if assignee != user.user_id {
        // 被指派的人要知道
        let text = format!("{}安排你負責 {} 的點心", display_name(&state.db, user.user_id).await?, req.day.format("%-m/%-d"));
        chat::post_assistant_message(&state, &text, Some(assignee)).await?;
    }
    Ok(Json(snack))
}

async fn display_name(db: &Db, id: Uuid) -> AppResult<String> {
    let name: Option<(String,)> = sqlx::query_as("SELECT display_name FROM users WHERE id = ?1").bind(id).fetch_optional(db).await?;
    Ok(name.map(|(n,)| n).unwrap_or_default())
}

/// 買好了：通知所有人。負責人或管理者可按；重複按不會重複通知。
async fn bought(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<SnackView>> {
    let now = Utc::now();
    let changed = sqlx::query("UPDATE snack_days SET status = 'bought', bought_at = ?2, updated_at = ?2 WHERE id = ?1 AND status = 'planned' AND (assignee_id = ?3 OR ?4 = 1)")
        .bind(id)
        .bind(now)
        .bind(user.user_id)
        .bind(user.role == "admin")
        .execute(&state.db)
        .await?
        .rows_affected();
    let snack = view(&state.db, id).await?;
    if changed == 0 {
        return match snack.status.as_str() {
            "bought" if snack.assignee_id == user.user_id || user.role == "admin" => Ok(Json(snack)),
            "bought" => Err(AppError::Forbidden),
            _ if snack.assignee_id != user.user_id => Err(AppError::Forbidden),
            _ => Err(AppError::NotFound), // 已取消
        };
    }
    let what = if snack.note.is_empty() { String::new() } else { format!("：{}", snack.note) };
    let when = if snack.day == leaves::today() { "今天".to_string() } else { snack.day.format("%-m/%-d").to_string() };
    chat::post_assistant_message(&state, &format!("{}買好{when}的點心了{what}", snack.assignee_name), None).await?;
    Ok(Json(snack))
}

/// 取消還沒買的點心日：登記的人、負責人或管理者
async fn cancel(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let changed = sqlx::query(
        "UPDATE snack_days SET status = 'cancelled', updated_at = ?2
         WHERE id = ?1 AND status = 'planned' AND (assignee_id = ?3 OR created_by = ?3 OR ?4 = 1)",
    )
    .bind(id)
    .bind(Utc::now())
    .bind(user.user_id)
    .bind(user.role == "admin")
    .execute(&state.db)
    .await?
    .rows_affected();
    if changed == 0 {
        let snack = view(&state.db, id).await?;
        let allowed = snack.assignee_id == user.user_id || snack.created_by == user.user_id || user.role == "admin";
        return Err(if !allowed { AppError::Forbidden } else if snack.status == "bought" { AppError::Conflict("已經買好了，不能取消".into()) } else { AppError::NotFound });
    }
    Ok(Json(json!({ "ok": true })))
}

/// 前一天、當天提醒負責人（只在 `reminder_hour` 之後；每個階段只提醒一次）。回傳這次發出幾則。
pub async fn sweep(state: &AppState, now: DateTime<Local>) -> AppResult<usize> {
    if now.hour() < state.config.reminder_hour {
        return Ok(0);
    }
    let today = now.date_naive();
    let due: Vec<(Uuid, NaiveDate, Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT s.id, s.day, s.assignee_id, u.display_name, s.notified_stage FROM snack_days s JOIN users u ON u.id = s.assignee_id
         WHERE s.status = 'planned' AND s.day IN (?1, ?2) AND u.disabled_at IS NULL ORDER BY s.day",
    )
    .bind(today)
    .bind(today + Days::new(1))
    .fetch_all(&state.db)
    .await?;

    let mut sent = 0;
    for (id, day, assignee, name, previous) in due {
        let stage = if day == today { "day" } else { "eve" };
        let claimed = sqlx::query("UPDATE snack_days SET notified_stage = ?2 WHERE id = ?1 AND status = 'planned' AND notified_stage IS NOT ?2")
            .bind(id)
            .bind(stage)
            .execute(&state.db)
            .await?
            .rows_affected();
        if claimed == 0 {
            continue;
        }
        let (_, am, pm) = leaves::presence_on(&state.db, day).await?;
        let people = if am == pm { format!("{am} 人") } else { format!("上午 {am} 人、下午 {pm} 人") };
        let body = match stage {
            "eve" => format!("{name}，明天輪到你準備點心（預計在班 {people}）。買好後到月曆按「買好了」"),
            _ => format!("{name}，今天是你的點心日（今天在班 {people}），買好後到月曆按「買好了」"),
        };
        match chat::post_assistant_message(state, &body, Some(assignee)).await {
            Ok(_) => sent += 1,
            Err(e) => {
                // 沒發出去就放回去，下一輪再試
                tracing::error!("snack reminder failed: {e}");
                sqlx::query("UPDATE snack_days SET notified_stage = ?2 WHERE id = ?1 AND notified_stage = ?3").bind(id).bind(previous).bind(stage).execute(&state.db).await?;
            }
        }
    }
    Ok(sent)
}
