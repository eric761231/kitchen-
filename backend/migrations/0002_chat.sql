-- 聊天、已讀、Web Push（W2）

-- 目前只有一個全員群組，小助手也在裡面發言；保留 kind 以便日後增加自訂群組
CREATE TABLE rooms (
    id         BLOB PRIMARY KEY NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('group')),
    created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX rooms_single_group_idx ON rooms(kind) WHERE kind = 'group';

-- seq 全域遞增：用於排序、已讀位置，以及離線後「補 seq 之後的訊息」。
-- sender_id 為 NULL 代表小助手。client_id 由 App 產生，重送同一則不會重複建立。
CREATE TABLE messages (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    room_id    BLOB NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    sender_id  BLOB REFERENCES users(id),
    client_id  BLOB,
    body       TEXT NOT NULL,
    -- 照片檔存在 media 資料夾：<image_id>.jpg 與 <image_id>-thumb.jpg
    image_id     BLOB UNIQUE,
    image_width  INTEGER,
    image_height INTEGER,
    created_at TEXT NOT NULL,
    CHECK (body <> '' OR image_id IS NOT NULL),
    UNIQUE (sender_id, client_id)
);
CREATE INDEX messages_room_seq_idx ON messages(room_id, seq);

CREATE TABLE room_reads (
    room_id       BLOB NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    user_id       BLOB NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    last_read_seq INTEGER NOT NULL,
    PRIMARY KEY (room_id, user_id)
);

-- 伺服器自行產生並保存的設定（例如 VAPID 金鑰）。
-- VAPID 金鑰放資料庫是為了隨備份一起還原：金鑰一變，所有人的推播訂閱都會失效。
CREATE TABLE app_settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

-- 推播最終失敗的紀錄（重試後仍失敗，或訂閱已失效）
CREATE TABLE push_failures (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id   BLOB NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    message_seq INTEGER,
    error       TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

-- 舊欄位 push_token 改存 Web Push 訂閱（JSON：endpoint、p256dh、auth）
ALTER TABLE devices RENAME COLUMN push_token TO push_subscription;
UPDATE devices SET push_subscription = NULL;
