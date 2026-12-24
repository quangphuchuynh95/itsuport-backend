-- Approved documents and their searchable passages (rules/B07 §4).

CREATE TABLE knowledge_documents (
    id TEXT PRIMARY KEY NOT NULL,
    -- Path below the knowledge folder.
    source TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    text TEXT NOT NULL,
    -- SHA-256 of the file.
    version TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE knowledge_passages (
    id INTEGER PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES knowledge_documents (id) ON DELETE CASCADE,
    heading TEXT NOT NULL,
    text TEXT NOT NULL
) STRICT;

CREATE INDEX knowledge_passages_document_id ON knowledge_passages (document_id);

CREATE VIRTUAL TABLE knowledge_passages_fts USING fts5 (
    heading, text,
    content = 'knowledge_passages', content_rowid = 'id', tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER knowledge_passages_fts_insert AFTER INSERT ON knowledge_passages BEGIN
    INSERT INTO knowledge_passages_fts (rowid, heading, text) VALUES (new.id, new.heading, new.text);
END;

CREATE TRIGGER knowledge_passages_fts_delete AFTER DELETE ON knowledge_passages BEGIN
    INSERT INTO knowledge_passages_fts (knowledge_passages_fts, rowid, heading, text)
    VALUES ('delete', old.id, old.heading, old.text);
END;
