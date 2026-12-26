-- Quais pares podem ver a lista de jogos daqui. Começa desligado.
ALTER TABLE connect_peers ADD COLUMN games_view INTEGER NOT NULL DEFAULT 0 CHECK (games_view IN (0,1));
