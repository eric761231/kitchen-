//! 整合測試：冰箱登記、辨識建議、待確認、取走／保留／丟棄與到期提醒。

mod common;

use axum::{body::Bytes, http::StatusCode};
use chrono::{Days, Local, NaiveDate, Timelike};
use common::{TestApp, setup, setup_with};
use kitchen_backend::{fridge, ocr::Ocr};
use serde_json::{Value, json};

fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(400, 300).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn raw(t: &TestApp, method: &str, path: &str, token: &str, body: Vec<u8>) -> (StatusCode, Value) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = axum::http::Request::builder().method(method).uri(path).header("authorization", format!("Bearer {token}"));
    let res = t.router.clone().oneshot(req.body(axum::body::Body::from(body)).unwrap()).await.unwrap();
    let status = res.status();
    let bytes: Bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn in_days(n: i64) -> NaiveDate {
    let today = Local::now().date_naive();
    if n >= 0 { today + Days::new(n as u64) } else { today - Days::new((-n) as u64) }
}

/// 今天上午十點：一定在提醒時間之後
fn ten_am() -> chrono::DateTime<Local> {
    Local::now().with_hour(10).unwrap()
}

async fn draft(t: &TestApp, token: &str) -> Value {
    let (s, v) = raw(t, "POST", "/api/fridge/draft?zone=fridge", token, png()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn confirm(t: &TestApp, token: &str, item: &Value, name: &str, date: Option<NaiveDate>) -> (StatusCode, Value) {
    let path = format!("/api/fridge/{}", item["id"].as_str().unwrap());
    t.call("PUT", &path, Some(token), Some(json!({ "name": name, "zone": "fridge", "expire_on": date }))).await
}

/// 登記一個已確認的物品
async fn register(t: &TestApp, token: &str, name: &str, date: NaiveDate) -> Value {
    let d = draft(t, token).await;
    let (s, v) = confirm(t, token, &d, name, Some(date)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn act(t: &TestApp, token: &str, item: &Value, action: &str, body: Option<Value>) -> (StatusCode, Value) {
    t.call("POST", &format!("/api/fridge/{}/{action}", item["id"].as_str().unwrap()), Some(token), body).await
}

async fn list(t: &TestApp, token: &str) -> Vec<Value> {
    t.call("GET", "/api/fridge", Some(token), None).await.1["items"].as_array().unwrap().clone()
}

async fn chat(t: &TestApp, token: &str) -> Vec<Value> {
    let room = t.call("GET", "/api/rooms", Some(token), None).await.1[0]["id"].as_str().unwrap().to_string();
    t.call("GET", &format!("/api/rooms/{room}/messages"), Some(token), None).await.1["messages"].as_array().unwrap().clone()
}

fn cards(messages: &[Value]) -> Vec<&Value> {
    messages.iter().filter(|m| !m["fridge_item"].is_null()).collect()
}

#[tokio::test]
async fn ocr_off_gives_an_empty_draft_to_fill_in_by_hand() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let d = draft(&t, &amy).await;
    assert_eq!(d["status"], "draft");
    assert_eq!(d["suggestion"]["state"], "off");
    assert!(d["suggestion"]["date"].is_null());
    assert_eq!(t.call("GET", "/api/fridge", Some(&amy), None).await.1["ocr"], false);
}

#[tokio::test]
async fn ocr_suggestion_is_prefilled_only_when_the_label_is_clear() {
    let date = in_days(40);
    let text = format!("製造日期：{}\n有效日期：{}", in_days(-10).format("%Y.%m.%d"), date.format("%Y.%m.%d"));
    let t = setup_with(|c| c.ocr = Ocr::Fixed(text)).await;
    let (amy, _) = t.onboard("amy", "member").await;
    let d = draft(&t, &amy).await;
    assert_eq!(d["suggestion"]["state"], "ok");
    assert_eq!((d["suggestion"]["date"].as_str(), d["suggestion"]["confident"].as_bool()), (Some(date.to_string().as_str()), Some(true)));

    // 兩個沒有標示的日期：不猜，只給候選
    let text = format!("{} {}", in_days(30).format("%Y.%m.%d"), in_days(60).format("%Y.%m.%d"));
    let t = setup_with(|c| c.ocr = Ocr::Fixed(text)).await;
    let (amy, _) = t.onboard("amy", "member").await;
    let d = draft(&t, &amy).await;
    assert!(d["suggestion"]["date"].is_null());
    assert_eq!(d["suggestion"]["confident"], false);
    assert_eq!(d["suggestion"]["candidates"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn draft_is_private_until_confirmed_and_unknown_date_goes_to_review() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let d = draft(&t, &amy).await;
    assert_eq!(list(&t, &amy).await.len(), 1);
    assert!(list(&t, &bob).await.is_empty(), "草稿只有本人看得到");
    assert_eq!(act(&t, &bob, &d, "take", None).await.0, StatusCode::NOT_FOUND);

    // 不確定到期日：進待確認，大家看得到，但不會提醒
    let (s, v) = confirm(&t, &amy, &d, "優格", None).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("review")), "{v}");
    assert_eq!(list(&t, &bob).await.len(), 1);
    assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 0);

    // 補上日期後變成已登記；已登記的物品不能再清掉日期
    let (_, v) = confirm(&t, &amy, &d, "優格", Some(in_days(20))).await;
    assert_eq!(v["status"], "active");
    let (s, v) = confirm(&t, &amy, &d, "優格", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    // 別人不能改
    assert_eq!(confirm(&t, &bob, &d, "改名", Some(in_days(5))).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn validation() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let d = draft(&t, &amy).await;
    for (name, date) in [("", Some(in_days(5))), ("   ", Some(in_days(5))), (&"長".repeat(31), Some(in_days(5))), ("優格", Some(in_days(-500))), ("優格", Some(in_days(4000)))] {
        assert_eq!(confirm(&t, &amy, &d, name, date).await.0, StatusCode::BAD_REQUEST, "{name} {date:?}");
    }
    let path = format!("/api/fridge/{}", d["id"].as_str().unwrap());
    let (s, _) = t.call("PUT", &path, Some(&amy), Some(json!({ "name": "優格", "zone": "garage", "expire_on": null }))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(raw(&t, "POST", "/api/fridge/draft?zone=garage", &amy, png()).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(raw(&t, "POST", "/api/fridge/draft", &amy, b"not an image".to_vec()).await.0, StatusCode::BAD_REQUEST);
    let (s, _) = t.call("GET", "/api/fridge", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn draft_limit_and_cancel_removes_the_photo() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let first = draft(&t, &amy).await;
    for _ in 1..10 {
        draft(&t, &amy).await;
    }
    assert_eq!(raw(&t, "POST", "/api/fridge/draft", &amy, png()).await.0, StatusCode::CONFLICT);

    let media = t.state.config.media_dir.join(format!("{}.jpg", first["image_id"].as_str().unwrap()));
    assert!(media.exists());
    let (s, _) = t.call("DELETE", &format!("/api/fridge/{}", first["id"].as_str().unwrap()), Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!media.exists(), "取消草稿要一併刪掉照片");
    assert_eq!(draft(&t, &amy).await["status"], "draft");
}

#[tokio::test]
async fn owner_can_take_keep_and_undo() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let item = register(&t, &amy, "優格", in_days(2)).await;

    // 別人不能拿走、也不能延長還沒過期的東西
    assert_eq!(act(&t, &bob, &item, "take", None).await.0, StatusCode::CONFLICT);
    assert_eq!(act(&t, &bob, &item, "keep", Some(json!({ "until": in_days(9) }))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(act(&t, &bob, &item, "discard", None).await.0, StatusCode::CONFLICT);

    let (s, v) = act(&t, &amy, &item, "keep", Some(json!({ "until": in_days(9) }))).await;
    assert_eq!((s, v["expire_on"].as_str()), (StatusCode::OK, Some(in_days(9).to_string().as_str())), "{v}");
    assert_eq!(act(&t, &amy, &item, "keep", Some(json!({ "until": in_days(-1) }))).await.0, StatusCode::BAD_REQUEST);

    let (s, v) = act(&t, &amy, &item, "take", None).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("taken")), "{v}");
    assert!(list(&t, &bob).await.is_empty());
    // 連按兩次視為成功；別人看到的是「已被拿走」
    assert_eq!(act(&t, &amy, &item, "take", None).await.0, StatusCode::OK);
    let (s, v) = act(&t, &bob, &item, "take", None).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert!(v["error"].as_str().unwrap_or_default().contains("拿走") || v.to_string().contains("拿走"), "{v}");

    // 只有本人能復原
    assert_eq!(act(&t, &bob, &item, "undo", None).await.0, StatusCode::CONFLICT);
    let (s, v) = act(&t, &amy, &item, "undo", None).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("active")), "{v}");
    assert_eq!(list(&t, &bob).await.len(), 1);
    assert_eq!(act(&t, &amy, &item, "undo", None).await.0, StatusCode::CONFLICT);

    // 超過兩分鐘就不能復原
    act(&t, &amy, &item, "take", None).await;
    sqlx::query("UPDATE fridge_items SET ended_at = ?").bind(kitchen_backend::db::ts(chrono::Utc::now() - chrono::Duration::minutes(3))).execute(&t.db).await.unwrap();
    assert_eq!(act(&t, &amy, &item, "undo", None).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn others_may_discard_only_expired_items_and_the_owner_is_told() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let fresh = register(&t, &amy, "牛奶", in_days(3)).await;
    let old = register(&t, &amy, "優格", in_days(-2)).await;

    assert_eq!(act(&t, &bob, &fresh, "discard", None).await.0, StatusCode::CONFLICT);
    assert_eq!(act(&t, &bob, &old, "take", None).await.0, StatusCode::CONFLICT, "別人不能「拿走」，只能丟過期的");
    let (s, v) = act(&t, &bob, &old, "discard", None).await;
    assert_eq!((s, v["status"].as_str(), v["ended_by_name"].as_str()), (StatusCode::OK, Some("discarded"), Some("bob 名稱")), "{v}");
    // 重複按不會再通知一次
    assert_eq!(act(&t, &bob, &old, "discard", None).await.0, StatusCode::OK);
    let told: Vec<_> = chat(&t, &amy).await.into_iter().filter(|m| m["body"].as_str().is_some_and(|b| b.contains("bob 名稱把「優格」丟掉了"))).collect();
    assert_eq!(told.len(), 1);

    // 物主與管理者隨時可以丟
    assert_eq!(act(&t, &amy, &fresh, "discard", None).await.1["status"], "discarded");
    let other = register(&t, &amy, "起司", in_days(10)).await;
    assert_eq!(act(&t, &boss, &other, "discard", None).await.0, StatusCode::OK);
    assert!(list(&t, &amy).await.is_empty());
}

#[tokio::test]
async fn reminder_is_sent_once_per_stage_and_resets_when_the_date_changes() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let item = register(&t, &amy, "優格", in_days(1)).await;
    register(&t, &bob, "牛奶", in_days(30)).await;

    // 早上九點以前不提醒
    let early = Local::now().with_hour(8).unwrap();
    assert_eq!(fridge::sweep(&t.state, early).await.unwrap(), 0);

    assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 1);
    let messages = chat(&t, &bob).await;
    let found = cards(&messages);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["body"], "amy 名稱的「優格」明天到期");
    assert!(found[0]["sender_id"].is_null());
    assert_eq!(found[0]["fridge_item"]["id"], item["id"]);

    // 同一階段重複檢查（排程每 10 分鐘一次）不會重複通知
    for _ in 0..3 {
        assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 0);
    }
    // 同時跑兩次也只會通知一次
    let (a, b) = tokio::join!(fridge::sweep(&t.state, ten_am()), fridge::sweep(&t.state, ten_am()));
    assert_eq!(a.unwrap() + b.unwrap(), 0);

    // 隔天：階段變成「已過期」，再通知一次
    let tomorrow = ten_am() + chrono::Duration::days(2);
    assert_eq!(fridge::sweep(&t.state, tomorrow).await.unwrap(), 1);
    assert_eq!(fridge::sweep(&t.state, tomorrow).await.unwrap(), 0);
    let messages = chat(&t, &amy).await;
    let bodies: Vec<&str> = cards(&messages).iter().map(|m| m["body"].as_str().unwrap()).collect();
    assert_eq!(bodies, ["amy 名稱的「優格」明天到期", "amy 名稱的「優格」已過期1天"]);

    // 保留（延長）之後重新計算：新的日期快到時又會提醒
    act(&t, &amy, &item, "keep", Some(json!({ "until": in_days(1) }))).await;
    assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 1);
}

