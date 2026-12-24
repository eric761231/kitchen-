//! 整合測試：耗材庫存數量與「快沒了」提醒。

mod common;

use axum::http::StatusCode;
use common::{TestApp, setup};
use serde_json::{Value, json};

const TISSUE: &str = "/api/stock/%E9%A4%90%E5%B7%BE%E7%B4%99"; // 餐巾紙

async fn put(t: &TestApp, token: &str, body: Value) -> (StatusCode, Value) {
    t.call("PUT", TISSUE, Some(token), Some(body)).await
}

async fn notices(t: &TestApp) -> Vec<String> {
    let rows: Vec<(String,)> = sqlx::query_as("SELECT body FROM messages WHERE sender_id IS NULL ORDER BY seq").fetch_all(&t.state.db).await.unwrap();
    rows.into_iter().map(|r| r.0).collect()
}

#[tokio::test]
async fn low_stock_is_announced_once_until_restocked() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;

    let (s, list) = t.call("GET", "/api/stock", Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(list["items"].as_array().unwrap().iter().all(|i| i["qty"].is_null()));

    let (s, item) = put(&t, &amy, json!({ "qty": 5, "min_qty": 2 })).await;
    assert_eq!((s, item["qty"].as_i64()), (StatusCode::OK, Some(5)));
    assert!(notices(&t).await.is_empty());

    put(&t, &amy, json!({ "delta": -3 })).await;
    put(&t, &amy, json!({ "delta": -1 })).await;
    assert_eq!(notices(&t).await, ["餐巾紙快沒了，剩 2"]);

    put(&t, &amy, json!({ "qty": 10 })).await;
    let (_, item) = put(&t, &amy, json!({ "delta": -99 })).await;
    assert_eq!(item["qty"], 0);
    assert_eq!(notices(&t).await, ["餐巾紙快沒了，剩 2", "餐巾紙沒了"]);
}

#[tokio::test]
async fn new_item_needs_flag_and_bad_numbers_are_rejected() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    assert_eq!(put(&t, &amy, json!({ "qty": -1 })).await.0, StatusCode::BAD_REQUEST);
    let path = "/api/stock/%E9%9B%BB%E6%B1%A0"; // 電池
    assert_eq!(t.call("PUT", path, Some(&amy), Some(json!({ "qty": 1 }))).await.0, StatusCode::NOT_FOUND);
    let (s, item) = t.call("PUT", path, Some(&amy), Some(json!({ "qty": 4, "new": true }))).await;
    assert_eq!((s, item["qty"].as_i64()), (StatusCode::OK, Some(4)));
}
