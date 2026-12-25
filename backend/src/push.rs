//! Web Push：VAPID 簽章、內容加密、發送與失敗處理。

use std::time::Duration;

use anyhow::Context;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use chrono::Utc;
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::{Generate, sec1::ToSec1Point},
};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;
use uuid::Uuid;

use crate::{
    Db,
    config::Config,
    error::{AppError, AppResult},
};

/// 推播服務最多保留多久：手機關機一天內開機仍收得到。
const TTL_SECS: u64 = 24 * 3600;
/// Web Push 內容上限約 4 KB，內文只放預覽。
const PREVIEW_CHARS: usize = 120;

/// 瀏覽器 `PushSubscription` 中需要的欄位
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

impl Subscription {
    fn keys(&self) -> anyhow::Result<(p256::PublicKey, web_push_native::Auth)> {
        let public = p256::PublicKey::from_sec1_bytes(&B64.decode(self.p256dh.trim_end_matches('='))?)?;
        let auth = B64.decode(self.auth.trim_end_matches('='))?;
        let auth = auth.try_into().map_err(|_| anyhow::anyhow!("auth 長度錯誤"))?;
        Ok((public, auth))
    }
}

/// 只允許已知的推播服務，避免有人登記內部網址，讓伺服器代為發請求（SSRF）。
fn is_known_push_host(host: &str) -> bool {
    host == "fcm.googleapis.com"
        || [".push.apple.com", ".push.services.mozilla.com", ".notify.windows.com"].iter().any(|s| host.ends_with(s))
}

#[derive(Debug, Serialize)]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub room_id: Uuid,
}

impl Notification {
    pub fn new(title: impl Into<String>, body: &str, room_id: Uuid) -> Self {
        let mut preview: String = body.chars().take(PREVIEW_CHARS).collect();
        if body.chars().count() > PREVIEW_CHARS {
            preview.push('…');
        }
        Self { title: title.into(), body: preview, room_id }
    }
}

enum SendError {
    /// 訂閱已失效（使用者移除 App 或關閉通知），不必再送
    Gone(String),
    Temporary(String),
    Permanent(String),
}

pub struct PushService {
    http: reqwest::Client,
    key: SigningKey,
    public_key: String,
    subject: String,
    allow_any_endpoint: bool,
}

