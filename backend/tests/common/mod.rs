//! 整合測試共用：暫存 SQLite 上的完整後端。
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

pub async fn setup_with(tweak: impl FnOnce(&mut Config)) -> TestApp {
    let dir = std::env::temp_dir().join(format!("kitchen-test-{}", uuid::Uuid::new_v4()));
    let path = dir.join("test.db");
    let db = open_db(path.to_str().unwrap()).await.unwrap();
    let mut config = Config {
        database_path: path.to_string_lossy().into(),
        media_dir: dir.join("media"),
        jwt_secret: b"test-secret-test-secret-test-secret!".to_vec(),
        bind_addr: "127.0.0.1:0".into(),
        cors_origin: None,
        web_dir: None,
        internal_key: Some("test-internal-key-123456".into()),
        vapid_subject: "mailto:test@example.com".into(),
        ocr: kitchen_backend::ocr::Ocr::Off,
        reminder_hour: 9,
        allow_any_push_endpoint: true,
    };
    tweak(&mut config);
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

    pub async fn create_user(&self, username: &str, role: &str) -> String {
        let req = api::CreateUserReq { username: username.into(), display_name: format!("{username} 名稱"), role: role.into(), employee_no: None };
        api::create_user_with_invite(&self.db, &req).await.unwrap().invite_code
    }

    pub async fn redeem(&self, code: &str, password: &str) -> (StatusCode, Value) {
        self.call("POST", "/api/auth/redeem", None, Some(json!({ "code": code, "password": password, "device_name": "測試手機", "platform": "ios" })))
            .await
    }

    /// 建立帳號並完成首次啟用，回傳 (access, refresh)
    pub async fn onboard(&self, username: &str, role: &str) -> (String, String) {
        let code = self.create_user(username, role).await;
        let (s, v) = self.redeem(&code, "password123").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        (v["access_token"].as_str().unwrap().into(), v["refresh_token"].as_str().unwrap().into())
    }

    pub async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        self.call("POST", "/api/auth/login", None, Some(json!({ "username": username, "password": password, "device_name": "另一台" }))).await
    }
}
