use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

#[derive(Clone)]
pub struct Config {
    pub database_host: String,
    pub database_port: u16,
    pub database_user: String,
    pub database_password: String,
    pub database_name: String,
    /// 啟動時要讀取並顯示筆數的資料表。空白代表資料庫裡的全部資料表
    pub load_tables: Vec<String>,
    /// 實際採用的 database.ini；沒有設定檔時為 None
    pub database_ini: Option<PathBuf>,
    /// 照片資料夾，預設與 database.ini 同層的 media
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
        let settings = database_settings()?;
        let media_dir = std::env::var_os("MEDIA_DIR").map(PathBuf::from).unwrap_or(settings.media_dir);
        let jwt_secret = std::env::var("JWT_SECRET").context("缺少環境變數 JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            bail!("JWT_SECRET 至少要 32 個字元");
        }
        let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8081".into());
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
            database_host: settings.host,
            database_port: settings.port,
            database_user: settings.user,
            database_password: settings.password,
            database_name: settings.name,
            load_tables: settings.load_tables,
            database_ini: settings.ini,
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

struct DatabaseSettings {
    host: String,
    port: u16,
    user: String,
    password: String,
    name: String,
    load_tables: Vec<String>,
    ini: Option<PathBuf>,
    media_dir: PathBuf,
}

/// 只讀 MySQL。連線寫在 `data/database.ini` 或 `database.ini`。
fn database_settings() -> anyhow::Result<DatabaseSettings> {
    let ini = std::env::var_os("DATABASE_INI").map(PathBuf::from).filter(|p| p.is_file()).or_else(|| {
        ["data/database.ini", "database.ini"].into_iter().map(PathBuf::from).find(|p| p.is_file())
    });
    let Some(ini) = ini else {
        bail!("找不到 database.ini。後端只連接 MySQL，請在設定檔填 host、port、user、password、database");
    };
    let text = std::fs::read_to_string(&ini).with_context(|| format!("無法讀取 {}", ini.display()))?;
    let values = parse_ini(&text);
    if values.contains_key("database.file") || values.contains_key("file") {
        bail!("database.ini 仍指向 SQLite 檔。請改成 MySQL 的 host、port、user、password、database");
    }
    let host = values.get("database.host").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "127.0.0.1".into());
    let port = match values.get("database.port").map(String::as_str).filter(|s| !s.is_empty()) {
        Some(port) => port.parse::<u16>().context("database.port 需為 1～65535")?,
        None => 3306,
    };
    let user = values.get("database.user").cloned().filter(|s| !s.is_empty()).context("database.ini 缺少 database.user")?;
    let password = values.get("database.password").cloned().unwrap_or_default();
    if password.is_empty() {
        bail!("database.ini 的 password 是空的。請填入 MySQL 密碼後重新啟動");
    }
    let name = values.get("database.database").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "kitchen".into());
    let load_tables = values
        .get("tables.load")
        .map(|s| s.split([',', '，', ' ', '\t']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default();
    for table in &load_tables {
        if !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("資料表名稱只能使用英數與底線：{table}");
        }
    }
    let media_dir = ini.parent().unwrap_or_else(|| Path::new(".")).join("media");
    Ok(DatabaseSettings { host, port, user, password, name, load_tables, ini: Some(ini), media_dir })
}

fn parse_ini(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut section = String::new();
    let mut values = std::collections::BTreeMap::new();
    let text = text.trim_start_matches('\u{feff}');
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim().trim_matches('"');
        let full = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
        values.insert(full, value.to_string());
    }
    values
}

#[cfg(test)]
mod tests {
    use super::parse_ini;

    #[test]
    fn reads_mysql_settings_and_table_list() {
        let values = parse_ini(
            "
            ; 註解
            [database]
            host = 127.0.0.1
            port = 3306
            user = root
            password = secret
            database = kitchen
            [tables]
            load = kitchen_users, kitchen_messages，kitchen_announcements
            ",
        );
        assert_eq!(values.get("database.host").map(String::as_str), Some("127.0.0.1"));
        assert_eq!(values.get("database.database").map(String::as_str), Some("kitchen"));
        assert_eq!(values.get("tables.load").map(String::as_str), Some("kitchen_users, kitchen_messages，kitchen_announcements"));
    }
}
