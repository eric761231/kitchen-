//! 整合測試：選項目錄（餐點／耗材）、拍照辨識、編號與員工編號。

mod common;

use axum::{body::Bytes, http::StatusCode};
use chrono::{Days, Local};
use common::{TestApp, setup, setup_with};
use kitchen_backend::ocr::Ocr;
use serde_json::{Value, json};

fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(400, 300).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn raw(t: &TestApp, path: &str, token: &str, body: Vec<u8>) -> (StatusCode, Value) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = axum::http::Request::builder().method("POST").uri(path).header("authorization", format!("Bearer {token}"));
    let res = t.router.clone().oneshot(req.body(axum::body::Body::from(body)).unwrap()).await.unwrap();
    let status = res.status();
    let bytes: Bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn day(n: u64) -> String {
    (Local::now().date_naive() + Days::new(n)).to_string()
}

fn names(v: &Value) -> Vec<String> {
    v["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn new_names_join_the_menu_and_keep_their_icon() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, v) = t.call("GET", "/api/catalog/snack", Some(&amy), None).await;
    assert!(names(&v).contains(&"蛋糕".to_string()), "餐點選單預置常見餐點");

    // 手動輸入選單沒有的新餐點登記 → 自動加入選單，圖示照使用者選的
    let (s, snack) = t.call("POST", "/api/snacks", Some(&amy), Some(json!({"day": day(3), "item": "車輪餅", "icon": "🎂"}))).await;
    assert_eq!(s, StatusCode::OK, "{snack}");
    assert_eq!((snack["icon"].as_str(), snack["no"].as_i64()), (Some("🎂"), Some(1)));
    let (_, v) = t.call("GET", "/api/catalog/snack", Some(&amy), None).await;
    assert_eq!(names(&v)[0], "車輪餅", "用過的排最前面");

    // 第二次同名：沿用原圖示，不重複，編號遞增；選單裡本來就有的餐點也沿用它的圖示
    let before = names(&t.call("GET", "/api/catalog/snack", Some(&amy), None).await.1).len();
    let (_, snack2) = t.call("POST", "/api/snacks", Some(&amy), Some(json!({"day": day(4), "item": "車輪餅", "icon": "🍞"}))).await;
    assert_eq!((snack2["icon"].as_str(), snack2["no"].as_i64()), (Some("🎂"), Some(2)));
    let (_, cake) = t.call("POST", "/api/snacks", Some(&amy), Some(json!({"day": day(5), "item": "蛋糕", "icon": "🎂"}))).await;
    assert_eq!(cake["icon"], "🍰");
    let (_, v) = t.call("GET", "/api/catalog/snack", Some(&amy), None).await;
    assert_eq!(names(&v).len(), before);

    // 只新增選項；圖示不是 emoji 會被拒絕；不存在的種類是 404
    let (s, item) = t.call("POST", "/api/catalog/snack", Some(&amy), Some(json!({"name": "鬆餅", "icon": "🥞"}))).await;
    assert_eq!((s, item["use_count"].as_i64()), (StatusCode::OK, Some(0)));
    assert_eq!(t.call("POST", "/api/catalog/snack", Some(&amy), Some(json!({"name": "餅乾", "icon": "abc"}))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.call("GET", "/api/catalog/other", Some(&amy), None).await.0, StatusCode::NOT_FOUND);
    assert!(names(&t.call("GET", "/api/catalog/snack", Some(&amy), None).await.1).contains(&"鬆餅".to_string()));
}

#[tokio::test]
async fn supplies_come_from_the_menu_and_new_ones_need_an_explicit_flag() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, v) = t.call("GET", "/api/catalog/supply", Some(&amy), None).await;
    assert_eq!(names(&v).len(), 3, "預置三種耗材");

    // 沒在選單的品項不能直接回報（防打錯字）；帶 new=1 才新增
    assert_eq!(raw(&t, "/api/supplies/%E6%B4%97%E7%A2%97%E7%B2%BE/report", &amy, png()).await.0, StatusCode::BAD_REQUEST);
    let (s, task) = raw(&t, "/api/supplies/%E6%B4%97%E7%A2%97%E7%B2%BE/report?new=true&icon=%F0%9F%A7%BC", &amy, png()).await;
    assert_eq!(s, StatusCode::OK, "{task}");
    assert_eq!((task["icon"].as_str(), task["no"].as_i64(), task["reporter_no"].as_str()), (Some("🧼"), Some(1), Some("amy")));
    let (_, v) = t.call("GET", "/api/catalog/supply", Some(&amy), None).await;
    assert!(names(&v).contains(&"洗碗精".to_string()));
}

