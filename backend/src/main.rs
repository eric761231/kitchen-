use anyhow::Context;
use kitchen_backend::{AppState, api, config, open_db};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "用法：
  kitchen-backend                                      啟動伺服器
  kitchen-backend create-user <帳號> <顯示名稱> <角色> <密碼> [員工編號]  建立帳號（角色：admin / buyer / member）
  kitchen-backend set-password <帳號> <新密碼>          重設密碼並登出所有裝置
  kitchen-backend backup <資料夾>                       線上備份資料庫（保留最新 30 份）與照片";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=info".into()))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = config::Config::from_env()?;
    if let Some(ini) = &config.database_ini {
        tracing::info!("資料庫設定：{}，帳號 {}", ini.display(), config.database_user);
    }
    let db = open_db(&config).await?;

    match args.first().map(String::as_str) {
        None | Some("serve") => serve(AppState::new(db, config).await?).await,
        Some("create-user") if args.len() == 5 || args.len() == 6 => {
            let req = api::CreateUserReq { username: args[1].clone(), display_name: args[2].clone(), role: args[3].clone(), password: args[4].clone(), employee_no: args.get(5).cloned() };
            match api::create_user(&db, &req).await {
                Ok(_) => {
                    println!("已建立帳號 {}，可直接用帳號密碼登入", req.username.trim().to_lowercase());
                    Ok(())
                }
                Err(e) => anyhow::bail!("建立失敗：{e}"),
            }
        }
        Some("set-password") if args.len() == 3 => {
            let id = api::user_id_by_name(&db, &args[1]).await.map_err(|e| anyhow::anyhow!("找不到帳號：{e}"))?;
            match api::set_password(&db, id, &args[2]).await {
                Ok(()) => {
                    println!("已重設 {} 的密碼，所有裝置需重新登入", args[1]);
                    Ok(())
                }
                Err(e) => anyhow::bail!("重設失敗：{e}"),
            }
        }
        Some("backup") if args.len() == 2 => {
            let file = kitchen_backend::backup(&db, &config.media_dir, std::path::Path::new(&args[1]), 30).await?;
            println!("已備份到 {}", file.display());
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

async fn serve(state: AppState) -> anyhow::Result<()> {
    if let Some(ini) = &state.config.database_ini {
        tracing::info!("資料庫設定：{}", ini.display());
    }
    kitchen_backend::log_loaded_tables(&state.db, &kitchen_backend::db::database_label(&state.config), &state.config.load_tables).await?;
    tracing::info!("目前連線用戶：無");
    kitchen_backend::spawn_scheduler(state.clone());
    let bind = state.config.bind_addr.clone();
    let cors = state.config.cors_origin.clone();
    let mut app = kitchen_backend::app(state).layer(TraceLayer::new_for_http());
    if let Some(origin) = cors {
        use axum::http::{HeaderName, HeaderValue, Method, header};
        let layer = tower_http::cors::CorsLayer::new()
            .allow_origin(origin.parse::<HeaderValue>().context("CORS_ORIGIN 格式錯誤")?)
            .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, HeaderName::from_static("ngrok-skip-browser-warning")]);
        app = app.layer(layer);
        tracing::warn!("CORS enabled for {origin}");
    }
    let listener = tokio::net::TcpListener::bind(&bind).await.with_context(|| format!("無法綁定 {bind}"))?;
    tracing::info!("listening on {bind}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
