//! HTTP API：認證、個人資料、管理者。

use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post},
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::{self, AuthUser},
    error::{AppError, AppResult},
};

type Tx<'a> = sqlx::Transaction<'a, sqlx::MySql>;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", post(login))
        .route("/api/auth/refresh", post(refresh))
        .route("/api/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/me/profile", post(update_profile))
        .route("/api/me/password", post(change_password))
        .route("/api/admin/users", get(list_users).post(create_user_route))
        .route("/api/admin/users/{id}/password", post(reset_password))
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
    #[sqlx(try_from = "crate::db::DbUuid")]
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub employee_no: Option<String>,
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
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(crate::db::id(device_id))
    .bind(crate::db::id(user.id))
    .bind(device_name)
    .bind(platform)
    .bind(auth::sha256_hex(&refresh_token))
    .bind(crate::db::ts(now + Duration::days(auth::REFRESH_TTL_DAYS)))
    .bind(crate::db::ts(now))
    .bind(crate::db::ts(now))
    .execute(&mut **tx)
    .await?;
    let access_token = auth::issue_access_token(&state.config.jwt_secret, user.id, device_id)?;
    Ok(TokenResp { access_token, refresh_token, expires_in: auth::ACCESS_TTL_SECS, user })
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<LoginReq>) -> AppResult<Json<TokenResp>> {
    let username = req.username.trim().to_lowercase();
    state.limiter.check(&format!("login-ip:{}", auth::client_ip(&headers)))?;
    state.limiter.check(&format!("login-user:{username}"))?;
    let (device_name, platform) = validate_device(&req.device)?;

    #[derive(sqlx::FromRow)]
    struct LoginRow {
        #[sqlx(try_from = "crate::db::DbUuid")]
        id: Uuid,
        username: String,
        display_name: String,
        role: String,
        password_hash: Option<String>,
        employee_no: Option<String>,
    }
    let row: Option<LoginRow> = sqlx::query_as(
        "SELECT id, username, display_name, role, password_hash, employee_no FROM users
         WHERE username = ? AND disabled_at IS NULL",
    )
    .bind(&username)
    .fetch_optional(&state.db)
    .await?;
    let wrong = || AppError::BadRequest("帳號或密碼錯誤".into());
    let Some(LoginRow { id, username, display_name, role, password_hash: Some(hash), employee_no }) = row else {
        return Err(wrong());
    };
    if !auth::verify_password(&req.password, &hash) {
        return Err(wrong());
    }

    let mut tx = state.db.begin().await?;
    let user = UserView { id, username, display_name, role, employee_no };
    let resp = create_device_and_tokens(&mut tx, &state, user, &device_name, &platform).await?;
    tx.commit().await?;
    tracing::info!("登入讀取資料表：users、devices");
    tracing::info!("用戶登入：{}（{}）", resp.user.display_name, resp.user.username);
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
        "UPDATE devices SET refresh_hash = ?, refresh_expires_at = ?, last_seen_at = ?
         WHERE id = ? AND refresh_hash = ? AND revoked_at IS NULL AND refresh_expires_at > ?",
    )
    .bind(auth::sha256_hex(&new_token))
    .bind(crate::db::ts(now + Duration::days(auth::REFRESH_TTL_DAYS)))
    .bind(crate::db::ts(now))
    .bind(crate::db::id(device_id))
    .bind(auth::sha256_hex(&req.refresh_token))
    .bind(crate::db::ts(now))
    .execute(&mut *tx)
    .await?;

    if swapped.rows_affected() == 0 {
        let reused = sqlx::query(
            "UPDATE devices SET revoked_at = ?, push_subscription = NULL
             WHERE id = ? AND revoked_at IS NULL AND refresh_expires_at > ?",
        )
        .bind(crate::db::ts(now))
        .bind(crate::db::id(device_id))
        .bind(crate::db::ts(now))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if reused.rows_affected() > 0 {
            state.chat.kick_device(device_id);
            tracing::warn!(%device_id, "refresh token reuse detected; device revoked");
        }
        return Err(AppError::Unauthorized);
    }

    let user: Option<UserView> = sqlx::query_as(
        "SELECT u.id, u.username, u.display_name, u.role, u.employee_no FROM devices d JOIN users u ON u.id = d.user_id
         WHERE d.id = ? AND u.disabled_at IS NULL",
    )
    .bind(crate::db::id(device_id))
    .fetch_optional(&mut *tx)
    .await?;
    let user = user.ok_or(AppError::Unauthorized)?; // 帳號已停用：交易不提交
    tx.commit().await?;

    let access_token = auth::issue_access_token(&state.config.jwt_secret, user.id, device_id)?;
    Ok(Json(TokenResp { access_token, refresh_token: new_token, expires_in: auth::ACCESS_TTL_SECS, user }))
}

