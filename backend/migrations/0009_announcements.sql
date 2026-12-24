-- 佈達：待佈達／佈達完成。聊天「紀錄」指令與手動新增共用。
CREATE TABLE announcements (
    id               BLOB PRIMARY KEY NOT NULL,
    body             TEXT NOT NULL,
    status           TEXT NOT NULL CHECK (status IN ('pending', 'done')),
    created_by       BLOB NOT NULL REFERENCES users(id),
    source           TEXT NOT NULL CHECK (source IN ('chat', 'manual')),
    source_seq       INTEGER,
    source_client_id BLOB,
    done_by          BLOB REFERENCES users(id),
    done_at          TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);

CREATE UNIQUE INDEX announcements_source_client_idx ON announcements(source_client_id) WHERE source_client_id IS NOT NULL;
CREATE INDEX announcements_status_created_idx ON announcements(status, created_at);
