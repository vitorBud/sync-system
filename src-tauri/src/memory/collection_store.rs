use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use uuid::Uuid;

use super::{
    collectors::{application, filesystem, KINDS},
    models::{
        CollectorKind, ExclusionKind, FileLocation, MemoryError, MemoryResult, WatchedFolder,
        COLLECTOR_CONSENT_VERSION, DAY_MS,
    },
    repository,
};

pub(super) fn permissions(connection: &Connection) -> MemoryResult<[(bool, bool); 3]> {
    let mut states = [(false, false); 3];
    let mut query =
        connection.prepare("SELECT kind, enabled, consent_version FROM collector_permissions")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let kind = CollectorKind::from_storage(&row.get::<_, String>(0)?)?;
        let version = row.get::<_, Option<u16>>(2)?;
        states[kind.index()] = (
            row.get::<_, bool>(1)? && version == Some(COLLECTOR_CONSENT_VERSION),
            version == Some(COLLECTOR_CONSENT_VERSION),
        );
    }
    Ok(states)
}

pub(super) fn set_permission(
    tx: &Transaction<'_>,
    kind: CollectorKind,
    enabled: bool,
    now: i64,
) -> MemoryResult<()> {
    if enabled {
        tx.execute("UPDATE collector_permissions SET enabled=1, consent_version=?2, consented_at_utc_ms=?3 WHERE kind=?1",
            params![kind.as_str(), COLLECTOR_CONSENT_VERSION, now])?;
    } else {
        tx.execute(
            "UPDATE collector_permissions SET enabled=0 WHERE kind=?1",
            [kind.as_str()],
        )?;
    }
    Ok(())
}

pub(super) fn folders(connection: &Connection) -> MemoryResult<Vec<WatchedFolder>> {
    let mut query = connection
        .prepare("SELECT id, path, kind, enabled FROM watched_folders ORDER BY kind, path_key")?;
    let mut rows = query.query([])?;
    let mut folders = Vec::new();
    while let Some(row) = rows.next()? {
        folders.push(WatchedFolder {
            id: row.get(0)?,
            path: row.get(1)?,
            kind: CollectorKind::from_storage(&row.get::<_, String>(2)?)?,
            enabled: row.get(3)?,
        });
    }
    Ok(folders)
}

pub(super) fn add_folder(
    tx: &Transaction<'_>,
    path: &Path,
    kind: CollectorKind,
    now: i64,
) -> MemoryResult<()> {
    let count: u16 = tx.query_row("SELECT COUNT(*) FROM watched_folders", [], |row| row.get(0))?;
    if count >= 24 {
        return Err(MemoryError::FolderLimit);
    }
    let path_text = path.to_str().ok_or(MemoryError::InvalidFolder)?;
    let key = filesystem::path_key(path);
    if folders(tx)?.iter().any(|folder| {
        let existing = filesystem::path_key(Path::new(&folder.path));
        filesystem::under(&key, &existing) || filesystem::under(&existing, &key)
    }) {
        return Err(MemoryError::FolderOverlap);
    }
    let changed = tx.execute(
        "INSERT INTO watched_folders (id, path, path_key, kind, authorized_at_utc_ms)
         VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(path_key) DO NOTHING",
        params![
            Uuid::new_v4().to_string(),
            path_text,
            key,
            kind.as_str(),
            now
        ],
    )?;
    if changed == 0 {
        return Err(MemoryError::InvalidFolder);
    }
    Ok(())
}

pub(super) fn remove_folder(tx: &Transaction<'_>, id: &str) -> MemoryResult<()> {
    tx.execute("DELETE FROM watched_folders WHERE id=?1", [id])?;
    Ok(())
}

fn volumes(connection: &Connection) -> MemoryResult<Vec<(String, String)>> {
    let mut query = connection.prepare_cached("SELECT path_key, volume FROM memory_volumes")?;
    let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) struct Policy {
    pub(crate) files: filesystem::Policy,
    pub(crate) excluded_apps: Vec<String>,
    pub(crate) collect_git: bool,
}

pub(super) fn policy(connection: &Connection, home: Option<PathBuf>) -> MemoryResult<Policy> {
    let preferences = repository::preferences(connection)?;
    let permissions = permissions(connection)?;
    let mut files = filesystem::Policy {
        home,
        folders: folders(connection)?
            .into_iter()
            .filter(|folder| folder.enabled)
            .collect(),
        volumes: volumes(connection)?,
        ..Default::default()
    };
    for kind in KINDS {
        files.allowed[kind.index()] =
            preferences.enabled && !preferences.paused && permissions[kind.index()].0;
    }
    let mut excluded_apps = Vec::new();
    for exclusion in repository::exclusions(connection)? {
        match exclusion.kind {
            ExclusionKind::App => excluded_apps.push(exclusion.value),
            ExclusionKind::Folder => {
                let path = Path::new(&exclusion.value);
                files.excluded.push(filesystem::path_key(path));
                if let Some(alias) = super::privacy::canonical_folder_exclusion(&exclusion) {
                    let key = filesystem::path_key(Path::new(&alias.value));
                    if !files.excluded.contains(&key) {
                        files.excluded.push(key);
                    }
                }
            }
        }
    }
    Ok(Policy {
        files,
        excluded_apps,
        collect_git: preferences.enabled && !preferences.paused && connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM memory_projects WHERE revoked=0 AND git_consent_version=?1)",
            [super::projects::GIT_CONSENT_VERSION], |row| row.get::<_, bool>(0),
        )?,
    })
}

