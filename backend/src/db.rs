//! MySQL 連線、與匯入資料表對應的檢視，以及 CHAR(36)／文字時間的讀寫型別。

use std::{
    ops::Deref,
    path::Path,
    str::FromStr,
};

use anyhow::{Context, bail};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{
    Decode, Encode, MySql, Type,
    encode::IsNull,
    error::BoxDynError,
    mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions, MySqlTypeInfo, MySqlValueRef},
};
use uuid::Uuid;

use crate::config::Config;

pub type Db = MySqlPool;

/// 資料庫裡的 UUID 以 36 字元字串存放，不能用 sqlx 預設的 16 位元組格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DbUuid(pub Uuid);

impl From<Uuid> for DbUuid {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<DbUuid> for Uuid {
    fn from(value: DbUuid) -> Self {
        value.0
    }
}

impl Deref for DbUuid {
    type Target = Uuid;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Type<MySql> for DbUuid {
    fn type_info() -> MySqlTypeInfo {
        <String as Type<MySql>>::type_info()
    }
    fn compatible(ty: &MySqlTypeInfo) -> bool {
        <String as Type<MySql>>::compatible(ty)
    }
}

impl<'q> Encode<'q, MySql> for DbUuid {
    fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
        <String as Encode<MySql>>::encode(self.0.hyphenated().to_string(), buf)
    }
}

impl<'r> Decode<'r, MySql> for DbUuid {
    fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
        let text = <String as Decode<MySql>>::decode(value)?;
        Ok(Self(Uuid::parse_str(&text)?))
    }
}

/// 時間以 RFC 3339 UTC 字串存放，和匯入資料一致，字串比較才能維持先後順序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DbTime(pub DateTime<Utc>);

impl From<DateTime<Utc>> for DbTime {
    fn from(value: DateTime<Utc>) -> Self {
        Self(value)
    }
}

impl From<DbTime> for DateTime<Utc> {
    fn from(value: DbTime) -> Self {
        value.0
    }
}

impl Deref for DbTime {
    type Target = DateTime<Utc>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Type<MySql> for DbTime {
    fn type_info() -> MySqlTypeInfo {
        <String as Type<MySql>>::type_info()
    }
    fn compatible(ty: &MySqlTypeInfo) -> bool {
        <String as Type<MySql>>::compatible(ty)
    }
}

impl<'q> Encode<'q, MySql> for DbTime {
    fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
        <String as Encode<MySql>>::encode(self.0.to_rfc3339_opts(SecondsFormat::Micros, true), buf)
    }
}

impl<'r> Decode<'r, MySql> for DbTime {
    fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
        let text = <String as Decode<MySql>>::decode(value)?;
        Ok(Self(DateTime::parse_from_rfc3339(&text).map_err(|e| e.to_string())?.with_timezone(&Utc)))
    }
}

/// 日期以 YYYY-MM-DD 字串存放。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DbDate(pub NaiveDate);

impl From<NaiveDate> for DbDate {
    fn from(value: NaiveDate) -> Self {
        Self(value)
    }
}

impl From<DbDate> for NaiveDate {
    fn from(value: DbDate) -> Self {
        value.0
    }
}

impl Deref for DbDate {
    type Target = NaiveDate;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Type<MySql> for DbDate {
    fn type_info() -> MySqlTypeInfo {
        <String as Type<MySql>>::type_info()
    }
    fn compatible(ty: &MySqlTypeInfo) -> bool {
        <String as Type<MySql>>::compatible(ty)
    }
}

impl<'q> Encode<'q, MySql> for DbDate {
    fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
        <String as Encode<MySql>>::encode(self.0.format("%Y-%m-%d").to_string(), buf)
    }
}

impl<'r> Decode<'r, MySql> for DbDate {
    fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
        let text = <String as Decode<MySql>>::decode(value)?;
        Ok(Self(NaiveDate::from_str(&text)?))
    }
}

pub fn id(value: Uuid) -> DbUuid {
    DbUuid(value)
}

pub fn opt_id(value: Option<Uuid>) -> Option<DbUuid> {
    value.map(DbUuid)
}

pub fn ts(value: DateTime<Utc>) -> DbTime {
    DbTime(value)
}

