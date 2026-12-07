use std::{fs, path::Path};

use rusqlite::{params, Connection};
use tempfile::TempDir;
use uuid::Uuid;

use super::{
    db, migrations,
    models::{
        DatabaseStatus, Exclusion, ExclusionKind, MemoryError, RecordCounts, CONSENT_VERSION,
        DAY_MS, SCHEMA_VERSION,
    },
    service::MemoryService,
};

const EMPTY: RecordCounts = RecordCounts {
    activity_events: 0,
    usage_sessions: 0,
};

fn setup() -> (TempDir, MemoryService) {
    let temporary = tempfile::tempdir().unwrap();
    let service = reopen(temporary.path());
    (temporary, service)
}

fn reopen(directory: &Path) -> MemoryService {
    let service = MemoryService::new();
    assert_eq!(
        service
            .initialize(Ok(directory.to_owned()))
            .unwrap()
            .database,
        DatabaseStatus::Available {
            schema_version: SCHEMA_VERSION
        },
    );
    service
}

fn sqlite(directory: &Path) -> Connection {
    let connection = Connection::open(directory.join(db::FILE_NAME)).unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    connection
}

fn add_event(connection: &Connection, device: &str, time: i64) -> String {
    let id = Uuid::new_v4().to_string();
    connection.execute(
        "INSERT INTO activity_events (id, device_id, category, type, source, occurred_at_utc_ms)
         VALUES (?1, ?2, 'test', 'point', 'test', ?3)",
        params![id, device, time],
    ).unwrap();
    id
}

fn add_session(
    connection: &Connection,
    device: &str,
    start: i64,
    end: Option<i64>,
) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO usage_sessions (id, device_id, category, type, source, started_at_utc_ms, ended_at_utc_ms)
         VALUES (?1, ?2, 'test', 'session', 'test', ?3, ?4)",
        params![Uuid::new_v4().to_string(), device, start, end],
    )
}

fn app(value: &str) -> Exclusion {
    Exclusion {
        kind: ExclusionKind::App,
        value: value.into(),
    }
}

#[test]
fn creates_database_and_v1_schema_with_private_defaults_and_no_history() {
    let temporary = tempfile::tempdir().unwrap();
    let data = temporary.path().join("new-data-dir");
    let service = reopen(&data);
    assert!(data.join(db::FILE_NAME).is_file());
    let connection = sqlite(&data);
    let table_names: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        table_names,
        [
            "activity_events",
            "devices",
            "memory_settings",
            "privacy_exclusions",
            "usage_sessions"
        ]
    );
    let version: i32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    let status = service.status().unwrap();
    assert!(!status.enabled && !status.paused && !status.collection_available);
    let preferences = service.preferences().unwrap();
    assert_eq!(preferences.retention_days, Some(90));
    assert_eq!(preferences.consent_version, None);
    assert_eq!(preferences.consented_at_utc_ms, None);
    assert_eq!(service.counts().unwrap(), EMPTY);
    assert!(service.exclusions().unwrap().is_empty());
}

#[test]
fn reopens_without_recreating_uuid_or_preferences() {
    let (temporary, service) = setup();
    let identity = service.identity().unwrap();
    assert_eq!(Uuid::parse_str(&identity.id).unwrap().get_version_num(), 4);
    service.enable(true, CONSENT_VERSION).unwrap();
    service.set_paused(true).unwrap();
    service.set_retention(Some(180)).unwrap();
    let preferences = service.preferences().unwrap();
    drop(service);
    let service = reopen(temporary.path());
    assert_eq!(service.identity().unwrap(), identity);
    assert_eq!(service.preferences().unwrap(), preferences);
    let devices: u32 = sqlite(temporary.path())
        .query_row("SELECT COUNT(*) FROM devices", [], |row| row.get(0))
        .unwrap();
    assert_eq!(devices, 1);
}

