//! 一般待辦：待處理 → 完成。任何人都能新增、標成完成、改回待辦。
//! 聊天訊息若以 @ 開頭，會自動建成一筆待辦。缺貨通報仍走 supplies。

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, post},
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::AuthUser,
    chat,
    error::{AppError, AppResult},
};

const MAX_BODY_CHARS: usize = 4000;
const KEEP_DONE_DAYS: i64 = 30;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/todos", get(list).post(create_manual))
        .route("/api/todos/{id}/done", post(mark_done))
        .route("/api/todos/{id}/reopen", post(reopen))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TodoView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    pub body: String,
    /// pending（待辦）／done（完成）
    pub status: String,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub created_by: Uuid,
    pub created_by_name: String,
    pub source: String,
    pub done_by_name: Option<String>,
        pub done_at: Option<crate::db::DbTime>,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub created_at: crate::db::DbTime,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub updated_at: crate::db::DbTime,
}

const SELECT: &str = "SELECT t.id, t.body, t.status, t.created_by, u.display_name AS created_by_name, t.source,
        d.display_name AS done_by_name, t.done_at, t.created_at, t.updated_at
     FROM todos t
     JOIN users u ON u.id = t.created_by
     LEFT JOIN users d ON d.id = t.done_by";

async fn view(db: &Db, id: Uuid) -> AppResult<TodoView> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE t.id = ?"))).bind(crate::db::id(id)).fetch_optional(db).await?.ok_or(AppError::NotFound)
}

async fn list(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let since = Utc::now() - Duration::days(KEEP_DONE_DAYS);
    let items: Vec<TodoView> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE t.status = 'pending' OR (t.status = 'done' AND t.done_at >= ?)
         ORDER BY CASE t.status WHEN 'pending' THEN 0 ELSE 1 END, t.created_at DESC"
    )))
    .bind(crate::db::ts(since))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "items": items })))
}

#[derive(Deserialize)]
struct CreateReq {
    body: String,
}

fn clean_body(body: &str) -> AppResult<String> {
    let body = body.trim();
    if body.is_empty() || body.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::BadRequest(format!("待辦內容需為 1～{MAX_BODY_CHARS} 字")));
    }
    Ok(body.to_string())
}

async fn insert(
    db: &Db,
    body: &str,
    created_by: Uuid,
    source: &str,
    source_seq: Option<i64>,
    source_client_id: Option<Uuid>,
) -> AppResult<TodoView> {
    let id = Uuid::new_v4();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO todos (id, body, status, created_by, source, source_seq, source_client_id, created_at, updated_at)
         VALUES (?, ?, 'pending', ?, ?, ?, ?, ?, ?)",
    )
    .bind(crate::db::id(id))
    .bind(body)
    .bind(crate::db::id(created_by))
    .bind(source)
    .bind(source_seq)
    .bind(crate::db::opt_id(source_client_id))
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .execute(db)
    .await?;
    view(db, id).await
}

async fn create_manual(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateReq>) -> AppResult<Json<TodoView>> {
    let body = clean_body(&req.body)?;
    let item = insert(&state.db, &body, user.user_id, "manual", None, None).await?;
    state.chat.publish(json!({ "type": "todo" }));
    Ok(Json(item))
}

async fn mark_done(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TodoView>> {
    let now = Utc::now();
    let updated = sqlx::query("UPDATE todos SET status = 'done', done_by = ?, done_at = ?, updated_at = ? WHERE id = ? AND status = 'pending'")
        .bind(crate::db::id(user.user_id))
        .bind(crate::db::ts(now))
        .bind(crate::db::ts(now))
        .bind(crate::db::id(id))
        .execute(&state.db)
        .await?;
    if updated.rows_affected() == 0 {
        let current = view(&state.db, id).await?;
        if current.status == "done" {
            return Ok(Json(current));
        }
        return Err(AppError::NotFound);
    }
    state.chat.publish(json!({ "type": "todo" }));
    Ok(Json(view(&state.db, id).await?))
}

async fn reopen(State(state): State<AppState>, _user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TodoView>> {
    let now = Utc::now();
    let updated = sqlx::query("UPDATE todos SET status = 'pending', done_by = NULL, done_at = NULL, updated_at = ? WHERE id = ? AND status = 'done'")
        .bind(crate::db::ts(now))
        .bind(crate::db::id(id))
        .execute(&state.db)
        .await?;
    if updated.rows_affected() == 0 {
        let current = view(&state.db, id).await?;
        if current.status == "pending" {
            return Ok(Json(current));
        }
        return Err(AppError::NotFound);
    }
    state.chat.publish(json!({ "type": "todo" }));
    Ok(Json(view(&state.db, id).await?))
}

/// 聊天開頭的 @ 指令。`None` 代表不是指令；`Some(None)` 代表只有指令沒有內容。
pub fn parse_todo(body: &str) -> Option<Option<String>> {
    crate::announcements::parse_prefixed(body, &['@', '＠'])
}

/// 聊天寫入成功後處理 @ 指令：建檔並請小助手回覆。失敗只記 log，不讓聊天送出失敗。
pub async fn handle_chat_command(state: &AppState, user_id: Uuid, seq: i64, client_id: Uuid, body: &str) {
    let Some(parsed) = parse_todo(body) else { return };
    match parsed {
        None => {
            if let Err(e) = chat::post_assistant_message(state, "請在 @ 後面寫待辦事項", None).await {
                tracing::error!("assistant todo hint failed: {e}");
            }
        }
        Some(text) => {
            if let Err(e) = clean_body(&text) {
                tracing::error!("todo body rejected: {e}");
                return;
            }
            match insert(&state.db, &text, user_id, "chat", Some(seq), Some(client_id)).await {
                Ok(_) => {
                    state.chat.publish(json!({ "type": "todo" }));
                    let reply = format!("已記下待辦：{text}");
                    if let Err(e) = chat::post_assistant_message(state, &reply, None).await {
                        tracing::error!("assistant todo reply failed: {e}");
                    }
                }
                Err(e) => tracing::error!("record todo failed: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_todo;

    #[test]
    fn parses_todo_commands() {
        assert_eq!(parse_todo("今天天氣很好"), None);
        assert_eq!(parse_todo("請 @小美 看一下"), None);
        assert_eq!(parse_todo("#提醒大家關燈"), None);
        assert_eq!(parse_todo("@"), Some(None));
        assert_eq!(parse_todo("＠："), Some(None));
        assert_eq!(parse_todo("@明天記得補洗碗精"), Some(Some("明天記得補洗碗精".into())));
        assert_eq!(parse_todo("@ 下班記得關燈"), Some(Some("下班記得關燈".into())));
        assert_eq!(parse_todo("＠：補洗碗精"), Some(Some("補洗碗精".into())));
    }
}
