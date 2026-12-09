use rusqlite::{params, Connection, OptionalExtension, Transaction};

use super::models::{
    DeviceIdentity, Exclusion, ExclusionKind, MemoryError, MemoryResult, Preferences, RecordCounts,
    DAY_MS,
};

pub(super) fn identity(connection: &Connection) -> MemoryResult<DeviceIdentity> {
    connection
        .query_row(
            "SELECT d.id, d.created_at_utc_ms FROM devices d
         JOIN memory_settings m ON m.local_device_id = d.id WHERE m.singleton = 1",
            [],
            |row| {
                Ok(DeviceIdentity {
                    id: row.get(0)?,
                    created_at_utc_ms: row.get(1)?,
                })
            },
        )
        .optional()?
        .ok_or(MemoryError::InvalidSchema)
}

pub(super) fn preferences(connection: &Connection) -> MemoryResult<Preferences> {
    connection
        .query_row(
            "SELECT enabled, paused, consent_version, consented_at_utc_ms, retention_days
         FROM memory_settings WHERE singleton = 1",
            [],
            |row| {
                Ok(Preferences {
                    enabled: row.get(0)?,
                    paused: row.get(1)?,
                    consent_version: row.get(2)?,
                    consented_at_utc_ms: row.get(3)?,
                    retention_days: row.get(4)?,
                })
            },
        )
        .optional()?
        .ok_or(MemoryError::InvalidSchema)
}

pub(super) fn enable(connection: &Connection, version: u16, now: i64) -> MemoryResult<()> {
    connection.execute(
        "UPDATE memory_settings SET enabled = 1, paused = 0,
         consent_version = ?1, consented_at_utc_ms = ?2 WHERE singleton = 1",
        params![version, now],
    )?;
    Ok(())
}

pub(super) fn disable(connection: &Connection) -> MemoryResult<()> {
    connection.execute(
        "UPDATE memory_settings SET enabled = 0, paused = 0 WHERE singleton = 1",
        [],
    )?;
    Ok(())
}

pub(super) fn set_paused(connection: &Connection, paused: bool) -> MemoryResult<()> {
    let changed = connection.execute(
        "UPDATE memory_settings SET paused = ?1 WHERE singleton = 1 AND enabled = 1",
        [paused],
    )?;
    if changed == 0 {
        return Err(MemoryError::MemoryDisabled);
    }
    Ok(())
}

pub(super) fn set_retention(transaction: &Transaction<'_>, days: Option<u16>) -> MemoryResult<()> {
    transaction.execute(
        "UPDATE memory_settings SET retention_days = ?1 WHERE singleton = 1",
        [days],
    )?;
    Ok(())
}

pub(super) fn counts(connection: &Connection) -> MemoryResult<RecordCounts> {
    Ok(connection.query_row(
        "SELECT (SELECT COUNT(*) FROM activity_events), (SELECT COUNT(*) FROM usage_sessions)",
        [],
        |row| {
            Ok(RecordCounts {
                activity_events: row.get(0)?,
                usage_sessions: row.get(1)?,
            })
        },
    )?)
}

pub(super) fn exclusions(connection: &Connection) -> MemoryResult<Vec<Exclusion>> {
    let mut statement =
        connection.prepare("SELECT kind, value FROM privacy_exclusions ORDER BY kind, value")?;
    let mut rows = statement.query([])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let kind = match row.get::<_, String>(0)?.as_str() {
            "app" => ExclusionKind::App,
            "folder" => ExclusionKind::Folder,
            _ => return Err(MemoryError::InvalidSchema),
        };
        result.push(Exclusion {
            kind,
            value: row.get(1)?,
        });
    }
    Ok(result)
}

pub(super) fn add_exclusion(connection: &Connection, exclusion: &Exclusion) -> MemoryResult<()> {
    let changed = connection.execute(
        "INSERT INTO privacy_exclusions (kind, value) VALUES (?1, ?2) ON CONFLICT(kind, value) DO NOTHING",
        params![exclusion.kind.as_str(), exclusion.value],
    )?;
    if changed == 0 {
        return Err(MemoryError::DuplicateExclusion);
    }
    Ok(())
}

pub(super) fn remove_exclusion(
    connection: &Connection,
    exclusion: &Exclusion,
) -> MemoryResult<bool> {
    let changed = connection.execute(
        "DELETE FROM privacy_exclusions WHERE kind = ?1 AND value = ?2",
        params![exclusion.kind.as_str(), exclusion.value],
    )?;
    Ok(changed != 0)
}

pub(super) fn expire(transaction: &Transaction<'_>, now: i64, days: u16) -> MemoryResult<usize> {
    let cutoff = now - i64::from(days) * DAY_MS;
    let events = transaction.execute(
        "DELETE FROM activity_events WHERE occurred_at_utc_ms < ?1",
        [cutoff],
    )?;
    let sessions = transaction.execute(
        "DELETE FROM usage_sessions WHERE ended_at_utc_ms IS NOT NULL AND ended_at_utc_ms < ?1",
        [cutoff],
    )?;
    Ok(events + sessions)
}

pub(super) fn clear(transaction: &Transaction<'_>) -> MemoryResult<RecordCounts> {
    Ok(RecordCounts {
        activity_events: transaction.execute("DELETE FROM activity_events", [])? as u64,
        usage_sessions: transaction.execute("DELETE FROM usage_sessions", [])? as u64,
    })
}
