SELECT start_ms, id, kind_order, end_ms, category, record_type, source,
       device_id = (SELECT local_device_id FROM memory_settings WHERE singleton = 1),
       CASE kind_order
           WHEN 0 THEN (SELECT file_name FROM file_activities WHERE event_id = records.id)
           ELSE (SELECT app_name FROM foreground_sessions WHERE session_id = records.id)
       END
FROM (
    SELECT occurred_at_utc_ms AS start_ms, id, 0 AS kind_order, NULL AS end_ms,
           category, type AS record_type, source, device_id
    FROM activity_events
    WHERE occurred_at_utc_ms >= COALESCE(:cursor_ms, :from_ms) AND occurred_at_utc_ms < :to_ms
    UNION ALL
    SELECT started_at_utc_ms, id, 1, ended_at_utc_ms, category, type, source, device_id
    FROM usage_sessions
    WHERE started_at_utc_ms >= COALESCE(:cursor_ms, :from_ms) AND started_at_utc_ms < :to_ms
) AS records
WHERE :cursor_ms IS NULL OR (start_ms, kind_order, id) > (:cursor_ms, :cursor_kind, :cursor_id)
ORDER BY start_ms, kind_order, id
LIMIT :limit