async fn logout(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("UPDATE devices SET revoked_at = ?, push_subscription = NULL WHERE id = ?")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(user.device_id))
        .execute(&state.db)
        .await?;
    state.chat.kick_device(user.device_id);
    Ok(ok())
}

// ---------- 個人 ----------

#[derive(Serialize)]
struct MeResp {
    user: UserView,
    device_id: Uuid,
}

async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<MeResp>> {
    let u: UserView = sqlx::query_as("SELECT id, username, display_name, role, employee_no FROM users WHERE id = ?")
        .bind(crate::db::id(user.user_id))
        .fetch_one(&state.db)
        .await?;
    Ok(Json(MeResp { user: u, device_id: user.device_id }))
}

#[derive(Deserialize)]
struct ProfileReq {
    display_name: String,
    #[serde(default)]
    employee_no: Option<String>,
}

/// 本人修改顯示名稱與員工編號（員工編號留空代表清除，紀錄表改顯示帳號）
async fn update_profile(State(state): State<AppState>, user: AuthUser, Json(req): Json<ProfileReq>) -> AppResult<Json<MeResp>> {
    let display_name = req.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 50 {
        return Err(AppError::BadRequest("顯示名稱需為 1～50 字".into()));
    }
    let employee_no = req.employee_no.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if employee_no.is_some_and(|n| n.chars().count() > 20) {
        return Err(AppError::BadRequest("員工編號最多 20 字".into()));
    }
    sqlx::query("UPDATE users SET display_name = ?, employee_no = ? WHERE id = ?").bind(display_name).bind(employee_no).bind(crate::db::id(user.user_id)).execute(&state.db).await?;
    me(State(state), user).await
}

#[derive(Deserialize)]
struct ChangePasswordReq {
    old_password: String,
    new_password: String,
}

/// 本人改密碼：要先輸入舊密碼；改完後其他裝置會被登出，這台維持登入
async fn change_password(State(state): State<AppState>, headers: HeaderMap, user: AuthUser, Json(req): Json<ChangePasswordReq>) -> AppResult<Json<serde_json::Value>> {
    state.limiter.check(&format!("password:{}", user.user_id))?;
    state.limiter.check(&format!("password-ip:{}", auth::client_ip(&headers)))?;
    validate_password(&req.new_password)?;
    let (hash,): (Option<String>,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = ?").bind(crate::db::id(user.user_id)).fetch_one(&state.db).await?;
    if !hash.is_some_and(|h| auth::verify_password(&req.old_password, &h)) {
        return Err(AppError::BadRequest("舊密碼不正確".into()));
    }
    let new_hash = auth::hash_password(&req.new_password)?;
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?").bind(new_hash).bind(crate::db::id(user.user_id)).execute(&mut *tx).await?;
    let others: Vec<(crate::db::DbUuid,)> = sqlx::query_as("SELECT id FROM devices WHERE user_id = ? AND id <> ? AND revoked_at IS NULL")
        .bind(crate::db::id(user.user_id))
        .bind(crate::db::id(user.device_id))
        .fetch_all(&mut *tx)
        .await?;
    sqlx::query("UPDATE devices SET revoked_at = ?, push_subscription = NULL WHERE user_id = ? AND id <> ? AND revoked_at IS NULL")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(user.user_id))
        .bind(crate::db::id(user.device_id))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    for (id,) in others {
        state.chat.kick_device(id.into());
    }
    Ok(ok())
}

// ---------- 管理者 ----------

#[derive(Serialize, sqlx::FromRow)]
struct AdminUserView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    id: Uuid,
    username: String,
    display_name: String,
    role: String,
    activated: bool,
        disabled_at: Option<crate::db::DbTime>,
    #[sqlx(try_from = "crate::db::DbTime")]
    created_at: crate::db::DbTime,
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
    /// 員工編號（選填）；沒填時紀錄表顯示帳號
    #[serde(default)]
    pub employee_no: Option<String>,
    /// 初始密碼（至少 8 字）；同事登入後可請管理者重設
    pub password: String,
}

