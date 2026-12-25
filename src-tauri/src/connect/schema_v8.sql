-- Este computador pode enviar a área de transferência ao par.
ALTER TABLE connect_peers ADD COLUMN clipboard_send INTEGER NOT NULL DEFAULT 0 CHECK (clipboard_send IN (0,1));
-- Este computador aceita a área de transferência do par.
ALTER TABLE connect_peers ADD COLUMN clipboard_receive INTEGER NOT NULL DEFAULT 0 CHECK (clipboard_receive IN (0,1));
