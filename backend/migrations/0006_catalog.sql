-- 選項目錄（餐點、耗材）、流水編號、員工編號

-- 員工編號：管理者建立帳號時填；沒填就顯示帳號
ALTER TABLE users ADD COLUMN employee_no TEXT;

-- 下拉選單的選項。手動輸入新名稱時自動加入，下次就出現在選單。icon 是 emoji
CREATE TABLE catalog_items (
    id         BLOB PRIMARY KEY NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('snack', 'supply')),
    name       TEXT NOT NULL,
    icon       TEXT NOT NULL,
    created_by BLOB REFERENCES users(id),
    created_at TEXT NOT NULL,
    use_count  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (kind, name)
);

INSERT INTO catalog_items (id, kind, name, icon, created_at) VALUES
    (randomblob(16), 'supply', '餐巾紙', '🧻', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'supply', '擦手紙', '📄', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'supply', '酒精',   '🧴', '2026-01-01T00:00:00Z');

INSERT INTO catalog_items (id, kind, name, icon, created_at) VALUES
    (randomblob(16), 'snack', '蛋糕',   '🍰', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'snack', '麵包',   '🍞', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'snack', '餅乾',   '🍪', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'snack', '水果',   '🍎', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'snack', '手搖飲', '🧋', '2026-01-01T00:00:00Z'),
    (randomblob(16), 'snack', '雞蛋糕', '🧁', '2026-01-01T00:00:00Z');

-- 流水編號與圖示（點心日、缺貨通報）
ALTER TABLE snack_days ADD COLUMN no INTEGER;
ALTER TABLE snack_days ADD COLUMN icon TEXT NOT NULL DEFAULT '🍽️';
ALTER TABLE supply_tasks ADD COLUMN no INTEGER;
ALTER TABLE supply_tasks ADD COLUMN icon TEXT NOT NULL DEFAULT '📦';

UPDATE snack_days SET no = (SELECT COUNT(*) FROM snack_days b WHERE b.rowid <= snack_days.rowid);
UPDATE supply_tasks SET no = (SELECT COUNT(*) FROM supply_tasks b WHERE b.rowid <= supply_tasks.rowid);
UPDATE supply_tasks SET icon = COALESCE((SELECT icon FROM catalog_items c WHERE c.kind = 'supply' AND c.name = supply_tasks.item), '📦');

CREATE UNIQUE INDEX snack_days_no_idx ON snack_days(no);
CREATE UNIQUE INDEX supply_tasks_no_idx ON supply_tasks(no);
