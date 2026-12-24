-- Users, roles, credentials and sessions (rules/B02).

CREATE TABLE roles (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    -- The Admin role: it always has every permission and cannot be edited or deleted.
    is_protected INTEGER NOT NULL DEFAULT 0 CHECK (is_protected IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX roles_one_protected ON roles (is_protected) WHERE is_protected = 1;

CREATE TABLE role_permissions (
    role_id TEXT NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    permission TEXT NOT NULL,
    PRIMARY KEY (role_id, permission)
) STRICT, WITHOUT ROWID;

CREATE TABLE users (
    id TEXT PRIMARY KEY NOT NULL,
    email TEXT NOT NULL COLLATE NOCASE UNIQUE,
    display_name TEXT NOT NULL,
    role_id TEXT NOT NULL REFERENCES roles (id),
    state TEXT NOT NULL CHECK (state IN ('active', 'disabled')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE INDEX users_role_id ON users (role_id);

-- Absent until the invite is accepted.
CREATE TABLE password_credentials (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    password_hash TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE auth_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('invite', 'reset')),
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TEXT NOT NULL,
    used_at TEXT,
    created_at TEXT NOT NULL
) STRICT;

CREATE INDEX auth_tokens_user_id ON auth_tokens (user_id, kind);
CREATE INDEX auth_tokens_expires_at ON auth_tokens (expires_at);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    -- The absolute end; the idle end follows from last_seen_at.
    expires_at TEXT NOT NULL
) STRICT;

CREATE INDEX sessions_user_id ON sessions (user_id);
CREATE INDEX sessions_expires_at ON sessions (expires_at);

INSERT INTO roles (id, name, is_protected, created_at, updated_at) VALUES
    ('00000000-0000-7000-8000-000000000001', 'Admin', 1, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z'),
    ('00000000-0000-7000-8000-000000000002', 'Employee', 0, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z');

INSERT INTO role_permissions (role_id, permission) VALUES
    ('00000000-0000-7000-8000-000000000002', 'report.create'),
    ('00000000-0000-7000-8000-000000000002', 'report.view_own');
