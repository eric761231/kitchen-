pub mod api;
pub mod auth;
pub mod config;
pub mod error;

use std::{path::Path, str::FromStr, sync::Arc, time::Duration};

use anyhow::Context;
use axum::Router;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous};

pub type Db = SqlitePool;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Arc<config::Config>,
    pub limiter: Arc<auth::RateLimiter>,
}

impl AppState {
    pub fn new(db: Db, config: config::Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
            // 每個 IP／帳號 15 分鐘內最多 10 次登入或兌換嘗試
            limiter: Arc::new(auth::RateLimiter::new(10, Duration::from_secs(15 * 60))),
        }
    }
}

/// 開啟（必要時建立）SQLite 資料庫並套用遷移。
pub async fn open_db(path: &str) -> anyhow::Result<Db> {
    if let Some(dir) = Path::new(path).parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("無法建立資料夾 {}", dir.display()))?;
    }
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{path}"))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let db = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .with_context(|| format!("無法開啟資料庫 {path}"))?;
    sqlx::migrate!("./migrations").run(&db).await.context("資料庫遷移失敗")?;
    Ok(db)
}

/// 線上備份：用 `VACUUM INTO` 產生一致的備份檔（服務執行中也安全），只保留最新 `keep` 份。
pub async fn backup(db: &Db, dir: &Path, keep: usize) -> anyhow::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("無法建立備份資料夾 {}", dir.display()))?;
    let file = dir.join(format!("kitchen-{}.db", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    sqlx::query("VACUUM INTO ?1").bind(file.to_string_lossy().to_string()).execute(db).await.context("備份失敗")?;

    let mut old: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("kitchen-") && n.ends_with(".db")))
        .collect();
    old.sort();
    let excess = old.len().saturating_sub(keep);
    for p in &old[..excess] {
        let _ = std::fs::remove_file(p);
    }
    Ok(file)
}

pub fn app(state: AppState) -> Router {
    api::router().with_state(state)
}
