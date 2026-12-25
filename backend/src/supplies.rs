//! 耗材缺貨通報：待處理 → 已叫貨 → 已到貨。
//!
//! - 每個品項同時只有一筆未結案通報（資料庫唯一索引保證，重複回報、同時回報都不會建出第二筆）。
//! - 只有採買人（沒有採買人時由管理者）能改狀態；狀態只能依序前進，過期的按鈕會得到明確的錯誤。
//! - 通報以「小助手卡片」出現在群組對話，卡片上的狀態與按鈕即時更新。

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    routing::{get, post},
};
use chrono::{Duration, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::AuthUser,
    chat::{self, Content, MessageView, PushTo},
    error::{AppError, AppResult},
    media,
    push::Notification,
};

#[derive(serde::Deserialize, Default)]
struct ReportQuery {
    #[serde(default)]
    new: bool,
    icon: Option<String>,
}
/// 已到貨的通報在待辦頁保留幾天
const KEEP_DONE_DAYS: i64 = 7;
/// 改完狀態後可以復原的時間
const UNDO_WINDOW: Duration = Duration::minutes(2);

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(list_tasks))
        .route("/api/supplies/{item}/report", post(report).layer(DefaultBodyLimit::max(media::MAX_UPLOAD_BYTES)))
        .route("/api/tasks/{id}/ordered", post(mark_ordered))
        .route("/api/tasks/{id}/arrived", post(mark_arrived))
        .route("/api/tasks/{id}/undo", post(undo))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TaskView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    pub item: String,
    pub no: i64,
    pub icon: String,
    pub reporter_no: String,
    /// pending / ordered / arrived
    pub status: String,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub reporter_id: Uuid,
    pub reporter_name: String,
        pub image_id: Option<crate::db::DbUuid>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    /// 叫貨的人
    pub handler_name: Option<String>,
        pub updated_by: Option<crate::db::DbUuid>,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub created_at: crate::db::DbTime,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub updated_at: crate::db::DbTime,
        pub ordered_at: Option<crate::db::DbTime>,
        pub arrived_at: Option<crate::db::DbTime>,
}

// 下面的 AssertSqlSafe 只組合本檔的常數與欄位名稱，沒有任何使用者輸入。
const SELECT_TASK: &str = "SELECT t.id, t.item, t.no, t.icon, COALESCE(r.employee_no, r.username) AS reporter_no, t.status, t.reporter_id, r.display_name AS reporter_name,
        t.image_id, t.image_width, t.image_height, o.display_name AS handler_name, t.updated_by,
        t.created_at, t.updated_at, t.ordered_at, t.arrived_at
     FROM supply_tasks t JOIN users r ON r.id = t.reporter_id LEFT JOIN users o ON o.id = t.ordered_by";

pub async fn task_view(db: &Db, id: Uuid) -> AppResult<TaskView> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_TASK} WHERE t.id = ?"))).bind(crate::db::id(id)).fetch_optional(db).await?.ok_or(AppError::NotFound)
}

pub async fn open_tasks(db: &Db) -> AppResult<Vec<TaskView>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_TASK} WHERE t.status <> 'arrived' ORDER BY t.created_at"))).fetch_all(db).await?)
}

/// 替訊息補上它所指的通報、冰箱物品（卡片訊息）。
pub async fn attach(db: &Db, messages: &mut [MessageView]) -> AppResult<()> {
    crate::fridge::attach(db, messages).await?;
    for m in messages.iter_mut().filter(|m| m.task_id.is_some()) {
        m.task = Some(task_view(db, (*m.task_id.expect("filtered")).into()).await?);
    }
    Ok(())
}

fn require_handler(user: &AuthUser) -> AppResult<()> {
    if matches!(user.role.as_str(), "buyer" | "admin") { Ok(()) } else { Err(AppError::Forbidden) }
}

