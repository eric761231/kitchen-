-- 耗材缺貨通報（W4）：待處理 → 已叫貨 → 已到貨

CREATE TABLE supply_tasks (
    id           BLOB PRIMARY KEY NOT NULL,
    item         TEXT NOT NULL,
    status       TEXT NOT NULL CHECK (status IN ('pending', 'ordered', 'arrived')),
    reporter_id  BLOB NOT NULL REFERENCES users(id),
    image_id     BLOB,
    image_width  INTEGER,
    image_height INTEGER,
    ordered_by   BLOB REFERENCES users(id),
    ordered_at   TEXT,
    arrived_by   BLOB REFERENCES users(id),
    arrived_at   TEXT,
    -- 最近一次改變狀態的人；用於「復原」。復原後清空，不能連續復原
    updated_by   BLOB REFERENCES users(id),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- 每個品項同一時間只能有一筆未結案通報（不重複建單）
CREATE UNIQUE INDEX supply_tasks_open_item_idx ON supply_tasks(item) WHERE status <> 'arrived';
CREATE INDEX supply_tasks_created_idx ON supply_tasks(created_at);

-- 小助手的通報卡片訊息指向通報；卡片上的狀態與按鈕即時反映通報目前的狀態
ALTER TABLE messages ADD COLUMN task_id BLOB REFERENCES supply_tasks(id);
