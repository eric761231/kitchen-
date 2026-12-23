//! 整合測試：休假（全日／半日／連續／每週重複／取消）、在班人數與點心日。

mod common;

use axum::http::StatusCode;
use chrono::{Days, Local, NaiveDate, Timelike};
use common::{TestApp, setup};
use kitchen_backend::{leaves, snacks};
use serde_json::{Value, json};

fn in_days(n: u64) -> NaiveDate {
    Local::now().date_naive() + Days::new(n)
}

fn ten_am() -> chrono::DateTime<Local> {
    Local::now().with_hour(10).unwrap()
}

async fn leave(t: &TestApp, token: &str, body: Value) -> (StatusCode, Value) {
    t.call("POST", "/api/leaves", Some(token), Some(body)).await
}

async fn cancel(t: &TestApp, token: &str, id: &str, day: Option<NaiveDate>) -> (StatusCode, Value) {
    let q = day.map(|d| format!("?day={d}")).unwrap_or_default();
    t.call("DELETE", &format!("/api/leaves/{id}{q}"), Some(token), None).await
}

/// 某天的月曆資料
async fn day(t: &TestApp, token: &str, date: NaiveDate) -> Value {
    let month = date.format("%Y-%m").to_string();
    let (s, v) = t.call("GET", &format!("/api/calendar?month={month}"), Some(token), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["days"].as_array().unwrap().iter().find(|d| d["date"] == date.to_string().as_str()).unwrap().clone()
}

async fn messages(t: &TestApp, token: &str) -> Vec<String> {
    let room = t.call("GET", "/api/rooms", Some(token), None).await.1[0]["id"].as_str().unwrap().to_string();
    let page = t.call("GET", &format!("/api/rooms/{room}/messages"), Some(token), None).await.1;
    page["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect()
}

async fn team(t: &TestApp) -> (String, String, String) {
    let amy = t.onboard("amy", "member").await.0;
    let bob = t.onboard("bob", "member").await.0;
    let boss = t.onboard("boss", "admin").await.0;
    (amy, bob, boss)
}

#[tokio::test]
async fn full_day_and_half_days_change_the_headcount() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    let d = in_days(3);
    let (s, v) = leave(&t, &amy, json!({ "start_on": d, "part": "full" })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    leave(&t, &bob, json!({ "start_on": d, "part": "am" })).await;
    leave(&t, &boss, json!({ "start_on": d, "part": "pm" })).await;

    let cal = day(&t, &amy, d).await;
    // 3 人：阿美全天不在、阿寶上午不在、老闆下午不在
    assert_eq!((cal["present_am"].as_i64(), cal["present_pm"].as_i64()), (Some(1), Some(1)));
    assert_eq!(cal["leaves"].as_array().unwrap().len(), 3);
    let other = day(&t, &amy, in_days(4)).await;
    assert_eq!((other["present_am"].as_i64(), other["present_pm"].as_i64()), (Some(3), Some(3)));
    assert_eq!(t.call("GET", "/api/calendar?month=2027-13", Some(&amy), None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.call("GET", "/api/calendar", None, None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn multi_day_ranges_and_validation() {
    let t = setup().await;
    let (amy, ..) = team(&t).await;
    let (s, v) = leave(&t, &amy, json!({ "start_on": in_days(10), "end_on": in_days(12), "part": "full" })).await;
    assert_eq!((s, v["days"].as_i64()), (StatusCode::OK, Some(3)), "{v}");
    for d in [10, 11, 12] {
        assert_eq!(day(&t, &amy, in_days(d)).await["leaves"].as_array().unwrap().len(), 1);
    }
    assert_eq!(day(&t, &amy, in_days(13)).await["leaves"].as_array().unwrap().len(), 0);

    let bad = |body: Value| {
        let (t, amy) = (&t, amy.clone());
        async move { leave(t, &amy, body).await.0 }
    };
    let yesterday = Local::now().date_naive() - Days::new(1);
    assert_eq!(bad(json!({ "start_on": yesterday, "part": "full" })).await, StatusCode::BAD_REQUEST);
    assert_eq!(bad(json!({ "start_on": in_days(20), "end_on": in_days(19), "part": "full" })).await, StatusCode::BAD_REQUEST);
    assert_eq!(bad(json!({ "start_on": in_days(20), "end_on": in_days(60), "part": "full" })).await, StatusCode::BAD_REQUEST);
    assert_eq!(bad(json!({ "start_on": in_days(20), "part": "night" })).await, StatusCode::BAD_REQUEST);
    // 每週重複只能搭配單一天，且最多一年內
    assert_eq!(bad(json!({ "start_on": in_days(20), "end_on": in_days(21), "part": "full", "repeat_until": in_days(60) })).await, StatusCode::BAD_REQUEST);
    assert_eq!(bad(json!({ "start_on": in_days(20), "part": "full", "repeat_until": in_days(22) })).await, StatusCode::BAD_REQUEST);
    assert_eq!(bad(json!({ "start_on": in_days(20), "part": "full", "repeat_until": in_days(500) })).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn overlapping_leaves_are_rejected_but_am_plus_pm_is_fine() {
    let t = setup().await;
    let (amy, bob, _) = team(&t).await;
    let d = in_days(5);
    assert_eq!(leave(&t, &amy, json!({ "start_on": d, "part": "am" })).await.0, StatusCode::OK);
    assert_eq!(leave(&t, &amy, json!({ "start_on": d, "part": "am" })).await.0, StatusCode::CONFLICT);
    assert_eq!(leave(&t, &amy, json!({ "start_on": d, "part": "full" })).await.0, StatusCode::CONFLICT);
    assert_eq!(leave(&t, &amy, json!({ "start_on": d, "part": "pm" })).await.0, StatusCode::OK);
    // 範圍中只要有一天重疊就整筆拒絕，不會建一半
    assert_eq!(leave(&t, &amy, json!({ "start_on": in_days(4), "end_on": in_days(6), "part": "full" })).await.0, StatusCode::CONFLICT);
    assert_eq!(day(&t, &amy, in_days(4)).await["leaves"].as_array().unwrap().len(), 0);
    // 別人同一天不受影響
    assert_eq!(leave(&t, &bob, json!({ "start_on": d, "part": "full" })).await.0, StatusCode::OK);
    // 上午＋下午 = 全天不在
    let cal = day(&t, &amy, d).await;
    assert_eq!((cal["present_am"].as_i64(), cal["present_pm"].as_i64()), (Some(1), Some(1)));
}

#[tokio::test]
async fn weekly_repeat_skip_one_day_and_cancel_the_rest() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    let start = in_days(2);
    let (s, v) = leave(&t, &amy, json!({ "start_on": start, "part": "pm", "repeat_until": start + Days::new(21) })).await;
    assert_eq!((s, v["days"].as_i64()), (StatusCode::OK, Some(4)), "{v}");
    let id = v["id"].as_str().unwrap().to_string();
    for w in 0..4 {
        let cal = day(&t, &amy, start + Days::new(w * 7)).await;
        assert_eq!(cal["leaves"][0]["repeating"], true, "第 {w} 週");
        assert_eq!(cal["present_pm"].as_i64(), Some(2));
    }
    assert_eq!(day(&t, &amy, start + Days::new(8)).await["leaves"].as_array().unwrap().len(), 0, "只有同一個星期幾");
    assert_eq!(day(&t, &amy, start + Days::new(28)).await["leaves"].as_array().unwrap().len(), 0, "結束日之後不再出現");

    // 只取消第二週：別人不能取消、管理者可以；不是休假的那天不行
    let second = start + Days::new(7);
    assert_eq!(cancel(&t, &bob, &id, Some(second)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(cancel(&t, &amy, &id, Some(start + Days::new(1))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(cancel(&t, &amy, &id, Some(second)).await.0, StatusCode::OK);
    assert_eq!(day(&t, &amy, second).await["leaves"].as_array().unwrap().len(), 0);
    assert_eq!(day(&t, &amy, second).await["present_pm"].as_i64(), Some(3));
    assert_eq!(day(&t, &amy, start + Days::new(14)).await["leaves"].as_array().unwrap().len(), 1);
    // 取消後可以在那天重新登記
    assert_eq!(leave(&t, &amy, json!({ "start_on": second, "part": "pm" })).await.0, StatusCode::OK);

    // 整筆取消（還沒開始）：全部消失
    assert_eq!(cancel(&t, &boss, &id, None).await.0, StatusCode::OK);
    for w in [0, 2, 3] {
        assert_eq!(day(&t, &amy, start + Days::new(w * 7)).await["leaves"].as_array().unwrap().len(), 0);
    }
    assert_eq!(cancel(&t, &amy, &id, None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cancelling_a_series_that_has_started_keeps_the_past() {
    let t = setup().await;
    let (amy, ..) = team(&t).await;
    let today = Local::now().date_naive();
    let (_, v) = leave(&t, &amy, json!({ "start_on": today, "part": "full", "repeat_until": today + Days::new(28) })).await;
    let id: uuid::Uuid = v["id"].as_str().unwrap().parse().unwrap();
    // 假裝這筆休假三週前就開始了（登記時不能選過去的日期）：過去三週＋今天起每週都有
    let started = today - Days::new(21);
    sqlx::query("UPDATE leaves SET start_on = ?1, end_on = ?1 WHERE id = ?2").bind(started).bind(id).execute(&t.db).await.unwrap();
    assert_eq!(day(&t, &amy, today).await["leaves"].as_array().unwrap().len(), 1);

    assert_eq!(cancel(&t, &amy, &id.to_string(), None).await.0, StatusCode::OK);
    // 今天以後都沒了，但過去的日子還在（歷史紀錄）
    assert_eq!(day(&t, &amy, today).await["leaves"].as_array().unwrap().len(), 0);
    assert_eq!(day(&t, &amy, today + Days::new(7)).await["leaves"].as_array().unwrap().len(), 0);
    assert_eq!(day(&t, &amy, today - Days::new(7)).await["leaves"].as_array().unwrap().len(), 1);
    assert_eq!(day(&t, &amy, started).await["leaves"].as_array().unwrap().len(), 1);
    // 已經沒有未來的日子：再取消回報「已結束」
    assert_eq!(cancel(&t, &amy, &id.to_string(), None).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn disabled_users_do_not_count_as_staff() {
    let t = setup().await;
    let (amy, ..) = team(&t).await;
    assert_eq!(leaves::staff_count(&t.db).await.unwrap(), 3);
    sqlx::query("UPDATE users SET disabled_at = ?1 WHERE username = 'bob'").bind(chrono::Utc::now()).execute(&t.db).await.unwrap();
    assert_eq!(leaves::staff_count(&t.db).await.unwrap(), 2);
    assert_eq!(day(&t, &amy, in_days(1)).await["present_am"], 2);
}

async fn snack(t: &TestApp, token: &str, date: NaiveDate, who: Option<&str>, note: &str) -> (StatusCode, Value) {
    t.call("POST", "/api/snacks", Some(token), Some(json!({ "day": date, "assignee_id": who, "note": note }))).await
}

async fn uid(t: &TestApp, token: &str) -> String {
    t.call("GET", "/api/me", Some(token), None).await.1["user"]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn snack_day_basics_permissions_and_one_per_day() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    let d = in_days(2);
    let (s, v) = snack(&t, &amy, d, None, "雞蛋糕").await;
    assert_eq!((s, v["assignee_name"].as_str(), v["status"].as_str()), (StatusCode::OK, Some("amy 名稱"), Some("planned")), "{v}");
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(snack(&t, &bob, d, None, "").await.0, StatusCode::CONFLICT, "同一天只能有一個點心日");
    assert_eq!(snack(&t, &bob, in_days(0), None, &"長".repeat(61)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(snack(&t, &bob, Local::now().date_naive() - Days::new(1), None, "").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(snack(&t, &bob, in_days(9), Some(&uuid::Uuid::new_v4().to_string()), "").await.0, StatusCode::BAD_REQUEST);

    let cal = day(&t, &bob, d).await;
    assert_eq!((cal["snack"]["note"].as_str(), cal["snack"]["assignee_away"].as_bool()), (Some("雞蛋糕"), Some(false)));

    // 只有負責人（或管理者）能按「買好了」；只有相關的人能取消
    let post = |tok: &str, action: &str| {
        let (t, tok, id) = (&t, tok.to_string(), id.clone());
        let action = action.to_string();
        async move { t.call(if action == "cancel" { "DELETE" } else { "POST" }, &if action == "cancel" { format!("/api/snacks/{id}") } else { format!("/api/snacks/{id}/{action}") }, Some(&tok), None).await.0 }
    };
    assert_eq!(post(&bob, "bought").await, StatusCode::FORBIDDEN);
    assert_eq!(post(&bob, "cancel").await, StatusCode::FORBIDDEN);
    assert_eq!(post(&amy, "bought").await, StatusCode::OK);
    assert_eq!(post(&amy, "bought").await, StatusCode::OK, "重複按視為成功");
    let said: Vec<_> = messages(&t, &bob).await.into_iter().filter(|m| m.contains("買好")).collect();
    assert_eq!(said, ["amy 名稱買好" .to_string() + &d.format("%-m/%-d").to_string() + "的點心了：雞蛋糕"], "通知所有人，且只有一則");
    assert_eq!(post(&amy, "cancel").await, StatusCode::CONFLICT, "買好了不能取消");

    // 取消後同一天可以重新安排；管理者可以取消別人的
    let (_, v) = snack(&t, &bob, in_days(6), None, "").await;
    let other = v["id"].as_str().unwrap();
    assert_eq!(t.call("DELETE", &format!("/api/snacks/{other}"), Some(&boss), None).await.0, StatusCode::OK);
    assert_eq!(snack(&t, &amy, in_days(6), None, "").await.0, StatusCode::OK);
}

#[tokio::test]
async fn assigning_someone_else_tells_them_and_shows_when_they_are_away() {
    let t = setup().await;
    let (amy, bob, _) = team(&t).await;
    let d = in_days(3);
    leave(&t, &bob, json!({ "start_on": d, "part": "full" })).await;
    let bob_id = uid(&t, &bob).await;
    let (s, v) = snack(&t, &amy, d, Some(&bob_id), "").await;
    assert_eq!((s, v["assignee_name"].as_str()), (StatusCode::OK, Some("bob 名稱")), "{v}");
    assert!(messages(&t, &amy).await.iter().any(|m| m.contains("amy 名稱安排你負責")));
    assert_eq!(day(&t, &amy, d).await["snack"]["assignee_away"], true, "負責人那天整天休假要標示");
}

#[tokio::test]
async fn snack_reminders_are_sent_once_per_stage_with_the_headcount() {
    let t = setup().await;
    let (amy, bob, _) = team(&t).await;
    let tomorrow = in_days(1);
    leave(&t, &bob, json!({ "start_on": tomorrow, "part": "am" })).await;
    let (_, v) = snack(&t, &amy, tomorrow, None, "").await;
    let id = v["id"].as_str().unwrap().to_string();

    assert_eq!(snacks::sweep(&t.state, Local::now().with_hour(8).unwrap()).await.unwrap(), 0, "早上九點前不提醒");
    assert_eq!(snacks::sweep(&t.state, ten_am()).await.unwrap(), 1);
    for _ in 0..3 {
        assert_eq!(snacks::sweep(&t.state, ten_am()).await.unwrap(), 0, "同一階段不重複");
    }
    let said = messages(&t, &amy).await;
    assert!(said.iter().any(|m| m == "amy 名稱，明天輪到你準備點心（預計在班 上午 2 人、下午 3 人）。買好後到月曆按「買好了」"), "{said:?}");

    // 隔天（當天）再提醒一次
    let next_day = ten_am() + chrono::Duration::days(1);
    assert_eq!(snacks::sweep(&t.state, next_day).await.unwrap(), 1);
    assert_eq!(snacks::sweep(&t.state, next_day).await.unwrap(), 0);
    assert!(messages(&t, &amy).await.iter().any(|m| m.starts_with("amy 名稱，今天是你的點心日")));

    // 買好之後不再提醒；取消的也不提醒
    t.call("POST", &format!("/api/snacks/{id}/bought"), Some(&amy), None).await;
    sqlx::query("UPDATE snack_days SET notified_stage = NULL").execute(&t.db).await.unwrap();
    assert_eq!(snacks::sweep(&t.state, next_day).await.unwrap(), 0);
}

#[tokio::test]
async fn internal_snack_sweep_needs_the_key() {
    let t = setup().await;
    assert_eq!(t.call("POST", "/internal/snacks/sweep", None, None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn members_list_is_for_logged_in_users_and_skips_disabled() {
    let t = setup().await;
    let (amy, ..) = team(&t).await;
    assert_eq!(t.call("GET", "/api/members", None, None).await.0, StatusCode::UNAUTHORIZED);
    sqlx::query("UPDATE users SET disabled_at = ?1 WHERE username = 'bob'").bind(chrono::Utc::now()).execute(&t.db).await.unwrap();
    let (s, v) = t.call("GET", "/api/members", Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK);
    let names: Vec<&str> = v["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["amy 名稱", "boss 名稱"]);
}
