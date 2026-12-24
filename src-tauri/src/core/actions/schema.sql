CREATE TABLE action_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at_utc_ms INTEGER NOT NULL,
    action TEXT NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('interface','automation','assistant')),
    result TEXT NOT NULL CHECK (result IN ('started','completed','requested','failed','refused','cancelled'))
) STRICT;
CREATE INDEX action_audit_recent ON action_audit(at_utc_ms DESC);