#[tokio::test]
async fn employee_number_is_shown_instead_of_username() {
    let t = setup().await;
    let admin = t.onboard("boss", "admin").await.0;
    let (s, inv) = t.call("POST", "/api/admin/users", Some(&admin), Some(json!({"username": "cat", "display_name": "Cat", "role": "member", "employee_no": "A012"}))).await;
    assert_eq!(s, StatusCode::OK, "{inv}");
    let (s, _) = t.redeem(inv["invite_code"].as_str().unwrap(), "correct-horse-1").await;
    assert_eq!(s, StatusCode::OK);
    let (_, login) = t.login("cat", "correct-horse-1").await;
    let cat = login["access_token"].as_str().unwrap().to_string();
    let (_, snack) = t.call("POST", "/api/snacks", Some(&cat), Some(json!({"day": day(2), "item": "蛋糕"}))).await;
    assert_eq!(snack["provider_no"], "A012");
}

#[tokio::test]
async fn recognition_suggests_from_label_text_and_falls_back_quietly() {
    // 辨識關閉：沒有建議，也不是錯誤
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (s, v) = raw(&t, "/api/recognize/snack", &amy, png()).await;
    assert_eq!((s, v["state"].as_str(), v["match"].is_null()), (StatusCode::OK, Some("off"), true));
    assert_eq!(std::fs::read_dir(&t.state.config.media_dir).map_or(0, |d| d.count()), 0, "辨識用的照片不保留");

    // 標籤上有「蛋糕」：選單有就直接選；有更長的名稱（草莓蛋糕）加入選單後優先
    let t = setup_with(|c| c.ocr = Ocr::Fixed("義美 草莓蛋糕 6入 保存期限".into())).await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, v) = raw(&t, "/api/recognize/snack", &amy, png()).await;
    assert_eq!(v["state"], "ok");
    assert_eq!((v["match"]["name"].as_str(), v["match"]["icon"].as_str(), v["match"]["known"].as_bool()), (Some("蛋糕"), Some("🍰"), Some(true)));
    t.call("POST", "/api/catalog/snack", Some(&amy), Some(json!({"name": "草莓蛋糕", "icon": "🍓"}))).await;
    let (_, v) = raw(&t, "/api/recognize/snack", &amy, png()).await;
    assert_eq!((v["match"]["name"].as_str(), v["match"]["known"].as_bool()), (Some("草莓蛋糕"), Some(true)));

    // 選單沒有的東西：用內建詞彙建議名稱與圖示，known 為 false（登記後才加入選單）
    let t = setup_with(|c| c.ocr = Ocr::Fixed("Mr. DONUT 甜甜圈 6入".into())).await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, v) = raw(&t, "/api/recognize/snack", &amy, png()).await;
    assert_eq!((v["match"]["name"].as_str(), v["match"]["icon"].as_str(), v["match"]["known"].as_bool()), (Some("甜甜圈"), Some("🍩"), Some(false)));

    // 沒有可辨識的字：不亂猜
    let t = setup_with(|c| c.ocr = Ocr::Fixed("營養標示 熱量 120 大卡".into())).await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, v) = raw(&t, "/api/recognize/supply", &amy, png()).await;
    assert!(v["match"].is_null());
}
