CREATE TABLE memory_projects (
    id TEXT PRIMARY KEY CHECK (length(id) = 36),
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    authorized_at_utc_ms INTEGER NOT NULL,
    revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1)),
    git_consent_version INTEGER,
    git_messages INTEGER NOT NULL DEFAULT 0 CHECK (git_messages IN (0, 1)),
    editor TEXT CHECK (editor IS NULL OR editor = 'vscode'),
    git_state TEXT NOT NULL,
    branch TEXT,
    head_hash TEXT,
    staged_files INTEGER,
    checked_at_utc_ms INTEGER,
    git_initialized INTEGER NOT NULL DEFAULT 0 CHECK (git_initialized IN (0, 1)),
    CHECK (git_messages = 0 OR git_consent_version IS NOT NULL),
    CHECK (revoked = 0 OR (git_consent_version IS NULL AND editor IS NULL))
) STRICT;

CREATE TABLE project_git_events (
    event_id TEXT PRIMARY KEY REFERENCES activity_events(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES memory_projects(id),
    branch TEXT,
    previous_branch TEXT,
    commit_hash TEXT,
    committed_at_utc_ms INTEGER,
    subject TEXT,
    UNIQUE (project_id, commit_hash)
) STRICT;

CREATE INDEX project_git_events_project ON project_git_events (project_id);
