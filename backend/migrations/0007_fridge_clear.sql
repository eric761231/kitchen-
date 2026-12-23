-- 歸檔清除：只是從歸檔清單隱藏，聊天裡舊的到期卡片仍指向這筆資料
ALTER TABLE fridge_items ADD COLUMN cleared_at TEXT;
