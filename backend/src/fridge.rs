//! 冰箱登記：拍照 → 辨識到期日 → 人工確認 → 到期提醒 → 取走／保留／丟棄。
//!
//! - 拍照後先建立「草稿」（只有本人看得到、不廣播、不提醒）；確認後才算登記。
//! - 沒有到期日的物品進「待確認」（review）：看得到、但不會提醒；已登記的物品不能再清除到期日。
//! - 到期提醒由 `sweep` 發出：每個階段（快到期、已過期）對同一物品只通知一次，改了到期日才重新計算。
//! - 物主可以隨時取走、保留（延長到期日）或丟棄；其他人只能丟棄已過期的物品，丟棄時物主會收到通知。

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    routing::{get, post, put},
};
use chrono::{DateTime, Days, Duration, Local, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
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

const MAX_NAME_CHARS: usize = 30;
/// 每個人同時最多幾張未確認的草稿
const MAX_DRAFTS: i64 = 10;
/// 草稿保留多久（超過就連同照片清掉）
const DRAFT_TTL: Duration = Duration::hours(24);
/// 取走後可以復原的時間
const UNDO_WINDOW: Duration = Duration::minutes(2);

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/fridge", get(list))
        .route("/api/fridge/archive", get(archive))
        .route("/api/fridge/archive/clear", post(clear_all))
        .route("/api/fridge/{id}/clear", post(clear_one))
        .route("/api/fridge/draft", post(create_draft).layer(DefaultBodyLimit::max(media::MAX_UPLOAD_BYTES)))
        .route("/api/fridge/{id}", put(update).delete(cancel))
        .route("/api/fridge/{id}/take", post(take))
        .route("/api/fridge/{id}/keep", post(keep))
        .route("/api/fridge/{id}/discard", post(discard))
        .route("/api/fridge/{id}/undo", post(undo))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FridgeView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub owner_id: Uuid,
    pub owner_name: String,
    pub name: String,
    /// fridge／freezer
    pub zone: String,
    /// draft／review／active／taken／discarded
    pub status: String,
        pub expire_on: Option<crate::db::DbDate>,
    /// 沒附照片時三個欄位都是 None（資料庫裡寬高存 0）
        pub image_id: Option<crate::db::DbUuid>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    #[serde(skip)]
    ocr_json: Option<String>,
    /// 辨識結果（只有草稿與待確認的物品有）：state、date、confident、candidates
    #[sqlx(skip)]
    pub suggestion: Option<Value>,
        pub ended_by: Option<crate::db::DbUuid>,
    pub ended_by_name: Option<String>,
        pub ended_at: Option<crate::db::DbTime>,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub created_at: crate::db::DbTime,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub updated_at: crate::db::DbTime,
}

impl FridgeView {
    fn finish(mut self) -> Self {
        if matches!(self.status.as_str(), "draft" | "review") {
            self.suggestion = self.ocr_json.as_deref().and_then(|s| serde_json::from_str(s).ok());
        }
        self
    }
}

// 下面的 AssertSqlSafe 只組合本檔的常數，沒有任何使用者輸入。
const SELECT_ITEM: &str = "SELECT f.id, f.owner_id, o.display_name AS owner_name, f.name, f.zone, f.status, f.expire_on,
        CASE WHEN f.image_width > 0 THEN f.image_id END AS image_id, NULLIF(f.image_width, 0) AS image_width, NULLIF(f.image_height, 0) AS image_height, f.ocr_json, f.ended_by, e.display_name AS ended_by_name, f.ended_at,
        f.created_at, f.updated_at
     FROM fridge_items f JOIN users o ON o.id = f.owner_id LEFT JOIN users e ON e.id = f.ended_by";

pub async fn item_view(db: &Db, id: Uuid) -> AppResult<FridgeView> {
    let item: Option<FridgeView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_ITEM} WHERE f.id = ?"))).bind(crate::db::id(id)).fetch_optional(db).await?;
    item.map(FridgeView::finish).ok_or(AppError::NotFound)
}

