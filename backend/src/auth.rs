//! 密碼雜湊、Token 產生與驗證、登入使用者擷取器、簡易限流。

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{extract::FromRequestParts, http::request::Parts};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{AppState, error::AppError};

pub const ACCESS_TTL_SECS: i64 = 15 * 60;
pub const REFRESH_TTL_DAYS: i64 = 90;
pub const INVITE_TTL_DAYS: i64 = 7;

// ---------- 密碼 ----------

pub fn hash_password(password: &str) -> anyhow::Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow::anyhow!("hash password: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

// ---------- 隨機值與雜湊 ----------

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

pub fn sha256_hex(input: &str) -> String {
    hex::encode(Sha256::digest(input.as_bytes()))
}

/// 邀請碼：8 碼，去掉容易看錯的字元（0/O、1/I/L），顯示為 XXXX-XXXX。
pub fn new_invite_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut rng = rand::rng();
    let mut buf = [0u8; 8];
    rng.fill_bytes(&mut buf);
    let chars: String = buf.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

/// 使用者輸入的邀請碼正規化：去空白與連字號、轉大寫。
pub fn normalize_invite_code(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

/// Refresh Token 格式：`<device_id>.<隨機 64 位 hex>`，資料庫只存整串的雜湊。
pub fn new_refresh_token(device_id: Uuid) -> String {
    format!("{device_id}.{}", random_hex(32))
}

pub fn parse_refresh_token(token: &str) -> Option<Uuid> {
    let (id, secret) = token.split_once('.')?;
    if secret.len() != 64 {
        return None;
    }
    Uuid::parse_str(id).ok()
}

// ---------- Access Token（JWT） ----------

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub did: Uuid,
    pub iat: i64,
    pub exp: i64,
}

pub fn issue_access_token(secret: &[u8], user_id: Uuid, device_id: Uuid) -> anyhow::Result<String> {
    let now = Utc::now().timestamp();
    let claims = Claims { sub: user_id, did: device_id, iat: now, exp: now + ACCESS_TTL_SECS };
    Ok(jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &EncodingKey::from_secret(secret)?)?)
}

pub fn decode_access_token(secret: &[u8], token: &str) -> Option<Claims> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 30;
    jsonwebtoken::decode::<Claims>(token, &DecodingKey::from_secret(secret).ok()?, &validation)
        .ok()
        .map(|d| d.claims)
}

// ---------- 登入使用者擷取器 ----------

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub device_id: Uuid,
    pub role: String,
}

impl AuthUser {
    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.role == "admin" { Ok(()) } else { Err(AppError::Forbidden) }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;
        let token = header.strip_prefix("Bearer ").ok_or(AppError::Unauthorized)?;
        authenticate(state, token).await
    }
}

/// 驗證 Access Token（HTTP 與 WebSocket 共用）。
/// 每次都查裝置與帳號狀態，撤銷裝置或停用帳號會立即生效。
pub async fn authenticate(state: &AppState, token: &str) -> Result<AuthUser, AppError> {
    let claims = decode_access_token(&state.config.jwt_secret, token).ok_or(AppError::Unauthorized)?;
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT u.role FROM devices d JOIN users u ON u.id = d.user_id
         WHERE d.id = ?1 AND d.user_id = ?2 AND d.revoked_at IS NULL AND u.disabled_at IS NULL",
    )
    .bind(claims.did)
    .bind(claims.sub)
    .fetch_optional(&state.db)
    .await?;
    let (role,) = row.ok_or(AppError::Unauthorized)?;
    Ok(AuthUser { user_id: claims.sub, device_id: claims.did, role })
}

// ---------- 簡易限流（單機記憶體） ----------

pub struct RateLimiter {
    max: usize,
    window: Duration,
    hits: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new(max: usize, window: Duration) -> Self {
        Self { max, window, hits: Mutex::new(HashMap::new()) }
    }

    /// 記一次嘗試；超過上限回傳錯誤。
    pub fn check(&self, key: &str) -> Result<(), AppError> {
        let now = Instant::now();
        let mut hits = self.hits.lock().unwrap();
        hits.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < self.window);
            !v.is_empty()
        });
        let entry = hits.entry(key.to_string()).or_default();
        if entry.len() >= self.max {
            return Err(AppError::TooManyRequests);
        }
        entry.push(now);
        Ok(())
    }
}

/// 取得用戶端 IP：經 Cloudflare 時用 CF-Connecting-IP，否則用 X-Forwarded-For 第一段。
pub fn client_ip(headers: &axum::http::HeaderMap) -> String {
    headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip() {
        let h = hash_password("correct horse").unwrap();
        assert!(verify_password("correct horse", &h));
        assert!(!verify_password("wrong", &h));
        assert!(!verify_password("x", "not-a-hash"));
    }

    #[test]
    fn invite_code_format() {
        let c = new_invite_code();
        assert_eq!(c.len(), 9);
        assert_eq!(&c[4..5], "-");
        assert_eq!(normalize_invite_code(&c.to_lowercase()), c.replace('-', ""));
    }

    #[test]
    fn refresh_token_parse() {
        let id = Uuid::new_v4();
        let t = new_refresh_token(id);
        assert_eq!(parse_refresh_token(&t), Some(id));
        assert_eq!(parse_refresh_token("garbage"), None);
        assert_eq!(parse_refresh_token(&format!("{id}.short")), None);
    }

    #[test]
    fn jwt_roundtrip_and_tamper() {
        let secret = b"0123456789abcdef0123456789abcdef";
        let (u, d) = (Uuid::new_v4(), Uuid::new_v4());
        let t = issue_access_token(secret, u, d).unwrap();
        let c = decode_access_token(secret, &t).unwrap();
        assert_eq!((c.sub, c.did), (u, d));
        assert!(decode_access_token(b"another-secret-another-secret-xx", &t).is_none());
    }

    #[test]
    fn rate_limiter_blocks_after_max() {
        let rl = RateLimiter::new(2, Duration::from_secs(60));
        assert!(rl.check("a").is_ok());
        assert!(rl.check("a").is_ok());
        assert!(rl.check("a").is_err());
        assert!(rl.check("b").is_ok());
    }
}
