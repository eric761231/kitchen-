use anyhow::{Context, bail};

#[derive(Clone)]
pub struct Config {
    /// SQLite 資料庫檔案路徑，預設 data/kitchen.db
    pub database_path: String,
    pub jwt_secret: Vec<u8>,
    pub bind_addr: String,
    /// 只在本機開發時設定，例如 http://localhost:5000；正式環境同源，不設定
    pub cors_origin: Option<String>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "data/kitchen.db".into());
        let jwt_secret = std::env::var("JWT_SECRET").context("缺少環境變數 JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!("JWT_SECRET 至少要 32 個字元");
        }
        let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into());
        let cors_origin = std::env::var("CORS_ORIGIN").ok().filter(|s| !s.is_empty());
        Ok(Self { database_path, jwt_secret: jwt_secret.into_bytes(), bind_addr, cors_origin })
    }
}