#[test]
fn requires_current_consent_and_handles_pause_resume_and_disable() {
    let (_temporary, service) = setup();
    assert_eq!(
        service.enable(false, CONSENT_VERSION),
        Err(MemoryError::InvalidConsent)
    );
    assert_eq!(service.enable(true, 0), Err(MemoryError::InvalidConsent));
    assert_eq!(service.set_paused(true), Err(MemoryError::MemoryDisabled));

    let granted = service.enable(true, CONSENT_VERSION).unwrap();
    assert!(granted.enabled && !granted.paused && granted.consented_at_utc_ms.is_some());
    assert_eq!(granted.consent_version, Some(CONSENT_VERSION));
    let paused = service.set_paused(true).unwrap();
    assert!(paused.paused);
    assert_eq!(service.enable(true, CONSENT_VERSION).unwrap(), paused);
    assert!(!service.set_paused(false).unwrap().paused);
    let disabled = service.disable().unwrap();
    assert!(!disabled.enabled && !disabled.paused);
    assert_eq!(disabled.consented_at_utc_ms, granted.consented_at_utc_ms);
    assert!(!service.status().unwrap().collection_available);
}

#[test]
fn validates_retention_and_persists_explicit_unlimited_mode() {
    let (temporary, service) = setup();
    assert_eq!(
        service.set_retention(Some(0)),
        Err(MemoryError::InvalidRetention)
    );
    assert_eq!(
        service.set_retention(Some(31)),
        Err(MemoryError::InvalidRetention)
    );
    assert_eq!(service.preferences().unwrap().retention_days, Some(90));
    for days in [7, 30, 90, 180, 365] {
        assert_eq!(
            service.set_retention(Some(days)).unwrap().retention_days,
            Some(days)
        );
    }
    service.set_retention(None).unwrap();
    let device = service.identity().unwrap().id;
    let connection = sqlite(temporary.path());
    add_event(&connection, &device, 0);
    add_session(&connection, &device, 0, Some(1)).unwrap();
    drop(connection);
    drop(service);

    let service = reopen(temporary.path());
    assert_eq!(service.preferences().unwrap().retention_days, None);
    assert_eq!(
        service.counts().unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 1
        }
    );
    service.set_retention(None).unwrap();
    assert_eq!(
        service.counts().unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 1
        }
    );
}

#[test]
fn validates_and_deduplicates_exclusions_by_kind_and_normalized_value() {
    let (temporary, service) = setup();
    let folder = Exclusion {
        kind: ExclusionKind::Folder,
        value: temporary.path().display().to_string(),
    };
    let normalized = service.add_exclusion(folder.clone()).unwrap();
    assert_eq!(
        service.add_exclusion(folder.clone()),
        Err(MemoryError::DuplicateExclusion)
    );
    assert_eq!(
        service.add_exclusion(app("  Example.EXE  ")).unwrap(),
        app("example.exe")
    );
    assert_eq!(
        service.add_exclusion(app("EXAMPLE.EXE")),
        Err(MemoryError::DuplicateExclusion)
    );
    assert_eq!(
        service.add_exclusion(app("relative/program.exe")),
        Err(MemoryError::InvalidExclusion)
    );
    assert_eq!(
        service.add_exclusion(app("bad\u{0}value")),
        Err(MemoryError::InvalidExclusion)
    );
    assert_eq!(
        service.add_exclusion(app(&"x".repeat(256))),
        Err(MemoryError::InvalidExclusion)
    );
    assert_eq!(
        service.add_exclusion(Exclusion {
            kind: ExclusionKind::Folder,
            value: "relative".into()
        }),
        Err(MemoryError::InvalidExclusion)
    );
    let traversal = temporary.path().join("nested").join("..");
    assert_eq!(
        service.add_exclusion(Exclusion {
            kind: ExclusionKind::Folder,
            value: traversal.display().to_string()
        }),
        Err(MemoryError::InvalidExclusion)
    );
    assert_eq!(
        service.exclusions().unwrap(),
        [app("example.exe"), normalized]
    );
    drop(service);

    let service = reopen(temporary.path());
    assert_eq!(service.exclusions().unwrap().len(), 2);
    assert!(service.remove_exclusion(app("Example.exe")).unwrap());
    assert!(service.remove_exclusion(folder.clone()).unwrap());
    assert!(!service.remove_exclusion(folder).unwrap());
}

