ALTER TABLE connect_settings ADD COLUMN private_listener TEXT;
ALTER TABLE connect_peers ADD COLUMN private_endpoint TEXT;

CREATE TABLE connect_bridge (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1))
) STRICT;
INSERT INTO connect_bridge(singleton) VALUES (1);

CREATE TABLE connect_bridge_targets (
    target TEXT PRIMARY KEY REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    mac TEXT NOT NULL,
    broadcast TEXT NOT NULL
) STRICT;
CREATE TABLE connect_bridge_grants (
    target TEXT NOT NULL REFERENCES connect_bridge_targets(target) ON DELETE CASCADE,
    requester TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    PRIMARY KEY(target,requester),
    CHECK (target<>requester)
) STRICT;
CREATE TABLE connect_bridge_history (
    id TEXT PRIMARY KEY,
    requester TEXT NOT NULL,
    target TEXT NOT NULL,
    at_utc_ms INTEGER NOT NULL,
    result TEXT NOT NULL CHECK (result IN ('received','sent','failed'))
) STRICT;
CREATE INDEX connect_bridge_history_recent ON connect_bridge_history(at_utc_ms DESC);
