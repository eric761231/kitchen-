# Convert the live SQLite kitchen.db into renamed MySQL SQL.
import sqlite3
import sys
import uuid
from pathlib import Path

SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(r"C:\dev\kitchen-export.db")
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(r"D:\程式碼測試區\Rust\kitchen\backend\data\kitchen-mysql.sql")

# old_table -> (new_table, {old_col: new_col})
RENAME = {
    "_sqlx_migrations": (
        "system_migrations",
        {
            "version": "system_version",
            "description": "system_description",
            "installed_on": "system_installed_at",
            "success": "system_success",
            "checksum": "system_checksum",
            "execution_time": "system_execution_time",
        },
    ),
    "app_settings": (
        "system_settings",
        {"key": "system_key", "value": "system_value"},
    ),
    "invites": (
        "system_invites",
        {
            "id": "system_invite_id",
            "user_id": "system_user_id",
            "code_hash": "system_code_hash",
            "expires_at": "system_expires_at",
            "used_at": "system_used_at",
            "created_at": "system_created_at",
        },
    ),
    "devices": (
        "system_devices",
        {
            "id": "system_device_id",
            "user_id": "system_user_id",
            "name": "system_device_name",
            "platform": "system_platform",
            "refresh_hash": "system_refresh_hash",
            "refresh_expires_at": "system_refresh_expires_at",
            "push_subscription": "system_push_subscription",
            "created_at": "system_created_at",
            "last_seen_at": "system_last_seen_at",
            "revoked_at": "system_revoked_at",
        },
    ),
    "push_failures": (
        "system_push_failures",
        {
            "id": "system_failure_id",
            "device_id": "system_device_id",
            "message_seq": "system_message_seq",
            "error": "system_error",
            "created_at": "system_created_at",
        },
    ),
    "users": (
        "kitchen_users",
        {
            "id": "kitchen_user_id",
            "username": "kitchen_username",
            "display_name": "kitchen_display_name",
            "role": "kitchen_role",
            "password_hash": "kitchen_password_hash",
            "disabled_at": "kitchen_disabled_at",
            "created_at": "kitchen_created_at",
            "employee_no": "kitchen_employee_no",
        },
    ),
    "rooms": (
        "kitchen_rooms",
        {
            "id": "kitchen_room_id",
            "kind": "kitchen_room_kind",
            "created_at": "kitchen_created_at",
        },
    ),
    "messages": (
        "kitchen_messages",
        {
            "seq": "kitchen_message_seq",
            "room_id": "kitchen_room_id",
            "sender_id": "kitchen_sender_id",
            "client_id": "kitchen_client_id",
            "body": "kitchen_body",
            "image_id": "kitchen_image_id",
            "image_width": "kitchen_image_width",
            "image_height": "kitchen_image_height",
            "created_at": "kitchen_created_at",
            "task_id": "kitchen_supply_report_id",
            "fridge_item_id": "kitchen_fridge_item_id",
        },
    ),
    "room_reads": (
        "kitchen_reads",
        {
            "room_id": "kitchen_room_id",
            "user_id": "kitchen_user_id",
            "last_read_seq": "kitchen_last_read_seq",
        },
    ),
    "supply_tasks": (
        "kitchen_supply_reports",
        {
            "id": "kitchen_supply_report_id",
            "item": "kitchen_item_name",
            "status": "kitchen_status",
            "reporter_id": "kitchen_reporter_id",
            "image_id": "kitchen_image_id",
            "image_width": "kitchen_image_width",
            "image_height": "kitchen_image_height",
            "ordered_by": "kitchen_ordered_by",
            "ordered_at": "kitchen_ordered_at",
            "arrived_by": "kitchen_arrived_by",
            "arrived_at": "kitchen_arrived_at",
            "updated_by": "kitchen_updated_by",
            "created_at": "kitchen_created_at",
            "updated_at": "kitchen_updated_at",
            "no": "kitchen_serial_no",
            "icon": "kitchen_icon",
        },
    ),
    "fridge_items": (
        "kitchen_fridge_items",
        {
            "id": "kitchen_fridge_item_id",
            "owner_id": "kitchen_owner_id",
            "name": "kitchen_item_name",
            "zone": "kitchen_zone",
            "status": "kitchen_status",
            "expire_on": "kitchen_expire_on",
            "image_id": "kitchen_image_id",
            "image_width": "kitchen_image_width",
            "image_height": "kitchen_image_height",
            "ocr_json": "kitchen_ocr_json",
            "notified_stage": "kitchen_notified_stage",
            "ended_by": "kitchen_ended_by",
            "ended_at": "kitchen_ended_at",
            "created_at": "kitchen_created_at",
            "updated_at": "kitchen_updated_at",
            "cleared_at": "kitchen_cleared_at",
        },
    ),
    "leaves": (
        "kitchen_dayoff",
        {
            "id": "kitchen_dayoff_id",
            "user_id": "kitchen_user_id",
            "start_on": "kitchen_start_on",
            "end_on": "kitchen_end_on",
            "part": "kitchen_part",
            "repeat_until": "kitchen_repeat_until",
            "created_at": "kitchen_created_at",
            "cancelled_at": "kitchen_cancelled_at",
            "cancelled_by": "kitchen_cancelled_by",
        },
    ),
    "leave_skips": (
        "kitchen_dayoff_skips",
        {"leave_id": "kitchen_dayoff_id", "day": "kitchen_day"},
    ),
    "snack_days": (
        "kitchen_snack_days",
        {
            "id": "kitchen_snack_day_id",
            "day": "kitchen_day",
            "assignee_id": "kitchen_assignee_id",
            "note": "kitchen_note",
            "status": "kitchen_status",
            "created_by": "kitchen_created_by",
            "created_at": "kitchen_created_at",
            "updated_at": "kitchen_updated_at",
            "bought_at": "kitchen_bought_at",
            "notified_stage": "kitchen_notified_stage",
            "no": "kitchen_serial_no",
            "icon": "kitchen_icon",
        },
    ),
    "catalog_items": (
        "kitchen_catalog",
        {
            "id": "kitchen_catalog_id",
            "kind": "kitchen_kind",
            "name": "kitchen_item_name",
            "icon": "kitchen_icon",
            "created_by": "kitchen_created_by",
            "created_at": "kitchen_created_at",
            "use_count": "kitchen_use_count",
        },
    ),
    "supply_stock": (
        "kitchen_stock",
        {
            "name": "kitchen_item_name",
            "qty": "kitchen_quantity",
            "min_qty": "kitchen_min_quantity",
            "notified": "kitchen_notified",
            "updated_at": "kitchen_updated_at",
        },
    ),
    "announcements": (
        "kitchen_announcements",
        {
            "id": "kitchen_announcement_id",
            "body": "kitchen_body",
            "status": "kitchen_status",
            "created_by": "kitchen_created_by",
            "source": "kitchen_source",
            "source_seq": "kitchen_source_seq",
            "source_client_id": "kitchen_source_client_id",
            "done_by": "kitchen_done_by",
            "done_at": "kitchen_done_at",
            "created_at": "kitchen_created_at",
            "updated_at": "kitchen_updated_at",
        },
    ),
    "todos": (
        "kitchen_todos",
        {
            "id": "kitchen_todo_id",
            "body": "kitchen_body",
            "status": "kitchen_status",
            "created_by": "kitchen_created_by",
            "source": "kitchen_source",
            "source_seq": "kitchen_source_seq",
            "source_client_id": "kitchen_source_client_id",
            "done_by": "kitchen_done_by",
            "done_at": "kitchen_done_at",
            "created_at": "kitchen_created_at",
            "updated_at": "kitchen_updated_at",
        },
    ),
}