#[test]
fn retention_uses_event_time_and_closed_session_end_and_keeps_open_sessions() {
    let (temporary, service) = setup();
    let device = service.identity().unwrap().id;
    let now = db::utc_now_ms().unwrap();
    let old = now - 60 * DAY_MS;
    let recent = now - DAY_MS;
    let connection = sqlite(temporary.path());
    add_event(&connection, &device, old);
    let recent_event = add_event(&connection, &device, recent);
    add_session(&connection, &device, old, Some(old + DAY_MS)).unwrap();
    add_session(&connection, &device, old, Some(recent)).unwrap();
    add_session(&connection, &device, old, None).unwrap();

    service.set_retention(Some(30)).unwrap();
    assert_eq!(
        service.counts().unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 2
        }
    );
    let remaining_event: String = connection
        .query_row("SELECT id FROM activity_events", [], |row| row.get(0))
        .unwrap();
    assert_eq!(remaining_event, recent_event);
    let remaining: Vec<Option<i64>> = connection
        .prepare("SELECT ended_at_utc_ms FROM usage_sessions ORDER BY ended_at_utc_ms")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(remaining, [None, Some(recent)]);

    add_event(&connection, &device, old);
    drop(connection);
    drop(service);
    let service = reopen(temporary.path());
    assert_eq!(
        service.counts().unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 2
        }
    );
}

#[test]
fn clear_history_requires_confirmation_and_preserves_identity_consent_and_privacy() {
    let (temporary, service) = setup();
    let identity = service.identity().unwrap();
    service.enable(true, CONSENT_VERSION).unwrap();
    service.set_paused(true).unwrap();
    service.set_retention(Some(365)).unwrap();
    let preferences = service.preferences().unwrap();
    let exclusion = service.add_exclusion(app("Example")).unwrap();
    let connection = sqlite(temporary.path());
    add_event(&connection, &identity.id, 0);
    add_session(&connection, &identity.id, 0, None).unwrap();

    assert_eq!(
        service.clear_history(false),
        Err(MemoryError::ConfirmationRequired)
    );
    assert_eq!(
        service.counts().unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 1
        }
    );
    assert_eq!(
        service.clear_history(true).unwrap(),
        RecordCounts {
            activity_events: 1,
            usage_sessions: 1
        }
    );
    assert_eq!(service.counts().unwrap(), EMPTY);
    assert_eq!(service.identity().unwrap(), identity);
    assert_eq!(service.preferences().unwrap(), preferences);
    assert_eq!(service.exclusions().unwrap(), [exclusion]);
}

#[test]
fn database_rejects_backwards_sessions_and_unknown_devices() {
    let (temporary, service) = setup();
    let identity = service.identity().unwrap();
    let connection = sqlite(temporary.path());
    assert!(add_session(&connection, &identity.id, 20, Some(19)).is_err());
    assert!(add_session(&connection, &Uuid::new_v4().to_string(), 20, None).is_err());
    assert!(add_session(&connection, &identity.id, 20, Some(20)).is_ok());
    assert!(add_session(&connection, &identity.id, 20, None).is_ok());
    assert_eq!(service.counts().unwrap().usage_sessions, 2);
}

#[test]
fn failed_initialization_can_retry_without_replacing_the_blocker() {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("blocked");
    fs::write(&path, b"preserve").unwrap();
    let service = MemoryService::new();
    assert_eq!(
        service.status().unwrap().database,
        DatabaseStatus::Initializing
    );
    assert_eq!(service.counts(), Err(MemoryError::Initializing));
    let status = service.initialize(Ok(path.clone())).unwrap();
    assert_eq!(
        status.database,
        DatabaseStatus::Unavailable {
            reason: MemoryError::StorageUnavailable
        }
    );
    assert_eq!(fs::read(&path).unwrap(), b"preserve");
    fs::rename(&path, temporary.path().join("original")).unwrap();
    assert!(matches!(
        service.initialize(Ok(path)).unwrap().database,
        DatabaseStatus::Available { .. }
    ));
}