impl PushService {
    pub async fn load(db: &Db, config: &Config) -> anyhow::Result<Self> {
        // 第一次啟動時產生金鑰；已存在則沿用
        sqlx::query("INSERT IGNORE INTO app_settings (`key`, value) VALUES ('vapid_private_key', ?)")
            .bind(B64.encode(SecretKey::generate().to_bytes()))
            .execute(db)
            .await?;
        let (stored,): (String,) = sqlx::query_as("SELECT value FROM app_settings WHERE `key` = 'vapid_private_key'").fetch_one(db).await?;
        let secret = SecretKey::from_slice(&B64.decode(stored)?).context("VAPID 金鑰格式錯誤")?;
        let public_key = B64.encode(secret.public_key().as_affine().to_sec1_point(false).as_bytes());
        // 用 ring 而非預設的 aws-lc：後者在 Windows 需要 NASM，且無法在含中文的路徑下編譯
        #[allow(deprecated)] // 棄用原因是 ring 不支援後量子演算法；連線到推播服務不需要
        let _ = rustls::crypto::ring::default_provider().install_default(); // 已安裝過會回錯，可忽略
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            key: SigningKey::from(secret),
            public_key,
            subject: config.vapid_subject.clone(),
            allow_any_endpoint: config.allow_any_push_endpoint,
        })
    }

    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    pub fn validate(&self, sub: &Subscription) -> AppResult<()> {
        let bad = || AppError::BadRequest("推播訂閱格式錯誤".into());
        if sub.endpoint.len() > 2048 {
            return Err(bad());
        }
        let url = Url::parse(&sub.endpoint).map_err(|_| bad())?;
        let known = url.scheme() == "https" && url.port().is_none() && url.host_str().is_some_and(is_known_push_host);
        if !known && !self.allow_any_endpoint {
            return Err(AppError::BadRequest("不支援的推播服務".into()));
        }
        sub.keys().map_err(|_| bad())?;
        Ok(())
    }

    /// VAPID（RFC 8292）：以 ES256 簽署的短效 JWT，證明推播來自本伺服器。
    fn authorization(&self, endpoint: &Url) -> String {
        let header = B64.encode(json!({ "typ": "JWT", "alg": "ES256" }).to_string());
        let claims = B64.encode(
            json!({
                "aud": endpoint.origin().ascii_serialization(),
                "exp": Utc::now().timestamp() + 12 * 3600,
                "sub": self.subject,
            })
            .to_string(),
        );
        let signing_input = format!("{header}.{claims}");
        let signature: Signature = self.key.sign(signing_input.as_bytes());
        format!("vapid t={signing_input}.{}, k={}", B64.encode(signature.to_bytes()), self.public_key)
    }

    async fn send_once(&self, sub: &Subscription, payload: &[u8]) -> Result<(), SendError> {
        let permanent = |e: String| SendError::Permanent(e);
        let url = Url::parse(&sub.endpoint).map_err(|e| permanent(e.to_string()))?;
        let (public, auth) = sub.keys().map_err(|e| permanent(e.to_string()))?;
        let body = web_push_native::encrypt(payload.to_vec(), &public, &auth).map_err(|e| permanent(e.to_string()))?;
        let res = self
            .http
            .post(url.clone())
            .header("authorization", self.authorization(&url))
            .header("content-encoding", "aes128gcm")
            .header("content-type", "application/octet-stream")
            .header("ttl", TTL_SECS)
            .header("urgency", "high")
            .body(body)
            .send()
            .await
            // 錯誤訊息不帶網址：endpoint 本身等同於推播憑證
            .map_err(|e| SendError::Temporary(format!("連線失敗：{}", e.without_url())))?;
        let status = res.status();
        if status.is_success() {
            return Ok(());
        }
        let detail: String = res.text().await.unwrap_or_default().chars().take(200).collect();
        let msg = format!("HTTP {status} {detail}");
        Err(match status {
            StatusCode::NOT_FOUND | StatusCode::GONE => SendError::Gone(msg),
            s if s == StatusCode::TOO_MANY_REQUESTS || s.is_server_error() => SendError::Temporary(msg),
            _ => SendError::Permanent(msg),
        })
    }

    /// 送到一台裝置：暫時性錯誤最多試 3 次；訂閱失效就清除；最終失敗寫入 push_failures。
    pub async fn deliver(&self, db: &Db, device_id: Uuid, subscription: &str, note: &Notification, message_seq: Option<i64>) -> Result<(), String> {
        let payload = serde_json::to_vec(note).expect("notification is serializable");
        let result = match serde_json::from_str::<Subscription>(subscription) {
            Err(e) => Err(SendError::Gone(e.to_string())),
            Ok(sub) => {
                let mut attempt = 1;
                loop {
                    match self.send_once(&sub, &payload).await {
                        Err(SendError::Temporary(_)) if attempt < 3 => {
                            tokio::time::sleep(Duration::from_secs(attempt * 2)).await;
                            attempt += 1;
                        }
                        other => break other,
                    }
                }
            }
        };
        let (error, gone) = match result {
            Ok(()) => {
                tracing::debug!(%device_id, "push accepted");
                return Ok(());
            }
            Err(SendError::Gone(e)) => (e, true),
            Err(SendError::Temporary(e) | SendError::Permanent(e)) => (e, false),
        };
        tracing::warn!(%device_id, gone, "push failed: {error}");
        if gone {
            // 比對原值再清除，避免清掉剛更新的新訂閱
            let _ = sqlx::query("UPDATE devices SET push_subscription = NULL WHERE id = ? AND push_subscription = ?")
                .bind(crate::db::id(device_id))
                .bind(subscription)
                .execute(db)
                .await;
        }
        let logged = sqlx::query("INSERT INTO push_failures (device_id, message_seq, error, created_at) VALUES (?, ?, ?, ?)")
            .bind(crate::db::id(device_id))
            .bind(message_seq)
            .bind(&error)
            .bind(crate::db::ts(Utc::now()))
            .execute(db)
            .await;
        if let Err(e) = logged {
            tracing::error!("cannot record push failure: {e}");
        }
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_host_allowlist() {
        for ok in ["fcm.googleapis.com", "web.push.apple.com", "updates.push.services.mozilla.com", "wns2-by3p.notify.windows.com"] {
            assert!(is_known_push_host(ok), "{ok}");
        }
        for bad in ["127.0.0.1", "localhost", "evilfcm.googleapis.com", "push.apple.com.evil.test"] {
            assert!(!is_known_push_host(bad), "{bad}");
        }
    }

    #[test]
    fn preview_is_truncated_by_characters() {
        let n = Notification::new("a", &"廚".repeat(500), Uuid::new_v4());
        assert_eq!(n.body.chars().count(), PREVIEW_CHARS + 1);
    }
}
