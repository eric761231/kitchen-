-- 冰箱登記（W5）：拍照 → 辨識到期日 → 人工確認 → 到期提醒 → 取走／保留／丟棄

CREATE TABLE fridge_items (
    id             BLOB PRIMARY KEY NOT NULL,
    owner_id       BLOB NOT NULL REFERENCES users(id),
    name           TEXT NOT NULL DEFAULT '',
    zone           TEXT NOT NULL DEFAULT 'fridge' CHECK (zone IN ('fridge', 'freezer')),
    -- draft：剛拍照、還沒確認（不廣播、不提醒）；review：已登記但到期日未確認（不提醒）
    -- active：已確認到期日；taken：已取走；discarded：已丟棄
    status         TEXT NOT NULL CHECK (status IN ('draft', 'review', 'active', 'taken', 'discarded')),
    expire_on      TEXT,
    image_id       BLOB NOT NULL,
    image_width    INTEGER NOT NULL,
    image_height   INTEGER NOT NULL,
    -- 辨識結果（JSON）：建議的日期、候選日期；只在 draft／review 階段給 App 使用
    ocr_json       TEXT,
    -- 最近一次已通知的階段（soon／expired）；同一階段只通知一次，改到期日就重置
    notified_stage TEXT,
    ended_by       BLOB REFERENCES users(id),
    ended_at       TEXT,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    CHECK (status <> 'active' OR expire_on IS NOT NULL)
);

CREATE INDEX fridge_items_status_expire_idx ON fridge_items(status, expire_on);
CREATE INDEX fridge_items_owner_idx ON fridge_items(owner_id, status);

ALTER TABLE messages ADD COLUMN fridge_item_id BLOB REFERENCES fridge_items(id);
