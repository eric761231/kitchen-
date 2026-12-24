-- 耗材庫存：每個耗材選項的實際數量。沒有列代表還沒盤點過。
CREATE TABLE supply_stock (
    name       TEXT PRIMARY KEY NOT NULL,
    qty        INTEGER NOT NULL,
    min_qty    INTEGER NOT NULL DEFAULT 1,
    -- 這一輪「快沒了」已經通知過
    notified   INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);