/// 替訊息補上它所指的冰箱物品（到期卡片）。
pub async fn attach(db: &Db, messages: &mut [MessageView]) -> AppResult<()> {
    for m in messages.iter_mut().filter(|m| m.fridge_item_id.is_some()) {
        m.fridge_item = Some(item_view(db, (*m.fridge_item_id.expect("filtered")).into()).await?);
    }
    Ok(())
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn publish(state: &AppState, item: &FridgeView) {
    state.chat.publish(json!({ "type": "fridge", "item": item }));
}

fn is_admin(user: &AuthUser) -> bool {
    user.role == "admin"
}

fn check_date(date: NaiveDate) -> AppResult<()> {
    let today = today();
    if date < today - Days::new(365) || date > today + Days::new(3650) {
        return Err(AppError::BadRequest("到期日看起來不對，請再確認".into()));
    }
    Ok(())
}

async fn display_name(db: &Db, id: Uuid) -> AppResult<String> {
    let name: Option<(String,)> = sqlx::query_as("SELECT display_name FROM users WHERE id = ?").bind(crate::db::id(id)).fetch_optional(db).await?;
    Ok(name.map(|(n,)| n).unwrap_or_default())
}

async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let items: Vec<FridgeView> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_ITEM} WHERE f.status IN ('active', 'review') OR (f.status = 'draft' AND f.owner_id = ?)
         ORDER BY f.expire_on IS NULL, f.expire_on, f.created_at"
    )))
    .bind(crate::db::id(user.user_id))
    .fetch_all(&state.db)
    .await?;
    let items: Vec<FridgeView> = items.into_iter().map(FridgeView::finish).collect();
    Ok(Json(json!({ "items": items, "today": today(), "ocr": state.config.ocr.available() })))
}

/// 歸檔：已經拿走或丟掉的物品，最近處理的在前（最多 200 筆）
async fn archive(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let items: Vec<FridgeView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_ITEM} WHERE f.status IN ('taken', 'discarded') AND f.cleared_at IS NULL ORDER BY f.ended_at DESC, f.updated_at DESC LIMIT 200")))
        .fetch_all(&state.db)
        .await?;
    Ok(Json(json!({ "items": items })))
}

/// 清除歸檔：物品本人、處理的人或管理者可以清；清掉的只是不再出現在歸檔清單
async fn clear_one(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let item = item_view(&state.db, id).await?;
    if !matches!(item.status.as_str(), "taken" | "discarded") {
        return Err(AppError::Conflict("這個物品還在冰箱裡，不能清除".into()));
    }
    if !is_admin(&user) && item.owner_id != user.user_id && item.ended_by.map(Uuid::from) != Some(user.user_id) {
        return Err(AppError::Forbidden);
    }
    sqlx::query("UPDATE fridge_items SET cleared_at = ? WHERE id = ? AND cleared_at IS NULL").bind(crate::db::ts(Utc::now())).bind(crate::db::id(id)).execute(&state.db).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 一次清除歸檔：管理者清全部，其他人清自己的（自己放入或自己處理的）
async fn clear_all(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let done = sqlx::query("UPDATE fridge_items SET cleared_at = ? WHERE status IN ('taken', 'discarded') AND cleared_at IS NULL AND (? = 1 OR owner_id = ? OR ended_by = ?)")
        .bind(crate::db::ts(Utc::now()))
        .bind(i64::from(is_admin(&user)))
        .bind(crate::db::id(user.user_id))
        .bind(crate::db::id(user.user_id))
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "cleared": done.rows_affected() })))
}

#[derive(Deserialize)]
struct DraftQuery {
    zone: Option<String>,
}

fn check_zone(zone: &str) -> AppResult<()> {
    if matches!(zone, "fridge" | "freezer") { Ok(()) } else { Err(AppError::BadRequest("位置只能是冷藏或冷凍".into())) }
}

