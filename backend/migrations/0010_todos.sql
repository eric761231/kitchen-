-- 一般待辦：聊天 @ 指令與手動新增。與佈達、缺貨通報分開。
CREATE TABLE todos (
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

CREATE UNIQUE INDEX todos_source_client_idx ON todos(source_client_id) WHERE source_client_id IS NOT NULL;
CREATE INDEX todos_status_created_idx ON todos(status, created_at);
