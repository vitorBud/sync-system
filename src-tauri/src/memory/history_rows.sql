WITH raw AS (
    SELECT occurred_at_utc_ms AS start_ms, id, 0 AS kind_order, NULL AS end_ms,
           category, type AS record_type, source, device_id
    FROM activity_events WHERE occurred_at_utc_ms >= :from_ms AND occurred_at_utc_ms < :to_ms
    UNION ALL
    SELECT started_at_utc_ms, id, 1, ended_at_utc_ms, category, type, source, device_id
    FROM usage_sessions
    WHERE started_at_utc_ms < :to_ms AND (started_at_utc_ms >= :from_ms OR (
       :include_overlap = 1 AND (ended_at_utc_ms > :from_ms OR (ended_at_utc_ms IS NULL AND EXISTS (
           SELECT 1 FROM foreground_sessions progress
           WHERE progress.session_id=usage_sessions.id AND progress.last_activity_at_utc_ms > :from_ms
       )))
    ))
),
details AS (
    SELECT r.*, f.relative_path,
           CASE WHEN w.id IS NOT NULL THEN memory_file_key(w.path, f.relative_path) END AS file_key,
           CASE WHEN f.folder_id IS NOT NULL THEN f.folder_id || '/' || memory_file_key('', f.relative_path) END AS file_identity,
           COALESCE(f.file_name, s.app_name, g.subject,
                    CASE WHEN g.commit_hash IS NOT NULL THEN substr(g.commit_hash, 1, 12) END) AS title,
           COALESCE(s.app_key, s.app_name) AS app_key,
           COALESCE(r.end_ms, s.last_activity_at_utc_ms, r.start_ms) AS evidence_end,
           g.project_id AS git_project_id, g.branch, g.previous_branch, g.commit_hash, g.committed_at_utc_ms
    FROM raw r
    LEFT JOIN file_activities f ON r.kind_order = 0 AND f.event_id = r.id
    LEFT JOIN watched_folders w ON w.id = f.folder_id
    LEFT JOIN foreground_sessions s ON r.kind_order = 1 AND s.session_id = r.id
    LEFT JOIN project_git_events g ON r.kind_order = 0 AND g.event_id = r.id
),
related AS (
    SELECT details.*,
           COALESCE((SELECT p.id FROM memory_projects p WHERE p.id=git_project_id AND p.revoked=0
               AND NOT EXISTS(SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
                   AND memory_under(p.path_key,memory_file_key('',x.value)))), (
               SELECT p.id FROM memory_projects p
               WHERE revoked = 0 AND memory_under(details.file_key, p.path_key)
                 AND NOT EXISTS (
                     SELECT 1 FROM privacy_exclusions x WHERE x.kind = 'folder'
                     AND memory_under(details.file_key, memory_file_key('', x.value))
                 )
               ORDER BY length(p.path_key) DESC LIMIT 1
           )) AS project_id
    FROM details
),
records AS (
    SELECT related.*, p.name AS project_name,
           device_id = (SELECT local_device_id FROM memory_settings WHERE singleton = 1) AS local_device
    FROM related LEFT JOIN memory_projects p ON p.id = related.project_id
    WHERE (:project IS NULL OR project_id = :project)
      AND (:category IS NULL OR category = :category)
      AND (:term = '' OR memory_matches(
          COALESCE(title, '') || ' ' || COALESCE(relative_path, '') || ' ' ||
          COALESCE(p.name, '') || ' ' || COALESCE(related.branch, '') || ' ' ||
          COALESCE(previous_branch, '') || ' ' || COALESCE(commit_hash, '') ||
          ' ' || category || ' ' || record_type, :term))
)