pub fn day(value: NaiveDate) -> DbDate {
    DbDate(value)
}

pub fn opt_day(value: Option<NaiveDate>) -> Option<DbDate> {
    value.map(DbDate)
}

pub fn database_label(config: &Config) -> String {
    format!("mysql://{}@{}:{}/{}", config.database_user, config.database_host, config.database_port, config.database_name)
}

fn connect_options(config: &Config) -> MySqlConnectOptions {
    MySqlConnectOptions::new()
        .host(&config.database_host)
        .port(config.database_port)
        .username(&config.database_user)
        .password(&config.database_password)
        .database(&config.database_name)
        .charset("utf8mb4")
}

/// 連接 MySQL。資料表不存在時建立；已匯入的 kitchen_*／system_* 表會保留。
pub async fn open_db(config: &Config) -> anyhow::Result<Db> {
    if config.database_name.is_empty() || !config.database_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("資料庫名稱只能使用英數與底線");
    }
    let server = MySqlConnectOptions::new()
        .host(&config.database_host)
        .port(config.database_port)
        .username(&config.database_user)
        .password(&config.database_password)
        .charset("utf8mb4");
    let mut conn = sqlx::ConnectOptions::connect(&server)
        .await
        .with_context(|| format!("無法連接 MySQL {}:{}", config.database_host, config.database_port))?;
    let create = format!(
        "CREATE DATABASE IF NOT EXISTS `{}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
        config.database_name
    );
    sqlx::query(sqlx::AssertSqlSafe(create))
        .execute(&mut conn)
        .await
        .with_context(|| format!("無法建立資料庫 {}", config.database_name))?;
    drop(conn);

    let db = MySqlPoolOptions::new()
        .max_connections(8)
        .connect_with(connect_options(config))
        .await
        .with_context(|| format!("無法開啟 MySQL 資料庫 {}", database_label(config)))?;
    ensure_schema(&db).await?;
    Ok(db)
}

async fn ensure_schema(db: &Db) -> anyhow::Result<()> {
    for statement in SCHEMA.split(";") {
        let sql = statement.trim();
        if sql.is_empty() {
            continue;
        }
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(db)
            .await
            .with_context(|| format!("無法建立資料表：{}", sql.lines().next().unwrap_or(sql)))?;
    }
    add_column_if_missing(db, "kitchen_messages", "kitchen_recalled_at", "VARCHAR(40) NULL COMMENT '收回時間（UTC）；空值代表未收回'").await?;
    // 產生欄位要 MySQL 5.7.6 以上。5.5 沒有這個語法，改由程式在寫入前檢查重複。
    if mysql_supports_generated_columns(db).await? {
        add_generated_unique(
            db,
            "kitchen_supply_reports",
            "kitchen_open_item",
            "VARCHAR(191) GENERATED ALWAYS AS (CASE WHEN `kitchen_status` <> 'arrived' THEN `kitchen_item_name` ELSE NULL END) STORED",
            "kitchen_supply_open_item_uq",
        )
        .await?;
        add_generated_unique(
            db,
            "kitchen_snack_days",
            "kitchen_active_day",
            "VARCHAR(16) GENERATED ALWAYS AS (CASE WHEN `kitchen_status` <> 'cancelled' THEN `kitchen_day` ELSE NULL END) STORED",
            "kitchen_snack_active_day_uq",
        )
        .await?;
    }
    for statement in VIEWS.split(";") {
        let sql = statement.trim();
        if sql.is_empty() {
            continue;
        }
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(db)
            .await
            .with_context(|| format!("無法建立資料檢視：{}", sql.lines().next().unwrap_or(sql)))?;
    }
    seed_catalog(db).await?;
    Ok(())
}

