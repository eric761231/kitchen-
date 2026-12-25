pub mod announcements;
pub mod api;
pub mod auth;
pub mod catalog;
pub mod chat;
pub mod config;
pub mod db;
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

use std::{sync::Arc, time::Duration};

use axum::Router;

pub use db::{Db, backup, log_loaded_tables, open_db};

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
