-- Conversations, tickets and attachments (rules/B04, B05, B06).

CREATE TABLE conversations (
    id TEXT PRIMARY KEY NOT NULL,
    owner_id TEXT NOT NULL REFERENCES users (id),
    -- The area the employee picked before writing.
    area_id TEXT REFERENCES areas (id),
    latest_seq INTEGER NOT NULL DEFAULT 0,
    idempotency_key TEXT NOT NULL,
    -- 1 from the first message until the ticket is submitted.
    is_collecting INTEGER NOT NULL DEFAULT 0 CHECK (is_collecting IN (0, 1)),
    created_at TEXT NOT NULL,
    last_message_at TEXT NOT NULL,
    UNIQUE (owner_id, idempotency_key)
) STRICT;

CREATE INDEX conversations_area_id ON conversations (area_id);
CREATE INDEX conversations_idle ON conversations (last_message_at) WHERE is_collecting = 1;

CREATE TABLE messages (
    id TEXT PRIMARY KEY NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    -- The sequence of its message.created event.
    seq INTEGER NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('employee', 'assistant')),
    text TEXT NOT NULL,
    generation_id TEXT,
    created_at TEXT NOT NULL,
    UNIQUE (conversation_id, seq)
) STRICT;

CREATE TABLE generations (
    id TEXT PRIMARY KEY NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    -- The assistant message it will create.
    message_id TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('active', 'done', 'failed', 'cancelled')),
    cancel_requested INTEGER NOT NULL DEFAULT 0 CHECK (cancel_requested IN (0, 1)),
    -- The newest message it answers.
    up_to_seq INTEGER NOT NULL,
    failure_code TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT
) STRICT;

CREATE INDEX generations_conversation_id ON generations (conversation_id, started_at);
CREATE UNIQUE INDEX generations_one_active ON generations (conversation_id) WHERE state = 'active';

CREATE TABLE conversation_events (
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    -- The `type` and `data` of the server frame.
    event TEXT NOT NULL CHECK (json_valid(event)),
    created_at TEXT NOT NULL,
    PRIMARY KEY (conversation_id, seq)
) STRICT, WITHOUT ROWID;

CREATE TABLE command_receipts (
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    command_id TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    committed_seq INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (conversation_id, command_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE ticket_counter (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    last_number INTEGER NOT NULL
) STRICT;

INSERT INTO ticket_counter (id, last_number) VALUES (1, 1000);

CREATE TABLE tickets (
    id TEXT PRIMARY KEY NOT NULL,
    number INTEGER NOT NULL UNIQUE,
    reference TEXT NOT NULL UNIQUE,
    conversation_id TEXT NOT NULL UNIQUE REFERENCES conversations (id) ON DELETE CASCADE,
    reporter_id TEXT NOT NULL REFERENCES users (id),
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    area_id TEXT REFERENCES areas (id),
    category_id TEXT REFERENCES categories (id),
    priority_id TEXT REFERENCES priorities (id),
    impact TEXT NOT NULL DEFAULT '',
    environment TEXT,
    reproduction_steps TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(reproduction_steps)),
    expected_behavior TEXT,
    actual_behavior TEXT,
    error_details TEXT,
    attempted_solutions TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(attempted_solutions)),
    missing_information TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(missing_information)),
    status TEXT NOT NULL CHECK (status IN ('collecting', 'open', 'in_progress', 'resolved', 'closed')),
    resolution_outcome TEXT NOT NULL CHECK (resolution_outcome IN (
        'unknown', 'workaround_confirmed', 'requires_team', 'resolved_by_reporter', 'resolved_by_team'
    )),
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    closed_at TEXT
) STRICT;

CREATE INDEX tickets_status_created ON tickets (status, created_at, id);
CREATE INDEX tickets_status_updated ON tickets (status, updated_at, id);
CREATE INDEX tickets_reporter_id ON tickets (reporter_id, created_at);
CREATE INDEX tickets_area_id ON tickets (area_id);
CREATE INDEX tickets_category_id ON tickets (category_id);
CREATE INDEX tickets_priority_id ON tickets (priority_id);
CREATE INDEX tickets_closed_at ON tickets (closed_at) WHERE status = 'closed';

CREATE VIRTUAL TABLE tickets_fts USING fts5 (
    reference, title, description,
    content = 'tickets', content_rowid = 'number', tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER tickets_fts_insert AFTER INSERT ON tickets BEGIN
    INSERT INTO tickets_fts (rowid, reference, title, description)
    VALUES (new.number, new.reference, new.title, new.description);
END;

CREATE TRIGGER tickets_fts_delete AFTER DELETE ON tickets BEGIN
    INSERT INTO tickets_fts (tickets_fts, rowid, reference, title, description)
    VALUES ('delete', old.number, old.reference, old.title, old.description);
END;

CREATE TRIGGER tickets_fts_update AFTER UPDATE OF title, description ON tickets BEGIN
    INSERT INTO tickets_fts (tickets_fts, rowid, reference, title, description)
    VALUES ('delete', old.number, old.reference, old.title, old.description);
    INSERT INTO tickets_fts (rowid, reference, title, description)
    VALUES (new.number, new.reference, new.title, new.description);
END;

-- Fields the AI must not overwrite, because a person chose the value.
CREATE TABLE ticket_field_locks (
    ticket_id TEXT NOT NULL REFERENCES tickets (id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    locked_by TEXT NOT NULL REFERENCES users (id),
    created_at TEXT NOT NULL,
    PRIMARY KEY (ticket_id, field)
) STRICT, WITHOUT ROWID;

CREATE INDEX ticket_field_locks_locked_by ON ticket_field_locks (locked_by);

CREATE TABLE ticket_activity (
    id TEXT PRIMARY KEY NOT NULL,
    ticket_id TEXT NOT NULL REFERENCES tickets (id) ON DELETE CASCADE,
    actor_kind TEXT NOT NULL CHECK (actor_kind IN ('handler', 'reporter', 'ai', 'system')),
    actor_id TEXT REFERENCES users (id),
    action TEXT NOT NULL,
    -- [{ field, from, to }]
    changes TEXT NOT NULL CHECK (json_valid(changes)),
    created_at TEXT NOT NULL,
    CHECK ((actor_kind IN ('handler', 'reporter')) = (actor_id IS NOT NULL))
) STRICT;

CREATE INDEX ticket_activity_ticket_id ON ticket_activity (ticket_id, id);
CREATE INDEX ticket_activity_actor_id ON ticket_activity (actor_id);

CREATE TABLE attachments (
    id TEXT PRIMARY KEY NOT NULL,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL REFERENCES users (id),
    -- NULL until a message uses it.
    message_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
    object_key TEXT NOT NULL UNIQUE,
    file_name TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    -- pending: the object is being stored. deleting: it is being removed. deleted: it is gone, the row stays.
    state TEXT NOT NULL CHECK (state IN ('pending', 'stored', 'deleting', 'deleted')),
    created_at TEXT NOT NULL
) STRICT;

CREATE INDEX attachments_conversation_id ON attachments (conversation_id);
CREATE INDEX attachments_owner_id ON attachments (owner_id);
CREATE INDEX attachments_message_id ON attachments (message_id);
CREATE INDEX attachments_unused ON attachments (created_at) WHERE message_id IS NULL;
CREATE INDEX attachments_deleting ON attachments (id) WHERE state = 'deleting';
