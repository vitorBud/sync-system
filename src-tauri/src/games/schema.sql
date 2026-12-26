-- Uma linha só. Medir o tempo e consultar a Steam começam desligados.
CREATE TABLE preferences (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    measuring_since INTEGER,
    steam_account TEXT,
    steam_read_at INTEGER
) STRICT;
INSERT INTO preferences(singleton) VALUES (1);
-- Tempo que o SYNC viu um jogo aberto. Nunca se mistura com o informado pela plataforma.
CREATE TABLE plays (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    game TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    seconds INTEGER NOT NULL CHECK (seconds >= 0)
) STRICT;
CREATE INDEX plays_title ON plays(title, ended_at);
-- A última vez que a pessoa abriu o jogo pelo SYNC.
CREATE TABLE launches (
    title TEXT PRIMARY KEY,
    at INTEGER NOT NULL
) STRICT;
-- O que a API oficial da Steam respondeu, só com o consentimento da pessoa.
CREATE TABLE steam_games (
    app INTEGER PRIMARY KEY,
    minutes INTEGER NOT NULL CHECK (minutes >= 0),
    last_played_at INTEGER,
    achieved INTEGER,
    achievements INTEGER,
    achievements_at INTEGER
) STRICT;
CREATE TABLE collections (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    folded TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE collection_titles (
    collection TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    PRIMARY KEY (collection, title)
) STRICT;
-- Cópias que a pessoa disse não serem o mesmo jogo.
CREATE TABLE apart (game TEXT PRIMARY KEY) STRICT;
-- Espaço medido aqui, quando a plataforma não informa.
CREATE TABLE sizes (
    game TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    at INTEGER NOT NULL
) STRICT;
-- A última lista recebida de cada computador pareado que permitiu.
CREATE TABLE peer_libraries (
    peer TEXT PRIMARY KEY,
    at INTEGER NOT NULL,
    partial INTEGER NOT NULL CHECK (partial IN (0, 1))
) STRICT;
CREATE TABLE peer_games (
    peer TEXT NOT NULL REFERENCES peer_libraries(peer) ON DELETE CASCADE,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    size_bytes INTEGER,
    steam_app INTEGER
) STRICT;
CREATE INDEX peer_games_peer ON peer_games(peer);
