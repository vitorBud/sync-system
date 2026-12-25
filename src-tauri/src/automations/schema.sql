CREATE TABLE run (
    id TEXT PRIMARY KEY,
    rule TEXT NOT NULL,
    name TEXT NOT NULL,
    cause TEXT NOT NULL,
    started_at_utc_ms INTEGER NOT NULL,
    finished_at_utc_ms INTEGER,
    state TEXT NOT NULL
) STRICT;
CREATE INDEX run_recent ON run(started_at_utc_ms DESC);
CREATE INDEX run_rule ON run(rule, started_at_utc_ms DESC);
CREATE TABLE step (
    run TEXT NOT NULL REFERENCES run(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    task TEXT NOT NULL,
    state TEXT NOT NULL,
    message TEXT NOT NULL,
    attempts INTEGER NOT NULL,
    PRIMARY KEY (run, position)
) STRICT;
