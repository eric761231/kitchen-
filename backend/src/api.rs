//! HTTP API：認證、個人資料、管理者。

use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post, put},
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::{self, AuthUser},
    error::{AppError, AppResult},
};

type Tx<'a> = sqlx::Transaction<'a, sqlx::Sqlite>;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/redeem", post(redeem))
        .route("/api/auth/login", post(login))
        .route("/api/auth/refresh", post(refresh))
        .route("/api/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/me/push-token", put(set_push_token))
        .route("/api/admin/users", get(list_users).post(create_user))
        .route("/api/admin/users/{id}/invite", post(reissue_invite))
        .route("/api/admin/users/{id}/disable", post(disable_user))
        .route("/api/admin/devices", get(list_devices))
        .route("/api/admin/devices/{id}/revoke", post(revoke_device))
}

async fn health() -> &'static str {
    "ok"
}

fn ok() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

// ---------- 認證 ----------

#[derive(Debug, Deserialize)]
pub struct DeviceInfo {
    pub device_name: String,
    #[serde(default)]
    pub platform: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RedeemReq {
    pub code: String,
    pub password: String,
    #[serde(flatten)]
    pub device: DeviceInfo,
}

#[derive(Debug, Deserialize)]
pub struct LoginReq {
    pub username: String,
    pub password: String,
    #[serde(flatten)]
    pub device: DeviceInfo,
}

#[derive(Debug, Deserialize)]
pub struct RefreshReq {
    pub refresh_token: String,
}

#[derive(Debug, Serialize)]
pub struct TokenResp {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user: UserView,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct UserView {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub role: String,
}

fn validate_password(pw: &str) -> AppResult<()> {
    if pw.chars().count() < 8 {
        return Err(AppError::BadRequest("密碼至少 8 個字元".into()));
    }
    Ok(())
}

fn validate_device(d: &DeviceInfo) -> AppResult<(String, String)> {
    let name = d.device_name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::BadRequest("裝置名稱需為 1～100 字".into()));
    }
    let platform = match d.platform.as_deref() {
        Some(p @ ("android" | "ios" | "web" | "windows" | "macos" | "linux")) => p.to_string(),
        _ => "unknown".to_string(),
    };
    Ok((name.to_string(), platform))
}

/// 建立新裝置並發 Token（在交易中執行）。
async fn create_device_and_tokens(tx: &mut Tx<'_>, state: &AppState, user: UserView, device_name: &str, platform: &str) -> AppResult<TokenResp> {
    let now = Utc::now();
    let device_id = Uuid::new_v4();
    let refresh_token = auth::new_refresh_token(device_id);
    sqlx::query(
        "INSERT INTO devices (id, user_id, name, platform, refresh_hash, refresh_expires_at, created_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
    )
    .bind(device_id)
    .bind(user.id)
    .bind(device_name)
    .bind(platform)
    .bind(auth::sha256_hex(&refresh_token))
    .bind(now + Duration::days(auth::REFRESH_TTL_DAYS))
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let access_token = auth::issue_access_token(&state.config.jwt_secret, user.id, device_id)?;
    Ok(TokenResp { access_token, refresh_token, expires_in: auth::ACCESS_TTL_SECS, user })
}

/// 首次使用：輸入邀請碼與自訂密碼，同時綁定這台裝置。
async fn redeem(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<RedeemReq>) -> AppResult<Json<TokenResp>> {
    state.limiter.check(&format!("redeem:{}", auth::client_ip(&headers)))?;
    validate_password(&req.password)?;
    let (device_name, platform) = validate_device(&req.device)?;
    let code_hash = auth::sha256_hex(&auth::normalize_invite_code(&req.code));
    let password_hash = auth::hash_password(&req.password)?;
    let now = Utc::now();

    let mut tx = state.db.begin().await?;
    // 原子地「用掉」邀請碼：已用過或過期就拿不到列。
    let used: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE invites SET used_at = ?2
         WHERE code_hash = ?1 AND used_at IS NULL AND expires_at > ?2
         RETURNING user_id",
    )
    .bind(&code_hash)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    let invalid = || AppError::BadRequest("邀請碼無效或已過期".into());
    let (user_id,) = used.ok_or_else(invalid)?;

    let user: Option<UserView> = sqlx::query_as(
        "UPDATE users SET password_hash = ?2 WHERE id = ?1 AND disabled_at IS NULL
         RETURNING id, username, display_name, role",
    )
    .bind(user_id)
    .bind(&password_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let user = user.ok_or_else(invalid)?;

    let resp = create_device_and_tokens(&mut tx, &state, user, &device_name, &platform).await?;
    tx.commit().await?;
    Ok(Json(resp))
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<LoginReq>) -> AppResult<Json<TokenResp>> {
    let username = req.username.trim().to_lowercase();
    state.limiter.check(&format!("login-ip:{}", auth::client_ip(&headers)))?;
    state.limiter.check(&format!("login-user:{username}"))?;
    let (device_name, platform) = validate_device(&req.device)?;

    let row: Option<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, username, display_name, role, password_hash FROM users
         WHERE username = ?1 AND disabled_at IS NULL",
    )
    .bind(&username)
    .fetch_optional(&state.db)
    .await?;
    let wrong = || AppError::BadRequest("帳號或密碼錯誤".into());
    let Some((id, username, display_name, role, Some(hash))) = row else {
        return Err(wrong());
    };
    if !auth::verify_password(&req.password, &hash) {
        return Err(wrong());
    }

    let mut tx = state.db.begin().await?;
    let user = UserView { id, username, display_name, role };
    let resp = create_device_and_tokens(&mut tx, &state, user, &device_name, &platform).await?;
    tx.commit().await?;
    Ok(Json(resp))
}

