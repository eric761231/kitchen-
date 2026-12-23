//! 整合測試：用暫存的 SQLite 檔案跑完整的帳號、登入、續期與撤銷流程。

mod common;

use axum::http::StatusCode;
use common::setup;
use kitchen_backend::open_db;
use serde_json::json;

#[tokio::test]
async fn health() {
    let t = setup().await;
    assert_eq!(t.call("GET", "/api/health", None, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn login_checks_account_and_password_directly() {
    let t = setup().await;
    t.create_user("amy", "member").await;
    // 帳號不分大小寫、前後空白忽略；密碼要完全正確
    let (s, v) = t.login(" AMY ", "password123").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!((v["user"]["username"].as_str(), v["user"]["role"].as_str()), (Some("amy"), Some("member")));
    let (s, v) = t.login("amy", "wrong-password").await;
    assert_eq!((s, v["message"].as_str()), (StatusCode::BAD_REQUEST, Some("帳號或密碼錯誤")));
    // 帳號不存在與密碼錯誤的訊息相同，不洩漏哪個帳號存在
    assert_eq!(t.login("nobody", "password123").await.1["message"], "帳號或密碼錯誤");
}

#[tokio::test]
async fn short_initial_password_is_rejected() {
    let t = setup().await;
    let admin = t.onboard("boss", "admin").await.0;
    let (s, _) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "bob", "display_name": "x", "role": "member", "password": "short" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(t.login("bob", "short").await.0, StatusCode::BAD_REQUEST, "沒建立成功");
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
    // 空密碼不能登入
    t.create_user("newbie", "member").await;
    assert_eq!(t.login("newbie", "").await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn login_is_rate_limited() {
    let t = setup().await;
    t.onboard("amy", "member").await;
    // onboard 的登入已用掉 1 次，共 10 次額度
    for _ in 0..9 {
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
    let (s, _) = t.call("POST", "/api/admin/users", Some(&amy), Some(json!({ "username": "x", "display_name": "x", "role": "admin", "password": "password123" }))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn admin_creates_user_via_api() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (s, v) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "Cara", "display_name": "小卡", "role": "buyer", "password": "password123" }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, _) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "cara", "display_name": "重複", "role": "member", "password": "password123" }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({ "username": "dan", "display_name": "x", "role": "boss", "password": "password123" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // 建好就能直接登入
    let (s, v) = t.login("cara", "password123").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["user"]["role"], "buyer");

    let (_, users) = t.call("GET", "/api/admin/users", Some(&admin), None).await;
    let cara = users.as_array().unwrap().iter().find(|u| u["username"] == "cara").unwrap().clone();
    assert_eq!(cara["activated"], true);
}

#[tokio::test]
async fn reset_password_revokes_devices() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, me) = t.call("GET", "/api/me", Some(&amy), None).await;
    let amy_id = me["user"]["id"].as_str().unwrap().to_string();

    // 一般同事不能重設別人的密碼
    let (s, _) = t.call("POST", &format!("/api/admin/users/{amy_id}/password"), Some(&amy), Some(json!({ "password": "newpassword1" }))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = t.call("POST", &format!("/api/admin/users/{amy_id}/password"), Some(&admin), Some(json!({ "password": "short" }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = t.call("POST", &format!("/api/admin/users/{amy_id}/password"), Some(&admin), Some(json!({ "password": "newpassword1" }))).await;
    assert_eq!(s, StatusCode::OK);

    assert_eq!(t.call("GET", "/api/me", Some(&amy), None).await.0, StatusCode::UNAUTHORIZED, "舊裝置被登出");
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.login("amy", "newpassword1").await.0, StatusCode::OK);
}

#[tokio::test]
async fn disabled_user_is_locked_out() {
    let t = setup().await;
    let (admin, _) = t.onboard("boss", "admin").await;
    let (amy, amy_refresh) = t.onboard("amy", "member").await;
    let (_, me) = t.call("GET", "/api/me", Some(&amy), None).await;
    let amy_id = me["user"]["id"].as_str().unwrap().to_string();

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
async fn backup_creates_readable_copy_and_prunes() {
    let t = setup().await;
    t.create_user("amy", "member").await;
    let dir = t._dir.0.join("backups");
    std::fs::create_dir_all(&t.state.config.media_dir).unwrap();
    std::fs::write(t.state.config.media_dir.join("a.jpg"), b"photo").unwrap();
    for i in 0..3 {
        // 檔名精確到秒，先放幾個舊檔模擬過去的備份
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("kitchen-2000010{i}-000000.db")), b"old").unwrap();
    }
    let file = kitchen_backend::backup(&t.db, &t.state.config.media_dir, &dir, 2).await.unwrap();
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".db")).collect();
    assert_eq!(std::fs::read(dir.join("media/a.jpg")).unwrap(), b"photo", "照片也要備份");
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&file.file_name().unwrap().to_string_lossy().to_string()));

    let copy = open_db(file.to_str().unwrap()).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE username = 'amy'").fetch_one(&copy).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn user_edits_own_profile() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (s, v) = t.call("POST", "/api/me/profile", Some(&amy), Some(json!({ "display_name": "  小美  ", "employee_no": " A012 " }))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!((v["user"]["display_name"].as_str(), v["user"]["employee_no"].as_str()), (Some("小美"), Some("A012")));
    // 之後的登入與 /api/me 都是新資料
    let (_, v) = t.login("amy", "password123").await;
    assert_eq!((v["user"]["display_name"].as_str(), v["user"]["employee_no"].as_str()), (Some("小美"), Some("A012")));
    // 員工編號留空 = 清除；名稱不能空白或過長
    let (_, v) = t.call("POST", "/api/me/profile", Some(&amy), Some(json!({ "display_name": "小美", "employee_no": "" }))).await;
    assert!(v["user"]["employee_no"].is_null());
    assert_eq!(t.call("POST", "/api/me/profile", Some(&amy), Some(json!({ "display_name": "   " }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.call("POST", "/api/me/profile", Some(&amy), Some(json!({ "display_name": "x".repeat(51) }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.call("POST", "/api/me/profile", None, Some(json!({ "display_name": "x" }))).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn user_changes_own_password() {
    let t = setup().await;
    let (phone, _) = t.onboard("amy", "member").await;
    let (_, v) = t.login("amy", "password123").await;
    let laptop = v["access_token"].as_str().unwrap().to_string();

    let body = |old: &str, new: &str| Some(json!({ "old_password": old, "new_password": new }));
    let (s, v) = t.call("POST", "/api/me/password", Some(&phone), body("wrong-old-pass", "newpassword1")).await;
    assert_eq!((s, v["message"].as_str()), (StatusCode::BAD_REQUEST, Some("舊密碼不正確")));
    assert_eq!(t.call("POST", "/api/me/password", Some(&phone), body("password123", "short")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::OK, "失敗不改密碼");

    assert_eq!(t.call("POST", "/api/me/password", Some(&phone), body("password123", "newpassword1")).await.0, StatusCode::OK);
    // 這台維持登入，其他裝置被登出
    assert_eq!(t.call("GET", "/api/me", Some(&phone), None).await.0, StatusCode::OK);
    assert_eq!(t.call("GET", "/api/me", Some(&laptop), None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(t.login("amy", "password123").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.login("amy", "newpassword1").await.0, StatusCode::OK);
}
