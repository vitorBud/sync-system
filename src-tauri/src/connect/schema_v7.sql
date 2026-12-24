-- O que este computador permite: que o par use os dados recebidos daqui com um provedor de IA externo.
ALTER TABLE connect_peers ADD COLUMN assistant_allowed INTEGER NOT NULL DEFAULT 0 CHECK (assistant_allowed IN (0,1));
-- O que o par informou, para os dados dele que estão aqui.
ALTER TABLE connect_peers ADD COLUMN assistant_granted INTEGER NOT NULL DEFAULT 0 CHECK (assistant_granted IN (0,1));