/// 續期：每次都換新的 Refresh Token。
/// 用單一 UPDATE 比對舊雜湊並換新，同一組 Token 只能兌換一次；
/// 若裝置仍有效、Token 卻對不上，代表舊 Token 被重複使用，視為外洩並撤銷該裝置。
async fn refresh(State(state): State<AppState>, Json(req): Json<RefreshReq>) -> AppResult<Json<TokenResp>> {
    let device_id = auth::parse_refresh_token(&req.refresh_token).ok_or(AppError::Unauthorized)?;
    let now = Utc::now();
    let new_token = auth::new_refresh_token(device_id);

    let mut tx = state.db.begin().await?;
    let swapped = sqlx::query(
        "UPDATE devices SET refresh_hash = ?3, refresh_expires_at = ?4, last_seen_at = ?5
         WHERE id = ?1 AND refresh_hash = ?2 AND revoked_at IS NULL AND refresh_expires_at > ?5",
    )
    .bind(device_id)
    .bind(auth::sha256_hex(&req.refresh_token))
    .bind(auth::sha256_hex(&new_token))
    .bind(now + Duration::days(auth::REFRESH_TTL_DAYS))
    .bind(now)
    .execute(&mut *tx)
    .await?;

    if swapped.rows_affected() == 0 {
        let reused = sqlx::query(
            "UPDATE devices SET revoked_at = ?2, push_token = NULL
             WHERE id = ?1 AND revoked_at IS NULL AND refresh_expires_at > ?2",
        )
        .bind(device_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if reused.rows_affected() > 0 {
            tracing::warn!(%device_id, "refresh token reuse detected; device revoked");
        }
        return Err(AppError::Unauthorized);
    }

    let user: Option<UserView> = sqlx::query_as(
        "SELECT u.id, u.username, u.display_name, u.role FROM devices d JOIN users u ON u.id = d.user_id
         WHERE d.id = ?1 AND u.disabled_at IS NULL",
    )
    .bind(device_id)
    .fetch_optional(&mut *tx)
    .await?;
    let user = user.ok_or(AppError::Unauthorized)?; // 帳號已停用：交易不提交
    tx.commit().await?;

    let access_token = auth::issue_access_token(&state.config.jwt_secret, user.id, device_id)?;
    Ok(Json(TokenResp { access_token, refresh_token: new_token, expires_in: auth::ACCESS_TTL_SECS, user }))
}

async fn logout(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("UPDATE devices SET revoked_at = ?2, push_token = NULL WHERE id = ?1")
        .bind(user.device_id)
        .bind(Utc::now())
        .execute(&state.db)
        .await?;
    Ok(ok())
}

// ---------- 個人 ----------

#[derive(Serialize)]
struct MeResp {
    user: UserView,
    device_id: Uuid,
}

async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<MeResp>> {
    let u: UserView = sqlx::query_as("SELECT id, username, display_name, role FROM users WHERE id = ?1")
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(MeResp { user: u, device_id: user.device_id }))
}

#[derive(Deserialize)]
struct PushTokenReq {
    token: Option<String>,
}

async fn set_push_token(State(state): State<AppState>, user: AuthUser, Json(req): Json<PushTokenReq>) -> AppResult<Json<serde_json::Value>> {
    let token = req.token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if token.as_ref().is_some_and(|t| t.len() > 4096) {
        return Err(AppError::BadRequest("推播 Token 過長".into()));
    }
    sqlx::query("UPDATE devices SET push_token = ?2, last_seen_at = ?3 WHERE id = ?1")
        .bind(user.device_id)
        .bind(token)
        .bind(Utc::now())
        .execute(&state.db)
        .await?;
    Ok(ok())
}

// ---------- 管理者 ----------

