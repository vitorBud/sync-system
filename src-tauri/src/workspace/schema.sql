-- Um workspace e a pasta dele neste computador. O id é o mesmo em todos os computadores.
CREATE TABLE spaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    volume TEXT,
    -- Quem escreve as versões daqui. Novo a cada vez que a pasta é incluída.
    replica TEXT NOT NULL,
    written INTEGER NOT NULL DEFAULT 0,
    reads INTEGER NOT NULL DEFAULT 0,
    read_at INTEGER,
    branch TEXT,
    editor INTEGER NOT NULL DEFAULT 0 CHECK (editor IN (0,1)),
    note TEXT,
    paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0,1)),
    largest INTEGER NOT NULL,
    -- Arquivos que sumiram daqui e esperam uma decisão.
    missing INTEGER NOT NULL DEFAULT 0,
    skipped TEXT NOT NULL DEFAULT '{}',
    added_at INTEGER NOT NULL
) STRICT;
-- Com quem cada workspace é dividido, e em que sentido.
CREATE TABLE links (
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    peer TEXT NOT NULL,
    sends INTEGER NOT NULL DEFAULT 0 CHECK (sends IN (0,1)),
    receives INTEGER NOT NULL DEFAULT 0 CHECK (receives IN (0,1)),
    -- A prévia da primeira execução foi confirmada.
    started INTEGER NOT NULL DEFAULT 0 CHECK (started IN (0,1)),
    -- Exclusões que a pessoa confirmou, pelo resumo do conjunto exato.
    accepted TEXT,
    state TEXT,
    at INTEGER,
    PRIMARY KEY (space, peer)
) STRICT, WITHOUT ROWID;
CREATE TABLE files (
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    path TEXT NOT NULL,
    hash TEXT,
    size INTEGER NOT NULL,
    version TEXT NOT NULL,
    -- Como o arquivo estava no disco quando o resumo foi calculado.
    stamp TEXT,
    PRIMARY KEY (space, key)
) STRICT, WITHOUT ROWID;
CREATE TABLE skipped (
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    reason TEXT NOT NULL,
    PRIMARY KEY (space, path)
) STRICT, WITHOUT ROWID;
-- Pastas que a pessoa tirou da sincronização e arquivos que ela liberou.
CREATE TABLE choices (
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    path TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('excluded','allowed')),
    PRIMARY KEY (space, kind, key)
) STRICT, WITHOUT ROWID;
CREATE TABLE conflicts (
    id TEXT PRIMARY KEY,
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    peer TEXT NOT NULL,
    path TEXT NOT NULL,
    -- `NULL` quando o outro computador excluiu.
    hash TEXT,
    size INTEGER NOT NULL,
    version TEXT NOT NULL,
    at INTEGER NOT NULL,
    UNIQUE (space, key, peer)
) STRICT;
-- Arquivos guardados antes de uma troca ou exclusão.
CREATE TABLE kept (
    id TEXT PRIMARY KEY,
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    reason TEXT NOT NULL CHECK (reason IN ('deleted','replaced','refused')),
    peer TEXT,
    at INTEGER NOT NULL
) STRICT;
-- Uma troca em andamento, para terminar ou desfazer depois de uma queda.
CREATE TABLE journal (
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    -- O que o arquivo passa a ser.
    file TEXT NOT NULL,
    partial TEXT,
    kept TEXT,
    kept_path TEXT,
    kept_size INTEGER,
    peer TEXT,
    PRIMARY KEY (space, key)
) STRICT, WITHOUT ROWID;
CREATE TABLE history (
    id INTEGER PRIMARY KEY,
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    peer TEXT,
    kind TEXT NOT NULL,
    path TEXT
) STRICT;
CREATE INDEX history_order ON history(space, id DESC);
-- Aplicativos, páginas e arquivos que a pessoa escolheu para reabrir, só neste computador.
CREATE TABLE shelf (
    id TEXT PRIMARY KEY,
    space TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('application','link','file')),
    label TEXT NOT NULL,
    value TEXT NOT NULL,
    UNIQUE (space, kind, value)
) STRICT;
-- O último contexto recebido de cada computador, para quando ele estiver desligado.
CREATE TABLE offers (
    peer TEXT NOT NULL,
    space TEXT NOT NULL,
    offer TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (peer, space)
) STRICT, WITHOUT ROWID;
