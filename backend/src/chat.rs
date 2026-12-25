//! 聊天：聊天室、訊息、已讀、WebSocket 即時事件，以及訊息觸發的推播。
//!
//! 送訊息走 HTTP（有明確的成功／失敗，可安全重送）；WebSocket 只由伺服器往下推事件。

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        DefaultBodyLimit, Path, Query, State,
        ws::{CloseFrame, Message as WsMessage, WebSocket, WebSocketUpgrade},
    },
    response::Response,
    routing::{get, post, put},
};
use chrono::Utc;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::broadcast::{self, error::RecvError};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::{self, AuthUser},
    error::{AppError, AppResult},
    media::{self, StoredImage},
    supplies,
    push::{Notification, Subscription},
};

const MAX_BODY_CHARS: usize = 4000;
const PAGE_SIZE: i64 = 50;
pub(crate) const ASSISTANT_NAME: &str = "小助手";
const GROUP_NAME: &str = "飽胃站";
/// App 在前景時每 15 秒回報一次；超過這個時間沒回報就視為不在畫面上，改發推播。
const VISIBLE_TTL: Duration = Duration::from_secs(25);
const PING_EVERY: Duration = Duration::from_secs(25);
const IDLE_LIMIT: Duration = Duration::from_secs(70);
/// WebSocket 關閉碼：驗證失敗或裝置被撤銷
const CLOSE_UNAUTHORIZED: u16 = 4401;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/rooms", get(list_rooms))
        .route("/api/rooms/{id}/messages", get(list_messages).post(send_message))
        .route("/api/rooms/{id}/messages/{seq}/recall", post(recall_message))
        .route("/api/rooms/{id}/images", post(send_image).layer(DefaultBodyLimit::max(media::MAX_UPLOAD_BYTES)))
        .route("/api/images/{id}", get(media::get_image))
        .route("/api/rooms/{id}/read", post(mark_read))
        .route("/api/push/config", get(push_config))
        .route("/api/me/push-subscription", put(set_push_subscription))
        .route("/api/me/push-test", post(push_test))
        .route("/ws", get(ws))
}

// ---------- 即時事件 ----------

#[derive(Debug, Clone)]
enum Event {
    Send(String),
    KickDevice(Uuid),
    KickUser(Uuid),
}

pub struct ChatHub {
    tx: broadcast::Sender<Event>,
    /// 寫入與廣播在同一把鎖內完成，確保 WebSocket 收到的順序等於 seq 順序，用戶端才能安全地補訊息。
    write_lock: tokio::sync::Mutex<()>,
    /// 目前正在畫面上的連線：連線編號 → (裝置, 最後回報時間)
    visible: Mutex<HashMap<Uuid, (Uuid, Instant)>>,
    /// 目前已完成驗證的 WebSocket 連線
    online: Mutex<HashMap<Uuid, OnlineUser>>,
}

#[derive(Clone)]
struct OnlineUser {
    username: String,
    display_name: String,
}

impl Default for ChatHub {
    fn default() -> Self {
        Self {
            tx: broadcast::channel(256).0,
            write_lock: Default::default(),
            visible: Default::default(),
            online: Default::default(),
        }
    }
}

impl ChatHub {
    /// 立即切斷某裝置的連線（登出、撤銷）
    pub fn kick_device(&self, id: Uuid) {
        let _ = self.tx.send(Event::KickDevice(id));
    }

    /// 立即切斷某帳號的所有連線（停用、重發邀請碼）
    pub fn kick_user(&self, id: Uuid) {
        let _ = self.tx.send(Event::KickUser(id));
    }

    pub(crate) fn publish(&self, event: Value) {
        let _ = self.tx.send(Event::Send(event.to_string())); // 沒有人連線時會回錯，可忽略
    }

    fn set_visible(&self, conn: Uuid, device: Uuid, visible: bool) {
        let mut map = self.visible.lock().unwrap();
        if visible {
            map.insert(conn, (device, Instant::now()));
        } else {
            map.remove(&conn);
        }
    }

