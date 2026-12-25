CREATE TABLE item (
  id TEXT PRIMARY KEY,
  digest TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL CHECK (kind IN ('text','link','image')),
  body BLOB NOT NULL,
  -- Chave do computador de origem. Nula para o que foi copiado aqui.
  origin TEXT,
  at_utc_ms INTEGER NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1))
) STRICT;
CREATE INDEX item_age ON item(pinned, at_utc_ms);
