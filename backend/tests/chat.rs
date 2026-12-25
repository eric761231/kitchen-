//! 整合測試：聊天室、已讀、補訊息、WebSocket 與 Web Push。

mod common;

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use common::{TestApp, setup};
use futures_util::{SinkExt, StreamExt};
use kitchen_backend::chat;
use p256::elliptic_curve::{Generate, sec1::ToSec1Point};
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use uuid::Uuid;

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

const WAIT: Duration = Duration::from_secs(5);

async fn room(t: &TestApp, token: &str) -> Value {
    let (s, v) = t.call("GET", "/api/rooms", Some(token), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v.as_array().unwrap().len(), 1, "只有一個對話：群組與小助手合併");
    v[0].clone()
}

async fn room_id(t: &TestApp, token: &str) -> String {
    room(t, token).await["id"].as_str().unwrap().to_string()
}

async fn send(t: &TestApp, token: &str, room: &str, body: &str) -> Value {
    let (s, v) = t
        .call("POST", &format!("/api/rooms/{room}/messages"), Some(token), Some(json!({ "client_id": Uuid::new_v4(), "body": body })))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn user_id(t: &TestApp, token: &str) -> Uuid {
    t.call("GET", "/api/me", Some(token), None).await.1["user"]["id"].as_str().unwrap().parse().unwrap()
}

async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

async fn connect(addr: &str, token: &str) -> Ws {
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws")).await.unwrap();
    ws.send(Message::text(json!({ "type": "auth", "token": token }).to_string())).await.unwrap();
    ws
}

/// 下一個 JSON 事件（略過 ping）；連線關閉時回傳 `{"closed": 關閉碼}`
async fn next_event(ws: &mut Ws) -> Value {
    loop {
        match timeout(WAIT, ws.next()).await.expect("等不到事件") {
            Some(Ok(Message::Text(t))) => return serde_json::from_str(&t).unwrap(),
            Some(Ok(Message::Close(f))) => return json!({ "closed": f.map(|f| u16::from(f.code)) }),
            Some(Ok(_)) => {}
            other => panic!("連線異常結束：{other:?}"),
        }
    }
}

// ---------- 訊息與已讀 ----------

#[tokio::test]
async fn message_reaches_others_with_unread_and_read_state() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let group = room_id(&t, &amy).await;
    assert_eq!(group, room_id(&t, &bob).await, "大家在同一個群組");

    let m = send(&t, &amy, &group, "  咖啡豆快沒了 ").await;
    assert_eq!(m["body"], "咖啡豆快沒了");
    assert_eq!(m["sender_name"], "amy 名稱");

    let r = room(&t, &bob).await;
    assert_eq!(r["unread"], 1);
    assert_eq!(r["last_message"]["body"], "咖啡豆快沒了");
    assert_eq!(room(&t, &amy).await["unread"], 0, "自己發的不算未讀");

    // 已讀超過最後一則也只會標到最後一則
    let (s, _) = t.call("POST", &format!("/api/rooms/{group}/read"), Some(&bob), Some(json!({ "seq": 9999 }))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(room(&t, &bob).await["unread"], 0);
    send(&t, &amy, &group, "第二則").await;
    assert_eq!(room(&t, &bob).await["unread"], 1);
}

#[tokio::test]
async fn resending_same_client_id_does_not_duplicate() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let group = room_id(&t, &amy).await;
    let req = json!({ "client_id": Uuid::new_v4(), "body": "hi" });
    let path = format!("/api/rooms/{group}/messages");
    let (_, a) = t.call("POST", &path, Some(&amy), Some(req.clone())).await;
    let (s, b) = t.call("POST", &path, Some(&amy), Some(req)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(a["seq"], b["seq"]);
    let (_, page) = t.call("GET", &path, Some(&amy), None).await;
    assert_eq!(page["messages"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn catch_up_and_history_paging() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let group = room_id(&t, &amy).await;
    let mut seqs = Vec::new();
    for i in 0..60 {
        seqs.push(send(&t, &amy, &group, &format!("m{i}")).await["seq"].as_i64().unwrap());
    }
    let get = async |q: String| {
        let v = t.call("GET", &format!("/api/rooms/{group}/messages{q}"), Some(&amy), None).await.1;
        let got: Vec<i64> = v["messages"].as_array().unwrap().iter().map(|m| m["seq"].as_i64().unwrap()).collect();
        (got, v["has_more"].as_bool().unwrap())
    };
    assert_eq!(get(String::new()).await, (seqs[10..].to_vec(), true), "預設取最新一頁");
    assert_eq!(get(format!("?before={}", seqs[10])).await, (seqs[..10].to_vec(), false));
    assert_eq!(get(format!("?after={}", seqs[4])).await, (seqs[5..55].to_vec(), true), "補訊息要從最舊的開始，不能跳過中間");
    assert_eq!(get(format!("?after={}", seqs[59])).await, (vec![], false));
}

#[tokio::test]
async fn invalid_messages_rejected() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let group = room_id(&t, &amy).await;
    for body in ["   ".to_string(), "字".repeat(4001)] {
        let (s, _) = t.call("POST", &format!("/api/rooms/{group}/messages"), Some(&amy), Some(json!({ "client_id": Uuid::new_v4(), "body": body }))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    let path = format!("/api/rooms/{}/messages", Uuid::new_v4());
    assert_eq!(t.call("GET", &path, Some(&amy), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(t.call("GET", &format!("/api/rooms/{group}/messages"), None, None).await.0, StatusCode::UNAUTHORIZED)
}

#[tokio::test]
async fn assistant_speaks_in_group_but_only_notifies_the_person_concerned() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let (mut amy_phone, mut bob_phone) = (Phone::new(StatusCode::CREATED).await, Phone::new(StatusCode::CREATED).await);
    amy_phone.subscribe(&t, &amy).await;
    bob_phone.subscribe(&t, &bob).await;

    chat::post_assistant_message(&t.state, "小美的優格明天到期", Some(user_id(&t, &amy).await)).await.unwrap();
    assert_eq!(amy_phone.next().await.1["title"], "小助手");
    bob_phone.expect_silence().await;
    let r = room(&t, &bob).await;
    assert_eq!((r["unread"].as_i64(), r["last_message"]["sender_name"].as_str()), (Some(1), Some("小助手")), "群組裡大家都看得到");

    chat::post_assistant_message(&t.state, "明天是點心日", None).await.unwrap();
    assert_eq!(amy_phone.next().await.1["body"], "明天是點心日");
    assert_eq!(bob_phone.next().await.1["body"], "明天是點心日");
}

// ---------- 照片 ----------

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn raw(t: &TestApp, method: &str, path: &str, token: Option<&str>, body: Vec<u8>) -> (StatusCode, Bytes) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder().method(method).uri(path);
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let res = t.router.clone().oneshot(req.body(axum::body::Body::from(body)).unwrap()).await.unwrap();
    (res.status(), res.into_body().collect().await.unwrap().to_bytes())
}

#[tokio::test]
async fn photo_is_shrunk_and_requires_login() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let mut phone = Phone::new(StatusCode::CREATED).await;
    phone.subscribe(&t, &bob).await;
    let group = room_id(&t, &amy).await;
    let path = format!("/api/rooms/{group}/images?client_id={}", Uuid::new_v4());

    let (s, b) = raw(&t, "POST", &path, Some(&amy), png(3200, 1600)).await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let m: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!((m["image_width"].as_i64(), m["image_height"].as_i64()), (Some(1600), Some(800)));
    assert_eq!(phone.next().await.1["body"], "amy 名稱：傳了一張照片");

    let url = format!("/api/images/{}", m["image_id"].as_str().unwrap());
    let (s, full) = raw(&t, "GET", &url, Some(&bob), vec![]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(image::load_from_memory(&full).unwrap().width(), 1600);
    let (_, thumb) = raw(&t, "GET", &format!("{url}?thumb=true"), Some(&bob), vec![]).await;
    assert_eq!(image::load_from_memory(&thumb).unwrap().width(), 640);
    assert_eq!(raw(&t, "GET", &url, None, vec![]).await.0, StatusCode::UNAUTHORIZED, "未登入不能看照片");

    // 重送同一張：不重複建立，也不留下多餘的檔案
    let (_, again) = raw(&t, "POST", &path, Some(&amy), png(3200, 1600)).await;
    assert_eq!(serde_json::from_slice::<Value>(&again).unwrap()["seq"], m["seq"]);
    assert_eq!(std::fs::read_dir(&t.state.config.media_dir).unwrap().count(), 2);
}

#[tokio::test]
async fn non_image_upload_rejected() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let path = format!("/api/rooms/{}/images?client_id={}", room_id(&t, &amy).await, Uuid::new_v4());
    assert_eq!(raw(&t, "POST", &path, Some(&amy), b"<svg onload=alert(1)>".to_vec()).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(raw(&t, "POST", &path, Some(&amy), vec![0; 16 * 1024 * 1024]).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(raw(&t, "POST", &path, None, png(1, 1)).await.0, StatusCode::UNAUTHORIZED);
}

// ---------- WebSocket ----------

#[tokio::test]
async fn websocket_delivers_messages_and_reads() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let group = room_id(&t, &amy).await;
    let addr = serve(t.router.clone()).await;
    let mut ws = connect(&addr, &bob).await;
    assert_eq!(next_event(&mut ws).await["type"], "ready");

    chat::post_assistant_message(&t.state, "酒精已到貨", None).await.unwrap();
    let e = next_event(&mut ws).await;
    assert_eq!((e["message"]["sender_id"].is_null(), e["message"]["body"].as_str()), (true, Some("酒精已到貨")));
    send(&t, &amy, &group, "哈囉").await;
    let e = next_event(&mut ws).await;
    assert_eq!((e["type"].as_str(), e["message"]["body"].as_str()), (Some("message"), Some("哈囉")));
    let e = next_event(&mut ws).await;
    assert_eq!((e["type"].as_str(), e["user_id"].as_str().unwrap().parse()), (Some("read"), Ok(user_id(&t, &amy).await)));
}

#[tokio::test]
async fn websocket_rejects_bad_token() {
    let t = setup().await;
    let addr = serve(t.router.clone()).await;
    assert_eq!(next_event(&mut connect(&addr, "garbage").await).await["closed"], 4401);
}

#[tokio::test]
async fn revoked_device_is_disconnected_immediately() {
    let t = setup().await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let addr = serve(t.router.clone()).await;
    let mut amy_ws = connect(&addr, &amy).await;
    let mut bob_ws = connect(&addr, &bob).await;
    next_event(&mut amy_ws).await;
    next_event(&mut bob_ws).await;

    let device = t.call("GET", "/api/me", Some(&amy), None).await.1["device_id"].as_str().unwrap().to_string();
    t.call("POST", &format!("/api/admin/devices/{device}/revoke"), Some(&boss), None).await;
    assert_eq!(next_event(&mut amy_ws).await["closed"], 4401);

    let bob_id = user_id(&t, &bob).await;
    t.call("POST", &format!("/api/admin/users/{bob_id}/disable"), Some(&boss), None).await;
    assert_eq!(next_event(&mut bob_ws).await["closed"], 4401, "停用帳號也要斷線");
}

// ---------- Web Push ----------

struct Phone {
    secret: p256::SecretKey,
    auth: [u8; 16],
    endpoint: String,
    received: mpsc::UnboundedReceiver<(HeaderMap, Bytes)>,
}

impl Phone {
    /// 模擬推播服務＋手機：收下推播並能解密
    async fn new(status: StatusCode) -> Self {
        let (tx, received) = mpsc::unbounded_channel();
        let handler = move |State(tx): State<Arc<mpsc::UnboundedSender<(HeaderMap, Bytes)>>>, h: HeaderMap, b: Bytes| async move {
            let _ = tx.send((h, b));
            status
        };
        let addr = serve(Router::new().route("/push/abc", post(handler)).with_state(Arc::new(tx))).await;
        Self { secret: p256::SecretKey::generate(), auth: *b"0123456789abcdef", endpoint: format!("http://{addr}/push/abc"), received }
    }

    fn subscription(&self) -> Value {
        json!({ "subscription": {
            "endpoint": self.endpoint,
            "p256dh": B64.encode(self.secret.public_key().as_affine().to_sec1_point(false).as_bytes()),
            "auth": B64.encode(self.auth),
        }})
    }

    async fn subscribe(&self, t: &TestApp, token: &str) {
        let (s, v) = t.call("PUT", "/api/me/push-subscription", Some(token), Some(self.subscription())).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    async fn next(&mut self) -> (HeaderMap, Value) {
        let (h, b) = timeout(WAIT, self.received.recv()).await.expect("等不到推播").unwrap();
        let plain = web_push_native::decrypt(b.to_vec(), &self.secret, &self.auth).unwrap();
        (h, serde_json::from_slice(&plain).unwrap())
    }

    async fn expect_silence(&mut self) {
        assert!(timeout(Duration::from_millis(400), self.received.recv()).await.is_err(), "不應收到推播");
    }
}

#[tokio::test]
async fn push_is_encrypted_signed_and_skips_sender() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let (mut amy_phone, mut bob_phone) = (Phone::new(StatusCode::CREATED).await, Phone::new(StatusCode::CREATED).await);
    amy_phone.subscribe(&t, &amy).await;
    bob_phone.subscribe(&t, &bob).await;
    let group = room_id(&t, &amy).await;
    send(&t, &amy, &group, "酒精用完了").await;

    let (headers, note) = bob_phone.next().await;
    assert_eq!(note, json!({ "title": "飽胃站", "body": "amy 名稱：酒精用完了", "room_id": group }));
    assert_eq!(headers["content-encoding"], "aes128gcm");
    amy_phone.expect_silence().await;

    // 用公開金鑰驗證 VAPID 簽章
    use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
    let public = t.call("GET", "/api/push/config", Some(&bob), None).await.1["public_key"].as_str().unwrap().to_string();
    let (jwt, k) = headers["authorization"].to_str().unwrap().strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
    assert_eq!(k, public);
    let (signed, sig) = jwt.rsplit_once('.').unwrap();
    let key = VerifyingKey::from_sec1_bytes(&B64.decode(&public).unwrap()).unwrap();
    key.verify(signed.as_bytes(), &Signature::from_slice(&B64.decode(sig).unwrap()).unwrap()).unwrap();
    let claims: Value = serde_json::from_slice(&B64.decode(signed.split_once('.').unwrap().1).unwrap()).unwrap();
    assert_eq!(claims["aud"], bob_phone.endpoint.strip_suffix("/push/abc").unwrap());
}

#[tokio::test]
async fn no_push_while_app_is_on_screen() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let mut phone = Phone::new(StatusCode::CREATED).await;
    phone.subscribe(&t, &bob).await;
    let group = room_id(&t, &amy).await;
    let addr = serve(t.router.clone()).await;
    let mut ws = connect(&addr, &bob).await;
    next_event(&mut ws).await;

    ws.send(Message::text(r#"{"type":"visible","visible":true}"#)).await.unwrap();
    assert_eq!(next_event(&mut ws).await["type"], "pong");
    send(&t, &amy, &group, "在畫面上").await;
    phone.expect_silence().await;

    // 切到背景：連線還在，也要改發推播
    ws.send(Message::text(r#"{"type":"visible","visible":false}"#)).await.unwrap();
    while next_event(&mut ws).await["type"] != "pong" {}
    send(&t, &amy, &group, "在背景").await;
    assert_eq!(phone.next().await.1["body"], "amy 名稱：在背景");
}

#[tokio::test]
async fn expired_subscription_is_removed_and_logged() {
    let t = setup().await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let mut phone = Phone::new(StatusCode::GONE).await;
    phone.subscribe(&t, &amy).await;
    let enabled = async || {
        let v = t.call("GET", "/api/admin/devices", Some(&boss), None).await.1;
        v.as_array().unwrap().iter().find(|d| d["display_name"] == "amy 名稱").unwrap()["push_enabled"].as_bool().unwrap()
    };
    assert!(enabled().await);
    let (s, _) = t.call("POST", "/api/me/push-test", Some(&amy), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "測試推播要回報失敗");
    phone.next().await;
    assert!(!enabled().await);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM push_failures").fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn push_stops_after_revoke_and_when_browser_changes_user() {
    let t = setup().await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let mut phone = Phone::new(StatusCode::CREATED).await;
    let group = room_id(&t, &boss).await;

    // 同一個瀏覽器先後登入 amy、bob：只會收到一次，不會重複
    phone.subscribe(&t, &amy).await;
    phone.subscribe(&t, &bob).await;
    send(&t, &boss, &group, "一").await;
    phone.next().await;
    phone.expect_silence().await;

    assert_eq!(t.call("POST", "/api/auth/logout", Some(&bob), None).await.0, StatusCode::OK);
    send(&t, &boss, &group, "二").await;
    phone.expect_silence().await;
}

#[tokio::test]
async fn malformed_subscription_rejected() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let sub = json!({ "subscription": { "endpoint": "https://fcm.googleapis.com/x", "p256dh": "AAAA", "auth": "AAAA" } });
    assert_eq!(t.call("PUT", "/api/me/push-subscription", Some(&amy), Some(sub)).await.0, StatusCode::BAD_REQUEST);
}

// ---------- 缺貨通報 ----------

async fn report(t: &TestApp, token: &str, item: &str) -> (StatusCode, Value) {
    let path = format!("/api/supplies/{}/report", urlencoding(item));
    let (s, b) = raw(t, "POST", &path, Some(token), png(800, 600)).await;
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

fn urlencoding(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

async fn step(t: &TestApp, token: &str, task: &Value, action: &str) -> (StatusCode, Value) {
    t.call("POST", &format!("/api/tasks/{}/{action}", task["id"].as_str().unwrap()), Some(token), None).await
}

#[tokio::test]
async fn report_without_photo_is_accepted() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let path = format!("/api/supplies/{}/report", urlencoding("餐巾紙"));
    let (s, b) = raw(&t, "POST", &path, Some(&amy), Vec::new()).await;
    assert_eq!(s, StatusCode::OK);
    let task: Value = serde_json::from_slice(&b).unwrap();
    assert!(task["image_id"].is_null());
    assert_eq!(task["status"], "pending");
}

#[tokio::test]
async fn report_posts_card_and_notifies_only_buyers() {
    let t = setup().await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let (mia, _) = t.onboard("mia", "buyer").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (mut boss_p, mut mia_p, mut amy_p) = (Phone::new(StatusCode::CREATED).await, Phone::new(StatusCode::CREATED).await, Phone::new(StatusCode::CREATED).await);
    boss_p.subscribe(&t, &boss).await;
    mia_p.subscribe(&t, &mia).await;
    amy_p.subscribe(&t, &amy).await;

    let (s, task) = report(&t, &amy, "酒精").await;
    assert_eq!(s, StatusCode::OK, "{task}");
    assert_eq!((task["status"].as_str(), task["reporter_name"].as_str()), (Some("pending"), Some("amy 名稱")));
    assert_eq!(mia_p.next().await.1["body"], "amy 名稱回報酒精快用完了，請安排採買");
    boss_p.expect_silence().await; // 有採買人時，管理者不被打擾
    amy_p.expect_silence().await;

    // 卡片在群組對話裡，大家都看得到，且帶著通報的目前狀態
    let group = room_id(&t, &mia).await;
    let page = t.call("GET", &format!("/api/rooms/{group}/messages"), Some(&amy), None).await.1;
    let card = &page["messages"][0];
    assert!(card["sender_id"].is_null());
    assert_eq!((card["task"]["item"].as_str(), card["task"]["status"].as_str()), (Some("酒精"), Some("pending")));
    assert_eq!(room(&t, &mia).await["unread"], 1);
}

#[tokio::test]
async fn admin_is_notified_when_there_is_no_buyer() {
    let t = setup().await;
    let (boss, _) = t.onboard("boss", "admin").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let mut boss_p = Phone::new(StatusCode::CREATED).await;
    boss_p.subscribe(&t, &boss).await;
    report(&t, &amy, "擦手紙").await;
    assert!(boss_p.next().await.1["body"].as_str().unwrap().contains("擦手紙"));
}

#[tokio::test]
async fn duplicate_and_invalid_reports_are_rejected() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    assert_eq!(report(&t, &amy, "酒精").await.0, StatusCode::OK);
    let (s, v) = report(&t, &bob, "酒精").await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert!(v["message"].as_str().unwrap().contains("已有通報（待處理）"), "{v}");
    assert_eq!(report(&t, &amy, "洗碗精").await.0, StatusCode::BAD_REQUEST);
    let path = format!("/api/supplies/{}/report", urlencoding("餐巾紙"));
    assert_eq!(raw(&t, "POST", &path, Some(&amy), b"not an image".to_vec()).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(raw(&t, "POST", &path, None, png(10, 10)).await.0, StatusCode::UNAUTHORIZED);
    let (_, v) = t.call("GET", "/api/tasks", Some(&amy), None).await;
    assert_eq!(v["tasks"].as_array().unwrap().len(), 1, "只有第一筆");
    let names: Vec<&str> = v["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 3);
    assert!(names.contains(&"酒精") && names.contains(&"餐巾紙") && names.contains(&"擦手紙"));
    // 被拒絕的照片不能殘留在磁碟上：第一筆通報的 2 個檔案而已
    assert_eq!(std::fs::read_dir(&t.state.config.media_dir).unwrap().count(), 2);
}

#[tokio::test]
async fn simultaneous_reports_create_exactly_one_task() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let (a, b) = tokio::join!(report(&t, &amy, "酒精"), report(&t, &bob, "酒精"));
    let mut codes = [a.0, b.0];
    codes.sort();
    assert_eq!(codes, [StatusCode::OK, StatusCode::CONFLICT]);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM supply_tasks").fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn order_and_arrival_flow_with_permissions() {
    let t = setup().await;
    let (mia, _) = t.onboard("mia", "buyer").await;
    let (kai, _) = t.onboard("kai", "buyer").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let mut amy_p = Phone::new(StatusCode::CREATED).await;
    amy_p.subscribe(&t, &amy).await;
    let (_, task) = report(&t, &amy, "酒精").await;

    assert_eq!(step(&t, &amy, &task, "ordered").await.0, StatusCode::FORBIDDEN, "一般同事不能改狀態");
    assert_eq!(step(&t, &mia, &task, "arrived").await.0, StatusCode::CONFLICT, "不能跳過已叫貨");

    let (s, v) = step(&t, &mia, &task, "ordered").await;
    assert_eq!((s, v["status"].as_str(), v["handler_name"].as_str()), (StatusCode::OK, Some("ordered"), Some("mia 名稱")));
    assert_eq!(amy_p.next().await.1["body"], "酒精已叫貨（mia 名稱處理）");
    // 同一人連按兩次沒事；別的採買人按則被告知已更新
    assert_eq!(step(&t, &mia, &task, "ordered").await.0, StatusCode::OK);
    assert_eq!(step(&t, &kai, &task, "ordered").await.0, StatusCode::CONFLICT);
    amy_p.expect_silence().await;

    assert_eq!(step(&t, &kai, &task, "arrived").await.1["status"], "arrived");
    assert_eq!(amy_p.next().await.1["body"], "酒精已到貨");
    assert_eq!(step(&t, &mia, &task, "arrived").await.0, StatusCode::CONFLICT);

    // 結案後可以再回報同一品項
    assert_eq!(report(&t, &amy, "酒精").await.0, StatusCode::OK);
    assert_eq!(t.call("POST", &format!("/api/tasks/{}/ordered", Uuid::new_v4()), Some(&mia), None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn undo_is_limited_to_the_same_person_one_step_and_two_minutes() {
    let t = setup().await;
    let (mia, _) = t.onboard("mia", "buyer").await;
    let (kai, _) = t.onboard("kai", "buyer").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let mut amy_p = Phone::new(StatusCode::CREATED).await;
    amy_p.subscribe(&t, &amy).await;
    let (_, task) = report(&t, &amy, "酒精").await;
    assert_eq!(step(&t, &mia, &task, "undo").await.0, StatusCode::CONFLICT, "還沒有可復原的步驟");

    step(&t, &mia, &task, "ordered").await;
    amy_p.next().await;
    assert_eq!(step(&t, &kai, &task, "undo").await.0, StatusCode::CONFLICT, "不是自己按的");
    let (s, v) = step(&t, &mia, &task, "undo").await;
    assert_eq!((s, v["status"].as_str(), v["handler_name"].is_null()), (StatusCode::OK, Some("pending"), true));
    assert_eq!(amy_p.next().await.1["body"], "更正：酒精目前是「待處理」");
    assert_eq!(step(&t, &mia, &task, "undo").await.0, StatusCode::CONFLICT, "只能退一步");

    // 超過兩分鐘就不能復原
    step(&t, &mia, &task, "ordered").await;
    sqlx::query("UPDATE supply_tasks SET updated_at = ?").bind(kitchen_backend::db::ts(chrono::Utc::now() - chrono::Duration::minutes(3))).execute(&t.db).await.unwrap();
    assert_eq!(step(&t, &mia, &task, "undo").await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn task_change_is_pushed_to_connected_apps() {
    let t = setup().await;
    let (mia, _) = t.onboard("mia", "buyer").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, task) = report(&t, &amy, "酒精").await;
    let addr = serve(t.router.clone()).await;
    let mut ws = connect(&addr, &amy).await;
    next_event(&mut ws).await;
    step(&t, &mia, &task, "ordered").await;
    let e = next_event(&mut ws).await;
    assert_eq!((e["type"].as_str(), e["task"]["status"].as_str()), (Some("task"), Some("ordered")));
}

#[tokio::test]
async fn finished_tasks_disappear_from_list_after_a_week() {
    let t = setup().await;
    let (mia, _) = t.onboard("mia", "buyer").await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (_, task) = report(&t, &amy, "酒精").await;
    step(&t, &mia, &task, "ordered").await;
    step(&t, &mia, &task, "arrived").await;
    let count = async || t.call("GET", "/api/tasks", Some(&amy), None).await.1["tasks"].as_array().unwrap().len();
    assert_eq!(count().await, 1, "剛完成的還看得到");
    sqlx::query("UPDATE supply_tasks SET updated_at = ?").bind(kitchen_backend::db::ts(chrono::Utc::now() - chrono::Duration::days(8))).execute(&t.db).await.unwrap();
    assert_eq!(count().await, 0);
}

// ---------- 內部 API ----------

async fn internal(t: &TestApp, method: &str, path: &str, headers: &[(&str, &str)], body: Value) -> (StatusCode, Value) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = t.router.clone().oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn internal_api_needs_key_and_rejects_proxied_requests() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let mut phone = Phone::new(StatusCode::CREATED).await;
    phone.subscribe(&t, &amy).await;
    let key = ("x-internal-key", "test-internal-key-123456");
    let body = json!({ "body": "明天是點心日", "notify_user": user_id(&t, &amy).await });

    assert_eq!(internal(&t, "POST", "/internal/assistant/messages", &[], body.clone()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(internal(&t, "POST", "/internal/assistant/messages", &[("x-internal-key", "wrong-wrong-wrong-1")], body.clone()).await.0, StatusCode::UNAUTHORIZED);
    // 金鑰正確，但經過 ngrok／Cloudflare 等代理：當作路徑不存在
    for proxy in [("x-forwarded-for", "1.2.3.4"), ("x-forwarded-host", "x.ngrok-free.dev"), ("cf-connecting-ip", "1.2.3.4"), ("ngrok-trace-id", "x")] {
        assert_eq!(internal(&t, "POST", "/internal/assistant/messages", &[key, proxy], body.clone()).await.0, StatusCode::NOT_FOUND, "{proxy:?}");
    }
    assert!(phone.received.try_recv().is_err());

    let (s, v) = internal(&t, "POST", "/internal/assistant/messages", &[key], body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(phone.next().await.1["body"], "明天是點心日");
    assert_eq!(internal(&t, "POST", "/internal/assistant/messages", &[key], json!({ "body": "  " })).await.0, StatusCode::BAD_REQUEST);

    report(&t, &amy, "酒精").await;
    let (s, v) = internal(&t, "GET", "/internal/tasks/open", &[key], Value::Null).await;
    assert_eq!((s, v["tasks"][0]["item"].as_str()), (StatusCode::OK, Some("酒精")));
}

#[tokio::test]
async fn sender_can_recall_own_message() {
    let t = setup().await;
    let (amy, _) = t.onboard("amy", "member").await;
    let (bob, _) = t.onboard("bob", "member").await;
    let room = room_id(&t, &amy).await;
    let sent = send(&t, &amy, &room, "傳錯了").await;
    let seq = sent["seq"].as_i64().unwrap();

    let (s, _) = t.call("POST", &format!("/api/rooms/{room}/messages/{seq}/recall"), Some(&bob), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, v) = t.call("POST", &format!("/api/rooms/{room}/messages/{seq}/recall"), Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["recalled"], true);
    assert_eq!(v["body"], "");

    let (s, v) = t.call("GET", &format!("/api/rooms/{room}/messages"), Some(&bob), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let recalled = v["messages"].as_array().unwrap().iter().find(|m| m["seq"] == seq).unwrap();
    assert_eq!(recalled["recalled"], true);
    assert_eq!(recalled["body"], "");
}

#[tokio::test]
async fn internal_api_is_off_without_a_configured_key() {
    let t = setup().await;
    let mut config = (*t.state.config).clone();
    config.internal_key = None;
    let off = kitchen_backend::app(kitchen_backend::AppState::new(t.db.clone(), config).await.unwrap());
    use tower::ServiceExt;
    let req = axum::http::Request::builder().uri("/internal/tasks/open").header("x-internal-key", "test-internal-key-123456").body(axum::body::Body::empty()).unwrap();
    assert_eq!(off.oneshot(req).await.unwrap().status(), StatusCode::NOT_FOUND);
}
