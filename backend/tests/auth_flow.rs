//! 整合測試：用暫存的 SQLite 檔案跑完整的帳號、登入、續期與撤銷流程。

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use kitchen_backend::{AppState, api, app, config::Config, open_db};
use serde_json::{Value, json};
use tower::ServiceExt;

struct TestApp {
    router: Router,
    db: kitchen_backend::Db,
    _dir: TempDir,
}

/// 測試結束自動刪除的暫存資料夾
struct TempDir(std::path::PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn setup() -> TestApp {
    let dir = std::env::temp_dir().join(format!("kitchen-test-{}", uuid::Uuid::new_v4()));
    let path = dir.join("test.db");
    let db = open_db(path.to_str().unwrap()).await.unwrap();
    let config = Config {
        database_path: path.to_string_lossy().into(),
        jwt_secret: b"test-secret-test-secret-test-secret!".to_vec(),
        bind_addr: "127.0.0.1:0".into(),
        cors_origin: None,
    };
    TestApp { router: app(AppState::new(db.clone(), config)), db, _dir: TempDir(dir) }
}

impl TestApp {
    async fn call(&self, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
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

    async fn create_user(&self, username: &str, role: &str) -> String {
        let req = api::CreateUserReq { username: username.into(), display_name: format!("{username} 名稱"), role: role.into() };
        api::create_user_with_invite(&self.db, &req).await.unwrap().invite_code
    }

    async fn redeem(&self, code: &str, password: &str) -> (StatusCode, Value) {
        self.call("POST", "/api/auth/redeem", None, Some(json!({ "code": code, "password": password, "device_name": "測試手機", "platform": "ios" })))
            .await
    }

    /// 建立帳號並完成首次啟用，回傳 (access, refresh)
    async fn onboard(&self, username: &str, role: &str) -> (String, String) {
        let code = self.create_user(username, role).await;
        let (s, v) = self.redeem(&code, "password123").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        (v["access_token"].as_str().unwrap().into(), v["refresh_token"].as_str().unwrap().into())
    }

    async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        self.call("POST", "/api/auth/login", None, Some(json!({ "username": username, "password": password, "device_name": "另一台" }))).await
    }
}

#[tokio::test]
async fn health() {
    let t = setup().await;
    assert_eq!(t.call("GET", "/api/health", None, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn redeem_accepts_messy_code_and_is_single_use() {
    let t = setup().await;
    let code = t.create_user("amy", "member").await;
    let messy = format!(" {} ", code.to_lowercase().replace('-', ""));
    let (s, v) = t.redeem(&messy, "password123").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["user"]["username"], "amy");
    assert_eq!(v["user"]["role"], "member");

    let (s, v) = t.redeem(&code, "password123").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["message"], "邀請碼無效或已過期");
}

#[tokio::test]
async fn short_password_does_not_consume_invite() {
    let t = setup().await;
    let code = t.create_user("bob", "member").await;
    assert_eq!(t.redeem(&code, "short").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.redeem(&code, "password123").await.0, StatusCode::OK);
}

#[tokio::test]
async fn me_requires_valid_token() {
    let t = setup().await;
    let (access, _) = t.onboard("amy", "member").await;
    let (s, v) = t.call("GET", "/api/me", Some(&access), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["user"]["display_name"], "amy 名稱");
    assert_eq!(t.call("GET", "/api/me", None, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(t.call("GET", "/api/me", Some("garbage"), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_with_password_after_activation() {
    let t = setup().await;
    t.onboard("amy", "member").await;
    let (s, v) = t.login("AMY ", "password123").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = t.login("amy", "wrong-password").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["message"], "帳號或密碼錯誤");
    // 尚未啟用的帳號不能用密碼登入
    t.create_user("newbie", "member").await;
    assert_eq!(t.login("newbie", "").await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn login_is_rate_limited() {
    let t = setup().await;
    t.onboard("amy", "member").await;
    for _ in 0..10 {
        assert_eq!(t.login("amy", "wrong-password").await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn refresh_rotates_and_reuse_revokes_device() {
    let t = setup().await;
    let (access, refresh1) = t.onboard("amy", "member").await;

    let (s, v) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": refresh1 }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let refresh2 = v["refresh_token"].as_str().unwrap().to_string();
    assert_ne!(refresh1, refresh2);

    // 舊 Token 再用一次：視為外洩，整台裝置被撤銷
    let (s, _) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": refresh1 }))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": refresh2 }))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "新 Token 也應一併失效");
    assert_eq!(t.call("GET", "/api/me", Some(&access), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn malformed_refresh_token_rejected() {
    let t = setup().await;
    for bad in ["", "abc", "not-a-uuid.0000000000000000000000000000000000000000000000000000000000000000"] {
        let (s, _) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": bad }))).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn admin_revoke_device_takes_effect_immediately() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (amy, amy_refresh) = t.onboard("amy", "member").await;

    let (s, devices) = t.call("GET", "/api/admin/devices", Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK);
    let amy_device = devices.as_array().unwrap().iter().find(|d| d["display_name"] == "amy 名稱").unwrap()["id"].as_str().unwrap().to_string();

    let (s, _) = t.call("POST", &format!("/api/admin/devices/{amy_device}/revoke"), Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK);
    // Access Token 還沒過期，但裝置已撤銷 → 立即失效
    assert_eq!(t.call("GET", "/api/me", Some(&amy), None).await.0, StatusCode::UNAUTHORIZED);
    let (s, _) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": amy_refresh }))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // 重複撤銷回 404
    let (s, _) = t.call("POST", &format!("/api/admin/devices/{amy_device}/revoke"), Some(&admin), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn member_cannot_use_admin_api() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    assert_eq!(t.call("GET", "/api/admin/users", Some(&amy), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(t.call("GET", "/api/admin/devices", Some(&amy), None).await.0, StatusCode::FORBIDDEN);
    let (s, _) = t.call("POST", "/api/admin/users", Some(&amy), Some(json!({ "username": "x", "display_name": "x", "role": "admin" }))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn admin_creates_user_via_api() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (s, v) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "Cara", "display_name": "小卡", "role": "buyer" }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let code = v["invite_code"].as_str().unwrap().to_string();
    let (s, _) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "cara", "display_name": "重複", "role": "member" }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "dan", "display_name": "x", "role": "boss" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, v) = t.redeem(&code, "password123").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["user"]["role"], "buyer");

    let (_, users) = t.call("GET", "/api/admin/users", Some(&admin), None).await;
    let cara = users.as_array().unwrap().iter().find(|u| u["username"] == "cara").unwrap().clone();
    assert_eq!(cara["activated"], true);
}

#[tokio::test]
async fn reissue_invite_revokes_devices_and_old_code() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let old_code = t.create_user("amy", "member").await;
    let (_, v) = t.redeem(&old_code, "password123").await;
    let amy = v["access_token"].as_str().unwrap().to_string();
    let amy_id = v["user"]["id"].as_str().unwrap().to_string();

    let (s, v) = t.call("POST", &format!("/api/admin/users/{amy_id}/invite"), Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK);
    let new_code = v["invite_code"].as_str().unwrap().to_string();

    assert_eq!(t.call("GET", "/api/me", Some(&amy), None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::BAD_REQUEST, "密碼已清除");

    // 再重發一次：前一組新碼也作廢
    let (_, v) = t.call("POST", &format!("/api/admin/users/{amy_id}/invite"), Some(&admin), None).await;
    let newest = v["invite_code"].as_str().unwrap().to_string();
    assert_eq!(t.redeem(&new_code, "newpassword1").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.redeem(&newest, "newpassword1").await.0, StatusCode::OK);
    assert_eq!(t.login("amy", "newpassword1").await.0, StatusCode::OK);
}

#[tokio::test]
async fn disabled_user_is_locked_out() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let code = t.create_user("amy", "member").await;
    let (_, v) = t.redeem(&code, "password123").await;
    let (amy, amy_refresh) = (v["access_token"].as_str().unwrap().to_string(), v["refresh_token"].as_str().unwrap().to_string());
    let amy_id = v["user"]["id"].as_str().unwrap().to_string();

    let (s, _) = t.call("POST", &format!("/api/admin/users/{amy_id}/disable"), Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(t.call("GET", "/api/me", Some(&amy), None).await.0, StatusCode::UNAUTHORIZED);
    let (s, _) = t.call("POST", "/api/auth/refresh", None, Some(json!({ "refresh_token": amy_refresh }))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::BAD_REQUEST);

    // 管理者不能停用自己
    let (_, me) = t.call("GET", "/api/me", Some(&admin), None).await;
    let (s, _) = t.call("POST", &format!("/api/admin/users/{}/disable", me["user"]["id"].as_str().unwrap()), Some(&admin), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn logout_revokes_only_this_device() {
    let t = setup().await;
    let (phone, _) = t.onboard("amy", "member").await;
    let (_, v) = t.login("amy", "password123").await;
    let laptop = v["access_token"].as_str().unwrap().to_string();

    assert_eq!(t.call("POST", "/api/auth/logout", Some(&phone), None).await.0, StatusCode::OK);
    assert_eq!(t.call("GET", "/api/me", Some(&phone), None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(t.call("GET", "/api/me", Some(&laptop), None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn push_token_saved_and_cleared_on_revoke() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (s, _) = t.call("PUT", "/api/me/push-token", Some(&amy), Some(json!({ "token": "endpoint-abc" }))).await;
    assert_eq!(s, StatusCode::OK);

    let (_, devices) = t.call("GET", "/api/admin/devices", Some(&admin), None).await;
    let d = devices.as_array().unwrap().iter().find(|d| d["display_name"] == "amy 名稱").unwrap().clone();
    assert_eq!(d["has_push_token"], true);
    assert_eq!(d["platform"], "ios");

    t.call("POST", &format!("/api/admin/devices/{}/revoke", d["id"].as_str().unwrap()), Some(&admin), None).await;
    let (_, devices) = t.call("GET", "/api/admin/devices", Some(&admin), None).await;
    let d = devices.as_array().unwrap().iter().find(|d| d["display_name"] == "amy 名稱").unwrap().clone();
    assert_eq!(d["has_push_token"], false, "撤銷後不應再推播到這台");
}

#[tokio::test]
async fn expired_invite_rejected() {
    let t = setup().await;
    let code = t.create_user("amy", "member").await;
    sqlx::query("UPDATE invites SET expires_at = ?1")
        .bind(chrono::Utc::now() - chrono::Duration::seconds(1))
        .execute(&t.db)
        .await
        .unwrap();
    assert_eq!(t.redeem(&code, "password123").await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn backup_creates_readable_copy_and_prunes() {
    let t = setup().await;
    t.create_user("amy", "member").await;
    let dir = t._dir.0.join("backups");
    for i in 0..3 {
        // 檔名精確到秒，先放幾個舊檔模擬過去的備份
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("kitchen-2000010{i}-000000.db")), b"old").unwrap();
    }
    let file = kitchen_backend::backup(&t.db, &dir, 2).await.unwrap();
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&file.file_name().unwrap().to_string_lossy().to_string()));

    let copy = open_db(file.to_str().unwrap()).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE username = 'amy'").fetch_one(&copy).await.unwrap();
    assert_eq!(n, 1);
}