fn status_name(status: &str) -> &'static str {
    match status {
        "pending" => "待處理",
        "ordered" => "已叫貨",
        _ => "已到貨",
    }
}

fn publish_task(state: &AppState, task: &TaskView) {
    state.chat.publish(json!({ "type": "task", "task": task }));
}

async fn list_tasks(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let tasks: Vec<TaskView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_TASK} WHERE t.status <> 'arrived' OR t.updated_at > ? ORDER BY t.created_at")))
        .bind(crate::db::ts(Utc::now() - Duration::days(KEEP_DONE_DAYS)))
        .fetch_all(&state.db)
        .await?;
    Ok(Json(json!({ "items": crate::catalog::items(&state.db, "supply").await?, "tasks": tasks })))
}

/// 回報缺貨：請求內容是剩餘量的照片，可以留空（不附照片）。
async fn report(State(state): State<AppState>, user: AuthUser, Path(item): Path<String>, Query(q): Query<ReportQuery>, bytes: Bytes) -> AppResult<Json<TaskView>> {
    let item = crate::catalog::clean_name(&item, crate::catalog::MAX_NAME_CHARS)?;
    let known: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM catalog_items WHERE kind = 'supply' AND name = ?").bind(&item).fetch_optional(&state.db).await?;
    // 選單沒有的品項要明確帶 new=1 才會新增，避免打錯字就多一個選項
    if known.is_none() && !q.new {
        return Err(AppError::BadRequest("不支援這個品項".into()));
    }
    let already = |status: &str| AppError::Conflict(format!("{item}已有通報（{}），不需要重複回報", status_name(status)));
    let open: Option<(String,)> = sqlx::query_as("SELECT status FROM supply_tasks WHERE item = ? AND status <> 'arrived'").bind(&item).fetch_optional(&state.db).await?;
    if let Some((status,)) = open {
        return Err(already(&status));
    }

    let image = if bytes.is_empty() { None } else { Some(media::store(&state.config.media_dir, bytes).await?) };
    let image_id = image.as_ref().map(|i| i.id);
    let icon = match crate::catalog::ensure_and_bump(&state.db, "supply", &item, q.icon.as_deref(), user.user_id).await {
        Ok(i) => i,
        Err(e) => {
            discard(&state, image_id).await;
            return Err(e);
        }
    };
    let id = Uuid::new_v4();
    let now = Utc::now();
    let inserted = sqlx::query(
        "INSERT INTO supply_tasks (id, item, status, reporter_id, image_id, image_width, image_height, created_at, updated_at, no, icon)
         VALUES (?, ?, 'pending', ?, ?, ?, ?, ?, ?, (SELECT n FROM (SELECT COALESCE(MAX(no), 0) + 1 AS n FROM supply_tasks) AS seq), ?)",
    )
    .bind(crate::db::id(id))
    .bind(&item)
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::opt_id(image_id))
    .bind(image.as_ref().map(|i| i.width))
    .bind(image.as_ref().map(|i| i.height))
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .bind(&icon)
    .execute(&state.db)
    .await;
    match inserted {
        Ok(_) => {}
        // 同時有人回報同一品項：資料庫擋下
        Err(e) if e.as_database_error().is_some_and(|d| d.is_unique_violation()) => {
            discard(&state, image_id).await;
            return Err(AppError::Conflict(format!("{item}剛剛已經有人通報了")));
        }
        Err(e) => {
            discard(&state, image_id).await;
            return Err(e.into());
        }
    }

    let task = task_view(&state.db, id).await?;
    let body = format!("{}回報{item}快用完了", task.reporter_name);
    let room = chat::group_room(&state.db).await?;
    let (message, _) = chat::insert_message(&state, room, None, Content::Task { id, body: &body }).await?;
    let note = Notification::new(chat::ASSISTANT_NAME, &format!("{body}，請安排採買"), room);
    chat::spawn_push(state, PushTo::Handlers(Some(user.user_id)), note, message.seq);
    Ok(Json(task))
}

