//! 整合測試：休假（全日／半日／連續／每週重複／取消）、在班人數與點心日。

mod common;

use axum::http::StatusCode;
use chrono::{Datelike, Days, Local, NaiveDate, Timelike};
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
    let boss_leave = cal["leaves"].as_array().unwrap().iter().find(|l| l["role"] == "admin").unwrap();
    assert_eq!(boss_leave["part"], "pm");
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
    sqlx::query("UPDATE leaves SET start_on = ?, end_on = ? WHERE id = ?").bind(kitchen_backend::db::day(started)).bind(kitchen_backend::db::day(started)).bind(kitchen_backend::db::id(id)).execute(&t.db).await.unwrap();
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
    sqlx::query("UPDATE users SET disabled_at = ? WHERE username = 'bob'").bind(kitchen_backend::db::ts(chrono::Utc::now())).execute(&t.db).await.unwrap();
    assert_eq!(leaves::staff_count(&t.db).await.unwrap(), 2);
    assert_eq!(day(&t, &amy, in_days(1)).await["present_am"], 2);
}

async fn snack(t: &TestApp, token: &str, date: NaiveDate, item: &str) -> (StatusCode, Value) {
    t.call("POST", "/api/snacks", Some(token), Some(json!({ "day": date, "item": item }))).await
}

async fn uid(t: &TestApp, token: &str) -> String {
    t.call("GET", "/api/me", Some(token), None).await.1["user"]["id"].as_str().unwrap().to_string()
}

fn is_weekend(d: NaiveDate) -> bool {
    matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun)
}

