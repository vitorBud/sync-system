CREATE TABLE connect_settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
    name TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO connect_settings(singleton) VALUES (1);

CREATE TABLE connect_peers (
    fingerprint TEXT PRIMARY KEY NOT NULL CHECK (length(fingerprint)=64),
    installation TEXT NOT NULL UNIQUE CHECK (length(installation)=36),
    name TEXT NOT NULL,
    address TEXT NOT NULL,
    last_seen INTEGER
) STRICT;

CREATE TABLE connect_policy (
    peer TEXT PRIMARY KEY REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    policy TEXT NOT NULL,
    epoch INTEGER NOT NULL,
    sequence INTEGER NOT NULL
) STRICT;
CREATE TABLE connect_export (
    peer TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(peer,item_key)
) STRICT;
CREATE TABLE connect_changes (
    peer TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    sequence INTEGER NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(peer,sequence)
) STRICT;
CREATE TABLE connect_received (
    peer TEXT PRIMARY KEY REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    epoch INTEGER NOT NULL,
    sequence INTEGER NOT NULL,
    synced_at INTEGER NOT NULL
) STRICT;
CREATE TABLE connect_inbox (
    peer TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    category TEXT NOT NULL,
    search_text TEXT NOT NULL,
    observed INTEGER NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(peer,item_key)
) STRICT;

CREATE TABLE connect_transfers (
    id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    peer_name TEXT NOT NULL,
    name TEXT NOT NULL,
    incoming INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    size INTEGER NOT NULL,
    result TEXT NOT NULL,
    at_utc_ms INTEGER NOT NULL,
    saved_path TEXT
) STRICT;
CREATE INDEX connect_transfers_recent ON connect_transfers(at_utc_ms DESC,id);