pub(super) fn close_open(connection: &Connection) -> MemoryResult<usize> {
    Ok(connection.execute(
        "UPDATE usage_sessions SET ended_at_utc_ms = (
        SELECT MAX(usage_sessions.started_at_utc_ms, last_activity_at_utc_ms)
        FROM foreground_sessions WHERE session_id = usage_sessions.id
    ) WHERE ended_at_utc_ms IS NULL AND id IN (SELECT session_id FROM foreground_sessions)",
        [],
    )?)
}

pub(super) fn checkpoint(tx: &Transaction<'_>, id: &str, evidence: i64) -> MemoryResult<()> {
    tx.execute(
        "UPDATE foreground_sessions SET last_activity_at_utc_ms=MAX(last_activity_at_utc_ms, ?2)
        WHERE session_id=?1 AND EXISTS (
            SELECT 1 FROM usage_sessions WHERE id=?1 AND ended_at_utc_ms IS NULL
        )",
        params![id, evidence],
    )?;
    Ok(())
}

pub(super) fn app_changes(
    tx: &Transaction<'_>,
    changes: &[application::Change],
    excluded: &[String],
) -> MemoryResult<bool> {
    let mut changed = false;
    for change in changes {
        match change {
            application::Change::Open(session) if !session.app.excluded(excluded) => {
                tx.execute("INSERT INTO usage_sessions (id, device_id, category, type, source, started_at_utc_ms)
                    SELECT ?1, local_device_id, 'app', 'app_used', 'foreground', ?2 FROM memory_settings WHERE singleton=1",
                    params![session.id, session.start])?;
                tx.execute(
                    "INSERT INTO foreground_sessions VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        session.id,
                        session.app.key,
                        session.app.name,
                        session.app.platform,
                        session.evidence
                    ],
                )?;
                changed = true;
            }
            application::Change::Open(_) => {}
            application::Change::Checkpoint(session) => {
                checkpoint(tx, &session.id, session.evidence)?;
            }
            application::Change::Close(session) => {
                checkpoint(tx, &session.id, session.evidence)?;
                changed |= tx.execute(
                    "UPDATE usage_sessions SET ended_at_utc_ms=MAX(started_at_utc_ms, ?2)
                    WHERE id=?1 AND ended_at_utc_ms IS NULL",
                    params![session.id, session.evidence],
                )? > 0;
            }
        }
    }
    Ok(changed)
}

pub(super) fn store_files(
    tx: &Transaction<'_>,
    entries: &[filesystem::Entry],
    policy: &filesystem::Policy,
    now: i64,
) -> MemoryResult<bool> {
    let preferences = repository::preferences(tx)?;
    let cutoff = preferences
        .retention_days
        .map_or(0, |days| now - i64::from(days) * DAY_MS);
    let mut changed = false;
    for entry in entries.iter().filter(|entry| entry.at >= cutoff) {
        let Some(location) = policy
            .locate(&entry.path, false)
            .filter(|location| location.folder.id == entry.folder_id)
        else {
            continue;
        };
        if !entry.valid_at_write(&location) {
            continue;
        }
        let Some(name) = location.relative.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(relative) = location.relative.to_str() else {
            continue;
        };
        let id = Uuid::new_v4().to_string();
        let category = if entry.change == filesystem::Change::NewInDownloads {
            "download"
        } else {
            "file"
        };
        tx.execute("INSERT INTO activity_events (id, device_id, category, type, source, occurred_at_utc_ms)
                    SELECT ?1, local_device_id, ?2, ?3, 'filesystem', ?4 FROM memory_settings WHERE singleton=1",
            params![id, category, entry.change.as_str(), entry.at])?;
        tx.execute(
            "INSERT INTO file_activities VALUES (?1, ?2, ?3, ?4)",
            params![id, entry.folder_id, name, relative],
        )?;
        changed = true;
    }
    Ok(changed)
}

pub(super) fn location(
    connection: &Connection,
    id: &str,
    home: Option<PathBuf>,
) -> MemoryResult<Option<FileLocation>> {
    let stored: Option<(String, String, String)> = connection
        .query_row(
            "SELECT w.id, w.path, f.relative_path FROM file_activities f
         JOIN watched_folders w ON w.id=f.folder_id WHERE event_id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((folder_id, root, relative)) = stored else {
        return Ok(None);
    };
    let mut policy = policy(connection, home)?.files;
    policy.folders = folders(connection)?;
    // Pausing capture does not change an existing folder grant. Revocations and exclusions still apply.
    policy.allowed = [true; 3];
    let path = Path::new(&root).join(relative);
    Ok(policy
        .locate(&path, false)
        .filter(|location| location.folder.id == folder_id)
        .map(|location| FileLocation {
            path: path.to_string_lossy().into_owned(),
            exists: location.metadata.is_some(),
        }))
}
