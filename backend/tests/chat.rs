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
    assert_eq!(note, json!({ "title": "廚房群組", "body": "amy 名稱：酒精用完了", "room_id": group }));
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