#[tokio::test]
async fn taken_items_are_not_reminded_until_restored() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let item = register(&t, &amy, "優格", in_days(0)).await;
    act(&t, &amy, &item, "take", None).await;
    assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 0);
    // 復原後恢復提醒
    act(&t, &amy, &item, "undo", None).await;
    assert_eq!(fridge::sweep(&t.state, ten_am()).await.unwrap(), 1);
    let messages = chat(&t, &amy).await;
    assert_eq!(cards(&messages)[0]["body"], "amy 名稱的「優格」今天到期");
}

#[tokio::test]
async fn stale_drafts_are_purged_with_their_photos() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let old = draft(&t, &amy).await;
    let fresh = draft(&t, &amy).await;
    let id: uuid::Uuid = old["id"].as_str().unwrap().parse().unwrap();
    sqlx::query("UPDATE fridge_items SET created_at = ? WHERE id = ?").bind(kitchen_backend::db::ts(chrono::Utc::now() - chrono::Duration::hours(25))).bind(kitchen_backend::db::id(id)).execute(&t.db).await.unwrap();

    fridge::sweep(&t.state, Local::now().with_hour(3).unwrap()).await.unwrap();
    let files = |item: &Value| t.state.config.media_dir.join(format!("{}.jpg", item["image_id"].as_str().unwrap())).exists();
    assert!(!files(&old));
    assert!(files(&fresh));
    assert_eq!(list(&t, &amy).await.len(), 1);
}