/// 建立帳號（含密碼），直接可用帳號密碼登入。管理 API 與命令列 `create-user` 共用。
pub async fn create_user(db: &Db, req: &CreateUserReq) -> AppResult<Uuid> {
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
    validate_password(&req.password)?;
    let employee_no = req.employee_no.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if employee_no.is_some_and(|n| n.chars().count() > 20) {
        return Err(AppError::BadRequest("員工編號最多 20 字".into()));
    }
    let hash = auth::hash_password(&req.password)?;
    let user_id = Uuid::new_v4();
    let inserted = sqlx::query(
        "INSERT IGNORE INTO users (id, username, display_name, role, created_at, employee_no, password_hash) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(crate::db::id(user_id))
    .bind(&username)
    .bind(display_name)
    .bind(&req.role)
    .bind(crate::db::ts(Utc::now()))
    .bind(employee_no)
    .bind(hash)
    .execute(db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(AppError::Conflict("帳號已存在".into()));
    }
    Ok(user_id)
}

/// 設定（重設）密碼：撤銷該帳號所有裝置，要用新密碼重新登入。命令列 `set-password` 共用。
pub async fn set_password(db: &Db, user_id: Uuid, password: &str) -> AppResult<()> {
    validate_password(password)?;
    let hash = auth::hash_password(password)?;
    let mut tx = db.begin().await?;
    let found = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ? AND disabled_at IS NULL").bind(hash).bind(crate::db::id(user_id)).execute(&mut *tx).await?;
    if found.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    revoke_all_devices(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn user_id_by_name(db: &Db, username: &str) -> AppResult<Uuid> {
    let row: Option<(crate::db::DbUuid,)> = sqlx::query_as("SELECT id FROM users WHERE username = ?").bind(username.trim().to_lowercase()).fetch_optional(db).await?;
    row.map(|(id,)| id.into()).ok_or(AppError::NotFound)
}

async fn revoke_all_devices(tx: &mut Tx<'_>, user_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE devices SET revoked_at = ?, push_subscription = NULL WHERE user_id = ? AND revoked_at IS NULL")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(user_id))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn create_user_route(State(state): State<AppState>, user: AuthUser, Json(req): Json<CreateUserReq>) -> AppResult<Json<serde_json::Value>> {
    user.require_admin()?;
    let id = create_user(&state.db, &req).await?;
    Ok(Json(serde_json::json!({ "user_id": id })))
}

#[derive(Deserialize)]
struct ResetPasswordReq {
    password: String,
}

/// 重設密碼（忘記密碼或換手機）：該帳號所有裝置會被登出。
async fn reset_password(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>, Json(req): Json<ResetPasswordReq>) -> AppResult<Json<serde_json::Value>> {
    user.require_admin()?;
    set_password(&state.db, id, &req.password).await?;
    state.chat.kick_user(id);
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn disable_user(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<serde_json::Value>> {
    user.require_admin()?;
    if id == user.user_id {
        return Err(AppError::BadRequest("不能停用自己的帳號".into()));
    }
    let mut tx = state.db.begin().await?;
    let found = sqlx::query("UPDATE users SET disabled_at = ? WHERE id = ? AND disabled_at IS NULL")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(id))
        .execute(&mut *tx)
        .await?;
    if found.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    revoke_all_devices(&mut tx, id).await?;
    tx.commit().await?;
    state.chat.kick_user(id);
    Ok(ok())
}

#[derive(Serialize, sqlx::FromRow)]
struct DeviceView {
    #[sqlx(try_from = "crate::db::DbUuid")]
    id: Uuid,
    #[sqlx(try_from = "crate::db::DbUuid")]
    user_id: Uuid,
    display_name: String,
    name: String,
    platform: String,
    push_enabled: bool,
    #[sqlx(try_from = "crate::db::DbTime")]
    created_at: crate::db::DbTime,
    #[sqlx(try_from = "crate::db::DbTime")]
    last_seen_at: crate::db::DbTime,
        revoked_at: Option<crate::db::DbTime>,
}

async fn list_devices(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<DeviceView>>> {
    user.require_admin()?;
    let rows = sqlx::query_as(
        "SELECT d.id, d.user_id, u.display_name, d.name, d.platform, d.push_subscription IS NOT NULL AS push_enabled,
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
    let res = sqlx::query("UPDATE devices SET revoked_at = ?, push_subscription = NULL WHERE id = ? AND revoked_at IS NULL")
        .bind(crate::db::ts(Utc::now()))
        .bind(crate::db::id(id))
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    state.chat.kick_device(id);
    Ok(ok())
}
