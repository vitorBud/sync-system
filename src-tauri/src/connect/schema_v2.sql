ALTER TABLE connect_received ADD COLUMN completed_at INTEGER;
ALTER TABLE connect_received ADD COLUMN rebuilding INTEGER NOT NULL DEFAULT 0 CHECK (rebuilding IN (0,1));

CREATE TABLE connect_inbox_stage (
    peer TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    category TEXT NOT NULL,
    search_text TEXT NOT NULL,
    observed INTEGER NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(peer,item_key)
) STRICT;

CREATE TABLE connect_acknowledged (
    peer TEXT PRIMARY KEY REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    epoch INTEGER NOT NULL,
    sequence INTEGER NOT NULL,
    records INTEGER NOT NULL
) STRICT;