/// 拍照登記：請求內容是標籤照片。先存成草稿並辨識，等使用者確認名稱與到期日。
async fn create_draft(State(state): State<AppState>, user: AuthUser, Query(q): Query<DraftQuery>, bytes: Bytes) -> AppResult<Json<FridgeView>> {
    let zone = q.zone.unwrap_or_else(|| "fridge".into());
    check_zone(&zone)?;
    let (drafts,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fridge_items WHERE owner_id = ? AND status = 'draft'").bind(crate::db::id(user.user_id)).fetch_one(&state.db).await?;
    if drafts >= MAX_DRAFTS {
        return Err(AppError::Conflict("有太多還沒確認的照片，請先完成或取消其中幾張".into()));
    }
    // 內容是空的代表不附照片
    let (image_id, width, height) = if bytes.is_empty() {
        (Uuid::nil(), 0, 0)
    } else {
        let image = media::store(&state.config.media_dir, bytes).await?;
        (image.id, image.width, image.height)
    };

    let suggestion = match state.config.ocr.read(&media::file(&state.config.media_dir, image_id, false)).await {
        _ if width == 0 || !state.config.ocr.available() => json!({ "state": "off", "date": null, "confident": false, "candidates": [] }),
        None => json!({ "state": "failed", "date": null, "confident": false, "candidates": [] }),
        Some(text) => {
            let mut s = serde_json::to_value(crate::ocr::suggest(&text, today())).map_err(anyhow::Error::from)?;
            s["state"] = json!("ok");
            s
        }
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let inserted = sqlx::query(
        "INSERT INTO fridge_items (id, owner_id, zone, status, image_id, image_width, image_height, ocr_json, created_at, updated_at)
         VALUES (?, ?, ?, 'draft', ?, ?, ?, ?, ?, ?)",
    )
    .bind(crate::db::id(id))
    .bind(crate::db::id(user.user_id))
    .bind(&zone)
    .bind(crate::db::id(image_id))
    .bind(width)
    .bind(height)
    .bind(suggestion.to_string())
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .execute(&state.db)
    .await;
    if let Err(e) = inserted {
        media::remove(&state.config.media_dir, image_id).await;
        return Err(e.into());
    }
    Ok(Json(item_view(&state.db, id).await?))
}

#[derive(Deserialize)]
struct UpdateReq {
    name: String,
    zone: String,
    expire_on: Option<NaiveDate>,
}

/// 確認登記（或修改已登記的物品）：有到期日 → 已登記；沒有 → 待確認，不會提醒。
async fn update(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<UpdateReq>) -> AppResult<Json<FridgeView>> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::BadRequest(format!("請輸入物品名稱（1～{MAX_NAME_CHARS} 字）")));
    }
    check_zone(&req.zone)?;
    if let Some(date) = req.expire_on {
        check_date(date)?;
    }
    let changed = sqlx::query(
        "UPDATE fridge_items
         SET name = ?, zone = ?, expire_on = ?, status = CASE WHEN ? IS NULL THEN 'review' ELSE 'active' END,
             notified_stage = CASE WHEN expire_on <=> ? THEN notified_stage ELSE NULL END, updated_at = ?
         WHERE id = ? AND owner_id = ? AND status IN ('draft', 'review', 'active') AND NOT (status = 'active' AND ? IS NULL)",
    )
    .bind(name)
    .bind(&req.zone)
    .bind(crate::db::opt_day(req.expire_on))
    .bind(crate::db::opt_day(req.expire_on))
    .bind(crate::db::opt_day(req.expire_on))
    .bind(crate::db::ts(Utc::now()))
    .bind(crate::db::id(id))
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::opt_day(req.expire_on))
    .execute(&state.db)
    .await?
    .rows_affected();
    let item = item_view(&state.db, id).await?;
    if changed == 0 {
        return Err(match item {
            i if i.owner_id != user.user_id => AppError::Forbidden,
            i if matches!(i.status.as_str(), "taken" | "discarded") => AppError::Conflict("這個物品已經被拿走或丟掉了".into()),
            _ => AppError::BadRequest("已登記的物品不能清除到期日".into()),
        });
    }
    publish(&state, &item);
    Ok(Json(item))
}

/// 取消還沒確認的草稿（連照片一起刪除）
async fn cancel(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let removed: Option<(crate::db::DbUuid,)> = sqlx::query_as("SELECT image_id FROM fridge_items WHERE id = ? AND owner_id = ? AND status = 'draft'")
        .bind(crate::db::id(id))
        .bind(crate::db::id(user.user_id))
        .fetch_optional(&state.db)
        .await?;
    if removed.is_some() {
        sqlx::query("DELETE FROM fridge_items WHERE id = ? AND owner_id = ? AND status = 'draft'")
            .bind(crate::db::id(id))
            .bind(crate::db::id(user.user_id))
            .execute(&state.db)
            .await?;
    }
    match removed {
        Some((image,)) => {
            media::remove(&state.config.media_dir, image.into()).await;
            Ok(Json(json!({ "ok": true })))
        }
        None => {
            // 已經不是草稿：重複取消視為成功；別人的物品不能取消
            let item = item_view(&state.db, id).await?;
            if item.owner_id != user.user_id { Err(AppError::Forbidden) } else { Err(AppError::Conflict("這個物品已經登記了，請改用「丟掉」".into())) }
        }
    }
}