    fn is_visible(&self, device: Uuid) -> bool {
        self.visible.lock().unwrap().values().any(|(d, at)| *d == device && at.elapsed() < VISIBLE_TTL)
    }

    fn join(&self, conn: Uuid, username: String, display_name: String) {
        self.online.lock().unwrap().insert(conn, OnlineUser { username, display_name });
        self.log_online("用戶連線");
    }

    fn leave(&self, conn: Uuid) {
        let removed = self.online.lock().unwrap().remove(&conn);
        if let Some(user) = removed {
            tracing::info!("用戶離線：{}（{}）", user.display_name, user.username);
        }
        self.log_online("目前連線用戶");
    }

    fn log_online(&self, title: &str) {
        let map = self.online.lock().unwrap();
        if map.is_empty() {
            tracing::info!("{title}：無");
            return;
        }
        let mut names: Vec<String> = map
            .values()
            .map(|u| format!("{}（{}）", u.display_name, u.username))
            .collect();
        names.sort();
        names.dedup();
        tracing::info!("{title}：{}", names.join("、"));
    }
}

// ---------- 聊天室 ----------

/// 全員群組（小助手也在裡面發言）。第一次使用時建立。
pub(crate) async fn group_room(db: &Db) -> AppResult<Uuid> {
    let find = || sqlx::query_as::<_, (crate::db::DbUuid,)>("SELECT id FROM rooms WHERE kind = 'group'");
    if let Some((id,)) = find().fetch_optional(db).await? {
        return Ok(id.into());
    }
    sqlx::query("INSERT IGNORE INTO rooms (id, kind, created_at) VALUES (?, 'group', ?)")
        .bind(crate::db::id(Uuid::new_v4()))
        .bind(crate::db::ts(Utc::now()))
        .execute(db)
        .await?;
    Ok(find().fetch_one(db).await?.0.into())
}

/// 確認聊天室存在。目前唯一的聊天室是全員群組，所有登入者都是成員；日後加自訂群組時在這裡檢查成員資格。
async fn check_room(db: &Db, room_id: Uuid) -> AppResult<()> {
    let found: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM rooms WHERE id = ?").bind(crate::db::id(room_id)).fetch_optional(db).await?;
    found.map(|_| ()).ok_or(AppError::NotFound)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MessageView {
    pub seq: i64,
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub room_id: Uuid,
    /// null 代表小助手
        pub sender_id: Option<crate::db::DbUuid>,
    pub sender_name: String,
        pub client_id: Option<crate::db::DbUuid>,
    /// 照片訊息為空字串
    pub body: String,
        pub image_id: Option<crate::db::DbUuid>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    #[sqlx(try_from = "crate::db::DbTime")]
    pub created_at: crate::db::DbTime,
    /// 缺貨通報卡片所指的通報
        pub task_id: Option<crate::db::DbUuid>,
    #[sqlx(skip)]
    pub task: Option<supplies::TaskView>,
    /// 冰箱到期卡片所指的物品
        pub fridge_item_id: Option<crate::db::DbUuid>,
    #[sqlx(skip)]
    pub fridge_item: Option<crate::fridge::FridgeView>,
    /// 發送者已收回；原文與照片不再回傳
    pub recalled: bool,
}

const MESSAGE_SELECT: &str = "SELECT m.seq, m.room_id, m.sender_id, COALESCE(u.display_name, '小助手') AS sender_name, m.client_id, m.body, m.image_id, m.image_width, m.image_height, m.created_at, m.task_id, m.fridge_item_id, m.recalled_at IS NOT NULL AS recalled
         FROM messages m LEFT JOIN users u ON u.id = m.sender_id";

fn hide_recalled(message: &mut MessageView) {
    if !message.recalled {
        return;
    }
    message.body.clear();
    message.image_id = None;
    message.image_width = None;
    message.image_height = None;
    message.task_id = None;
    message.task = None;
    message.fridge_item_id = None;
    message.fridge_item = None;
}

#[derive(Serialize, sqlx::FromRow)]
struct ReadView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    user_id: Uuid,
    last_read_seq: i64,
}

