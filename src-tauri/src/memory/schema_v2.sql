CREATE TABLE collector_permissions (
    kind TEXT PRIMARY KEY CHECK (kind IN ('applications', 'files', 'downloads')),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    consent_version INTEGER,
    consented_at_utc_ms INTEGER CHECK (consented_at_utc_ms >= 0),
    CHECK ((consent_version IS NULL) = (consented_at_utc_ms IS NULL)),
    CHECK (enabled = 0 OR consent_version IS NOT NULL)
) STRICT;

INSERT INTO collector_permissions (kind) VALUES ('applications'), ('files'), ('downloads');

CREATE TABLE watched_folders (
    id TEXT PRIMARY KEY CHECK (length(id) = 36),
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('files', 'downloads')),
    authorized_at_utc_ms INTEGER NOT NULL CHECK (authorized_at_utc_ms >= 0)
) STRICT;

CREATE TABLE foreground_sessions (
    session_id TEXT PRIMARY KEY REFERENCES usage_sessions(id) ON DELETE CASCADE,
    app_key TEXT NOT NULL,
    app_name TEXT NOT NULL,
    platform TEXT NOT NULL CHECK (platform IN ('macos', 'windows')),
    last_activity_at_utc_ms INTEGER NOT NULL CHECK (last_activity_at_utc_ms >= 0)
) STRICT;

CREATE TABLE file_activities (
    event_id TEXT PRIMARY KEY REFERENCES activity_events(id) ON DELETE CASCADE,
    folder_id TEXT REFERENCES watched_folders(id) ON DELETE SET NULL,
    file_name TEXT NOT NULL,
    relative_path TEXT NOT NULL
) STRICT;

CREATE INDEX file_activities_folder ON file_activities (folder_id);
