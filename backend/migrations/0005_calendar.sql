-- 休假與點心（W6）

-- 休假：start_on～end_on 每天套用 part（全日／上午／下午）。
-- 每週重複：start_on 與 end_on 同一天，之後每隔 7 天重複到 repeat_until（含）。
CREATE TABLE leaves (
    id           BLOB PRIMARY KEY NOT NULL,
    user_id      BLOB NOT NULL REFERENCES users(id),
    start_on     TEXT NOT NULL,
    end_on       TEXT NOT NULL,
    part         TEXT NOT NULL CHECK (part IN ('full', 'am', 'pm')),
    repeat_until TEXT,
    created_at   TEXT NOT NULL,
    cancelled_at TEXT,
    cancelled_by BLOB REFERENCES users(id),
    CHECK (end_on >= start_on),
    CHECK (repeat_until IS NULL OR (start_on = end_on AND repeat_until >= start_on))
);
CREATE INDEX leaves_user_idx ON leaves(user_id, start_on);

-- 只取消其中某一天（重複休假或連續休假的單日）
CREATE TABLE leave_skips (
    leave_id BLOB NOT NULL REFERENCES leaves(id),
    day      TEXT NOT NULL,
    PRIMARY KEY (leave_id, day)
);

-- 點心日：某天由某人負責準備點心
CREATE TABLE snack_days (
    id             BLOB PRIMARY KEY NOT NULL,
    day            TEXT NOT NULL,
    assignee_id    BLOB NOT NULL REFERENCES users(id),
    note           TEXT NOT NULL DEFAULT '',
    status         TEXT NOT NULL CHECK (status IN ('planned', 'bought', 'cancelled')),
    created_by     BLOB NOT NULL REFERENCES users(id),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    bought_at      TEXT,
    -- 最近一次已提醒的階段（eve＝前一天、day＝當天）；同一階段只提醒一次
    notified_stage TEXT
);
-- 同一天只能有一個點心日
CREATE UNIQUE INDEX snack_days_day_idx ON snack_days(day) WHERE status <> 'cancelled';