#[derive(Serialize)]
struct RoomView {
    id: Uuid,
    name: &'static str,
    unread: i64,
    last_message: Option<MessageView>,
    /// 每位成員讀到哪裡（含自己），用來顯示「已讀 N」
    reads: Vec<ReadView>,
}

async fn list_rooms(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<RoomView>>> {
    let room_id = group_room(&state.db).await?;
    let mut last_message: Option<MessageView> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{MESSAGE_SELECT} WHERE m.room_id = ? ORDER BY m.seq DESC LIMIT 1")))
        .bind(crate::db::id(room_id))
        .fetch_optional(&state.db)
        .await?;
    if let Some(message) = last_message.as_mut() {
        hide_recalled(message);
    }
    // 加入之前的舊訊息不算未讀
    let (unread,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM messages m
         WHERE m.room_id = ? AND NOT (m.sender_id <=> ?)
           AND m.seq > COALESCE((SELECT last_read_seq FROM room_reads WHERE room_id = ? AND user_id = ?), 0)
           AND m.created_at >= (SELECT created_at FROM users WHERE id = ?)",
    )
    .bind(crate::db::id(room_id))
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::id(room_id))
    .bind(crate::db::id(user.user_id))
    .bind(crate::db::id(user.user_id))
    .fetch_one(&state.db)
    .await?;
    let reads = sqlx::query_as(
        "SELECT r.user_id, r.last_read_seq FROM room_reads r JOIN users u ON u.id = r.user_id
         WHERE r.room_id = ? AND u.disabled_at IS NULL",
    )
    .bind(crate::db::id(room_id))
    .fetch_all(&state.db)
    .await?;
    // 回傳陣列：日後加自訂群組時不必改 API 格式
    Ok(Json(vec![RoomView { id: room_id, name: GROUP_NAME, unread, last_message, reads }]))
}

// ---------- 訊息 ----------

#[derive(Deserialize)]
struct PageQuery {
    /// 補訊息：取這個 seq 之後的（由舊到新）
    after: Option<i64>,
    /// 往上捲：取這個 seq 之前的
    before: Option<i64>,
}

#[derive(Serialize)]
struct MessagePage {
    /// 一律由舊到新
    messages: Vec<MessageView>,
    has_more: bool,
}

async fn list_messages(State(state): State<AppState>, _user: AuthUser, Path(id): Path<Uuid>, Query(q): Query<PageQuery>) -> AppResult<Json<MessagePage>> {
    check_room(&state.db, id).await?;
    let sql = if q.after.is_some() {
        format!("{MESSAGE_SELECT} WHERE m.room_id = ? AND m.seq > ? ORDER BY m.seq LIMIT ?")
    } else {
        format!("{MESSAGE_SELECT} WHERE m.room_id = ? AND m.seq < ? ORDER BY m.seq DESC LIMIT ?")
    };
    let mut messages: Vec<MessageView> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(crate::db::id(id))
        .bind(q.after.or(q.before).unwrap_or(i64::MAX))
        .bind(PAGE_SIZE + 1)
        .fetch_all(&state.db)
        .await?;
    let has_more = messages.len() as i64 > PAGE_SIZE;
    messages.truncate(PAGE_SIZE as usize);
    supplies::attach(&state.db, &mut messages).await?;
    for message in &mut messages {
        hide_recalled(message);
    }
    if q.after.is_none() {
        messages.reverse();
    }
    Ok(Json(MessagePage { messages, has_more }))
}

#[derive(Deserialize)]
struct SendReq {
    client_id: Uuid,
    body: String,
}