#[tokio::test]
async fn card_follows_the_item_and_internal_sweep_works() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let item = register(&t, &amy, "優格", in_days(0)).await;
    let (s, v) = t
        .call("POST", "/internal/fridge/sweep", None, None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{v}");
    // 內部 API 的時間用真實時鐘，這裡只確認有金鑰時能呼叫（提醒時間以前回 0）
    use tower::ServiceExt;
    let req = axum::http::Request::builder().method("POST").uri("/internal/fridge/sweep").header("x-internal-key", "test-internal-key-123456").body(axum::body::Body::empty()).unwrap();
    assert_eq!(t.router.clone().oneshot(req).await.unwrap().status(), StatusCode::OK);

    fridge::sweep(&t.state, ten_am()).await.unwrap();
    act(&t, &amy, &item, "take", None).await;
    let messages = chat(&t, &amy).await;
    assert_eq!(cards(&messages)[0]["fridge_item"]["status"], "taken", "卡片要反映物品現在的狀態");
}

#[tokio::test]
async fn archive_lists_taken_and_discarded_items_newest_first() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let archive = |token: String| {
        let t = &t;
        async move { t.call("GET", "/api/fridge/archive", Some(&token), None).await }
    };
    let (s, v) = archive(amy.clone()).await;
    assert_eq!((s, v["items"].as_array().unwrap().len()), (StatusCode::OK, 0));

    let yogurt = register(&t, &amy, "優格", in_days(2)).await;
    let milk = register(&t, &amy, "牛奶", in_days(5)).await;
    register(&t, &amy, "起司", in_days(9)).await; // 還在冰箱：不在歸檔
    act(&t, &amy, &yogurt, "take", None).await;
    sqlx::query("UPDATE fridge_items SET ended_at = ? WHERE name = '優格'").bind(kitchen_backend::db::ts(chrono::Utc::now() - chrono::Duration::hours(1))).execute(&t.db).await.unwrap();
    sqlx::query("UPDATE fridge_items SET expire_on = ? WHERE name = '牛奶'").bind(kitchen_backend::db::day(in_days(-1))).execute(&t.db).await.unwrap();
    assert_eq!(act(&t, &bob, &milk, "discard", None).await.0, StatusCode::OK);

    // 所有同事都看得到；最近處理的在前，並帶有處理的人
    let (_, v) = archive(bob).await;
    let items = v["items"].as_array().unwrap();
    let got: Vec<(&str, &str)> = items.iter().map(|i| (i["name"].as_str().unwrap(), i["status"].as_str().unwrap())).collect();
    assert_eq!(got, [("牛奶", "discarded"), ("優格", "taken")]);
    assert_eq!(items[0]["ended_by_name"], "bob 名稱");
    assert_eq!(t.call("GET", "/api/fridge/archive", None, None).await.0, StatusCode::UNAUTHORIZED);

    // 清除：還在冰箱的不能清；沒有關係的人不能清別人的；本人清掉後從歸檔消失，聊天卡片仍在
    let cheese = list(&t, &amy).await[0].clone();
    assert_eq!(t.call("POST", &format!("/api/fridge/{}/clear", cheese["id"].as_str().unwrap()), Some(&amy), None).await.0, StatusCode::CONFLICT);
    let (carol, _) = t.onboard("carol", "member").await;
    let yid = yogurt["id"].as_str().unwrap();
    assert_eq!(t.call("POST", &format!("/api/fridge/{yid}/clear"), Some(&carol), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(t.call("POST", &format!("/api/fridge/{yid}/clear"), Some(&amy), None).await.0, StatusCode::OK);
    let (_, v) = archive(amy.clone()).await;
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(item_status(&t, yid).await, "taken");

    // 全部清除：只清自己相關的（carol 沒有）；amy 清掉剩下的
    let (_, v) = t.call("POST", "/api/fridge/archive/clear", Some(&carol), None).await;
    assert_eq!(v["cleared"], 0);
    let (_, v) = t.call("POST", "/api/fridge/archive/clear", Some(&amy), None).await;
    assert_eq!(v["cleared"], 1);
    assert!(archive(amy).await.1["items"].as_array().unwrap().is_empty());
}

async fn item_status(t: &TestApp, id: &str) -> String {
    sqlx::query_as::<_, (String,)>("SELECT status FROM fridge_items WHERE id = ?").bind(kitchen_backend::db::id(uuid::Uuid::parse_str(id).unwrap())).fetch_one(&t.db).await.unwrap().0
}

#[tokio::test]
async fn registering_without_a_photo_works() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (s, item) = raw(&t, "POST", "/api/fridge/draft?zone=fridge", &amy, Vec::new()).await;
    assert_eq!(s, StatusCode::OK, "{item}");
    assert!(item["image_id"].is_null() && item["image_width"].is_null());
    let (s, saved) = confirm(&t, &amy, &item, "優格", Some(Local::now().date_naive())).await;
    assert_eq!((s, saved["status"].as_str()), (StatusCode::OK, Some("active")), "{saved}");
}