#[derive(Serialize, sqlx::FromRow)]
struct AdminUserView {
    id: Uuid,
    username: String,
    display_name: String,
    role: String,
    activated: bool,
    disabled_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

async fn list_users(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<AdminUserView>>> {
    user.require_admin()?;
    let rows = sqlx::query_as(
        "SELECT id, username, display_name, role, password_hash IS NOT NULL AS activated, disabled_at, created_at
         FROM users ORDER BY created_at",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct CreateUserReq {
    pub username: String,
    pub display_name: String,
    pub role: String,
}

#[derive(Serialize)]
pub struct InviteResp {
    pub user_id: Uuid,
    pub invite_code: String,
    pub expires_at: DateTime<Utc>,
}

/// 建立帳號並產生邀請碼。管理 API 與命令列 `create-user` 共用。
pub async fn create_user_with_invite(db: &Db, req: &CreateUserReq) -> AppResult<InviteResp> {
    let username = req.username.trim().to_lowercase();
    if username.is_empty() || username.len() > 32 || !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
        return Err(AppError::BadRequest("帳號限 1～32 個英數字、底線或句點".into()));
    }
    let display_name = req.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 50 {
        return Err(AppError::BadRequest("顯示名稱需為 1～50 字".into()));
    }
    if !matches!(req.role.as_str(), "admin" | "buyer" | "member") {
        return Err(AppError::BadRequest("角色只能是 admin、buyer 或 member".into()));
    }

    let mut tx = db.begin().await?;
    let user_id = Uuid::new_v4();
    let inserted = sqlx::query(
        "INSERT INTO users (id, username, display_name, role, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (username) DO NOTHING",
    )
    .bind(user_id)
    .bind(&username)
    .bind(display_name)
    .bind(&req.role)
    .bind(Utc::now())
    .execute(&mut *tx)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(AppError::Conflict("帳號已存在".into()));
    }
    let invite = insert_invite(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(invite)
}

async fn insert_invite(tx: &mut Tx<'_>, user_id: Uuid) -> AppResult<InviteResp> {
    let now = Utc::now();
    // 舊的未使用邀請碼一律作廢，同一時間只有一組有效。
    sqlx::query("UPDATE invites SET expires_at = ?2 WHERE user_id = ?1 AND used_at IS NULL AND expires_at > ?2")
        .bind(user_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    let code = auth::new_invite_code();
    let expires_at = now + Duration::days(auth::INVITE_TTL_DAYS);
    sqlx::query("INSERT INTO invites (id, user_id, code_hash, expires_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5)")
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(auth::sha256_hex(&auth::normalize_invite_code(&code)))
        .bind(expires_at)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    Ok(InviteResp { user_id, invite_code: code, expires_at })
}

async fn revoke_all_devices(tx: &mut Tx<'_>, user_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE devices SET revoked_at = ?2, push_token = NULL WHERE user_id = ?1 AND revoked_at IS NULL")
        .bind(user_id)
        .bind(Utc::now())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn create_user(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateUserReq>) -> AppResult<Json<InviteResp>> {
    user.require_admin()?;
    Ok(Json(create_user_with_invite(&state.db, &req).await?))
}

/// 重發邀請碼（例如忘記密碼或換手機）：會撤銷該帳號所有裝置並清除密碼。
async fn reissue_invite(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<InviteResp>> {
    user.require_admin()?;
    let mut tx = state.db.begin().await?;
    let found = sqlx::query("UPDATE users SET password_hash = NULL WHERE id = ?1 AND disabled_at IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if found.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    revoke_all_devices(&mut tx, id).await?;
    let invite = insert_invite(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(invite))
}

async fn disable_user(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<serde_json::Value>> {
    user.require_admin()?;
    if id == user.user_id {
        return Err(AppError::BadRequest("不能停用自己的帳號".into()));
    }
    let mut tx = state.db.begin().await?;
    let found = sqlx::query("UPDATE users SET disabled_at = ?2 WHERE id = ?1 AND disabled_at IS NULL")
        .bind(id)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await?;
    if found.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    revoke_all_devices(&mut tx, id).await?;
    tx.commit().await?;
    Ok(ok())
}

#[derive(Serialize, sqlx::FromRow)]
struct DeviceView {
    id: Uuid,
    user_id: Uuid,
    display_name: String,
    name: String,
    platform: String,
    has_push_token: bool,
    created_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

async fn list_devices(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<DeviceView>>> {
    user.require_admin()?;
    let rows = sqlx::query_as(
        "SELECT d.id, d.user_id, u.display_name, d.name, d.platform, d.push_token IS NOT NULL AS has_push_token,
                d.created_at, d.last_seen_at, d.revoked_at
         FROM devices d JOIN users u ON u.id = d.user_id
         ORDER BY d.revoked_at IS NOT NULL, d.last_seen_at DESC",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

async fn revoke_device(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<serde_json::Value>> {
    user.require_admin()?;
    let res = sqlx::query("UPDATE devices SET revoked_at = ?2, push_token = NULL WHERE id = ?1 AND revoked_at IS NULL")
        .bind(id)
        .bind(Utc::now())
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(ok())
}