#[test]
fn incompatible_schema_and_unrelated_database_are_preserved() {
    for version in [0, SCHEMA_VERSION + 1] {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join(db::FILE_NAME);
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE other_module (marker TEXT); INSERT INTO other_module VALUES ('preserve');").unwrap();
        connection
            .pragma_update(None, "user_version", version)
            .unwrap();
        drop(connection);
        let before = fs::read(&path).unwrap();
        let status = MemoryService::new()
            .initialize(Ok(temporary.path().to_owned()))
            .unwrap();
        let reason = if version == 0 {
            MemoryError::InvalidSchema
        } else {
            MemoryError::UnsupportedSchema {
                found: version,
                supported: SCHEMA_VERSION,
            }
        };
        assert_eq!(status.database, DatabaseStatus::Unavailable { reason });
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn migration_rolls_back_schema_and_version_on_error() {
    let mut connection = Connection::open_in_memory().unwrap();
    assert!(migrations::migrate(&mut connection, -1).is_err());
    let version: i32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let tables: i32 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(version, 0);
    assert_eq!(tables, 0);
    migrations::migrate(&mut connection, 10).unwrap();
}

#[test]
fn history_sorts_and_pages_events_and_sessions_without_raw_metadata() {
    use super::models::{HistoryQuery, RecordKind};
    let (temporary, service) = setup();
    let local = service.identity().unwrap().id;
    let connection = sqlite(temporary.path());
    let other = Uuid::new_v4().to_string();
    connection
        .execute("INSERT INTO devices VALUES (?1, 0)", [&other])
        .unwrap();
    add_event(&connection, &local, 9);
    let at_start = add_event(&connection, &local, 10);
    let event = add_event(&connection, &local, 12);
    connection
        .execute(
            "UPDATE activity_events SET category = 'file', type = 'file_created',
         source = '/private/test', metadata_json = 'private metadata' WHERE id = ?1",
            [&event],
        )
        .unwrap();
    add_session(&connection, &other, 12, Some(30)).unwrap();
    add_session(&connection, &local, 19, None).unwrap();
    add_event(&connection, &local, 20);

    let first = service
        .history(HistoryQuery {
            from_utc_ms: 10,
            to_utc_ms: 20,
            limit: 2,
            after: None,
        })
        .unwrap();
    assert_eq!(first.records.len(), 2);
    assert_eq!(first.records[0].cursor.id, at_start);
    assert_eq!(first.records[1].cursor.id, event);
    assert_eq!(
        first.records[1].record_type.as_deref(),
        Some("file_created")
    );
    assert!(first.records[1].local_device && first.records[1].source.is_none());
    assert!(!format!("{first:?}").contains("private"));
    let second = service
        .history(HistoryQuery {
            from_utc_ms: 10,
            to_utc_ms: 20,
            limit: 2,
            after: first.next_cursor,
        })
        .unwrap();
    assert_eq!(second.records.len(), 2);
    assert_eq!(second.records[0].cursor.kind, RecordKind::Session);
    assert!(!second.records[0].local_device);
    assert_eq!(second.records[0].ended_at_utc_ms, Some(30));
    assert_eq!(second.records[1].ended_at_utc_ms, None);
    assert!(second.next_cursor.is_none());
}

#[test]
fn history_rejects_invalid_bounds_page_sizes_and_cursors() {
    use super::models::{HistoryCursor, HistoryQuery, RecordKind};
    let (_temporary, service) = setup();
    for (from, to, limit) in [
        (-1, 20, 20),
        (10, 10, 20),
        (0, 33 * DAY_MS, 20),
        (0, 10, 0),
        (0, 10, 101),
    ] {
        let result = service.history(HistoryQuery {
            from_utc_ms: from,
            to_utc_ms: to,
            limit,
            after: None,
        });
        assert!(matches!(result, Err(MemoryError::InvalidHistoryQuery)));
    }
    let result = service.history(HistoryQuery {
        from_utc_ms: 10,
        to_utc_ms: 20,
        limit: 1,
        after: Some(HistoryCursor {
            started_at_utc_ms: 20,
            kind: RecordKind::Event,
            id: Uuid::new_v4().to_string(),
        }),
    });
    assert!(matches!(result, Err(MemoryError::InvalidHistoryQuery)));
}