/// 通報沒建成：把剛存的照片刪掉
async fn discard(state: &AppState, image: Option<Uuid>) {
    if let Some(id) = image {
        media::remove(&state.config.media_dir, id).await;
    }
}

#[derive(Clone, Copy)]
enum Step {
    Ordered,
    Arrived,
}

impl Step {
    fn from(self) -> &'static str {
        match self {
            Step::Ordered => "pending",
            Step::Arrived => "ordered",
        }
    }

    fn to(self) -> &'static str {
        match self {
            Step::Ordered => "ordered",
            Step::Arrived => "arrived",
        }
    }
}

async fn advance(state: AppState, user: AuthUser, id: Uuid, step: Step) -> AppResult<Json<TaskView>> {
    require_handler(&user)?;
    let now = Utc::now();
    let (by_col, at_col) = match step {
        Step::Ordered => ("ordered_by", "ordered_at"),
        Step::Arrived => ("arrived_by", "arrived_at"),
    };
    // 單一 UPDATE 同時檢查並改狀態：兩個人同時按只會有一個成功
    let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE supply_tasks SET status = ?, {by_col} = ?, {at_col} = ?, updated_by = ?, updated_at = ? WHERE id = ? AND status = ?"
    )))
    .bind(step.to())
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now))
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now))
    .bind(crate::db::id(id))
    .bind(step.from())
    .execute(&state.db)
    .await?
    .rows_affected();
    let task = task_view(&state.db, id).await?;
    if changed == 0 {
        // 同一個人連按兩次：視為成功，不報錯
        if task.status == step.to() && task.updated_by.map(Uuid::from) == Some(user.user_id) {
            return Ok(Json(task));
        }
        return Err(AppError::Conflict(format!("這筆通報目前是「{}」，已不能這樣更新", status_name(&task.status))));
    }

    publish_task(&state, &task);
    if task.reporter_id != user.user_id {
        let text = match step {
            Step::Ordered => format!("{}已叫貨（{}處理）", task.item, task.handler_name.as_deref().unwrap_or("採買")),
            Step::Arrived => format!("{}已到貨", task.item),
        };
        chat::post_assistant_message(&state, &text, Some(task.reporter_id)).await?;
    }
    Ok(Json(task))
}

async fn mark_ordered(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TaskView>> {
    advance(state, user, id, Step::Ordered).await
}

async fn mark_arrived(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TaskView>> {
    advance(state, user, id, Step::Arrived).await
}

/// 復原上一步：只有剛按的人、兩分鐘內，而且只能退一步。
async fn undo(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TaskView>> {
    require_handler(&user)?;
    let now = Utc::now();
    let before = task_view(&state.db, id).await?;
    let (back, clear_col) = match before.status.as_str() {
        "ordered" => ("pending", "ordered_by = NULL, ordered_at = NULL"),
        "arrived" => ("ordered", "arrived_by = NULL, arrived_at = NULL"),
        _ => return Err(AppError::Conflict("沒有可以復原的步驟".into())),
    };
    let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE supply_tasks SET status = ?, {clear_col}, updated_by = NULL, updated_at = ?
         WHERE id = ? AND status = ? AND updated_by = ? AND updated_at > ?"
    )))
    .bind(back)
    .bind(crate::db::ts(now))
    .bind(crate::db::id(id))
    .bind(&before.status)
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now - UNDO_WINDOW))
    .execute(&state.db)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(AppError::Conflict("已經不能復原了（只有剛按的人能在兩分鐘內復原）".into()));
    }
    let task = task_view(&state.db, id).await?;
    publish_task(&state, &task);
    if task.reporter_id != user.user_id {
        // 前一步已經通知過回報人，要讓他知道更正了
        let text = format!("更正：{}目前是「{}」", task.item, status_name(&task.status));
        chat::post_assistant_message(&state, &text, Some(task.reporter_id)).await?;
    }
    Ok(Json(task))
}
