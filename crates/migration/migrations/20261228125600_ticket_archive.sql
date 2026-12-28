-- When a closed ticket was taken off the board and the list. NULL: it was not.
ALTER TABLE tickets ADD COLUMN archived_at TEXT CHECK (archived_at IS NULL OR status = 'closed');