async fn send_message(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<SendReq>) -> AppResult<Json<MessageView>> {
    check_room(&state.db, id).await?;
    let body = req.body.trim();
    if body.is_empty() || body.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::BadRequest(format!("訊息需為 1～{MAX_BODY_CHARS} 字")));
    }
    let (message, created) = insert_message(&state, id, Some((user.user_id, req.client_id)), Content::Text(body)).await?;
    if created {
        notify_others(state.clone(), &message);
        crate::announcements::handle_chat_command(&state, user.user_id, message.seq, req.client_id, body).await;
        crate::todos::handle_chat_command(&state, user.user_id, message.seq, req.client_id, body).await;
    }
    Ok(Json(message))
}

/// 發送者收回自己傳錯的訊息。已收回再送一次仍成功。
async fn recall_message(State(state): State<AppState>, user: AuthUser, Path((id, seq)): Path<(Uuid, i64)>) -> AppResult<Json<MessageView>> {
    check_room(&state.db, id).await?;
    let row: Option<(Option<crate::db::DbUuid>, String, Option<String>)> = sqlx::query_as(
        "SELECT sender_id, body, recalled_at FROM messages WHERE room_id = ? AND seq = ?",
    )
    .bind(crate::db::id(id))
    .bind(seq)
    .fetch_optional(&state.db)
    .await?;
    let Some((sender_id, body, recalled_at)) = row else {
        return Err(AppError::NotFound);
    };
    if sender_id.map(Uuid::from) != Some(user.user_id) {
        return Err(AppError::Forbidden);
    }
    if recalled_at.is_none() {
        let now = Utc::now();
        sqlx::query("UPDATE messages SET recalled_at = ? WHERE room_id = ? AND seq = ? AND recalled_at IS NULL")
            .bind(crate::db::ts(now))
            .bind(crate::db::id(id))
            .bind(seq)
            .execute(&state.db)
            .await?;
        withdraw_command_records(&state, user.user_id, seq, &body).await?;
        state.chat.publish(json!({ "type": "message_recalled", "room_id": id, "seq": seq }));
    }
    let mut message: MessageView = sqlx::query_as(sqlx::AssertSqlSafe(format!("{MESSAGE_SELECT} WHERE m.room_id = ? AND m.seq = ?")))
        .bind(crate::db::id(id))
        .bind(seq)
        .fetch_one(&state.db)
        .await?;
    hide_recalled(&mut message);
    Ok(Json(message))
}

/// 收回由這則聊天指令建立、而且還沒完成的佈達或待辦，並收回小助手對應的回覆。
async fn withdraw_command_records(state: &AppState, user_id: Uuid, seq: i64, body: &str) -> AppResult<()> {
    let announce = crate::announcements::parse_announce(body);
    let todo = crate::todos::parse_todo(body);
    if announce.is_none() && todo.is_none() {
        return Ok(());
    }
    sqlx::query("DELETE FROM announcements WHERE source_seq = ? AND created_by = ? AND status = 'pending'")
        .bind(seq)
        .bind(crate::db::id(user_id))
        .execute(&state.db)
        .await?;
    sqlx::query("DELETE FROM todos WHERE source_seq = ? AND created_by = ? AND status = 'pending'")
        .bind(seq)
        .bind(crate::db::id(user_id))
        .execute(&state.db)
        .await?;
    state.chat.publish(json!({ "type": "announcement" }));
    state.chat.publish(json!({ "type": "todo" }));

    let reply = match (announce, todo) {
        (Some(Some(text)), _) => Some(format!("已記下待佈達：{text}")),
        (Some(None), _) => Some("請在 # 後面寫要佈達的事項".into()),
        (_, Some(Some(text))) => Some(format!("已記下待辦：{text}")),
        (_, Some(None)) => Some("請在 @ 後面寫待辦事項".into()),
        _ => None,
    };
    let Some(reply) = reply else { return Ok(()) };
    let found: Option<(i64, crate::db::DbUuid)> = sqlx::query_as(
        "SELECT seq, room_id FROM messages
         WHERE sender_id IS NULL AND body = ? AND seq > ? AND recalled_at IS NULL
         ORDER BY seq LIMIT 1",
    )
    .bind(&reply)
    .bind(seq)
    .fetch_optional(&state.db)
    .await?;
    if let Some((reply_seq, room_id)) = found {
        sqlx::query("UPDATE messages SET recalled_at = ? WHERE seq = ? AND recalled_at IS NULL")
            .bind(crate::db::ts(Utc::now()))
            .bind(reply_seq)
            .execute(&state.db)
            .await?;
        state.chat.publish(json!({ "type": "message_recalled", "room_id": Uuid::from(room_id), "seq": reply_seq }));
    }
    Ok(())
}

