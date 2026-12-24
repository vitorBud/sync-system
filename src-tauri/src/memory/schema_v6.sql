-- O histórico passa a ser permitido pasta a pasta. Quem estava com o coletor desligado continua sem histórico.
ALTER TABLE watched_folders ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1));
UPDATE watched_folders SET enabled = COALESCE((
    SELECT p.enabled FROM collector_permissions p WHERE p.kind = watched_folders.kind), 0);

-- Uma pasta em outro disco vale só para o disco em que foi autorizada.
CREATE TABLE memory_volumes (
    path_key TEXT PRIMARY KEY,
    volume TEXT NOT NULL
) STRICT;

CREATE TABLE memory_index_skipped (
    source_id TEXT NOT NULL REFERENCES memory_index_sources(id) ON DELETE CASCADE,
    reason TEXT NOT NULL,
    total INTEGER NOT NULL CHECK (total > 0),
    examples TEXT NOT NULL,
    PRIMARY KEY (source_id, reason)
) STRICT;

-- Marcas do que pode ser compartilhado. Uma gravação sem relação com o compartilhamento não mexe nelas.
CREATE TABLE memory_export_marks (
    part TEXT PRIMARY KEY,
    revision INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO memory_export_marks (part) VALUES ('policy'), ('index'), ('projects'), ('history'), ('sessions');

CREATE TRIGGER memory_export_entity_added AFTER INSERT ON memory_index_entities
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;
CREATE TRIGGER memory_export_entity_changed AFTER UPDATE ON memory_index_entities
WHEN old.revision <> new.revision OR old.available <> new.available
    OR old.name <> new.name OR old.path_key IS NOT new.path_key
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;
CREATE TRIGGER memory_export_entity_removed AFTER DELETE ON memory_index_entities WHEN old.available = 1
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;
CREATE TRIGGER memory_export_source_added AFTER INSERT ON memory_index_sources
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;
CREATE TRIGGER memory_export_source_changed AFTER UPDATE OF state ON memory_index_sources
WHEN (old.state = 'unavailable') <> (new.state = 'unavailable')
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;
CREATE TRIGGER memory_export_source_removed AFTER DELETE ON memory_index_sources
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'index'; END;

CREATE TRIGGER memory_export_exclusion_added AFTER INSERT ON privacy_exclusions
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'policy'; END;
CREATE TRIGGER memory_export_exclusion_removed AFTER DELETE ON privacy_exclusions
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'policy'; END;
CREATE TRIGGER memory_export_enabled AFTER UPDATE OF enabled ON memory_settings WHEN old.enabled <> new.enabled
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'policy'; END;

CREATE TRIGGER memory_export_project_added AFTER INSERT ON memory_projects
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'projects'; END;
CREATE TRIGGER memory_export_project_changed AFTER UPDATE ON memory_projects
WHEN old.name <> new.name OR old.revoked <> new.revoked OR old.path_key <> new.path_key
    OR old.authorized_at_utc_ms <> new.authorized_at_utc_ms
    OR old.git_consent_version IS NOT new.git_consent_version
    OR old.branch IS NOT new.branch OR old.head_hash IS NOT new.head_hash
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'projects'; END;
CREATE TRIGGER memory_export_project_removed AFTER DELETE ON memory_projects
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'projects'; END;

CREATE TRIGGER memory_export_event_added AFTER INSERT ON activity_events
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'history'; END;
CREATE TRIGGER memory_export_event_removed AFTER DELETE ON activity_events
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'history'; END;
CREATE TRIGGER memory_export_file_unlinked AFTER UPDATE OF folder_id ON file_activities
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'history'; END;

CREATE TRIGGER memory_export_session_added AFTER INSERT ON usage_sessions WHEN new.ended_at_utc_ms IS NOT NULL
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'sessions'; END;
CREATE TRIGGER memory_export_session_ended AFTER UPDATE OF ended_at_utc_ms ON usage_sessions
WHEN old.ended_at_utc_ms IS NOT new.ended_at_utc_ms
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'sessions'; END;
CREATE TRIGGER memory_export_session_removed AFTER DELETE ON usage_sessions WHEN old.ended_at_utc_ms IS NOT NULL
BEGIN UPDATE memory_export_marks SET revision = revision + 1 WHERE part = 'sessions'; END;
