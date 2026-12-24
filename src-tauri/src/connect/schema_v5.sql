ALTER TABLE connect_bridge ADD COLUMN link TEXT;
ALTER TABLE connect_bridge ADD COLUMN keep_awake INTEGER NOT NULL DEFAULT 0 CHECK (keep_awake IN (0,1));
