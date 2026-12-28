-- Projects, their repositories and members (rules/B10). Reports and areas belong to a project from now on.
-- This never invents a project: it fails on a database that still has areas, conversations or tickets.

CREATE TABLE projects (
    id TEXT PRIMARY KEY NOT NULL,
    -- Names the folder of the project's documents, so it never changes.
    key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    -- Shown when an employee picks a project.
    description TEXT NOT NULL,
    -- Markdown for the AI.
    context TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE project_repositories (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name TEXT NOT NULL COLLATE NOCASE,
    url TEXT NOT NULL,
    description TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (project_id, name)
) STRICT;

CREATE TABLE project_members (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    PRIMARY KEY (project_id, user_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX project_members_user_id ON project_members (user_id);

CREATE TABLE areas_new (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name TEXT NOT NULL COLLATE NOCASE,
    description TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (project_id, name)
) STRICT;

-- An existing area has no project, so this fails instead of losing it.
INSERT INTO areas_new
SELECT id, NULL, name, description, sort_order, active, created_at, updated_at FROM areas;
DROP TABLE areas;
ALTER TABLE areas_new RENAME TO areas;

-- SQLite cannot add a NOT NULL column without a default. The check does the same, also for existing rows.
ALTER TABLE conversations ADD COLUMN project_id TEXT REFERENCES projects (id) CHECK (project_id IS NOT NULL);
CREATE INDEX conversations_project_id ON conversations (project_id);
ALTER TABLE tickets ADD COLUMN project_id TEXT REFERENCES projects (id) CHECK (project_id IS NOT NULL);
CREATE INDEX tickets_project_id ON tickets (project_id, status, created_at, id);

-- The first folder of the source. NULL: the document is for every project.
ALTER TABLE knowledge_documents ADD COLUMN folder TEXT;
UPDATE knowledge_documents SET folder = substr(source, 1, instr(source, '/') - 1) WHERE instr(source, '/') > 0;

-- An entry that an admin already made keeps its text.
INSERT OR IGNORE INTO categories
    (id, name, description, sort_order, active, is_default, created_at, updated_at) VALUES
    ('00000000-0000-7000-8000-000000000102', 'Problem',
     'Something that exists does not work, is slow, shows an error or cannot be accessed.', 1, 1, 0,
     '2026-12-28T00:00:00.000Z', '2026-12-28T00:00:00.000Z'),
    ('00000000-0000-7000-8000-000000000103', 'Requirement',
     'Someone needs a new function or a change of an existing one, for a known purpose.', 2, 1, 0,
     '2026-12-28T00:00:00.000Z', '2026-12-28T00:00:00.000Z'),
    ('00000000-0000-7000-8000-000000000104', 'Idea',
     'A suggestion that could be useful, without a firm need behind it yet.', 3, 1, 0,
     '2026-12-28T00:00:00.000Z', '2026-12-28T00:00:00.000Z'),
    ('00000000-0000-7000-8000-000000000105', 'Off-topic',
     'The whole conversation is about something else than a problem, a requirement or an idea.', 4, 1, 0,
     '2026-12-28T00:00:00.000Z', '2026-12-28T00:00:00.000Z');
