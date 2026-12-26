-- Quais pares podem perguntar sobre os workspaces divididos com eles. Começa desligado.
ALTER TABLE connect_peers ADD COLUMN workspace INTEGER NOT NULL DEFAULT 0 CHECK (workspace IN (0,1));