/// 說明為什麼一次狀態更新沒有生效
async fn why_not(db: &Db, id: Uuid, user: &AuthUser, done: &str) -> AppError {
    match item_view(db, id).await {
        Err(e) => e,
        Ok(item) if item.status == "draft" => AppError::NotFound, // 草稿只有本人知道
        Ok(item) if matches!(item.status.as_str(), "taken" | "discarded") => {
            AppError::Conflict(format!("這個物品已經{}了", if item.status == "taken" { "被拿走" } else { "被丟掉" }))
        }
        Ok(item) if item.owner_id != user.user_id && !is_admin(user) => AppError::Forbidden,
        Ok(_) => AppError::Conflict(done.into()),
    }
}

async fn end_item(state: &AppState, user: &AuthUser, id: Uuid, status: &'static str, owner_only: bool) -> AppResult<(FridgeView, bool)> {
    let now = Utc::now();
    let changed = sqlx::query(
        "UPDATE fridge_items SET status = ?, ended_by = ?, ended_at = ?, updated_at = ?
         WHERE id = ? AND status IN ('review', 'active')
           AND (owner_id = ? OR ? = 1 OR (? = 0 AND status = 'active' AND expire_on < ?))",
    )
    .bind(status)
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .bind(crate::db::id(id))
    .bind(crate::db::id(user.user_id))
    .bind(is_admin(user))
    .bind(owner_only)
    .bind(crate::db::day(today()))
    .execute(&state.db)
    .await?
    .rows_affected();
    if changed == 0 {
        let item = item_view(&state.db, id).await?;
        // 同一個人連按兩次：視為成功
        if item.status == status && item.ended_by.map(Uuid::from) == Some(user.user_id) {
            return Ok((item, false));
        }
        if item.owner_id != user.user_id && !is_admin(user) && matches!(item.status.as_str(), "active" | "review") {
            return Err(AppError::Conflict("只有物主可以處理還沒過期的物品".into()));
        }
        return Err(why_not(&state.db, id, user, "目前不能這樣處理").await);
    }
    let item = item_view(&state.db, id).await?;
    publish(state, &item);
    Ok((item, true))
}

async fn take(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<FridgeView>> {
    // 取走只有物主（或管理者）；`owner_only = true` 關掉「別人處理過期物品」的條件
    Ok(Json(end_item(&state, &user, id, "taken", true).await?.0))
}

async fn discard(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<FridgeView>> {
    let (item, changed) = end_item(&state, &user, id, "discarded", false).await?;
    if changed && item.owner_id != user.user_id {
        // 別人丟掉過期物品：在聊天貼出來，大家都知道東西去哪了
        let actor = display_name(&state.db, user.user_id).await?;
        let text = format!("{actor}把「{}」丟掉了（已過期）", item.name);
        chat::post_assistant_message(&state, &text, None).await?;
    }
    Ok(Json(item))
}

#[derive(Deserialize)]
struct KeepReq {
    until: NaiveDate,
}

/// 保留：延長到期日。提醒會依新的日期重新計算。
async fn keep(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<KeepReq>) -> AppResult<Json<FridgeView>> {
    if req.until < today() {
        return Err(AppError::BadRequest("新的到期日不能是過去的日期".into()));
    }
    check_date(req.until)?;
    let changed = sqlx::query(
        "UPDATE fridge_items SET status = 'active', expire_on = ?, notified_stage = NULL, updated_at = ?
         WHERE id = ? AND status IN ('review', 'active') AND (owner_id = ? OR ? = 1)",
    )
    .bind(crate::db::day(req.until))
    .bind(crate::db::ts(Utc::now()))
    .bind(crate::db::id(id))
    .bind(crate::db::id(user.user_id))
    .bind(is_admin(&user))
    .execute(&state.db)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(why_not(&state.db, id, &user, "目前不能保留這個物品").await);
    }
    let item = item_view(&state.db, id).await?;
    publish(&state, &item);
    Ok(Json(item))
}

/// 復原「取走」：只有剛按的人、兩分鐘內。
async fn undo(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<FridgeView>> {
    let now = Utc::now();
    let changed = sqlx::query(
        "UPDATE fridge_items SET status = CASE WHEN expire_on IS NULL THEN 'review' ELSE 'active' END, ended_by = NULL, ended_at = NULL, updated_at = ?
         WHERE id = ? AND status = 'taken' AND ended_by = ? AND ended_at > ?",
    )
    .bind(crate::db::ts(now))
    .bind(crate::db::id(id))
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::ts(now - UNDO_WINDOW))
    .execute(&state.db)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(AppError::Conflict("已經不能復原了（只有剛按的人能在兩分鐘內復原）".into()));
    }
    let item = item_view(&state.db, id).await?;
    publish(&state, &item);
    Ok(Json(item))
}

