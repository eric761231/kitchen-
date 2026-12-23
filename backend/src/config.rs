use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

#[derive(Clone)]
pub struct Config {
    /// SQLite 資料庫檔案路徑，預設 data/kitchen.db
    pub database_path: String,
    /// 照片資料夾，預設與資料庫同層的 media
    pub media_dir: PathBuf,
    pub jwt_secret: Vec<u8>,
    pub bind_addr: String,
    /// 前端網址與後端不同源時設定，例如 https://kitchen-xxx.pages.dev 或 http://localhost:5000
    pub cors_origin: Option<String>,
    /// 設定後由後端同源提供 PWA 檔案（app/build/web）；前端放在 Cloudflare Pages 時不設定
    pub web_dir: Option<String>,
    /// 推播服務用來聯絡發送者的 `mailto:` 或 `https:` 網址（VAPID sub）
    pub vapid_subject: String,
    /// 內部 API（n8n）金鑰；沒設定就停用內部 API。至少 16 字元
    pub internal_key: Option<String>,
    /// 冰箱標籤的文字辨識；找不到 Tesseract 就關閉（改為手動輸入到期日）
    pub ocr: crate::ocr::Ocr,
    /// 每天幾點以後才發送到期提醒（本機時間，預設 9）
    pub reminder_hour: u32,
    /// 只供測試：允許把推播送到任意網址。不能由環境變數開啟
    pub allow_any_push_endpoint: bool,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "data/kitchen.db".into());
        let media_dir = std::env::var_os("MEDIA_DIR").map(PathBuf::from).unwrap_or_else(|| Path::new(&database_path).with_file_name("media"));
        let jwt_secret = std::env::var("JWT_SECRET").context("缺少環境變數 JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!("JWT_SECRET 至少要 32 個字元");
        }
        let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
        let cors_origin = std::env::var("CORS_ORIGIN").ok().filter(|s| !s.is_empty());
        let web_dir = std::env::var("WEB_DIR").ok().filter(|s| !s.is_empty());
        let vapid_subject = std::env::var("VAPID_SUBJECT")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| cors_origin.clone().filter(|o| o.starts_with("https://")))
            .unwrap_or_else(|| "mailto:kitchen@example.com".into());
        let internal_key = std::env::var("INTERNAL_KEY").ok().filter(|s| !s.is_empty());
        if internal_key.as_ref().is_some_and(|k| k.len() < 16) {
            bail!("INTERNAL_KEY 至少要 16 個字元");
        }
        let reminder_hour = match std::env::var("REMINDER_HOUR").ok().filter(|s| !s.is_empty()) {
            Some(h) => h.parse::<u32>().ok().filter(|h| *h < 24).context("REMINDER_HOUR 需為 0～23")?,
            None => 9,
        };
        Ok(Self {
            database_path,
            media_dir,
            jwt_secret: jwt_secret.into_bytes(),
            bind_addr,
            cors_origin,
            web_dir,
            internal_key,
            vapid_subject,
            ocr: crate::ocr::Ocr::detect(),
            reminder_hour,
            allow_any_push_endpoint: false,
        })
    }
}
