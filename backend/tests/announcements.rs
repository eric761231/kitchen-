//! 整合測試：佈達新增、完成、改回，以及聊天 # 指令。

mod common;

use axum::http::StatusCode;
use common::{TestApp, setup};
use serde_json::json;
use uuid::Uuid;

async fn room_id(t: &TestApp, token: &str) -> String {
    t.call("GET", "/api/rooms", Some(token), None).await.1[0]["id"].as_str().unwrap().to_string()
}

async fn send(t: &TestApp, token: &str, room: &str, body: &str) {
    let (s, v) = t
        .call("POST", &format!("/api/rooms/{room}/messages"), Some(token), Some(json!({ "client_id": Uuid::new_v4(), "body": body })))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn items(t: &TestApp, token: &str) -> Vec<serde_json::Value> {
    let (s, v) = t.call("GET", "/api/announcements", Some(token), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["items"].as_array().unwrap().clone()
}

async fn todos(t: &TestApp, token: &str) -> Vec<serde_json::Value> {
    let (s, v) = t.call("GET", "/api/todos", Some(token), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["items"].as_array().unwrap().clone()
}

async fn assistant_bodies(t: &TestApp) -> Vec<String> {
    let rows: Vec<(String,)> = sqlx::query_as("SELECT body FROM messages WHERE sender_id IS NULL ORDER BY seq").fetch_all(&t.state.db).await.unwrap();
    rows.into_iter().map(|r| r.0).collect()
}

#[tokio::test]
async fn announcements_require_login() {
    let t = setup().await;
    assert_eq!(t.call("GET", "/api/announcements", None, None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn manual_create_done_and_reopen() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;

    assert_eq!(t.call("POST", "/api/announcements", Some(&amy), Some(json!({ "body": "   " }))).await.0, StatusCode::BAD_REQUEST);

    let (s, created) = t.call("POST", "/api/announcements", Some(&amy), Some(json!({ "body": "廚餘機不能丟骨頭" }))).await;
    assert_eq!(s, StatusCode::OK, "{created}");
    assert_eq!(created["status"], "pending");
    assert_eq!(created["source"], "manual");
    let id = created["id"].as_str().unwrap();

    let (s, done) = t.call("POST", &format!("/api/announcements/{id}/done"), Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "done");
    assert_eq!(done["done_by_name"], "amy 名稱");

    let (s, again) = t.call("POST", &format!("/api/announcements/{id}/done"), Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK, "{again}");
    assert_eq!(again["status"], "done");

    let (s, open) = t.call("POST", &format!("/api/announcements/{id}/reopen"), Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK, "{open}");
    assert_eq!(open["status"], "pending");
    assert!(open["done_by_name"].is_null());
}

#[tokio::test]
async fn chat_record_command_creates_pending_item() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let room = room_id(&t, &amy).await;

    send(&t, &amy, &room, "今天天氣很好").await;
    assert!(items(&t, &amy).await.is_empty());

    send(&t, &amy, &room, "紀錄 提醒大家廚餘機不能丟骨頭").await;
    assert!(items(&t, &amy).await.is_empty());

    send(&t, &amy, &room, "#").await;
    assert!(items(&t, &amy).await.is_empty());
    assert_eq!(assistant_bodies(&t).await, ["請在 # 後面寫要佈達的事項"]);

    send(&t, &amy, &room, "#提醒大家廚餘機不能丟骨頭").await;
    let list = items(&t, &amy).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["body"], "提醒大家廚餘機不能丟骨頭");
    assert_eq!(list[0]["source"], "chat");
    assert_eq!(list[0]["status"], "pending");
    assert!(todos(&t, &amy).await.is_empty());
    assert_eq!(assistant_bodies(&t).await.last().unwrap(), "已記下待佈達：提醒大家廚餘機不能丟骨頭");

    send(&t, &amy, &room, "＃：下班記得關燈").await;
    assert_eq!(items(&t, &amy).await.len(), 2);
}

#[tokio::test]
async fn resent_chat_command_does_not_duplicate() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let room = room_id(&t, &amy).await;
    let client_id = Uuid::new_v4();
    let body = json!({ "client_id": client_id, "body": "#廚餘機不能丟骨頭" });
    assert_eq!(t.call("POST", &format!("/api/rooms/{room}/messages"), Some(&amy), Some(body.clone())).await.0, StatusCode::OK);
    assert_eq!(t.call("POST", &format!("/api/rooms/{room}/messages"), Some(&amy), Some(body)).await.0, StatusCode::OK);
    assert_eq!(items(&t, &amy).await.len(), 1);
}