#[tokio::test]
async fn snack_day_shows_who_provides_what_and_one_per_day() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    let d = in_days(2);
    let (s, v) = snack(&t, &amy, d, " 雞蛋糕 ").await;
    assert_eq!((s, v["provider_name"].as_str(), v["item"].as_str()), (StatusCode::OK, Some("amy 名稱"), Some("雞蛋糕")), "{v}");
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(snack(&t, &bob, d, "鳳梨酥").await.0, StatusCode::CONFLICT, "同一天只能有一個點心日");
    assert_eq!(snack(&t, &bob, in_days(3), "  ").await.0, StatusCode::BAD_REQUEST, "餐點名稱必填");
    assert_eq!(snack(&t, &bob, in_days(3), &"長".repeat(41)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(snack(&t, &bob, Local::now().date_naive() - Days::new(1), "鳳梨酥").await.0, StatusCode::BAD_REQUEST);

    // 月曆上大家都看得到「誰提供什麼」
    let cal = day(&t, &bob, d).await;
    assert_eq!((cal["snack"]["item"].as_str(), cal["snack"]["provider_name"].as_str()), (Some("雞蛋糕"), Some("amy 名稱")));

    // 只有提供者或管理者能取消；取消後同一天可以重新登記
    assert_eq!(t.call("DELETE", &format!("/api/snacks/{id}"), Some(&bob), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(t.call("DELETE", &format!("/api/snacks/{id}"), Some(&amy), None).await.0, StatusCode::OK);
    assert_eq!(snack(&t, &bob, d, "鳳梨酥").await.0, StatusCode::OK);
    let other = snack(&t, &amy, in_days(9), "泡芙").await.1;
    assert_eq!(t.call("DELETE", &format!("/api/snacks/{}", other["id"].as_str().unwrap()), Some(&boss), None).await.0, StatusCode::OK);
    assert_eq!(t.call("GET", "/api/snacks/suggest", None, None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn suggestions_rank_the_days_with_the_most_people_at_work() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    // 接下來的平日：除了第 6 個平日，每個平日都有人休假
    let weekdays: Vec<NaiveDate> = (1..40).map(in_days).filter(|d| !is_weekend(*d)).take(8).collect();
    let best = weekdays[5];
    for (i, d) in weekdays.iter().enumerate() {
        if *d == best {
            continue;
        }
        let who = if i % 2 == 0 { &amy } else { &bob };
        assert_eq!(leave(&t, who, json!({ "start_on": d, "part": "full" })).await.0, StatusCode::OK);
    }
    // 第一個平日再加半天假：人數更少
    leave(&t, &boss, json!({ "start_on": weekdays[0], "part": "am" })).await;

    let (s, v) = t.call("GET", "/api/snacks/suggest", Some(&amy), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["staff"], 3);
    let list = v["suggestions"].as_array().unwrap();
    let score = |x: &Value| x["present_am"].as_i64().unwrap() + x["present_pm"].as_i64().unwrap();
    // 由多到少排序，同分日期近的在前
    assert!(list.windows(2).all(|w| (score(&w[0]), w[1]["date"].as_str()) >= (score(&w[1]), w[0]["date"].as_str()) || score(&w[0]) > score(&w[1])), "排序");
    assert_eq!(score(&list[0]), 6, "全員到齊的日子排最前面");
    let pos = |d: NaiveDate| list.iter().position(|x| x["date"] == d.to_string().as_str());
    // 有人休假的平日一定排在全員到齊的那天後面；半天假比全天假之外的更少人 → 更後面
    let best_pos = pos(best).expect("在建議裡");
    for d in weekdays.iter().filter(|d| **d != best) {
        assert!(pos(*d).is_none_or(|p| p > best_pos), "{d} 有人休假，不該排在 {best} 前面");
    }
    assert!(list.iter().all(|x| !is_weekend(x["date"].as_str().unwrap().parse().unwrap())), "週末不排");
    assert!(pos(weekdays[0]).is_none_or(|p| p > pos(weekdays[1]).unwrap_or(0)), "全天＋半天都休的那天人最少");

    // 已經有人提供點心的日子不再建議
    assert_eq!(snack(&t, &amy, best, "雞蛋糕").await.0, StatusCode::OK);
    let v = t.call("GET", "/api/snacks/suggest", Some(&amy), None).await.1;
    assert!(v["suggestions"].as_array().unwrap().iter().all(|x| x["date"] != best.to_string().as_str()));
    assert_eq!((v["scheduled"][0]["item"].as_str(), v["scheduled"][0]["provider_name"].as_str()), (Some("雞蛋糕"), Some("amy 名稱")));
}

#[tokio::test]
async fn admin_can_enter_the_schedule_for_colleagues() {
    let t = setup().await;
    let (amy, bob, boss) = team(&t).await;
    let amy_id = uid(&t, &amy).await;
    let d = in_days(4);
    let body = json!({ "start_on": d, "part": "full", "user_id": amy_id });
    assert_eq!(t.call("POST", "/api/leaves", Some(&bob), Some(body.clone())).await.0, StatusCode::FORBIDDEN, "一般同事不能替別人登記");
    assert_eq!(t.call("POST", "/api/leaves", Some(&boss), Some(body)).await.0, StatusCode::OK);
    let cal = day(&t, &boss, d).await;
    assert_eq!(cal["leaves"][0]["user_name"], "amy 名稱");
    assert_eq!(cal["present_am"], 2);
    let ghost = json!({ "start_on": d, "part": "full", "user_id": uuid::Uuid::new_v4() });
    assert_eq!(t.call("POST", "/api/leaves", Some(&boss), Some(ghost)).await.0, StatusCode::BAD_REQUEST);
    // 本人也能取消管理者替他登記的
    let id = cal["leaves"][0]["leave_id"].as_str().unwrap().to_string();
    assert_eq!(cancel(&t, &amy, &id, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn snack_is_announced_once_on_the_day() {
    let t = setup().await;
    let (amy, bob, _) = team(&t).await;
    let today = Local::now().date_naive();
    leave(&t, &bob, json!({ "start_on": today, "part": "am" })).await;
    snack(&t, &amy, today, "雞蛋糕").await;
    snack(&t, &amy, in_days(1), "泡芙").await;

    assert_eq!(snacks::sweep(&t.state, Local::now().with_hour(8).unwrap()).await.unwrap(), 0, "早上九點前不公布");
    assert_eq!(snacks::sweep(&t.state, ten_am()).await.unwrap(), 1, "只公布當天的");
    assert_eq!(snacks::sweep(&t.state, ten_am()).await.unwrap(), 0, "不重複公布");
    let said = messages(&t, &bob).await;
    assert!(said.iter().any(|m| m == "今天有點心：雞蛋糕（amy 名稱提供）。今天在班 上午 2 人、下午 3 人"), "{said:?}");
    assert!(!said.iter().any(|m| m.contains("泡芙")));
}

#[tokio::test]
async fn internal_snack_sweep_needs_the_key() {
    let t = setup().await;
    assert_eq!(t.call("POST", "/internal/snacks/sweep", None, None).await.0, StatusCode::UNAUTHORIZED);
}
