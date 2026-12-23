//! 內部 API：給本機的 n8n 等排程工具使用，不給 App。
//!
//! 保護有兩層：
//! 1. 必須帶 `X-Internal-Key`，且伺服器有設定 `INTERNAL_KEY`（沒設定就整組停用）。
//! 2. 經過 ngrok、Cloudflare 或其他代理進來的請求一律拒絕。代理一定會加上轉送標頭，
//!    外面的人無法移除；本機直接連線則不會有。所以就算金鑰外洩，也不能從網際網路呼叫。

use axum::{
    Json, Router,
    extract::{FromRequestParts, State},
    http::{HeaderMap, request::Parts},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, auth,
    chat,
    error::{AppError, AppResult},
    fridge, snacks, supplies,
};

const PROXY_HEADERS: [&str; 8] = ["x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "forwarded", "x-real-ip", "cf-connecting-ip", "cf-ray", "via"];

pub fn router() -> Router<AppState> {
    Router::new().route("/internal/assistant/messages", post(assistant_message)).route("/internal/tasks/open", get(open_tasks))
        .route("/internal/fridge/sweep", post(fridge_sweep))
        .route("/internal/snacks/sweep", post(snack_sweep))
}

fn came_through_proxy(headers: &HeaderMap) -> bool {
    PROXY_HEADERS.iter().any(|h| headers.contains_key(*h)) || headers.keys().any(|k| k.as_str().starts_with("ngrok-") && k.as_str() != "ngrok-skip-browser-warning")
}

/// 通過驗證的內部呼叫
pub struct Internal;

impl FromRequestParts<AppState> for Internal {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        // 沒設定金鑰、或來自代理：假裝這組路徑不存在
        let Some(expected) = state.config.internal_key.as_deref() else { return Err(AppError::NotFound) };
        if came_through_proxy(&parts.headers) {
            return Err(AppError::NotFound);
        }
        let given = parts.headers.get("x-internal-key").and_then(|v| v.to_str().ok()).unwrap_or_default();
        // 比對雜湊而不是原文，避免從回應時間推測金鑰
        if auth::sha256_hex(given) != auth::sha256_hex(expected) {
            return Err(AppError::Unauthorized);
        }
        Ok(Internal)
    }
}

#[derive(Deserialize)]
struct AssistantMessage {
    body: String,
    /// 指定當事人時只推播給他；不指定則推播給所有人
    notify_user: Option<Uuid>,
}

async fn assistant_message(State(state): State<AppState>, _auth: Internal, Json(req): Json<AssistantMessage>) -> AppResult<Json<Value>> {
    let body = req.body.trim();
    if body.is_empty() || body.chars().count() > 4000 {
        return Err(AppError::BadRequest("訊息需為 1～4000 字".into()));
    }
    let m = chat::post_assistant_message(&state, body, req.notify_user).await?;
    Ok(Json(json!({ "seq": m.seq })))
}

async fn open_tasks(State(state): State<AppState>, _auth: Internal) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "tasks": supplies::open_tasks(&state.db).await? })))
}

/// 立刻檢查一次冰箱到期（平常由後端自己的排程執行；n8n 也可以呼叫）
async fn fridge_sweep(State(state): State<AppState>, _auth: Internal) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "sent": fridge::sweep(&state, chrono::Local::now()).await? })))
}

/// 立刻檢查一次點心提醒
async fn snack_sweep(State(state): State<AppState>, _auth: Internal) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "sent": snacks::sweep(&state, chrono::Local::now()).await? })))
}
