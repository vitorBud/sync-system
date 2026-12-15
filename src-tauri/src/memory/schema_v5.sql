ALTER TABLE memory_projects ADD COLUMN git_ok_at_utc_ms INTEGER;
ALTER TABLE memory_projects ADD COLUMN worktree_checked_at_utc_ms INTEGER;
ALTER TABLE memory_projects ADD COLUMN worktree TEXT;
ALTER TABLE memory_index_sources ADD COLUMN reconcile_after_utc_ms INTEGER;
ALTER TABLE memory_index_entities ADD COLUMN name_folded TEXT;
ALTER TABLE memory_index_entities ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;

CREATE INDEX memory_index_source_availability
    ON memory_index_entities(source_id, available, observed_at_utc_ms DESC, id);