fn notify_others(state: AppState, message: &MessageView) {
    let text = if message.image_id.is_some() { "傳了一張照片" } else { &message.body };
    let note = Notification::new(GROUP_NAME, &format!("{}：{text}", message.sender_name), message.room_id);
    spawn_push(state, PushTo::EveryoneExcept(message.sender_id.map(Uuid::from)), note, message.seq);
}

#[derive(Deserialize)]
struct SendImageQuery {
    client_id: Uuid,
}

/// 傳送照片：請求內容就是圖片檔本身。
async fn send_image(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Query(q): Query<SendImageQuery>, bytes: Bytes) -> AppResult<Json<MessageView>> {
    check_room(&state.db, id).await?;
    let image = media::store(&state.config.media_dir, bytes).await?;
    let result = insert_message(&state, id, Some((user.user_id, q.client_id)), Content::Image(image)).await;
    if !matches!(result, Ok((_, true))) {
        media::remove(&state.config.media_dir, image.id).await; // 重送或寫入失敗：這份檔案沒有訊息使用
    }
    let (message, created) = result?;
    if created {
        notify_others(state, &message);
    }
    Ok(Json(message))
}

pub(crate) enum Content<'a> {
    Text(&'a str),
    Image(StoredImage),
    /// 小助手的缺貨通報卡片
    Task { id: Uuid, body: &'a str },
    /// 小助手的冰箱到期卡片
    Fridge { id: Uuid, body: &'a str },
}

/// 小助手在群組發言。`notify` 指定當事人時只推播給他（例如「你的優格明天到期」），None 則推播給所有人；
/// 訊息本身大家都看得到。W4 的內部 API 也會使用。
pub async fn post_assistant_message(state: &AppState, body: &str, notify: Option<Uuid>) -> AppResult<MessageView> {
    let room_id = group_room(&state.db).await?;
    let (message, _) = insert_message(state, room_id, None, Content::Text(body)).await?;
    let to = notify.map_or(PushTo::EveryoneExcept(None), PushTo::Only);
    spawn_push(state.clone(), to, Notification::new(ASSISTANT_NAME, body, room_id), message.seq);
    Ok(message)
}

/// 寫入訊息並廣播。`from` 為 None 代表小助手。回傳 (訊息, 是否新建)；同一 client_id 重送會拿到原本那則。
pub(crate) async fn insert_message(state: &AppState, room_id: Uuid, from: Option<(Uuid, Uuid)>, content: Content<'_>) -> AppResult<(MessageView, bool)> {
    let (sender_id, client_id) = from.unzip();
    let (body, image, task_id, fridge_id) = match content {
        Content::Text(body) => (body, None, None, None),
        Content::Image(image) => ("", Some(image), None, None),
        Content::Task { id, body } => (body, None, Some(id), None),
        Content::Fridge { id, body } => (body, None, None, Some(id)),
    };
    let _guard = state.chat.write_lock.lock().await;
    let mut tx = state.db.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO messages (room_id, sender_id, client_id, body, created_at, image_id, image_width, image_height, task_id, fridge_item_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(crate::db::id(room_id))
    .bind(crate::db::opt_id(sender_id))
    .bind(crate::db::opt_id(client_id))
    .bind(body)
    .bind(crate::db::ts(Utc::now()))
    .bind(crate::db::opt_id(image.map(|i| i.id)))
    .bind(image.map(|i| i.width))
    .bind(image.map(|i| i.height))
    .bind(crate::db::opt_id(task_id))
    .bind(crate::db::opt_id(fridge_id))
    .execute(&mut *tx)
    .await;
    let (seq, created) = match inserted {
        Ok(result) => (Some(result.last_insert_id() as i64), true),
        Err(e) if e.as_database_error().is_some_and(|d| d.is_unique_violation()) => (None, false),
        Err(e) => return Err(e.into()),
    };
    let mut message: MessageView = sqlx::query_as(sqlx::AssertSqlSafe(format!("{MESSAGE_SELECT} WHERE m.seq = ? OR (m.sender_id = ? AND m.client_id = ?)")))
    .bind(seq)
    .bind(crate::db::opt_id(sender_id))
    .bind(crate::db::opt_id(client_id))
    .fetch_one(&mut *tx)
    .await?;
    if !created {
        return Ok((message, false));
    }
    if let Some(sender) = sender_id {
        upsert_read(&mut tx, room_id, sender, message.seq).await?; // 自己發的當然讀過
    }
    tx.commit().await?;
    supplies::attach(&state.db, std::slice::from_mut(&mut message)).await?;

    state.chat.publish(json!({ "type": "message", "message": message }));
    if let Some(sender) = sender_id {
        publish_read(state, room_id, sender, message.seq);
    }
    Ok((message, true))
}

// ---------- 已讀 ----------

#[derive(Deserialize)]
struct ReadReq {
    seq: i64,
}

/// 已讀位置只會前進，不會後退。
async fn upsert_read(tx: &mut sqlx::Transaction<'_, sqlx::MySql>, room: Uuid, user: Uuid, seq: i64) -> AppResult<bool> {
    let changed = sqlx::query(
        "INSERT INTO room_reads (room_id, user_id, last_read_seq) VALUES (?, ?, ?)
         ON DUPLICATE KEY UPDATE last_read_seq = IF(VALUES(last_read_seq) > last_read_seq, VALUES(last_read_seq), last_read_seq)",
    )
    .bind(crate::db::id(room))
    .bind(crate::db::id(user))
    .bind(seq)
    .execute(&mut **tx)
    .await?;
    Ok(changed.rows_affected() > 0)
}

fn publish_read(state: &AppState, room_id: Uuid, user_id: Uuid, seq: i64) {
    state.chat.publish(json!({ "type": "read", "room_id": room_id, "user_id": user_id, "last_read_seq": seq }));
}

async fn mark_read(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<ReadReq>) -> AppResult<Json<Value>> {
    check_room(&state.db, id).await?;
    // 不能超過實際存在的最後一則，否則會把未來的訊息也標成已讀
    let (seq,): (Option<i64>,) = sqlx::query_as("SELECT MAX(seq) FROM messages WHERE room_id = ? AND seq <= ?")
        .bind(crate::db::id(id))
        .bind(req.seq)
        .fetch_one(&state.db)
        .await?;
    if let Some(seq) = seq {
        let mut tx = state.db.begin().await?;
        let changed = upsert_read(&mut tx, id, user.user_id, seq).await?;
        tx.commit().await?;
        if changed {
            publish_read(&state, id, user.user_id, seq);
        }
    }
    Ok(Json(json!({ "ok": true })))
}

// ---------- 推播 ----------

#[derive(Debug, Clone, Copy)]
pub(crate) enum PushTo {
    EveryoneExcept(Option<Uuid>),
    Only(Uuid),
    /// 採買人；沒有採買人時改發給管理者。可略過某人（通常是回報人自己）
    Handlers(Option<Uuid>),
}

/// 推播給對象的所有裝置，略過 App 正開在畫面上的裝置。
pub(crate) fn spawn_push(state: AppState, to: PushTo, note: Notification, seq: i64) {
    let (only, except, handlers) = match to {
        PushTo::Only(id) => (Some(id), None, false),
        PushTo::EveryoneExcept(id) => (None, id, false),
        PushTo::Handlers(id) => (None, id, true),
    };
    tokio::spawn(async move {
        let devices: Result<Vec<(crate::db::DbUuid, String)>, _> = sqlx::query_as(
            "SELECT d.id, d.push_subscription FROM devices d JOIN users u ON u.id = d.user_id
             WHERE d.push_subscription IS NOT NULL AND d.revoked_at IS NULL AND u.disabled_at IS NULL
               AND (? IS NULL OR u.id = ?) AND NOT (u.id <=> ?)
               AND (? = 0 OR u.role = 'buyer'
                    OR (u.role = 'admin' AND NOT EXISTS (SELECT 1 FROM users b WHERE b.role = 'buyer' AND b.disabled_at IS NULL)))",
        )
        .bind(crate::db::opt_id(only))
        .bind(crate::db::opt_id(only))
        .bind(crate::db::opt_id(except))
        .bind(handlers)
        .fetch_all(&state.db)
        .await;
        match devices {
            Ok(devices) => {
                let jobs = devices
                    .iter()
                    .filter(|(id, _)| !state.chat.is_visible(Uuid::from(*id)))
                    .map(|(id, sub)| state.push.deliver(&state.db, Uuid::from(*id), sub, &note, Some(seq)));
                join_all(jobs).await;
            }
            Err(e) => tracing::error!("cannot load push subscriptions: {e}"),
        }
    });
}

async fn push_config(State(state): State<AppState>, _user: AuthUser) -> Json<Value> {
    Json(json!({ "public_key": state.push.public_key() }))
}

#[derive(Deserialize)]
struct PushSubscriptionReq {
    /// null 代表關閉這台裝置的推播
    subscription: Option<Subscription>,
}

async fn set_push_subscription(State(state): State<AppState>, user: AuthUser, Json(req): Json<PushSubscriptionReq>) -> AppResult<Json<Value>> {
    if let Some(sub) = &req.subscription {
        state.push.validate(sub)?;
    }
    let mut tx = state.db.begin().await?;
    if let Some(sub) = &req.subscription {
        // 同一個瀏覽器換人登入時，舊裝置紀錄不能再收到推播。
        // MySQL 5.5 沒有 JSON_EXTRACT，改在程式裡比對 endpoint。
        let others: Vec<(crate::db::DbUuid, Option<String>)> =
            sqlx::query_as("SELECT id, push_subscription FROM devices WHERE id <> ? AND push_subscription IS NOT NULL")
                .bind(crate::db::id(user.device_id))
                .fetch_all(&mut *tx)
                .await?;
        for (device_id, stored) in others {
            let same_endpoint = stored
                .as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|value| value.get("endpoint").and_then(Value::as_str).map(str::to_owned))
                .is_some_and(|endpoint| endpoint == sub.endpoint);
            if same_endpoint {
                sqlx::query("UPDATE devices SET push_subscription = NULL WHERE id = ?")
                    .bind(device_id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    let stored = req.subscription.map(|s| serde_json::to_string(&s).expect("subscription is serializable"));
    sqlx::query("UPDATE devices SET push_subscription = ?, last_seen_at = ? WHERE id = ? AND revoked_at IS NULL")
        .bind(stored)
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(user.device_id))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

/// 只對這台裝置發一則測試推播（即使 App 正開著也會送），並等待結果。
async fn push_test(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    state.limiter.check(&format!("push-test:{}", user.device_id))?;
    let (sub,): (Option<String>,) = sqlx::query_as("SELECT push_subscription FROM devices WHERE id = ?")
        .bind(crate::db::id(user.device_id))
        .fetch_one(&state.db)
        .await?;
    let sub = sub.ok_or_else(|| AppError::BadRequest("這台裝置還沒有開啟通知".into()))?;
    let note = Notification::new(ASSISTANT_NAME, "通知設定成功，之後有新訊息會在這裡提醒你", group_room(&state.db).await?);
    state
        .push
        .deliver(&state.db, user.device_id, &sub, &note, None)
        .await
        .map_err(|_| AppError::BadRequest("測試通知送不出去，請關閉通知後重新開啟".into()))?;
    Ok(Json(json!({ "ok": true })))
}

// ---------- WebSocket ----------

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMsg {
    /// 連線後的第一則訊息。Token 不放網址，避免留在代理或存取記錄裡。
    Auth { token: String },
    /// App 是否在畫面上，兼作心跳
    Visible { visible: bool },
}

async fn ws(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.max_message_size(16 * 1024).on_upgrade(move |socket| handle_socket(state, socket))
}

async fn close(mut socket: WebSocket, code: u16, reason: &'static str) {
    let _ = socket.send(WsMessage::Close(Some(CloseFrame { code, reason: reason.into() }))).await;
    // 等對方回覆關閉再放掉連線；太早丟掉會變成連線重置，App 收不到關閉碼
    let _ = tokio::time::timeout(Duration::from_secs(3), async { while let Some(Ok(_)) = socket.recv().await {} }).await;
}

async fn handle_socket(state: AppState, mut socket: WebSocket) {
    let token = match tokio::time::timeout(Duration::from_secs(10), socket.recv()).await {
        Ok(Some(Ok(WsMessage::Text(t)))) => match serde_json::from_str(&t) {
            Ok(ClientMsg::Auth { token }) => token,
            _ => return close(socket, CLOSE_UNAUTHORIZED, "auth required").await,
        },
        _ => return close(socket, CLOSE_UNAUTHORIZED, "auth required").await,
    };
    // 先訂閱再驗證：驗證當下若剛好被撤銷，KickDevice 事件也不會漏掉
    let mut events = state.chat.tx.subscribe();
    let user = match auth::authenticate(&state, &token).await {
        Ok(u) => u,
        Err(AppError::Unauthorized) => return close(socket, CLOSE_UNAUTHORIZED, "unauthorized").await,
        Err(_) => return close(socket, 1011, "internal").await,
    };
    let conn = Uuid::new_v4();
    let profile: Option<(String, String)> = sqlx::query_as("SELECT username, display_name FROM users WHERE id = ?")
        .bind(crate::db::id(user.user_id))
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    let (username, display_name) = profile.unwrap_or_else(|| (user.user_id.to_string(), "未知用戶".into()));
    tracing::info!("連線讀取資料表：devices、users");
    if socket.send(WsMessage::text(json!({ "type": "ready" }).to_string())).await.is_ok() {
        state.chat.join(conn, username, display_name);
        let unauthorized = run_socket(&state, &mut socket, &mut events, &user, conn).await;
        state.chat.leave(conn);
        state.chat.set_visible(conn, user.device_id, false);
        if unauthorized {
            close(socket, CLOSE_UNAUTHORIZED, "revoked").await;
        }
    }
}

/// 處理已驗證的連線直到斷線；回傳 true 代表是被撤銷而中斷。
async fn run_socket(state: &AppState, socket: &mut WebSocket, events: &mut broadcast::Receiver<Event>, user: &AuthUser, conn: Uuid) -> bool {
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut last_heard = Instant::now();
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(Event::Send(json)) => {
                    if socket.send(WsMessage::text(json)).await.is_err() {
                        return false;
                    }
                }
                Ok(Event::KickDevice(id)) if id == user.device_id => return true,
                Ok(Event::KickUser(id)) if id == user.user_id => return true,
                Ok(_) => {}
                // 跟不上時直接斷線，用戶端重連後會補訊息
                Err(RecvError::Lagged(_) | RecvError::Closed) => return false,
            },
            msg = socket.recv() => {
                let Some(Ok(msg)) = msg else { return false };
                last_heard = Instant::now();
                if let WsMessage::Text(t) = msg
                    && let Ok(ClientMsg::Visible { visible }) = serde_json::from_str(&t)
                {
                    state.chat.set_visible(conn, user.device_id, visible);
                    if socket.send(WsMessage::text(json!({ "type": "pong" }).to_string())).await.is_err() {
                        return false;
                    }
                }
            },
            _ = ping.tick() => {
                if last_heard.elapsed() > IDLE_LIMIT || socket.send(WsMessage::Ping(Default::default())).await.is_err() {
                    return false;
                }
            },
        }
    }
}
