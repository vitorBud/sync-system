-- O provedor, o modelo, as instruções e as ferramentas ficam presos à conversa. O histórico só
-- cresce, e cada mensagem é guardada como foi enviada.
CREATE TABLE conversation (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    system TEXT NOT NULL,
    tools TEXT NOT NULL,
    created_at_utc_ms INTEGER NOT NULL,
    updated_at_utc_ms INTEGER NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    token_limit INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX conversation_recent ON conversation(updated_at_utc_ms DESC);

CREATE TABLE message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id TEXT NOT NULL REFERENCES conversation(id) ON DELETE CASCADE,
    at_utc_ms INTEGER NOT NULL,
    body TEXT NOT NULL,
    folded TEXT NOT NULL
) STRICT;
CREATE INDEX message_conversation ON message(conversation_id, id);

-- Nomes curtos que o modelo usa no lugar de identificadores, chaves e caminhos.
CREATE TABLE reference (
    conversation_id TEXT NOT NULL REFERENCES conversation(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    target TEXT NOT NULL,
    title TEXT NOT NULL,
    PRIMARY KEY (conversation_id, name),
    UNIQUE (conversation_id, target)
) STRICT, WITHOUT ROWID;

-- As chaves não ficam aqui: só o registro de que existe uma no cofre do sistema.
CREATE TABLE provider (
    id TEXT PRIMARY KEY,
    model TEXT,
    key_saved INTEGER NOT NULL DEFAULT 0,
    consent_version INTEGER,
    consent_at_utc_ms INTEGER,
    categories TEXT NOT NULL DEFAULT '[]'
) STRICT, WITHOUT ROWID;

CREATE TABLE preference (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    provider TEXT,
    token_limit INTEGER NOT NULL
) STRICT;
INSERT INTO preference VALUES (1, NULL, 200000);
