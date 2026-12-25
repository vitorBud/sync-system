-- Pastas que a pessoa autorizou para a análise. São separadas das pastas da Memória.
CREATE TABLE folders (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    volume TEXT,
    added_at INTEGER NOT NULL
) STRICT;
-- O último resultado de cada pasta.
CREATE TABLE results (
    folder TEXT PRIMARY KEY REFERENCES folders(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    summary TEXT NOT NULL,
    map TEXT NOT NULL
) STRICT;
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    folder TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    relative TEXT NOT NULL,
    grp TEXT NOT NULL CHECK (grp IN ('candidate','review','keep')),
    reasons TEXT NOT NULL,
    used INTEGER NOT NULL,
    frees INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    mark TEXT NOT NULL,
    twin INTEGER
) STRICT;
CREATE INDEX items_order ON items(grp, frees DESC, used DESC, id);
CREATE INDEX items_twin ON items(twin) WHERE twin IS NOT NULL;
-- Só totais, para mostrar o crescimento.
CREATE TABLE growth (
    folder TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    sizes TEXT NOT NULL,
    PRIMARY KEY (folder, at)
) STRICT;
