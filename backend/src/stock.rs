//! 耗材庫存：直接記實際數量。數量降到提醒值（含）以下時，小助手在群組貼一次訊息；
//! 補到提醒值以上後，下次再不足才會重新提醒。所有同事都能修改。

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, put},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppState, Db,
    auth::AuthUser,
    catalog, chat,
    error::{AppError, AppResult},
};

const MAX_QTY: i64 = 9999;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/stock", get(list)).route("/api/stock/{name}", put(update))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct StockItem {
    pub name: String,
    pub icon: String,
    /// None 代表還沒盤點
    pub qty: Option<i64>,
    pub min_qty: i64,
        pub updated_at: Option<crate::db::DbTime>,
}

const SELECT: &str = "SELECT c.name, c.icon, s.qty, COALESCE(s.min_qty, 1) AS min_qty, s.updated_at
     FROM catalog_items c LEFT JOIN supply_stock s ON s.name = c.name WHERE c.kind = 'supply'";

async fn item(db: &Db, name: &str) -> AppResult<StockItem> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} AND c.name = ?"))).bind(name).fetch_optional(db).await?.ok_or(AppError::NotFound)
}

async fn list(State(state): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let items: Vec<StockItem> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} ORDER BY c.created_at, c.name"))).fetch_all(&state.db).await?;
    Ok(Json(json!({ "items": items })))
}

#[derive(Deserialize)]
struct UpdateReq {
    /// 直接設定數量
    qty: Option<i64>,
    /// 加減數量（＋／－按鈕），兩人同時按不會互相蓋掉
    delta: Option<i64>,
    min_qty: Option<i64>,
    /// 新增耗材：選單沒有時要帶 true
    #[serde(default)]
    new: bool,
    icon: Option<String>,
}

async fn update(State(state): State<AppState>, user: AuthUser, Path(name): Path<String>, Json(req): Json<UpdateReq>) -> AppResult<Json<StockItem>> {
    let name = catalog::clean_name(&name, catalog::MAX_NAME_CHARS)?;
    let in_range = |v: Option<i64>| v.is_none_or(|v| (0..=MAX_QTY).contains(&v));
    if !in_range(req.qty) || !in_range(req.min_qty) || req.delta.is_some_and(|d| d.abs() > MAX_QTY) {
        return Err(AppError::BadRequest(format!("數量需為 0～{MAX_QTY}")));
    }
    let known: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM catalog_items WHERE kind = 'supply' AND name = ?").bind(&name).fetch_optional(&state.db).await?;
    if known.is_none() {
        if !req.new {
            return Err(AppError::NotFound);
        }
        catalog::ensure_and_bump(&state.db, "supply", &name, req.icon.as_deref(), user.user_id).await?;
    }

    // 什麼數值都沒給（只新增選項）時，不建立庫存列
    if req.qty.is_some() || req.delta.is_some() || req.min_qty.is_some() {
        sqlx::query(
            "INSERT INTO supply_stock (name, qty, min_qty, updated_at) VALUES (?, LEAST(GREATEST(COALESCE(?, ?, 0), 0), ?), COALESCE(?, 1), ?)
             ON DUPLICATE KEY UPDATE qty = LEAST(GREATEST(COALESCE(?, qty + ?, qty), 0), ?), min_qty = COALESCE(?, min_qty), updated_at = ?",
        )
        .bind(&name)
        .bind(req.qty)
        .bind(req.delta)
        .bind(MAX_QTY)
        .bind(req.min_qty)
        .bind(crate::db::ts(Utc::now()))
        .bind(req.qty)
        .bind(req.delta)
        .bind(MAX_QTY)
        .bind(req.min_qty)
        .bind(crate::db::ts(Utc::now()))
        .execute(&state.db)
        .await?;
    }
    sqlx::query("UPDATE supply_stock SET notified = 0 WHERE name = ? AND qty > min_qty").bind(&name).execute(&state.db).await?;

    // 單一 UPDATE 認領通知：同時送出的請求也只會貼一次
    let updated = sqlx::query("UPDATE supply_stock SET notified = 1 WHERE name = ? AND notified = 0 AND qty <= min_qty").bind(&name).execute(&state.db).await?;
    let claimed: Option<(i64,)> = if updated.rows_affected() > 0 {
        sqlx::query_as("SELECT qty FROM supply_stock WHERE name = ?").bind(&name).fetch_optional(&state.db).await?
    } else {
        None
    };
    if let Some((qty,)) = claimed {
        let body = if qty == 0 { format!("{name}沒了") } else { format!("{name}快沒了，剩 {qty}") };
        chat::post_assistant_message(&state, &body, None).await?;
    }
    state.chat.publish(json!({ "type": "stock" }));
    Ok(Json(item(&state.db, &name).await?))
}
