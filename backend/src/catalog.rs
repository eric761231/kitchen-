//! 選項目錄：餐點與耗材的下拉選單，以及「拍照辨識」。
//!
//! - 選單選項（名稱＋emoji 圖示）存在 `catalog_items`；手動輸入新名稱登記時會自動加入，下次就出現在選單。
//! - 辨識是讀包裝、收據、標籤上的**文字**（Tesseract），再比對選單；選單沒有時用內建的常見詞彙
//!   （蛋糕、麵包、衛生紙…）建議新名稱與圖示。只看照片外觀、沒有文字的食物無法辨識，
//!   此時一律退回選單或手動輸入。

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    AppState, Db,
    auth::AuthUser,
    error::{AppError, AppResult},
    media,
};

pub const MAX_NAME_CHARS: usize = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/catalog/{kind}", get(list).post(add))
        .route("/api/recognize/{kind}", post(recognize).layer(DefaultBodyLimit::max(media::MAX_UPLOAD_BYTES)))
}

fn check_kind(kind: &str) -> AppResult<()> {
    if matches!(kind, "snack" | "supply") { Ok(()) } else { Err(AppError::NotFound) }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CatalogItem {
    pub name: String,
    pub icon: String,
    pub use_count: i64,
}

/// 內建的常見詞彙：辨識到這些字、而選單裡還沒有時，建議新增（名稱, 圖示, 比對用的關鍵字）
const VOCAB: &[(&str, &str, &[&str])] = &[
    ("蛋糕", "🍰", &["蛋糕", "CAKE", "戚風", "磅蛋糕"]),
    ("雞蛋糕", "🧁", &["雞蛋糕", "杯子蛋糕", "CUPCAKE", "馬芬", "MUFFIN"]),
    ("麵包", "🍞", &["麵包", "吐司", "BREAD", "土司"]),
    ("甜甜圈", "🍩", &["甜甜圈", "DONUT", "DOUGHNUT"]),
    ("餅乾", "🍪", &["餅乾", "COOKIE", "BISCUIT", "CRACKER", "洋芋片"]),
    ("巧克力", "🍫", &["巧克力", "CHOCOLATE", "可可"]),
    ("糖果", "🍬", &["糖果", "軟糖", "CANDY", "喉糖"]),
    ("水果", "🍎", &["水果", "蘋果", "香蕉", "橘子", "FRUIT", "APPLE", "草莓", "芭樂", "葡萄"]),
    ("手搖飲", "🧋", &["手搖", "珍珠", "奶茶", "BUBBLE TEA", "TEA", "紅茶", "綠茶"]),
    ("咖啡", "☕", &["咖啡", "COFFEE", "拿鐵", "LATTE"]),
    ("果汁", "🧃", &["果汁", "JUICE", "汽水", "SODA"]),
    ("泡麵", "🍜", &["泡麵", "麵", "NOODLE"]),
    ("鳳梨酥", "🍍", &["鳳梨酥", "鳳梨", "PINEAPPLE"]),
    ("布丁", "🍮", &["布丁", "PUDDING"]),
    ("冰淇淋", "🍦", &["冰淇淋", "冰品", "ICE CREAM", "雪糕"]),
    ("衛生紙", "🧻", &["衛生紙", "面紙", "餐巾紙", "TISSUE", "紙巾"]),
    ("擦手紙", "📄", &["擦手紙", "PAPER TOWEL"]),
    ("酒精", "🧴", &["酒精", "ALCOHOL", "消毒", "乾洗手", "SANITIZER"]),
    ("垃圾袋", "🗑️", &["垃圾袋", "GARBAGE BAG", "TRASH BAG"]),
    ("洗碗精", "🧼", &["洗碗精", "洗潔精", "DISH SOAP", "清潔劑", "肥皂", "洗手乳"]),
    ("海綿", "🧽", &["海綿", "菜瓜布", "SPONGE"]),
    ("咖啡豆", "🫘", &["咖啡豆", "COFFEE BEAN"]),
    ("電池", "🔋", &["電池", "BATTERY"]),
    ("紙杯", "🥤", &["紙杯", "杯", "PAPER CUP"]),
    ("筷子", "🥢", &["筷子", "CHOPSTICK", "餐具", "湯匙"]),
];

const DEFAULT_ICON: &str = "🍽️";
const DEFAULT_SUPPLY_ICON: &str = "📦";

/// 名稱對應的預設圖示：先看內建詞彙，沒有就用通用圖示
pub fn default_icon(kind: &str, name: &str) -> &'static str {
    let upper = name.to_uppercase();
    VOCAB.iter().find(|(n, _, keys)| *n == name || keys.iter().any(|k| upper.contains(k))).map_or(if kind == "supply" { DEFAULT_SUPPLY_ICON } else { DEFAULT_ICON }, |(_, icon, _)| icon)
}

