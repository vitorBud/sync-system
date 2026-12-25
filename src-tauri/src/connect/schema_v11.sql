-- Quais pares podem ver os totais de armazenamento daqui. Começa desligado.
ALTER TABLE connect_peers ADD COLUMN storage_view INTEGER NOT NULL DEFAULT 0 CHECK (storage_view IN (0,1));
