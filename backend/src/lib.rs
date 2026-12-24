pub mod announcements;
pub mod api;
pub mod auth;
pub mod catalog;
pub mod chat;
pub mod config;
pub mod error;
pub mod fridge;
pub mod internal;
pub mod leaves;
pub mod media;
pub mod ocr;
pub mod push;
pub mod snacks;
pub mod stock;
pub mod supplies;
pub mod todos;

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
    pub chat: Arc<chat::ChatHub>,
    pub push: Arc<push::PushService>,
}

impl AppState {
    pub async fn new(db: Db, config: config::Config) -> anyhow::Result<Self> {
        let push = push::PushService::load(&db, &config).await?;
        Ok(Self {
            db,
            config: Arc::new(config),
            // 每個 IP／帳號 15 分鐘內最多 10 次登入或兌換嘗試
            limiter: Arc::new(auth::RateLimiter::new(10, Duration::from_secs(15 * 60))),
            chat: Default::default(),
            push: Arc::new(push),
        })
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

/// 線上備份：資料庫用 `VACUUM INTO` 產生一致的備份檔（服務執行中也安全），只保留最新 `keep` 份；照片補進 `media` 子資料夾。
pub async fn backup(db: &Db, media: &Path, dir: &Path, keep: usize) -> anyhow::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("無法建立備份資料夾 {}", dir.display()))?;
    let file = dir.join(format!("kitchen-{}.db", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    sqlx::query("VACUUM INTO ?1").bind(file.to_string_lossy().to_string()).execute(db).await.context("備份失敗")?;
    // 資料庫先、照片後：備份中的訊息一定找得到照片
    media::backup(media, &dir.join("media"))?;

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
    let web_dir = state.config.web_dir.clone();
    let router = api::router()
        .merge(chat::router())
        .merge(supplies::router())
        .merge(fridge::router())
        .merge(leaves::router())
        .merge(snacks::router())
        .merge(catalog::router())
        .merge(internal::router())
        .merge(stock::router())
        .merge(announcements::router())
        .merge(todos::router())
        .with_state(state);
    match web_dir {
        // 同源提供 PWA：不必另外部署前端，用一個網址就能測試
        Some(dir) => router
            .nest_service("/api", axum::routing::any(|| async { error::AppError::NotFound }))
            .fallback_service(web_files(&dir)),
        None => router,
    }
}

fn web_files(dir: &str) -> Router {
    use axum::http::{HeaderValue, header::CACHE_CONTROL};
    // 檔名不含雜湊，必須每次向伺服器確認，否則更新後手機仍執行舊版
    Router::new()
        .fallback_service(tower_http::services::ServeDir::new(dir))
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(CACHE_CONTROL, HeaderValue::from_static("no-cache")))
}

/// 背景排程：每 10 分鐘檢查一次冰箱到期與點心提醒。伺服器重開機後會補發，不會漏。
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(600));
        loop {
            tick.tick().await;
            let now = chrono::Local::now();
            if let Err(e) = fridge::sweep(&state, now).await {
                tracing::error!("fridge sweep failed: {e}");
            }
            if let Err(e) = snacks::sweep(&state, now).await {
                tracing::error!("snack sweep failed: {e}");
            }
        }
    });
}