// ---------- 到期提醒 ----------

/// 發送到期提醒並清掉過期的草稿，回傳這次發出幾則提醒。
///
/// 每天 `reminder_hour` 點以後才會提醒（半夜不吵人）。每個物品的每個階段只通知一次：
/// 先用一條 UPDATE「認領」該階段，認領成功的才發訊息，所以重複執行、同時執行都不會重複通知。
pub async fn sweep(state: &AppState, now: DateTime<Local>) -> AppResult<usize> {
    purge_drafts(state).await?;
    if now.hour() < state.config.reminder_hour {
        return Ok(0);
    }
    let today = now.date_naive();
    let due: Vec<(crate::db::DbUuid, crate::db::DbUuid, String, crate::db::DbDate, Option<String>)> = sqlx::query_as(
        "SELECT f.id, f.owner_id, f.name, f.expire_on, f.notified_stage FROM fridge_items f
         JOIN users u ON u.id = f.owner_id
         WHERE f.status = 'active' AND f.expire_on <= ? AND u.disabled_at IS NULL ORDER BY f.expire_on",
    )
    .bind(crate::db::day(today + Days::new(1)))
    .fetch_all(&state.db)
    .await?;

    let mut sent = 0;
    for (id, owner, name, expire_on, previous) in due {
        let (id, owner, expire_on) = (Uuid::from(id), Uuid::from(owner), NaiveDate::from(expire_on));
        let days_left = (expire_on - today).num_days();
        let stage = if days_left < 0 { "expired" } else { "soon" };
        let claimed = sqlx::query("UPDATE fridge_items SET notified_stage = ? WHERE id = ? AND status = 'active' AND expire_on <=> ? AND NOT (notified_stage <=> ?)")
            .bind(stage)
            .bind(crate::db::id(id))
            .bind(crate::db::day(expire_on))
            .bind(stage)
            .execute(&state.db)
            .await?
            .rows_affected();
        if claimed == 0 {
            continue;
        }
        let owner_name = display_name(&state.db, owner).await?;
        let when = match days_left {
            0 => "今天到期".to_string(),
            1 => "明天到期".to_string(),
            d if d < 0 => format!("已過期{}天", -d),
            d => format!("{d}天後到期"),
        };
        let body = format!("{owner_name}的「{name}」{when}");
        let posted = async {
            let room = chat::group_room(&state.db).await?;
            let (message, _) = chat::insert_message(state, room, None, Content::Fridge { id, body: &body }).await?;
            let note = Notification::new(chat::ASSISTANT_NAME, &body, room);
            chat::spawn_push(state.clone(), PushTo::EveryoneExcept(None), note, message.seq);
            AppResult::Ok(())
        }
        .await;
        match posted {
            Ok(()) => sent += 1,
            Err(e) => {
                // 沒發出去就放回去，下一輪再試
                tracing::error!("fridge reminder failed: {e}");
                sqlx::query("UPDATE fridge_items SET notified_stage = ? WHERE id = ? AND notified_stage = ?").bind(previous).bind(crate::db::id(id)).bind(stage).execute(&state.db).await?;
            }
        }
    }
    Ok(sent)
}

/// 超過一天沒確認的草稿連同照片一起清掉
async fn purge_drafts(state: &AppState) -> AppResult<()> {
    let old: Vec<(crate::db::DbUuid, crate::db::DbUuid)> = sqlx::query_as("SELECT id, image_id FROM fridge_items WHERE status = 'draft' AND created_at < ?")
        .bind(crate::db::ts(Utc::now() - DRAFT_TTL))
        .fetch_all(&state.db)
        .await?;
    sqlx::query("DELETE FROM fridge_items WHERE status = 'draft' AND created_at < ?")
        .bind(crate::db::ts(Utc::now() - DRAFT_TTL))
        .execute(&state.db)
        .await?;
    for (_, image) in old {
        media::remove(&state.config.media_dir, image.into()).await;
    }
    Ok(())
}