TABLE_ORDER = [
    "_sqlx_migrations",
    "users",
    "invites",
    "devices",
    "rooms",
    "supply_tasks",
    "fridge_items",
    "messages",
    "room_reads",
    "app_settings",
    "push_failures",
    "leaves",
    "leave_skips",
    "snack_days",
    "catalog_items",
    "supply_stock",
    "announcements",
    "todos",
]

SCHEMA = r"""
-- 飽胃站 MySQL 匯入檔
-- 系統表使用 system 前綴；業務表與欄位使用 kitchen 前綴。
-- UUID 已轉成 36 字元字串。請用 UTF-8 / utf8mb4 匯入。
SET NAMES utf8mb4;
SET FOREIGN_KEY_CHECKS = 0;
SET SQL_MODE = 'NO_AUTO_VALUE_ON_ZERO';
SET UNIQUE_CHECKS = 0;

CREATE DATABASE IF NOT EXISTS `kitchen` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
USE `kitchen`;

DROP TABLE IF EXISTS `todos`;
DROP TABLE IF EXISTS `announcements`;
DROP TABLE IF EXISTS `supply_stock`;
DROP TABLE IF EXISTS `catalog_items`;
DROP TABLE IF EXISTS `snack_days`;
DROP TABLE IF EXISTS `leave_skips`;
DROP TABLE IF EXISTS `leaves`;
DROP TABLE IF EXISTS `push_failures`;
DROP TABLE IF EXISTS `app_settings`;
DROP TABLE IF EXISTS `room_reads`;
DROP TABLE IF EXISTS `messages`;
DROP TABLE IF EXISTS `fridge_items`;
DROP TABLE IF EXISTS `supply_tasks`;
DROP TABLE IF EXISTS `rooms`;
DROP TABLE IF EXISTS `devices`;
DROP TABLE IF EXISTS `invites`;
DROP TABLE IF EXISTS `users`;
DROP TABLE IF EXISTS `_sqlx_migrations`;
DROP TABLE IF EXISTS `kitchen_todos`;
DROP TABLE IF EXISTS `kitchen_announcements`;
DROP TABLE IF EXISTS `kitchen_stock`;
DROP TABLE IF EXISTS `kitchen_catalog`;
DROP TABLE IF EXISTS `kitchen_snack_days`;
DROP TABLE IF EXISTS `kitchen_leave_skips`;
DROP TABLE IF EXISTS `kitchen_leaves`;
DROP TABLE IF EXISTS `kitchen_dayoff_skips`;
DROP TABLE IF EXISTS `kitchen_dayoff`;
DROP TABLE IF EXISTS `kitchen_reads`;
DROP TABLE IF EXISTS `kitchen_messages`;
DROP TABLE IF EXISTS `kitchen_fridge_items`;
DROP TABLE IF EXISTS `kitchen_supply_reports`;
DROP TABLE IF EXISTS `kitchen_rooms`;
DROP TABLE IF EXISTS `kitchen_users`;
DROP TABLE IF EXISTS `system_push_failures`;
DROP TABLE IF EXISTS `system_devices`;
DROP TABLE IF EXISTS `system_invites`;
DROP TABLE IF EXISTS `system_settings`;
DROP TABLE IF EXISTS `system_migrations`;

CREATE TABLE `system_migrations` (
    `system_version` BIGINT NOT NULL COMMENT '遷移版本號',
    `system_description` VARCHAR(191) NOT NULL COMMENT '遷移名稱',
    `system_installed_at` TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '套用時間',
    `system_success` TINYINT(1) NOT NULL COMMENT '是否成功：1 成功、0 失敗',
    `system_checksum` CHAR(128) NOT NULL COMMENT '遷移檔檢查碼（十六進位）',
    `system_execution_time` BIGINT NOT NULL COMMENT '執行時間（奈秒）',
    PRIMARY KEY (`system_version`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系統：資料庫遷移紀錄';

CREATE TABLE `system_settings` (
    `system_key` VARCHAR(191) NOT NULL COMMENT '設定名稱',
    `system_value` TEXT NOT NULL COMMENT '設定值',
    PRIMARY KEY (`system_key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系統：設定值，例如推播金鑰';

CREATE TABLE `kitchen_users` (
    `kitchen_user_id` CHAR(36) NOT NULL COMMENT '使用者編號',
    `kitchen_username` VARCHAR(191) NOT NULL COMMENT '登入帳號',
    `kitchen_display_name` VARCHAR(191) NOT NULL COMMENT '顯示名稱',
    `kitchen_role` VARCHAR(16) NOT NULL COMMENT '角色：admin 管理員、buyer 採買、member 成員',
    `kitchen_password_hash` TEXT COMMENT '密碼雜湊，不是明文密碼',
    `kitchen_disabled_at` VARCHAR(40) COMMENT '停用時間；空值代表帳號可用',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_employee_no` VARCHAR(64) COMMENT '員工編號',
    PRIMARY KEY (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='使用者帳號';

CREATE TABLE `system_invites` (
    `system_invite_id` CHAR(36) NOT NULL COMMENT '邀請碼編號',
    `system_user_id` CHAR(36) NOT NULL COMMENT '被邀請的使用者編號',
    `system_code_hash` VARCHAR(191) NOT NULL COMMENT '邀請碼雜湊',
    `system_expires_at` VARCHAR(40) NOT NULL COMMENT '到期時間（UTC）',
    `system_used_at` VARCHAR(40) COMMENT '使用時間；空值代表尚未使用',
    `system_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    PRIMARY KEY (`system_invite_id`),
    CONSTRAINT `system_invites_user_fk` FOREIGN KEY (`system_user_id`) REFERENCES `kitchen_users` (`kitchen_user_id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系統：一次性邀請碼';

CREATE TABLE `system_devices` (
    `system_device_id` CHAR(36) NOT NULL COMMENT '裝置編號',
    `system_user_id` CHAR(36) NOT NULL COMMENT '登入使用者編號',
    `system_device_name` VARCHAR(191) NOT NULL COMMENT '裝置名稱',
    `system_platform` VARCHAR(64) NOT NULL DEFAULT 'unknown' COMMENT '平台，例如 web',
    `system_refresh_hash` VARCHAR(191) NOT NULL COMMENT 'Refresh Token 雜湊',
    `system_refresh_expires_at` VARCHAR(40) NOT NULL COMMENT 'Refresh Token 到期時間（UTC）',
    `system_push_subscription` TEXT COMMENT 'Web Push 訂閱 JSON',
    `system_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `system_last_seen_at` VARCHAR(40) NOT NULL COMMENT '最後上線時間（UTC）',
    `system_revoked_at` VARCHAR(40) COMMENT '撤銷時間；空值代表仍有效',
    PRIMARY KEY (`system_device_id`),
    CONSTRAINT `system_devices_user_fk` FOREIGN KEY (`system_user_id`) REFERENCES `kitchen_users` (`kitchen_user_id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系統：登入裝置與推播訂閱';

CREATE TABLE `kitchen_rooms` (
    `kitchen_room_id` CHAR(36) NOT NULL COMMENT '聊天室編號',
    `kitchen_room_kind` VARCHAR(32) NOT NULL COMMENT '聊天室種類；目前只有 group 全員群組',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    PRIMARY KEY (`kitchen_room_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='聊天室';

CREATE TABLE `kitchen_supply_reports` (
    `kitchen_supply_report_id` CHAR(36) NOT NULL COMMENT '缺貨通報編號',
    `kitchen_item_name` VARCHAR(191) NOT NULL COMMENT '耗材名稱',
    `kitchen_status` VARCHAR(16) NOT NULL COMMENT '狀態：pending 待處理、ordered 已叫貨、arrived 已到貨',
    `kitchen_reporter_id` CHAR(36) NOT NULL COMMENT '通報人編號',
    `kitchen_image_id` CHAR(36) COMMENT '照片編號',
    `kitchen_image_width` BIGINT COMMENT '照片寬度',
    `kitchen_image_height` BIGINT COMMENT '照片高度',
    `kitchen_ordered_by` CHAR(36) COMMENT '標記已叫貨的人',
    `kitchen_ordered_at` VARCHAR(40) COMMENT '標記已叫貨時間（UTC）',
    `kitchen_arrived_by` CHAR(36) COMMENT '標記已到貨的人',
    `kitchen_arrived_at` VARCHAR(40) COMMENT '標記已到貨時間（UTC）',
    `kitchen_updated_by` CHAR(36) COMMENT '最近一次改狀態的人',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    `kitchen_serial_no` BIGINT COMMENT '流水編號',
    `kitchen_icon` VARCHAR(32) NOT NULL DEFAULT '📦' COMMENT '顯示圖示',
    PRIMARY KEY (`kitchen_supply_report_id`),
    CONSTRAINT `kitchen_supply_reports_reporter_fk` FOREIGN KEY (`kitchen_reporter_id`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_supply_reports_ordered_fk` FOREIGN KEY (`kitchen_ordered_by`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_supply_reports_arrived_fk` FOREIGN KEY (`kitchen_arrived_by`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_supply_reports_updated_fk` FOREIGN KEY (`kitchen_updated_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='耗材缺貨通報';

CREATE TABLE `kitchen_fridge_items` (
    `kitchen_fridge_item_id` CHAR(36) NOT NULL COMMENT '冰箱物品編號',
    `kitchen_owner_id` CHAR(36) NOT NULL COMMENT '物主編號',
    `kitchen_item_name` VARCHAR(191) NOT NULL DEFAULT '' COMMENT '物品名稱',
    `kitchen_zone` VARCHAR(16) NOT NULL DEFAULT 'fridge' COMMENT '位置：fridge 冷藏、freezer 冷凍',
    `kitchen_status` VARCHAR(16) NOT NULL COMMENT '狀態：draft 草稿、review 待確認、active 使用中、taken 已取走、discarded 已丟棄',
    `kitchen_expire_on` VARCHAR(16) COMMENT '到期日 YYYY-MM-DD',
    `kitchen_image_id` CHAR(36) NOT NULL COMMENT '照片編號',
    `kitchen_image_width` BIGINT NOT NULL COMMENT '照片寬度',
    `kitchen_image_height` BIGINT NOT NULL COMMENT '照片高度',
    `kitchen_ocr_json` TEXT COMMENT '到期日辨識結果 JSON',
    `kitchen_notified_stage` VARCHAR(32) COMMENT '已通知階段：soon 即將到期、expired 已到期',
    `kitchen_ended_by` CHAR(36) COMMENT '結束這筆資料的人',
    `kitchen_ended_at` VARCHAR(40) COMMENT '結束時間（UTC）',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    `kitchen_cleared_at` VARCHAR(40) COMMENT '從歸檔清單隱藏的時間（UTC）',
    PRIMARY KEY (`kitchen_fridge_item_id`),
    CONSTRAINT `kitchen_fridge_items_owner_fk` FOREIGN KEY (`kitchen_owner_id`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_fridge_items_ended_fk` FOREIGN KEY (`kitchen_ended_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='冰箱物品登記';

CREATE TABLE `kitchen_messages` (
    `kitchen_message_seq` BIGINT NOT NULL AUTO_INCREMENT COMMENT '訊息序號，用於排序與已讀',
    `kitchen_room_id` CHAR(36) NOT NULL COMMENT '聊天室編號',
    `kitchen_sender_id` CHAR(36) COMMENT '發言者編號；空值代表小助手',
    `kitchen_client_id` CHAR(36) COMMENT 'App 產生的訊息編號，用來避免重送重複',
    `kitchen_body` TEXT NOT NULL COMMENT '訊息內容',
    `kitchen_image_id` CHAR(36) COMMENT '照片編號',
    `kitchen_image_width` BIGINT COMMENT '照片寬度',
    `kitchen_image_height` BIGINT COMMENT '照片高度',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '發送時間（UTC）',
    `kitchen_supply_report_id` CHAR(36) COMMENT '關聯的缺貨通報編號',
    `kitchen_fridge_item_id` CHAR(36) COMMENT '關聯的冰箱物品編號',
    PRIMARY KEY (`kitchen_message_seq`),
    CONSTRAINT `kitchen_messages_room_fk` FOREIGN KEY (`kitchen_room_id`) REFERENCES `kitchen_rooms` (`kitchen_room_id`) ON DELETE CASCADE,
    CONSTRAINT `kitchen_messages_sender_fk` FOREIGN KEY (`kitchen_sender_id`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_messages_report_fk` FOREIGN KEY (`kitchen_supply_report_id`) REFERENCES `kitchen_supply_reports` (`kitchen_supply_report_id`),
    CONSTRAINT `kitchen_messages_fridge_fk` FOREIGN KEY (`kitchen_fridge_item_id`) REFERENCES `kitchen_fridge_items` (`kitchen_fridge_item_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='聊天訊息';

CREATE TABLE `kitchen_reads` (
    `kitchen_room_id` CHAR(36) NOT NULL COMMENT '聊天室編號',
    `kitchen_user_id` CHAR(36) NOT NULL COMMENT '使用者編號',
    `kitchen_last_read_seq` BIGINT NOT NULL COMMENT '已讀到的訊息序號',
    PRIMARY KEY (`kitchen_room_id`, `kitchen_user_id`),
    CONSTRAINT `kitchen_reads_room_fk` FOREIGN KEY (`kitchen_room_id`) REFERENCES `kitchen_rooms` (`kitchen_room_id`) ON DELETE CASCADE,
    CONSTRAINT `kitchen_reads_user_fk` FOREIGN KEY (`kitchen_user_id`) REFERENCES `kitchen_users` (`kitchen_user_id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='聊天室已讀位置';

CREATE TABLE `system_push_failures` (
    `system_failure_id` BIGINT NOT NULL AUTO_INCREMENT COMMENT '失敗紀錄編號',
    `system_device_id` CHAR(36) NOT NULL COMMENT '裝置編號',
    `system_message_seq` BIGINT COMMENT '相關訊息序號',
    `system_error` TEXT NOT NULL COMMENT '失敗原因',
    `system_created_at` VARCHAR(40) NOT NULL COMMENT '紀錄時間（UTC）',
    PRIMARY KEY (`system_failure_id`),
    CONSTRAINT `system_push_failures_device_fk` FOREIGN KEY (`system_device_id`) REFERENCES `system_devices` (`system_device_id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系統：推播最終失敗紀錄';

CREATE TABLE `kitchen_dayoff` (
    `kitchen_dayoff_id` CHAR(36) NOT NULL COMMENT '休假編號',
    `kitchen_user_id` CHAR(36) NOT NULL COMMENT '休假人編號',
    `kitchen_start_on` VARCHAR(16) NOT NULL COMMENT '開始日期 YYYY-MM-DD',
    `kitchen_end_on` VARCHAR(16) NOT NULL COMMENT '結束日期 YYYY-MM-DD',
    `kitchen_part` VARCHAR(8) NOT NULL COMMENT '時段：full 全日、am 上午、pm 下午',
    `kitchen_repeat_until` VARCHAR(16) COMMENT '每週重複到這一天；空值代表不重複',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_cancelled_at` VARCHAR(40) COMMENT '取消時間（UTC）',
    `kitchen_cancelled_by` CHAR(36) COMMENT '取消人編號',
    PRIMARY KEY (`kitchen_dayoff_id`),
    CONSTRAINT `kitchen_dayoff_user_fk` FOREIGN KEY (`kitchen_user_id`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_dayoff_cancelled_fk` FOREIGN KEY (`kitchen_cancelled_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='休假資料';

CREATE TABLE `kitchen_dayoff_skips` (
    `kitchen_dayoff_id` CHAR(36) NOT NULL COMMENT '休假編號',
    `kitchen_day` VARCHAR(16) NOT NULL COMMENT '取消的單日 YYYY-MM-DD',
    PRIMARY KEY (`kitchen_dayoff_id`, `kitchen_day`),
    CONSTRAINT `kitchen_dayoff_skips_dayoff_fk` FOREIGN KEY (`kitchen_dayoff_id`) REFERENCES `kitchen_dayoff` (`kitchen_dayoff_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='休假中被取消的單日';

CREATE TABLE `kitchen_snack_days` (
    `kitchen_snack_day_id` CHAR(36) NOT NULL COMMENT '點心日編號',
    `kitchen_day` VARCHAR(16) NOT NULL COMMENT '點心日期 YYYY-MM-DD',
    `kitchen_assignee_id` CHAR(36) NOT NULL COMMENT '負責人編號',
    `kitchen_note` VARCHAR(255) NOT NULL DEFAULT '' COMMENT '備註',
    `kitchen_status` VARCHAR(16) NOT NULL COMMENT '狀態：planned 已安排、bought 已購買、cancelled 已取消',
    `kitchen_created_by` CHAR(36) NOT NULL COMMENT '建立人編號',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    `kitchen_bought_at` VARCHAR(40) COMMENT '標記已購買時間（UTC）',
    `kitchen_notified_stage` VARCHAR(32) COMMENT '已提醒階段：eve 前一天、day 當天',
    `kitchen_serial_no` BIGINT COMMENT '流水編號',
    `kitchen_icon` VARCHAR(32) NOT NULL DEFAULT '🍽️' COMMENT '顯示圖示',
    PRIMARY KEY (`kitchen_snack_day_id`),
    CONSTRAINT `kitchen_snack_days_assignee_fk` FOREIGN KEY (`kitchen_assignee_id`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_snack_days_created_fk` FOREIGN KEY (`kitchen_created_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='點心日安排';

CREATE TABLE `kitchen_catalog` (
    `kitchen_catalog_id` CHAR(36) NOT NULL COMMENT '選項編號',
    `kitchen_kind` VARCHAR(16) NOT NULL COMMENT '種類：snack 餐點、supply 耗材',
    `kitchen_item_name` VARCHAR(191) NOT NULL COMMENT '選項名稱',
    `kitchen_icon` VARCHAR(32) NOT NULL COMMENT '顯示圖示',
    `kitchen_created_by` CHAR(36) COMMENT '建立人編號',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_use_count` BIGINT NOT NULL DEFAULT 0 COMMENT '使用次數',
    PRIMARY KEY (`kitchen_catalog_id`),
    CONSTRAINT `kitchen_catalog_created_fk` FOREIGN KEY (`kitchen_created_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='餐點與耗材下拉選單';

CREATE TABLE `kitchen_stock` (
    `kitchen_item_name` VARCHAR(191) NOT NULL COMMENT '耗材名稱',
    `kitchen_quantity` BIGINT NOT NULL COMMENT '目前數量',
    `kitchen_min_quantity` BIGINT NOT NULL DEFAULT 1 COMMENT '低於此數量就提醒',
    `kitchen_notified` BIGINT NOT NULL DEFAULT 0 COMMENT '這一輪不足是否已提醒：1 已提醒、0 未提醒',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    PRIMARY KEY (`kitchen_item_name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='耗材庫存數量';

CREATE TABLE `kitchen_announcements` (
    `kitchen_announcement_id` CHAR(36) NOT NULL COMMENT '佈達編號',
    `kitchen_body` TEXT NOT NULL COMMENT '佈達內容',
    `kitchen_status` VARCHAR(16) NOT NULL COMMENT '狀態：pending 待佈達、done 佈達完成',
    `kitchen_created_by` CHAR(36) NOT NULL COMMENT '建立人編號',
    `kitchen_source` VARCHAR(16) NOT NULL COMMENT '來源：chat 聊天指令、manual 手動新增',
    `kitchen_source_seq` BIGINT COMMENT '來源聊天訊息序號',
    `kitchen_source_client_id` CHAR(36) COMMENT '來源聊天編號，避免重送重複建檔',
    `kitchen_done_by` CHAR(36) COMMENT '標成完成的人',
    `kitchen_done_at` VARCHAR(40) COMMENT '完成時間（UTC）',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    PRIMARY KEY (`kitchen_announcement_id`),
    CONSTRAINT `kitchen_announcements_created_fk` FOREIGN KEY (`kitchen_created_by`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_announcements_done_fk` FOREIGN KEY (`kitchen_done_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='佈達事項';

CREATE TABLE `kitchen_todos` (
    `kitchen_todo_id` CHAR(36) NOT NULL COMMENT '待辦編號',
    `kitchen_body` TEXT NOT NULL COMMENT '待辦內容',
    `kitchen_status` VARCHAR(16) NOT NULL COMMENT '狀態：pending 待辦、done 已完成',
    `kitchen_created_by` CHAR(36) NOT NULL COMMENT '建立人編號',
    `kitchen_source` VARCHAR(16) NOT NULL COMMENT '來源：chat 聊天指令、manual 手動新增',
    `kitchen_source_seq` BIGINT COMMENT '來源聊天訊息序號',
    `kitchen_source_client_id` CHAR(36) COMMENT '來源聊天編號，避免重送重複建檔',
    `kitchen_done_by` CHAR(36) COMMENT '完成人編號',
    `kitchen_done_at` VARCHAR(40) COMMENT '完成時間（UTC）',
    `kitchen_created_at` VARCHAR(40) NOT NULL COMMENT '建立時間（UTC）',
    `kitchen_updated_at` VARCHAR(40) NOT NULL COMMENT '更新時間（UTC）',
    PRIMARY KEY (`kitchen_todo_id`),
    CONSTRAINT `kitchen_todos_created_fk` FOREIGN KEY (`kitchen_created_by`) REFERENCES `kitchen_users` (`kitchen_user_id`),
    CONSTRAINT `kitchen_todos_done_fk` FOREIGN KEY (`kitchen_done_by`) REFERENCES `kitchen_users` (`kitchen_user_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='一般待辦';
"""

