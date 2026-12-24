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

-- A conta do ChatGPT. Os tokens não ficam aqui, e sim no cofre do sistema. O registro continua
-- depois de sair, para a próxima entrada usar o mesmo.
CREATE TABLE account (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    host_id TEXT NOT NULL,
    client_id TEXT,
    subject TEXT,
    email TEXT,
    signed_in INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE provider (
    id TEXT PRIMARY KEY,
    model TEXT,
    consent_version INTEGER,
    consent_at_utc_ms INTEGER,
    categories TEXT NOT NULL DEFAULT '[]'
) STRICT, WITHOUT ROWID;

CREATE TABLE preference (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    token_limit INTEGER NOT NULL
) STRICT;
INSERT INTO preference VALUES (1, 200000);
