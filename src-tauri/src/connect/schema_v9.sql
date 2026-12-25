-- Conexão pela internet, por um servidor de passagem escolhido pela pessoa.
ALTER TABLE connect_settings ADD COLUMN internet_enabled INTEGER NOT NULL DEFAULT 0 CHECK (internet_enabled IN (0,1));
ALTER TABLE connect_settings ADD COLUMN internet_server TEXT;
-- Este computador aceita falar com o par pela internet.
ALTER TABLE connect_peers ADD COLUMN internet_allowed INTEGER NOT NULL DEFAULT 0 CHECK (internet_allowed IN (0,1));
-- O que o par informou, numa conexão autenticada fora da internet.
ALTER TABLE connect_peers ADD COLUMN internet_id TEXT;
ALTER TABLE connect_peers ADD COLUMN internet_server TEXT;
