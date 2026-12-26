-- Entrar sem ninguém aceitar passa a exigir uma senha. Aqui fica só o resumo dela, com sal.
ALTER TABLE connect_peers ADD COLUMN remote_password BLOB;
ALTER TABLE connect_peers ADD COLUMN remote_password_failures INTEGER NOT NULL DEFAULT 0;
ALTER TABLE connect_peers ADD COLUMN remote_password_blocked_until INTEGER;
-- O que foi ligado antes não tinha senha. Quem quiser continuar cria uma.
UPDATE connect_peers SET remote_unattended_since=NULL,remote_unattended_until=NULL;
