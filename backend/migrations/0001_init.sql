-- 帳號、邀請碼、裝置（W1）
-- SQLite：UUID 以 16 位元組 BLOB 存放；時間由程式寫入（RFC 3339 UTC 字串），不使用 SQL 的目前時間函式。

CREATE TABLE users (
    id            BLOB PRIMARY KEY NOT NULL,
    username      TEXT NOT NULL UNIQUE,
    display_name  TEXT NOT NULL,
    role          TEXT NOT NULL CHECK (role IN ('admin', 'buyer', 'member')),
    password_hash TEXT,
    disabled_at   TEXT,
    created_at    TEXT NOT NULL
);

-- 一次性邀請碼：只存雜湊，用過或過期即失效
CREATE TABLE invites (
    id         BLOB PRIMARY KEY NOT NULL,
    user_id    BLOB NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    code_hash  TEXT NOT NULL UNIQUE,
    expires_at TEXT NOT NULL,
    used_at    TEXT,
    created_at TEXT NOT NULL
);

-- 每台登入的裝置一筆；Refresh Token 只存雜湊，每次續期都輪替
CREATE TABLE devices (
    id                 BLOB PRIMARY KEY NOT NULL,
    user_id            BLOB NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name               TEXT NOT NULL,
    platform           TEXT NOT NULL DEFAULT 'unknown',
    refresh_hash       TEXT NOT NULL,
    refresh_expires_at TEXT NOT NULL,
    push_token         TEXT,
    created_at         TEXT NOT NULL,
    last_seen_at       TEXT NOT NULL,
    revoked_at         TEXT
);

CREATE INDEX devices_user_id_idx ON devices(user_id);
