-- 傳錯的訊息可收回：內容留在資料庫，對外不再顯示原文與照片
ALTER TABLE messages ADD COLUMN recalled_at TEXT;
