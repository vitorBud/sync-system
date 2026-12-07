CREATE TABLE devices (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    created_at_utc_ms INTEGER NOT NULL CHECK (created_at_utc_ms >= 0)
) STRICT;

CREATE TABLE memory_settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    local_device_id TEXT NOT NULL REFERENCES devices(id),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1) AND paused <= enabled),
    consent_version INTEGER CHECK (consent_version BETWEEN 1 AND 65535),
    consented_at_utc_ms INTEGER CHECK (consented_at_utc_ms >= 0),
    retention_days INTEGER DEFAULT 90 CHECK (retention_days IN (7, 30, 90, 180, 365)),
    CHECK ((consent_version IS NULL) = (consented_at_utc_ms IS NULL)),
    CHECK (enabled = 0 OR consent_version IS NOT NULL)
) STRICT;

CREATE TABLE privacy_exclusions (
    kind TEXT NOT NULL CHECK (kind IN ('app', 'folder')),
    value TEXT NOT NULL CHECK (length(CAST(value AS BLOB)) BETWEEN 1 AND 4096),
    PRIMARY KEY (kind, value)
) STRICT;

CREATE TABLE activity_events (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    device_id TEXT NOT NULL REFERENCES devices(id),
    category TEXT NOT NULL CHECK (length(category) BETWEEN 1 AND 80),
    type TEXT NOT NULL CHECK (length(type) BETWEEN 1 AND 80),
    source TEXT NOT NULL CHECK (length(source) BETWEEN 1 AND 80),
    occurred_at_utc_ms INTEGER NOT NULL CHECK (occurred_at_utc_ms >= 0),
    metadata_json TEXT CHECK (length(CAST(metadata_json AS BLOB)) <= 8192)
) STRICT;

CREATE TABLE usage_sessions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    device_id TEXT NOT NULL REFERENCES devices(id),
    category TEXT NOT NULL CHECK (length(category) BETWEEN 1 AND 80),
    type TEXT NOT NULL CHECK (length(type) BETWEEN 1 AND 80),
    source TEXT NOT NULL CHECK (length(source) BETWEEN 1 AND 80),
    started_at_utc_ms INTEGER NOT NULL CHECK (started_at_utc_ms >= 0),
    ended_at_utc_ms INTEGER CHECK (ended_at_utc_ms >= started_at_utc_ms)
) STRICT;

CREATE INDEX activity_events_time ON activity_events (occurred_at_utc_ms, id);
CREATE INDEX activity_events_device_time ON activity_events (device_id, occurred_at_utc_ms, id);
CREATE INDEX activity_events_category_time ON activity_events (category, occurred_at_utc_ms, id);
CREATE INDEX usage_sessions_time ON usage_sessions (started_at_utc_ms, id);
CREATE INDEX usage_sessions_device_time ON usage_sessions (device_id, started_at_utc_ms, id);
CREATE INDEX usage_sessions_category_time ON usage_sessions (category, started_at_utc_ms, id);
CREATE INDEX usage_sessions_end ON usage_sessions (ended_at_utc_ms) WHERE ended_at_utc_ms IS NOT NULL;