async fn mysql_supports_generated_columns(db: &Db) -> anyhow::Result<bool> {
    let version: String = sqlx::query_scalar("SELECT VERSION()").fetch_one(db).await?;
    let numeric = version.split(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or(&version);
    let mut parts = numeric.split('.').filter_map(|part| part.parse::<u32>().ok());
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    Ok((major, minor, patch) >= (5, 7, 6))
}

async fn column_exists(db: &Db, table: &str, column: &str) -> anyhow::Result<bool> {
    let found: Option<(i64,)> = sqlx::query_as(
        "SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ?",
    )
    .bind(table)
    .bind(column)
    .fetch_optional(db)
    .await?;
    Ok(found.is_some())
}

async fn add_column_if_missing(db: &Db, table: &str, column: &str, definition: &str) -> anyhow::Result<()> {
    if column_exists(db, table, column).await? {
        return Ok(());
    }
    let sql = format!("ALTER TABLE `{table}` ADD COLUMN `{column}` {definition}");
    sqlx::query(sqlx::AssertSqlSafe(sql)).execute(db).await.with_context(|| format!("無法新增欄位 {table}.{column}"))?;
    Ok(())
}

async fn add_generated_unique(db: &Db, table: &str, column: &str, definition: &str, index: &str) -> anyhow::Result<()> {
    if !column_exists(db, table, column).await? {
        let sql = format!("ALTER TABLE `{table}` ADD COLUMN `{column}` {definition}");
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(db).await.with_context(|| format!("無法新增欄位 {table}.{column}"))?;
    }
    let found: Option<(i64,)> = sqlx::query_as(
        "SELECT 1 FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND INDEX_NAME = ?",
    )
    .bind(table)
    .bind(index)
    .fetch_optional(db)
    .await?;
    if found.is_none() {
        let sql = format!("CREATE UNIQUE INDEX `{index}` ON `{table}` (`{column}`)");
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(db).await.with_context(|| format!("無法建立索引 {index}"))?;
    }
    Ok(())
}

async fn seed_catalog(db: &Db) -> anyhow::Result<()> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM catalog_items").fetch_one(db).await?;
    if count > 0 {
        return Ok(());
    }
    let now = ts(Utc::now());
    let seeds = [
        ("supply", "餐巾紙", "🧻"),
        ("supply", "擦手紙", "📄"),
        ("supply", "酒精", "🧴"),
        ("snack", "蛋糕", "🍰"),
        ("snack", "麵包", "🍞"),
        ("snack", "餅乾", "🍪"),
        ("snack", "水果", "🍎"),
        ("snack", "手搖飲", "🧋"),
        ("snack", "雞蛋糕", "🧁"),
    ];
    for (kind, name, icon) in seeds {
        sqlx::query("INSERT INTO catalog_items (id, kind, name, icon, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(id(Uuid::new_v4()))
            .bind(kind)
            .bind(name)
            .bind(icon)
            .bind(now)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// 啟動時列出目前 MySQL 讀到的資料表與筆數。
pub async fn log_loaded_tables(db: &Db, label: &str, selected: &[String]) -> anyhow::Result<()> {
    tracing::info!("資料庫：{label}");
    let existing: Vec<(String,)> = sqlx::query_as(
        "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE' ORDER BY TABLE_NAME",
    )
    .fetch_all(db)
    .await
    .context("無法列出資料表")?;
    let existing_names: Vec<String> = existing.into_iter().map(|(name,)| name).collect();
    let tables: Vec<String> = if selected.is_empty() {
        existing_names.clone()
    } else {
        for name in selected {
            if !existing_names.iter().any(|have| have == name) && view_base(name).is_none_or(|base| !existing_names.iter().any(|have| have == base)) {
                tracing::warn!("設定要載入的資料表不存在：{name}");
            }
        }
        selected.to_vec()
    };
    tracing::info!("讀取資料表：");
    for name in tables {
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let target = if existing_names.iter().any(|have| have == &name) {
            name.clone()
        } else if let Some(base) = view_base(&name) {
            base.to_string()
        } else {
            tracing::warn!("設定要載入的資料表不存在：{name}");
            continue;
        };
        let count: (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM `{target}`")))
            .fetch_one(db)
            .await
            .with_context(|| format!("無法讀取資料表 {target}"))?;
        tracing::info!("  {target} {} 筆", count.0);
    }
    Ok(())
}

fn view_base(name: &str) -> Option<&'static str> {
    Some(match name {
        "users" => "kitchen_users",
        "rooms" => "kitchen_rooms",
        "messages" => "kitchen_messages",
        "room_reads" => "kitchen_reads",
        "supply_tasks" => "kitchen_supply_reports",
        "fridge_items" => "kitchen_fridge_items",
        "leaves" => "kitchen_dayoff",
        "leave_skips" => "kitchen_dayoff_skips",
        "snack_days" => "kitchen_snack_days",
        "catalog_items" => "kitchen_catalog",
        "supply_stock" => "kitchen_stock",
        "announcements" => "kitchen_announcements",
        "todos" => "kitchen_todos",
        "devices" => "system_devices",
        "invites" => "system_invites",
        "app_settings" => "system_settings",
        "push_failures" => "system_push_failures",
        _ => return None,
    })
}

/// 線上備份：把 MySQL 資料表匯出成 SQL，只保留最新 `keep` 份；照片補進 `media` 子資料夾。
pub async fn backup(db: &Db, media: &Path, dir: &Path, keep: usize) -> anyhow::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("無法建立備份資料夾 {}", dir.display()))?;
    let file = dir.join(format!("kitchen-{}.sql", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    let mut out = String::from("SET NAMES utf8mb4;\nSET FOREIGN_KEY_CHECKS = 0;\n");
    let tables: Vec<(String,)> = sqlx::query_as(
        "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE' ORDER BY TABLE_NAME",
    )
    .fetch_all(db)
    .await
    .context("無法列出備份資料表")?;
    for (table,) in tables {
        if !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let columns: Vec<(String,)> = sqlx::query_as(
            "SELECT COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND EXTRA NOT LIKE '%GENERATED%' ORDER BY ORDINAL_POSITION",
        )
        .bind(&table)
        .fetch_all(db)
        .await?;
        if columns.is_empty() {
            continue;
        }
        let col_sql = columns.iter().map(|(name,)| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT {col_sql} FROM `{table}`")))
            .fetch_all(db)
            .await
            .with_context(|| format!("無法讀取資料表 {table}"))?;
        out.push_str(&format!("-- {table}: {} rows\n", rows.len()));
        for row in rows {
            let values = columns
                .iter()
                .enumerate()
                .map(|(i, _)| sql_literal(&row, i))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ");
            out.push_str(&format!("INSERT INTO `{table}` ({col_sql}) VALUES ({values});\n"));
        }
        out.push('\n');
    }
    out.push_str("SET FOREIGN_KEY_CHECKS = 1;\n");
    std::fs::write(&file, out).with_context(|| format!("無法寫入備份 {}", file.display()))?;
    crate::media::backup(media, &dir.join("media"))?;

    let mut old: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("kitchen-") && n.ends_with(".sql")))
        .collect();
    old.sort();
    let excess = old.len().saturating_sub(keep);
    for p in &old[..excess] {
        let _ = std::fs::remove_file(p);
    }
    Ok(file)
}

fn sql_literal(row: &sqlx::mysql::MySqlRow, index: usize) -> anyhow::Result<String> {
    use sqlx::{Row, ValueRef};
    let raw = row.try_get_raw(index)?;
    if raw.is_null() {
        return Ok("NULL".into());
    }
    if let Ok(value) = row.try_get::<i64, _>(index) {
        return Ok(value.to_string());
    }
    if let Ok(value) = row.try_get::<u64, _>(index) {
        return Ok(value.to_string());
    }
    let text: String = row.try_get(index).or_else(|_| row.try_get::<Vec<u8>, _>(index).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))?;
    Ok(format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''")))
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS `system_settings` (
    `system_key` VARCHAR(191) NOT NULL,
    `system_value` TEXT NOT NULL,
    PRIMARY KEY (`system_key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_users` (
    `kitchen_user_id` CHAR(36) NOT NULL,
    `kitchen_username` VARCHAR(191) NOT NULL,
    `kitchen_display_name` VARCHAR(191) NOT NULL,
    `kitchen_role` VARCHAR(16) NOT NULL,
    `kitchen_password_hash` TEXT,
    `kitchen_disabled_at` VARCHAR(40),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_employee_no` VARCHAR(64),
    PRIMARY KEY (`kitchen_user_id`),
    UNIQUE KEY `kitchen_users_username_uq` (`kitchen_username`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `system_invites` (
    `system_invite_id` CHAR(36) NOT NULL,
    `system_user_id` CHAR(36) NOT NULL,
    `system_code_hash` VARCHAR(191) NOT NULL,
    `system_expires_at` VARCHAR(40) NOT NULL,
    `system_used_at` VARCHAR(40),
    `system_created_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`system_invite_id`),
    UNIQUE KEY `system_invites_code_hash_uq` (`system_code_hash`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `system_devices` (
    `system_device_id` CHAR(36) NOT NULL,
    `system_user_id` CHAR(36) NOT NULL,
    `system_device_name` VARCHAR(191) NOT NULL,
    `system_platform` VARCHAR(64) NOT NULL DEFAULT 'unknown',
    `system_refresh_hash` VARCHAR(191) NOT NULL,
    `system_refresh_expires_at` VARCHAR(40) NOT NULL,
    `system_push_subscription` TEXT,
    `system_created_at` VARCHAR(40) NOT NULL,
    `system_last_seen_at` VARCHAR(40) NOT NULL,
    `system_revoked_at` VARCHAR(40),
    PRIMARY KEY (`system_device_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_rooms` (
    `kitchen_room_id` CHAR(36) NOT NULL,
    `kitchen_room_kind` VARCHAR(32) NOT NULL,
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`kitchen_room_id`),
    UNIQUE KEY `kitchen_rooms_kind_uq` (`kitchen_room_kind`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_supply_reports` (
    `kitchen_supply_report_id` CHAR(36) NOT NULL,
    `kitchen_item_name` VARCHAR(191) NOT NULL,
    `kitchen_status` VARCHAR(16) NOT NULL,
    `kitchen_reporter_id` CHAR(36) NOT NULL,
    `kitchen_image_id` CHAR(36),
    `kitchen_image_width` BIGINT,
    `kitchen_image_height` BIGINT,
    `kitchen_ordered_by` CHAR(36),
    `kitchen_ordered_at` VARCHAR(40),
    `kitchen_arrived_by` CHAR(36),
    `kitchen_arrived_at` VARCHAR(40),
    `kitchen_updated_by` CHAR(36),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    `kitchen_serial_no` BIGINT,
    `kitchen_icon` VARCHAR(32) NOT NULL DEFAULT '📦',
    PRIMARY KEY (`kitchen_supply_report_id`),
    UNIQUE KEY `kitchen_supply_reports_serial_uq` (`kitchen_serial_no`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_fridge_items` (
    `kitchen_fridge_item_id` CHAR(36) NOT NULL,
    `kitchen_owner_id` CHAR(36) NOT NULL,
    `kitchen_item_name` VARCHAR(191) NOT NULL DEFAULT '',
    `kitchen_zone` VARCHAR(16) NOT NULL DEFAULT 'fridge',
    `kitchen_status` VARCHAR(16) NOT NULL,
    `kitchen_expire_on` VARCHAR(16),
    `kitchen_image_id` CHAR(36) NOT NULL,
    `kitchen_image_width` BIGINT NOT NULL,
    `kitchen_image_height` BIGINT NOT NULL,
    `kitchen_ocr_json` TEXT,
    `kitchen_notified_stage` VARCHAR(32),
    `kitchen_ended_by` CHAR(36),
    `kitchen_ended_at` VARCHAR(40),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    `kitchen_cleared_at` VARCHAR(40),
    PRIMARY KEY (`kitchen_fridge_item_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_messages` (
    `kitchen_message_seq` BIGINT NOT NULL AUTO_INCREMENT,
    `kitchen_room_id` CHAR(36) NOT NULL,
    `kitchen_sender_id` CHAR(36),
    `kitchen_client_id` CHAR(36),
    `kitchen_body` TEXT NOT NULL,
    `kitchen_image_id` CHAR(36),
    `kitchen_image_width` BIGINT,
    `kitchen_image_height` BIGINT,
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_supply_report_id` CHAR(36),
    `kitchen_fridge_item_id` CHAR(36),
    `kitchen_recalled_at` VARCHAR(40),
    PRIMARY KEY (`kitchen_message_seq`),
    UNIQUE KEY `kitchen_messages_image_uq` (`kitchen_image_id`),
    UNIQUE KEY `kitchen_messages_sender_client_uq` (`kitchen_sender_id`, `kitchen_client_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_reads` (
    `kitchen_room_id` CHAR(36) NOT NULL,
    `kitchen_user_id` CHAR(36) NOT NULL,
    `kitchen_last_read_seq` BIGINT NOT NULL,
    PRIMARY KEY (`kitchen_room_id`, `kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `system_push_failures` (
    `system_failure_id` BIGINT NOT NULL AUTO_INCREMENT,
    `system_device_id` CHAR(36) NOT NULL,
    `system_message_seq` BIGINT,
    `system_error` TEXT NOT NULL,
    `system_created_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`system_failure_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_dayoff` (
    `kitchen_dayoff_id` CHAR(36) NOT NULL,
    `kitchen_user_id` CHAR(36) NOT NULL,
    `kitchen_start_on` VARCHAR(16) NOT NULL,
    `kitchen_end_on` VARCHAR(16) NOT NULL,
    `kitchen_part` VARCHAR(8) NOT NULL,
    `kitchen_repeat_until` VARCHAR(16),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_cancelled_at` VARCHAR(40),
    `kitchen_cancelled_by` CHAR(36),
    PRIMARY KEY (`kitchen_dayoff_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_dayoff_skips` (
    `kitchen_dayoff_id` CHAR(36) NOT NULL,
    `kitchen_day` VARCHAR(16) NOT NULL,
    PRIMARY KEY (`kitchen_dayoff_id`, `kitchen_day`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_snack_days` (
    `kitchen_snack_day_id` CHAR(36) NOT NULL,
    `kitchen_day` VARCHAR(16) NOT NULL,
    `kitchen_assignee_id` CHAR(36) NOT NULL,
    `kitchen_note` VARCHAR(255) NOT NULL DEFAULT '',
    `kitchen_status` VARCHAR(16) NOT NULL,
    `kitchen_created_by` CHAR(36) NOT NULL,
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    `kitchen_bought_at` VARCHAR(40),
    `kitchen_notified_stage` VARCHAR(32),
    `kitchen_serial_no` BIGINT,
    `kitchen_icon` VARCHAR(32) NOT NULL DEFAULT '🍽️',
    PRIMARY KEY (`kitchen_snack_day_id`),
    UNIQUE KEY `kitchen_snack_days_serial_uq` (`kitchen_serial_no`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_catalog` (
    `kitchen_catalog_id` CHAR(36) NOT NULL,
    `kitchen_kind` VARCHAR(16) NOT NULL,
    `kitchen_item_name` VARCHAR(191) NOT NULL,
    `kitchen_icon` VARCHAR(32) NOT NULL,
    `kitchen_created_by` CHAR(36),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_use_count` BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (`kitchen_catalog_id`),
    UNIQUE KEY `kitchen_catalog_kind_name_uq` (`kitchen_kind`, `kitchen_item_name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_stock` (
    `kitchen_item_name` VARCHAR(191) NOT NULL,
    `kitchen_quantity` BIGINT NOT NULL,
    `kitchen_min_quantity` BIGINT NOT NULL DEFAULT 1,
    `kitchen_notified` BIGINT NOT NULL DEFAULT 0,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`kitchen_item_name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_announcements` (
    `kitchen_announcement_id` CHAR(36) NOT NULL,
    `kitchen_body` TEXT NOT NULL,
    `kitchen_status` VARCHAR(16) NOT NULL,
    `kitchen_created_by` CHAR(36) NOT NULL,
    `kitchen_source` VARCHAR(16) NOT NULL,
    `kitchen_source_seq` BIGINT,
    `kitchen_source_client_id` CHAR(36),
    `kitchen_done_by` CHAR(36),
    `kitchen_done_at` VARCHAR(40),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`kitchen_announcement_id`),
    UNIQUE KEY `kitchen_announcements_source_client_uq` (`kitchen_source_client_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `kitchen_todos` (
    `kitchen_todo_id` CHAR(36) NOT NULL,
    `kitchen_body` TEXT NOT NULL,
    `kitchen_status` VARCHAR(16) NOT NULL,
    `kitchen_created_by` CHAR(36) NOT NULL,
    `kitchen_source` VARCHAR(16) NOT NULL,
    `kitchen_source_seq` BIGINT,
    `kitchen_source_client_id` CHAR(36),
    `kitchen_done_by` CHAR(36),
    `kitchen_done_at` VARCHAR(40),
    `kitchen_created_at` VARCHAR(40) NOT NULL,
    `kitchen_updated_at` VARCHAR(40) NOT NULL,
    PRIMARY KEY (`kitchen_todo_id`),
    UNIQUE KEY `kitchen_todos_source_client_uq` (`kitchen_source_client_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci
"#;

const VIEWS: &str = r#"
CREATE OR REPLACE VIEW `users` AS SELECT `kitchen_user_id` AS `id`, `kitchen_username` AS `username`, `kitchen_display_name` AS `display_name`, `kitchen_role` AS `role`, `kitchen_password_hash` AS `password_hash`, `kitchen_disabled_at` AS `disabled_at`, `kitchen_created_at` AS `created_at`, `kitchen_employee_no` AS `employee_no` FROM `kitchen_users`;
CREATE OR REPLACE VIEW `invites` AS SELECT `system_invite_id` AS `id`, `system_user_id` AS `user_id`, `system_code_hash` AS `code_hash`, `system_expires_at` AS `expires_at`, `system_used_at` AS `used_at`, `system_created_at` AS `created_at` FROM `system_invites`;
CREATE OR REPLACE VIEW `devices` AS SELECT `system_device_id` AS `id`, `system_user_id` AS `user_id`, `system_device_name` AS `name`, `system_platform` AS `platform`, `system_refresh_hash` AS `refresh_hash`, `system_refresh_expires_at` AS `refresh_expires_at`, `system_push_subscription` AS `push_subscription`, `system_created_at` AS `created_at`, `system_last_seen_at` AS `last_seen_at`, `system_revoked_at` AS `revoked_at` FROM `system_devices`;
CREATE OR REPLACE VIEW `rooms` AS SELECT `kitchen_room_id` AS `id`, `kitchen_room_kind` AS `kind`, `kitchen_created_at` AS `created_at` FROM `kitchen_rooms`;
CREATE OR REPLACE VIEW `supply_tasks` AS SELECT `kitchen_supply_report_id` AS `id`, `kitchen_item_name` AS `item`, `kitchen_status` AS `status`, `kitchen_reporter_id` AS `reporter_id`, `kitchen_image_id` AS `image_id`, `kitchen_image_width` AS `image_width`, `kitchen_image_height` AS `image_height`, `kitchen_ordered_by` AS `ordered_by`, `kitchen_ordered_at` AS `ordered_at`, `kitchen_arrived_by` AS `arrived_by`, `kitchen_arrived_at` AS `arrived_at`, `kitchen_updated_by` AS `updated_by`, `kitchen_created_at` AS `created_at`, `kitchen_updated_at` AS `updated_at`, `kitchen_serial_no` AS `no`, `kitchen_icon` AS `icon` FROM `kitchen_supply_reports`;
CREATE OR REPLACE VIEW `fridge_items` AS SELECT `kitchen_fridge_item_id` AS `id`, `kitchen_owner_id` AS `owner_id`, `kitchen_item_name` AS `name`, `kitchen_zone` AS `zone`, `kitchen_status` AS `status`, `kitchen_expire_on` AS `expire_on`, `kitchen_image_id` AS `image_id`, `kitchen_image_width` AS `image_width`, `kitchen_image_height` AS `image_height`, `kitchen_ocr_json` AS `ocr_json`, `kitchen_notified_stage` AS `notified_stage`, `kitchen_ended_by` AS `ended_by`, `kitchen_ended_at` AS `ended_at`, `kitchen_created_at` AS `created_at`, `kitchen_updated_at` AS `updated_at`, `kitchen_cleared_at` AS `cleared_at` FROM `kitchen_fridge_items`;
CREATE OR REPLACE VIEW `messages` AS SELECT `kitchen_message_seq` AS `seq`, `kitchen_room_id` AS `room_id`, `kitchen_sender_id` AS `sender_id`, `kitchen_client_id` AS `client_id`, `kitchen_body` AS `body`, `kitchen_image_id` AS `image_id`, `kitchen_image_width` AS `image_width`, `kitchen_image_height` AS `image_height`, `kitchen_created_at` AS `created_at`, `kitchen_supply_report_id` AS `task_id`, `kitchen_fridge_item_id` AS `fridge_item_id`, `kitchen_recalled_at` AS `recalled_at` FROM `kitchen_messages`;
CREATE OR REPLACE VIEW `room_reads` AS SELECT `kitchen_room_id` AS `room_id`, `kitchen_user_id` AS `user_id`, `kitchen_last_read_seq` AS `last_read_seq` FROM `kitchen_reads`;
CREATE OR REPLACE VIEW `app_settings` AS SELECT `system_key` AS `key`, `system_value` AS `value` FROM `system_settings`;
CREATE OR REPLACE VIEW `push_failures` AS SELECT `system_failure_id` AS `id`, `system_device_id` AS `device_id`, `system_message_seq` AS `message_seq`, `system_error` AS `error`, `system_created_at` AS `created_at` FROM `system_push_failures`;
CREATE OR REPLACE VIEW `leaves` AS SELECT `kitchen_dayoff_id` AS `id`, `kitchen_user_id` AS `user_id`, `kitchen_start_on` AS `start_on`, `kitchen_end_on` AS `end_on`, `kitchen_part` AS `part`, `kitchen_repeat_until` AS `repeat_until`, `kitchen_created_at` AS `created_at`, `kitchen_cancelled_at` AS `cancelled_at`, `kitchen_cancelled_by` AS `cancelled_by` FROM `kitchen_dayoff`;
CREATE OR REPLACE VIEW `leave_skips` AS SELECT `kitchen_dayoff_id` AS `leave_id`, `kitchen_day` AS `day` FROM `kitchen_dayoff_skips`;
CREATE OR REPLACE VIEW `snack_days` AS SELECT `kitchen_snack_day_id` AS `id`, `kitchen_day` AS `day`, `kitchen_assignee_id` AS `assignee_id`, `kitchen_note` AS `note`, `kitchen_status` AS `status`, `kitchen_created_by` AS `created_by`, `kitchen_created_at` AS `created_at`, `kitchen_updated_at` AS `updated_at`, `kitchen_bought_at` AS `bought_at`, `kitchen_notified_stage` AS `notified_stage`, `kitchen_serial_no` AS `no`, `kitchen_icon` AS `icon` FROM `kitchen_snack_days`;
CREATE OR REPLACE VIEW `catalog_items` AS SELECT `kitchen_catalog_id` AS `id`, `kitchen_kind` AS `kind`, `kitchen_item_name` AS `name`, `kitchen_icon` AS `icon`, `kitchen_created_by` AS `created_by`, `kitchen_created_at` AS `created_at`, `kitchen_use_count` AS `use_count` FROM `kitchen_catalog`;
CREATE OR REPLACE VIEW `supply_stock` AS SELECT `kitchen_item_name` AS `name`, `kitchen_quantity` AS `qty`, `kitchen_min_quantity` AS `min_qty`, `kitchen_notified` AS `notified`, `kitchen_updated_at` AS `updated_at` FROM `kitchen_stock`;
CREATE OR REPLACE VIEW `announcements` AS SELECT `kitchen_announcement_id` AS `id`, `kitchen_body` AS `body`, `kitchen_status` AS `status`, `kitchen_created_by` AS `created_by`, `kitchen_source` AS `source`, `kitchen_source_seq` AS `source_seq`, `kitchen_source_client_id` AS `source_client_id`, `kitchen_done_by` AS `done_by`, `kitchen_done_at` AS `done_at`, `kitchen_created_at` AS `created_at`, `kitchen_updated_at` AS `updated_at` FROM `kitchen_announcements`;
CREATE OR REPLACE VIEW `todos` AS SELECT `kitchen_todo_id` AS `id`, `kitchen_body` AS `body`, `kitchen_status` AS `status`, `kitchen_created_by` AS `created_by`, `kitchen_source` AS `source`, `kitchen_source_seq` AS `source_seq`, `kitchen_source_client_id` AS `source_client_id`, `kitchen_done_by` AS `done_by`, `kitchen_done_at` AS `done_at`, `kitchen_created_at` AS `created_at`, `kitchen_updated_at` AS `updated_at` FROM `kitchen_todos`
"#;
