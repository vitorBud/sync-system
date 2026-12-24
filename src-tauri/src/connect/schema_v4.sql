ALTER TABLE connect_settings ADD COLUMN lan_port INTEGER CHECK (lan_port BETWEEN 1 AND 65535);
