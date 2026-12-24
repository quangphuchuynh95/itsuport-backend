-- Areas, categories and priorities (rules/B06 §6).

CREATE TABLE areas (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    description TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE categories (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    description TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (active = 1 OR is_default = 0)
) STRICT;

CREATE UNIQUE INDEX categories_one_default ON categories (is_default) WHERE is_default = 1;

CREATE TABLE priorities (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    description TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    -- Higher is more severe.
    rank INTEGER NOT NULL,
    is_urgent INTEGER NOT NULL CHECK (is_urgent IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (active = 1 OR is_default = 0)
) STRICT;

CREATE UNIQUE INDEX priorities_one_default ON priorities (is_default) WHERE is_default = 1;

INSERT INTO categories (id, name, description, sort_order, active, is_default, created_at, updated_at) VALUES
    ('00000000-0000-7000-8000-000000000101', 'General', 'Anything that fits no other category.', 0, 1, 1,
     '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z');

INSERT INTO priorities (id, name, description, sort_order, active, is_default, rank, is_urgent, created_at, updated_at)
VALUES
    ('00000000-0000-7000-8000-000000000201', 'Normal', 'The problem can wait for its turn.', 0, 1, 1, 0, 0,
     '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z');
