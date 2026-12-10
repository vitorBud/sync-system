CREATE TABLE memory_index_sources (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('files', 'applications', 'device', 'games')),
    label TEXT NOT NULL,
    root TEXT,
    root_key TEXT,
    consent_version INTEGER NOT NULL CHECK (consent_version = 1),
    authorized_at_utc_ms INTEGER NOT NULL,
    updated_at_utc_ms INTEGER,
    generation INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL CHECK (state IN ('queued', 'running', 'ready', 'partial', 'paused', 'cancelled', 'unavailable')),
    scanned INTEGER NOT NULL DEFAULT 0,
    CHECK ((kind = 'files') = (root IS NOT NULL)),
    CHECK ((root IS NULL) = (root_key IS NULL))
);
CREATE UNIQUE INDEX memory_index_folders ON memory_index_sources(root_key) WHERE kind = 'files';
CREATE UNIQUE INDEX memory_index_inventory ON memory_index_sources(kind) WHERE kind <> 'files';
CREATE INDEX memory_index_jobs ON memory_index_sources(state, authorized_at_utc_ms);

CREATE TABLE memory_index_entities (
    id TEXT PRIMARY KEY NOT NULL,
    source_id TEXT NOT NULL REFERENCES memory_index_sources(id) ON DELETE CASCADE,
    entry_key TEXT NOT NULL,
    name TEXT NOT NULL,
    search_text TEXT NOT NULL,
    relative_path TEXT,
    path_key TEXT,
    native_key TEXT,
    extension TEXT,
    byte_size INTEGER,
    created_at_utc_ms INTEGER,
    modified_at_utc_ms INTEGER,
    discovered_at_utc_ms INTEGER NOT NULL,
    observed_at_utc_ms INTEGER NOT NULL,
    generation INTEGER NOT NULL,
    available INTEGER NOT NULL CHECK (available IN (0, 1)),
    metadata TEXT NOT NULL DEFAULT '{}',
    UNIQUE (source_id, entry_key)
);
CREATE INDEX memory_index_identity ON memory_index_entities(source_id, native_key) WHERE native_key IS NOT NULL;
CREATE INDEX memory_index_path ON memory_index_entities(path_key) WHERE path_key IS NOT NULL;
CREATE INDEX memory_index_order ON memory_index_entities(available, observed_at_utc_ms DESC, id);