INDEXES = r"""
-- 索引
CREATE UNIQUE INDEX `kitchen_users_username_uq` ON `kitchen_users` (`kitchen_username`);
CREATE UNIQUE INDEX `system_invites_code_hash_uq` ON `system_invites` (`system_code_hash`);
CREATE INDEX `system_invites_user_idx` ON `system_invites` (`system_user_id`);
CREATE INDEX `system_devices_user_idx` ON `system_devices` (`system_user_id`);
CREATE UNIQUE INDEX `kitchen_rooms_kind_uq` ON `kitchen_rooms` (`kitchen_room_kind`);
CREATE UNIQUE INDEX `kitchen_supply_reports_serial_uq` ON `kitchen_supply_reports` (`kitchen_serial_no`);
CREATE INDEX `kitchen_supply_reports_created_idx` ON `kitchen_supply_reports` (`kitchen_created_at`);
CREATE INDEX `kitchen_supply_reports_item_status_idx` ON `kitchen_supply_reports` (`kitchen_item_name`, `kitchen_status`);
CREATE INDEX `kitchen_supply_reports_reporter_idx` ON `kitchen_supply_reports` (`kitchen_reporter_id`);
CREATE INDEX `kitchen_fridge_items_status_expire_idx` ON `kitchen_fridge_items` (`kitchen_status`, `kitchen_expire_on`);
CREATE INDEX `kitchen_fridge_items_owner_idx` ON `kitchen_fridge_items` (`kitchen_owner_id`, `kitchen_status`);
CREATE UNIQUE INDEX `kitchen_messages_image_uq` ON `kitchen_messages` (`kitchen_image_id`);
CREATE UNIQUE INDEX `kitchen_messages_sender_client_uq` ON `kitchen_messages` (`kitchen_sender_id`, `kitchen_client_id`);
CREATE INDEX `kitchen_messages_room_seq_idx` ON `kitchen_messages` (`kitchen_room_id`, `kitchen_message_seq`);
CREATE INDEX `kitchen_messages_report_idx` ON `kitchen_messages` (`kitchen_supply_report_id`);
CREATE INDEX `kitchen_messages_fridge_idx` ON `kitchen_messages` (`kitchen_fridge_item_id`);
CREATE INDEX `kitchen_reads_user_idx` ON `kitchen_reads` (`kitchen_user_id`);
CREATE INDEX `system_push_failures_device_idx` ON `system_push_failures` (`system_device_id`);
CREATE INDEX `kitchen_dayoff_user_idx` ON `kitchen_dayoff` (`kitchen_user_id`, `kitchen_start_on`);
CREATE INDEX `kitchen_dayoff_skips_day_idx` ON `kitchen_dayoff_skips` (`kitchen_day`);
CREATE UNIQUE INDEX `kitchen_snack_days_serial_uq` ON `kitchen_snack_days` (`kitchen_serial_no`);
CREATE INDEX `kitchen_snack_days_day_status_idx` ON `kitchen_snack_days` (`kitchen_day`, `kitchen_status`);
CREATE INDEX `kitchen_snack_days_assignee_idx` ON `kitchen_snack_days` (`kitchen_assignee_id`);
CREATE UNIQUE INDEX `kitchen_catalog_kind_name_uq` ON `kitchen_catalog` (`kitchen_kind`, `kitchen_item_name`);
CREATE INDEX `kitchen_catalog_kind_use_idx` ON `kitchen_catalog` (`kitchen_kind`, `kitchen_use_count`);
CREATE INDEX `kitchen_announcements_status_created_idx` ON `kitchen_announcements` (`kitchen_status`, `kitchen_created_at`);
CREATE UNIQUE INDEX `kitchen_announcements_source_client_uq` ON `kitchen_announcements` (`kitchen_source_client_id`);
CREATE INDEX `kitchen_announcements_created_by_idx` ON `kitchen_announcements` (`kitchen_created_by`);
CREATE INDEX `kitchen_todos_status_created_idx` ON `kitchen_todos` (`kitchen_status`, `kitchen_created_at`);
CREATE UNIQUE INDEX `kitchen_todos_source_client_uq` ON `kitchen_todos` (`kitchen_source_client_id`);
CREATE INDEX `kitchen_todos_created_by_idx` ON `kitchen_todos` (`kitchen_created_by`);
"""