pub fn clean_name(name: &str, max: usize) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > max {
        return Err(AppError::BadRequest(format!("名稱需為 1～{max} 字")));
    }
    Ok(name.to_string())
}

/// 圖示必須是 emoji：不能是英數字、控制字元，最多 8 個字元（含組合符號）
pub fn clean_icon(icon: &str) -> AppResult<String> {
    let icon = icon.trim();
    let ok = !icon.is_empty() && icon.chars().count() <= 8 && icon.chars().all(|c| !c.is_ascii_alphanumeric() && !c.is_control() && !c.is_whitespace() && c != '<' && c != '>');
    if ok { Ok(icon.to_string()) } else { Err(AppError::BadRequest("圖示請從清單選一個表情符號".into())) }
}

/// 確保名稱在目錄裡（不在就新增）並累計使用次數；回傳最終使用的圖示。
/// 已存在的選項沿用原本的圖示，不會被覆蓋。
pub async fn ensure_and_bump(db: &Db, kind: &str, name: &str, icon: Option<&str>, user: Uuid) -> AppResult<String> {
    let icon = match icon {
        Some(i) => clean_icon(i)?,
        None => default_icon(kind, name).to_string(),
    };
    sqlx::query("INSERT IGNORE INTO catalog_items (id, kind, name, icon, created_by, created_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(crate::db::id(Uuid::new_v4()))
        .bind(kind)
        .bind(name)
        .bind(&icon)
        .bind(crate::db::id(user))
        .bind(crate::db::ts(Utc::now()))
        .execute(db)
        .await?;
    sqlx::query("UPDATE catalog_items SET use_count = use_count + 1 WHERE kind = ? AND name = ?").bind(kind).bind(name).execute(db).await?;
    let (final_icon,): (String,) = sqlx::query_as("SELECT icon FROM catalog_items WHERE kind = ? AND name = ?").bind(kind).bind(name).fetch_one(db).await?;
    Ok(final_icon)
}

pub async fn items(db: &Db, kind: &str) -> AppResult<Vec<CatalogItem>> {
    Ok(sqlx::query_as("SELECT name, icon, use_count FROM catalog_items WHERE kind = ? ORDER BY use_count DESC, name").bind(kind).fetch_all(db).await?)
}

async fn list(State(state): State<AppState>, _user: AuthUser, Path(kind): Path<String>) -> AppResult<Json<Value>> {
    check_kind(&kind)?;
    Ok(Json(json!({ "items": items(&state.db, &kind).await? })))
}

#[derive(Deserialize)]
struct AddReq {
    name: String,
    icon: Option<String>,
}

/// 單純新增選項（不登記任何事項）
async fn add(State(state): State<AppState>, user: AuthUser, Path(kind): Path<String>, Json(req): Json<AddReq>) -> AppResult<Json<CatalogItem>> {
    check_kind(&kind)?;
    let name = clean_name(&req.name, MAX_NAME_CHARS)?;
    ensure_and_bump(&state.db, &kind, &name, req.icon.as_deref(), user.user_id).await?;
    // 只是新增選項，不算「使用」
    sqlx::query("UPDATE catalog_items SET use_count = GREATEST(use_count - 1, 0) WHERE kind = ? AND name = ?").bind(&kind).bind(&name).execute(&state.db).await?;
    let item: CatalogItem = sqlx::query_as("SELECT name, icon, use_count FROM catalog_items WHERE kind = ? AND name = ?").bind(&kind).bind(&name).fetch_one(&state.db).await?;
    Ok(Json(item))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Match {
    pub name: String,
    pub icon: String,
    /// 已經在選單裡；false 代表是內建詞彙的建議，登記後才會加入選單
    pub known: bool,
}

/// 從辨識出的文字找出餐點／耗材：優先比對選單（最長的名稱優先），其次內建詞彙。
pub fn find_match(text: &str, catalog: &[CatalogItem], kind: &str) -> Option<Match> {
    let upper = text.to_uppercase();
    let mut known: Vec<&CatalogItem> = catalog.iter().filter(|c| upper.contains(&c.name.to_uppercase())).collect();
    known.sort_by_key(|c| std::cmp::Reverse(c.name.chars().count()));
    if let Some(c) = known.first() {
        return Some(Match { name: c.name.clone(), icon: c.icon.clone(), known: true });
    }
    // 內建詞彙：關鍵字越長越具體（「雞蛋糕」比「蛋糕」優先）
    let mut best: Option<(usize, &str, &str)> = None;
    for (name, icon, keys) in VOCAB {
        for k in *keys {
            if upper.contains(k) && best.is_none_or(|(len, ..)| k.chars().count() > len) {
                best = Some((k.chars().count(), name, icon));
            }
        }
    }
    let _ = kind;
    best.map(|(_, name, icon)| {
        let in_catalog = catalog.iter().find(|c| c.name == name);
        Match { name: name.into(), icon: in_catalog.map_or(icon.into(), |c| c.icon.clone()), known: in_catalog.is_some() }
    })
}

/// 拍照辨識：回傳建議的名稱與圖示。辨識不出來（沒有文字、沒裝 Tesseract、沒對到）就 `match` 為 null，
/// 由使用者從選單挑或手動輸入。照片只用來辨識，不會保存。
async fn recognize(State(state): State<AppState>, _user: AuthUser, Path(kind): Path<String>, bytes: Bytes) -> AppResult<Json<Value>> {
    check_kind(&kind)?;
    let stored = media::store(&state.config.media_dir, bytes).await?;
    let text = state.config.ocr.read(&media::file(&state.config.media_dir, stored.id, false)).await;
    media::remove(&state.config.media_dir, stored.id).await;
    let state_name = match (&text, state.config.ocr.available()) {
        (_, false) => "off",
        (None, true) => "failed",
        (Some(_), true) => "ok",
    };
    let found = match &text {
        Some(t) => find_match(t, &items(&state.db, &kind).await?, &kind),
        None => None,
    };
    Ok(Json(json!({ "state": state_name, "match": found })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, icon: &str) -> CatalogItem {
        CatalogItem { name: name.into(), icon: icon.into(), use_count: 0 }
    }

    #[test]
    fn catalog_names_win_and_longest_name_first() {
        let catalog = [item("蛋糕", "🍰"), item("巧克力蛋糕", "🎂")];
        let m = find_match("義美 巧克力蛋糕 6入", &catalog, "snack").unwrap();
        assert_eq!((m.name.as_str(), m.icon.as_str(), m.known), ("巧克力蛋糕", "🎂", true));
    }

    #[test]
    fn vocabulary_suggests_new_names_with_icons() {
        let m = find_match("Fresh Strawberry CAKE 350g", &[], "snack").unwrap();
        assert_eq!((m.name.as_str(), m.icon.as_str(), m.known), ("蛋糕", "🍰", false));
        // 更具體的關鍵字優先：「雞蛋糕」不是「蛋糕」
        assert_eq!(find_match("古早味雞蛋糕", &[], "snack").unwrap().name, "雞蛋糕");
        assert_eq!(find_match("三層抽取式衛生紙 12捲", &[], "supply").unwrap().name, "衛生紙");
    }

    #[test]
    fn nothing_matches_gives_none() {
        assert!(find_match("", &[], "snack").is_none());
        assert!(find_match("營養標示 每份 熱量 120 大卡", &[], "snack").is_none());
    }

    #[test]
    fn icon_validation_accepts_emoji_only() {
        assert!(clean_icon("🍰").is_ok());
        assert!(clean_icon("🧑‍🍳").is_ok());
        assert!(clean_icon("abc").is_err());
        assert!(clean_icon("").is_err());
        assert!(clean_icon("<b>").is_err());
        assert!(clean_icon("🍰🍰🍰🍰🍰🍰🍰🍰🍰").is_err());
    }

    #[test]
    fn default_icons_follow_the_vocabulary() {
        assert_eq!(default_icon("snack", "草莓蛋糕"), "🍰");
        assert_eq!(default_icon("snack", "神秘料理"), DEFAULT_ICON);
        assert_eq!(default_icon("supply", "神秘物品"), DEFAULT_SUPPLY_ICON);
    }
}
