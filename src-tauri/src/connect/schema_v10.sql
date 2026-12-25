-- O que cada par pode fazer com a tela deste computador. Tudo começa desligado.
ALTER TABLE connect_peers ADD COLUMN remote_view INTEGER NOT NULL DEFAULT 0 CHECK (remote_view IN (0,1));
ALTER TABLE connect_peers ADD COLUMN remote_control INTEGER NOT NULL DEFAULT 0 CHECK (remote_control IN (0,1));
ALTER TABLE connect_peers ADD COLUMN remote_audio INTEGER NOT NULL DEFAULT 0 CHECK (remote_audio IN (0,1));
-- Entrar sem ninguém aceitar: desde quando vale e até quando. Sem fim quando `until` é nulo.
ALTER TABLE connect_peers ADD COLUMN remote_unattended_since INTEGER;
ALTER TABLE connect_peers ADD COLUMN remote_unattended_until INTEGER;
-- Sessões neste computador. O registro continua depois de o par ser removido.
CREATE TABLE remote_sessions (
    id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    name TEXT NOT NULL,
    control INTEGER NOT NULL CHECK (control IN (0,1)),
    audio INTEGER NOT NULL CHECK (audio IN (0,1)),
    unattended INTEGER NOT NULL CHECK (unattended IN (0,1)),
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    ending TEXT
);