def sql_literal(value):
    if value is None:
        return "NULL"
    if isinstance(value, bytes):
        if len(value) == 16:
            return "'" + str(uuid.UUID(bytes=value)) + "'"
        return "'" + value.hex() + "'"
    if isinstance(value, bool):
        return "1" if value else "0"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        return repr(value)
    text = str(value).replace("\\", "\\\\").replace("'", "''")
    return "'" + text + "'"


def main():
    conn = sqlite3.connect(str(SRC))
    conn.row_factory = sqlite3.Row
    lines = [SCHEMA.strip(), "", INDEXES.strip(), ""]
    counts = {}
    for old_table in TABLE_ORDER:
        new_table, colmap = RENAME[old_table]
        rows = conn.execute(f'SELECT * FROM "{old_table}"').fetchall()
        counts[new_table] = len(rows)
        if not rows:
            lines.append(f"-- {new_table}: 0 rows")
            lines.append("")
            continue
        old_cols = list(rows[0].keys())
        new_cols = [colmap[c] for c in old_cols]
        col_sql = ", ".join(f"`{c}`" for c in new_cols)
        lines.append(f"-- {new_table}: {len(rows)} rows")
        for row in rows:
            values = ", ".join(sql_literal(row[c]) for c in old_cols)
            lines.append(f"INSERT INTO `{new_table}` ({col_sql}) VALUES ({values});")
        lines.append("")
    lines.append("SET UNIQUE_CHECKS = 1;")
    lines.append("SET FOREIGN_KEY_CHECKS = 1;")
    lines.append("")
    OUT.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"wrote {OUT} bytes={OUT.stat().st_size}")
    for table, count in counts.items():
        print(f"{table}={count}")
    text = OUT.read_text(encoding="utf-8")
    print("bom=" + str(OUT.read_bytes()[:3] == b"\xef\xbb\xbf"))
    print("old_binary=" + str("BINARY(16)" in text or "X'" in text))
    print("create_table=" + str(text.count("CREATE TABLE")))
    print("create_index=" + str(text.count("CREATE INDEX") + text.count("CREATE UNIQUE INDEX")))
    sample = [line for line in text.splitlines() if line.startswith("INSERT INTO `kitchen_users`")][0]
    print("sample_user=" + sample[:220])


if __name__ == "__main__":
    main()
