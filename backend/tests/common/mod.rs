//! 整合測試共用：獨立 MySQL 資料庫上的完整後端。
#![allow(dead_code)] // 每個測試檔只用到其中一部分

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use kitchen_backend::{AppState, api, app, config::Config, open_db};
use serde_json::{Value, json};
use tower::ServiceExt;

pub struct TestApp {
    pub router: Router,
    pub db: kitchen_backend::Db,
    pub state: AppState,
    pub _dir: TempDir,
}

/// 測試結束自動刪除的暫存資料夾
pub struct TempDir(pub std::path::PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub async fn setup() -> TestApp {
    setup_with(|_| {}).await
}

fn test_config(media_dir: std::path::PathBuf, database_name: String) -> Config {
    Config {
        database_host: std::env::var("MYSQL_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        database_port: std::env::var("MYSQL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3306),
        database_user: std::env::var("MYSQL_USER").unwrap_or_else(|_| "root".into()),
        database_password: std::env::var("MYSQL_PASSWORD").unwrap_or_default(),
        database_name,
        load_tables: Vec::new(),
        database_ini: None,
        media_dir,
        jwt_secret: b"test-secret-test-secret-test-secret!".to_vec(),
        bind_addr: "127.0.0.1:0".into(),
        cors_origin: None,
        web_dir: None,
        internal_key: Some("test-internal-key-123456".into()),
        vapid_subject: "mailto:test@example.com".into(),
        ocr: kitchen_backend::ocr::Ocr::Off,
        reminder_hour: 9,
        allow_any_push_endpoint: true,
    }
}

pub async fn setup_with(tweak: impl FnOnce(&mut Config)) -> TestApp {
    let dir = std::env::temp_dir().join(format!("kitchen-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let database_name = format!("kitchen_test_{}", uuid::Uuid::new_v4().simple());
    let mut config = test_config(dir.join("media"), database_name);
    tweak(&mut config);
    let db = open_db(&config).await.expect("測試需要可建立資料庫的 MySQL，請設定 MYSQL_USER / MYSQL_PASSWORD");
    let state = AppState::new(db.clone(), config).await.unwrap();
    TestApp { router: app(state.clone()), db, state, _dir: TempDir(dir) }
}

impl TestApp {
    pub async fn call(&self, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path).header("content-type", "application/json");
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let body = body.map(|b| Body::from(b.to_string())).unwrap_or_else(Body::empty);
        let res = self.router.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
        (status, json)
    }

    pub async fn create_user(&self, username: &str, role: &str) {
        let req = api::CreateUserReq { username: username.into(), display_name: format!("{username} 名稱"), role: role.into(), employee_no: None, password: "password123".into() };
        api::create_user(&self.db, &req).await.unwrap();
    }

    /// 建立帳號並登入，回傳 (access, refresh)
    pub async fn onboard(&self, username: &str, role: &str) -> (String, String) {
        self.create_user(username, role).await;
        let (s, v) = self.login(username, "password123").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        (v["access_token"].as_str().unwrap().into(), v["refresh_token"].as_str().unwrap().into())
    }

    pub async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        self.call("POST", "/api/auth/login", None, Some(json!({ "username": username, "password": password, "device_name": "另一台" }))).await
    }
}
