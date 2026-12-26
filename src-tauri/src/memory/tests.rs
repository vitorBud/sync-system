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

#[test]
fn timeline_paginates_overlapping_sessions_without_changing_record_times() {
    let (temporary, service) = setup();
    let device = service.identity().unwrap().id;
    let connection = sqlite(temporary.path());
    add_session(&connection, &device, 900, Some(1100)).unwrap();
    add_session(&connection, &device, 920, Some(1000)).unwrap();
    add_event(&connection, &device, 1150);
    let filter = || {
        serde_json::from_value(serde_json::json!({
            "includeOverlappingSessions": true
        }))
        .unwrap()
    };
    let query = |after| super::models::HistoryQuery {
        from_utc_ms: 1000,
        to_utc_ms: 1200,
        limit: 1,
        after,
    };
    let first = service.search(query(None), filter()).unwrap();
    assert_eq!(first.records[0].cursor.started_at_utc_ms, 900);
    assert_eq!(first.next_cursor.as_ref().unwrap().started_at_utc_ms, 1000);
    let second = service.search(query(first.next_cursor), filter()).unwrap();
    assert_eq!(second.records[0].cursor.started_at_utc_ms, 1150);
    assert!(second.next_cursor.is_none());
    assert_eq!(
        serde_json::to_value(service.summary(query(None), filter()).unwrap()).unwrap()
            ["durationMs"],
        100
    );
}

fn app(value: &str) -> Exclusion {
    Exclusion {
        kind: ExclusionKind::App,
        value: value.into(),
    }
}

#[test]
fn project_scope_is_separate_from_files_and_revocation_preserves_history() {
    use super::{
        insights::Filter,
        models::{CollectorKind, HistoryQuery},
        projects::{Editor, ProjectSettings},
    };
    if !super::collectors::supported() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("Sync");
    let sibling = home.path().join("Sync-other");
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir(&sibling).unwrap();
    let data = home.path().join("db");
    let service = MemoryService::new().with_home(Some(home.path().to_path_buf()));
    service.initialize(Ok(data.clone())).unwrap();
    let first = service.authorize_project(&root).unwrap();
    assert_eq!(first.git_state, "repository");
    assert!(!first.git_enabled && service.watched_folders().unwrap().is_empty());
    assert!(matches!(
        service.project_git(&first.id, true),
        Err(MemoryError::InvalidConsent)
    ));
    assert!(matches!(
        service.save_project(
            &first.id,
            ProjectSettings {
                name: "Rede Própria".into(),
                git_enabled: true,
                git_accepted: false,
                git_consent_version: 1,
                git_messages: false,
                editor: None,
            }
        ),
        Err(MemoryError::InvalidConsent)
    ));
    service
        .save_project(
            &first.id,
            ProjectSettings {
                name: "Rede Própria".into(),
                git_enabled: false,
                git_accepted: false,
                git_consent_version: 1,
                git_messages: false,
                editor: Some(Editor::Vscode),
            },
        )
        .unwrap();
    service
        .authorize_folder(&root, CollectorKind::Files)
        .unwrap();
    let folders = service
        .authorize_folder(&sibling, CollectorKind::Files)
        .unwrap();
    assert_eq!(folders.len(), 2);
    let connection = sqlite(&data);
    let now = db::utc_now_ms().unwrap();
    let device = service.identity().unwrap().id;
    let file = "Árvore.ts";
    fs::write(root.join(file), b"temporary fixture").unwrap();
    let target = |name: &str, at: i64| {
        let folder = folders
            .iter()
            .find(|folder| Path::new(&folder.path).ends_with(name))
            .unwrap();
        let event = add_event(&connection, &device, at);
        connection.execute("UPDATE activity_events SET category='file', type='file_modified', source='filesystem' WHERE id=?1", [&event]).unwrap();
        connection
            .execute(
                "INSERT INTO file_activities VALUES (?1, ?2, ?3, ?3)",
                params![event, folder.id, file],
            )
            .unwrap();
        event
    };
    let event = target("Sync", now - 3);
    target("Sync", now - 2);
    target("Sync-other", now - 1);
    let query = || HistoryQuery {
        from_utc_ms: now - 30,
        to_utc_ms: now + 1,
        limit: 24,
        after: None,
    };
    let filter = || {
        serde_json::from_value::<Filter>(serde_json::json!({
        "term": "árvore PRÓPRIA", "category": "file", "projectId": first.id, "newestFirst": true,
    })).unwrap()
    };
    let page = service.search(query(), filter()).unwrap();
    assert_eq!(page.records.len(), 2);
    assert_eq!(page.records[1].cursor.id, event);
    let summary = serde_json::to_value(service.summary(query(), filter()).unwrap()).unwrap();
    assert_eq!(summary["files"], 1);
    assert_eq!(summary["projects"][0]["projectId"], first.id);
    let plain = serde_json::from_value(serde_json::json!({ "term": "arvore propria" })).unwrap();
    assert_eq!(service.search(query(), plain).unwrap().records.len(), 2);

    let pending = |worktree: &str| {
        connection
            .execute(
                "UPDATE memory_projects SET git_consent_version=1, git_state='ready',
                 worktree_checked_at_utc_ms=?1, worktree=?2",
                params![now, worktree],
            )
            .unwrap();
        let summary = service.summary(query(), Filter::default()).unwrap();
        serde_json::to_value(summary).unwrap()["pendingProjects"].take()
    };
    let state = |unstaged: u32, ahead: u32| {
        format!(
            r#"{{"staged":0,"unstaged":{unstaged},"untracked":0,"removed":0,"renamed":0,
            "conflicted":0,"incomplete":false,"ahead":{ahead},"behind":0}}"#
        )
    };
    assert_eq!(pending(&state(0, 0)), serde_json::json!([]));
    assert_eq!(pending("{}"), serde_json::json!([]));
    assert_eq!(pending(&state(0, 2))[0]["worktree"]["ahead"], 2);
    let changed = pending(&state(3, 0));
    assert_eq!(changed[0]["projectId"], first.id);
    assert_eq!(changed[0]["worktree"]["unstaged"], 3);
    connection
        .execute("UPDATE memory_projects SET git_consent_version=NULL", [])
        .unwrap();
    let recent = serde_json::to_value(service.recovery().unwrap()).unwrap();
    assert_eq!(recent["projects"][0]["id"], first.id);
    assert_eq!(recent["files"].as_array().unwrap().len(), 2);
    assert!(service
        .with_project_path(&first.id, |_, editor| Ok(editor.is_some()))
        .unwrap());
    assert!(service
        .with_file_path(&event, |path| Ok(path.is_file()))
        .unwrap());
    service.revoke_project(&first.id, false).unwrap();
    assert!(service.with_project_path(&first.id, |_, _| Ok(())).is_err());
    assert!(service
        .search(query(), filter())
        .unwrap()
        .records
        .is_empty());
    assert_eq!(service.history(query()).unwrap().records.len(), 3);
    assert_eq!(service.authorize_project(&root).unwrap().id, first.id);
    service
        .add_exclusion(Exclusion {
            kind: ExclusionKind::Folder,
            value: root.to_string_lossy().into(),
        })
        .unwrap();
    assert!(service.with_project_path(&first.id, |_, _| Ok(())).is_err());
    assert!(service.with_file_path(&event, |_| Ok(())).is_err());
}

#[test]
fn git_baseline_is_silent_and_commit_observations_are_unique_and_redactable() {
    use super::{
        project_git::{GitCommit, Snapshot},
        projects::{self, ProjectSettings},
    };
    let (temporary, service) = setup();
    let root = temporary.path().join("repo");
    let now = db::utc_now_ms().unwrap();
    let mut connection = sqlite(temporary.path());
    let initial = {
        let tx = connection.transaction().unwrap();
        let project = projects::authorize(&tx, &root, "repository", now).unwrap();
        projects::save(
            &tx,
            &project,
            &ProjectSettings {
                name: "Repo".into(),
                git_enabled: true,
                git_accepted: true,
                git_consent_version: 1,
                git_messages: true,
                editor: None,
            },
        )
        .unwrap();
        tx.commit().unwrap();
        project.id
    };
    let snapshot = |branch: &str, hashes: &[char]| Snapshot {
        state: "ready",
        branch: Some(branch.into()),
        staged_files: Some(0),
        worktree: None,
        commits: hashes
            .iter()
            .map(|hash| GitCommit {
                hash: hash.to_string().repeat(40),
                committed_at_utc_ms: now - 500,
                subject: Some("Private fixture".into()),
            })
            .collect(),
    };
    for (tick, (branch, hashes)) in [
        ("main", &['a'][..]),
        ("main", &['b', 'a'][..]),
        ("main", &['b', 'a'][..]),
        ("other", &['a'][..]),
        ("main", &['b', 'a'][..]),
    ]
    .into_iter()
    .enumerate()
    {
        let tx = connection.transaction().unwrap();
        let project = projects::find(&tx, &initial).unwrap();
        projects::apply_snapshot(&tx, &project, &snapshot(branch, hashes), now + tick as i64)
            .unwrap();
        tx.commit().unwrap();
        if tick == 0 {
            assert_eq!(service.counts().unwrap(), EMPTY);
        }
    }
    assert_eq!(service.counts().unwrap().activity_events, 3);
    let rows = || {
        connection.query_row(
        "SELECT count(commit_hash), count(subject), count(previous_branch) FROM project_git_events",
        [], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
    ).unwrap()
    };
    assert_eq!(rows(), (1, 1, 2));
    service.revoke_project(&initial, false).unwrap();
    assert_eq!(rows(), (1, 0, 2));
    let device = service.identity().unwrap().id;
    add_event(&connection, &device, now);
    service
        .with_connection(|connection| {
            let tx = connection.transaction()?;
            assert_eq!(
                projects::authorize(&tx, &root, "repository", now)?.id,
                initial
            );
            tx.commit()?;
            Ok(())
        })
        .unwrap();
    service.revoke_project(&initial, true).unwrap();
    assert_eq!(rows(), (0, 0, 0));
    assert_eq!(service.counts().unwrap().activity_events, 1);
}

#[test]
fn creates_database_and_current_schema_with_private_defaults_and_no_history() {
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
            "collector_permissions",
            "devices",
            "file_activities",
            "foreground_sessions",
            "memory_export_marks",
            "memory_index_entities",
            "memory_index_skipped",
            "memory_index_sources",
            "memory_projects",
            "memory_settings",
            "memory_volumes",
            "privacy_exclusions",
            "project_git_events",
            "usage_sessions",
            "watched_folders",
        ]
    );
    let version: i32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    let status = service.status().unwrap();
    assert!(service.index_sources().unwrap().is_empty());
    assert!(
        !status.enabled
            && !status.paused
            && status
                .collectors
                .iter()
                .all(|collector| !collector.authorized)
    );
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
    assert!(service.status().unwrap().active_application.is_none());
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

#[test]
fn migrates_v1_without_enabling_any_collector_or_replacing_identity() {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join(db::FILE_NAME);
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(include_str!("schema_v1.sql"))
        .unwrap();
    let id = Uuid::new_v4().to_string();
    connection
        .execute("INSERT INTO devices VALUES (?1, 10)", [&id])
        .unwrap();
    connection.execute("INSERT INTO memory_settings (singleton, local_device_id, enabled, consent_version, consented_at_utc_ms, retention_days)
        VALUES (1, ?1, 1, 1, 20, NULL)", [&id]).unwrap();
    connection
        .pragma_update(None, "application_id", 0x53594E43)
        .unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();
    add_event(&connection, &id, 21);
    drop(connection);

    let service = reopen(temporary.path());
    let status = service.status().unwrap();
    assert!(status.enabled);
    assert!(status
        .collectors
        .iter()
        .all(|collector| !collector.authorized));
    assert_eq!(service.identity().unwrap().id, id);
    assert_eq!(service.counts().unwrap().activity_events, 1);
}

#[test]
fn migrates_v4_preserving_index_identity_and_history() {
    let temporary = tempfile::tempdir().unwrap();
    let connection = Connection::open(temporary.path().join(db::FILE_NAME)).unwrap();
    for schema in [
        include_str!("schema_v1.sql"),
        include_str!("schema_v2.sql"),
        include_str!("schema_v3.sql"),
        include_str!("schema_v4.sql"),
    ] {
        connection.execute_batch(schema).unwrap();
    }
    let device = Uuid::new_v4().to_string();
    let source = Uuid::new_v4().to_string();
    let entity = Uuid::new_v4().to_string();
    connection
        .execute("INSERT INTO devices VALUES (?1,10)", [&device])
        .unwrap();
    connection.execute(
        "INSERT INTO memory_settings (singleton,local_device_id,enabled,consent_version,consented_at_utc_ms,retention_days)
         VALUES (1,?1,1,1,20,NULL)", [&device],
    ).unwrap();
    connection.execute(
        "INSERT INTO memory_index_sources (id,kind,label,consent_version,authorized_at_utc_ms,state)
         VALUES (?1,'applications','Aplicativos',1,20,'ready')", [&source],
    ).unwrap();
    connection.execute(
        "INSERT INTO memory_index_entities (id,source_id,entry_key,name,search_text,discovered_at_utc_ms,observed_at_utc_ms,generation,available)
         VALUES (?1,?2,'fixture','Aplicação','aplicacao',25,25,0,1)", [&entity, &source],
    ).unwrap();
    add_event(&connection, &device, 21);
    connection
        .pragma_update(None, "application_id", 0x53594E43)
        .unwrap();
    connection.pragma_update(None, "user_version", 4).unwrap();
    drop(connection);
    let service = reopen(temporary.path());
    assert_eq!(service.identity().unwrap().id, device);
    assert_eq!(service.counts().unwrap().activity_events, 1);
    let detail = serde_json::to_value(service.index_detail(&entity).unwrap()).unwrap();
    assert_eq!(detail["entity"]["sourceId"], source);
    assert_eq!(detail["entity"]["revision"], 1);
}

#[test]
fn foreground_tracking_confirms_switches_and_excludes_idle_and_interruption() {
    use super::collectors::application::{Application, Change, Tracker, IDLE_LIMIT_MS};
    let first = Application::new("com.example.editor", "Editor", "macos").unwrap();
    let second = Application::new("viewer.exe", "Viewer", "windows").unwrap();
    assert!(first.excluded(&["editor".into()]));
    assert!(second.excluded(&["viewer.exe".into()]));
    assert!(Application::new("C:\\Users\\Test", "Test", "windows").is_none());

    let mut tracker = Tracker::default();
    let started = 300_000;
    assert!(tracker
        .advance(started, Some((first.clone(), 0)))
        .is_empty());
    let changes = tracker.advance(started + 2_000, Some((first.clone(), 10)));
    assert!(matches!(&changes[..], [Change::Open(session)] if session.start == started));
    assert!(tracker
        .advance(started + 4_000, Some((first.clone(), 0)))
        .is_empty());
    let switched = tracker.advance(started + 6_000, Some((second, 0)));
    assert!(
        matches!(&switched[..], [Change::Close(session)] if session.evidence == started + 4_000)
    );
    assert!(tracker
        .advance(started + 6_500, Some((first.clone(), 0)))
        .is_empty());
    assert!(matches!(
        &tracker.advance(started + 8_500, Some((first.clone(), 0)))[..],
        [Change::Open(_)]
    ));
    let idle = tracker.advance(started + 10_500, Some((first.clone(), IDLE_LIMIT_MS)));
    assert!(matches!(&idle[..], [Change::Close(session)] if session.evidence == started + 8_500));
    tracker.advance(started + 12_500, Some((first.clone(), 0)));
    tracker.advance(started + 14_500, Some((first.clone(), 0)));
    let lock = tracker.advance(started + 16_500, None);
    assert!(matches!(&lock[..], [Change::Close(session)] if session.evidence == started + 14_500));
    tracker.advance(started + 18_500, Some((first.clone(), 0)));
    tracker.advance(started + 20_500, Some((first.clone(), 0)));
    let suspension = tracker.advance(started + 120_000, Some((first, 0)));
    assert!(
        matches!(&suspension[..], [Change::Close(session)] if session.evidence == started + 20_500)
    );
    assert!(tracker.active().is_none());
}

#[test]
fn specific_consent_and_privacy_epoch_block_queued_writes() {
    use super::{
        collectors::{
            self,
            application::{Application, Tracker},
        },
        models::CollectorKind,
    };
    if !collectors::supported() {
        return;
    }
    let (_temporary, service) = setup();
    service.enable(true, CONSENT_VERSION).unwrap();
    assert!(
        !service
            .policy(service.control.epoch())
            .unwrap()
            .unwrap()
            .files
            .allowed[0]
    );
    let kind = CollectorKind::Applications;
    assert!(matches!(
        service.set_collector(kind, true, false, 1),
        Err(MemoryError::InvalidConsent)
    ));
    service.set_collector(kind, true, true, 1).unwrap();
    let epoch = service.control.epoch();
    let policy = service.policy(epoch).unwrap().unwrap();
    let app = Application::new("example.exe", "Example", "windows").unwrap();
    let mut tracker = Tracker::default();
    let now = db::utc_now_ms().unwrap();
    tracker.advance(now, Some((app.clone(), 0)));
    let changes = tracker.advance(now + 2_000, Some((app, 0)));
    assert!(service
        .write_samples(epoch, &policy, &changes, &[], now + 2_000)
        .unwrap()
        .unwrap()
        .0
        .unwrap());
    service.set_paused(true).unwrap();
    assert!(service
        .policy(service.control.epoch())
        .unwrap()
        .unwrap()
        .files
        .allowed
        .iter()
        .all(|allowed| !allowed));
    assert!(service
        .write_samples(epoch, &policy, &changes, &[], now + 2_000)
        .unwrap()
        .is_none());
    service.set_paused(false).unwrap();
    service.clear_history(true).unwrap();
    assert!(service
        .write_samples(epoch, &policy, &changes, &[], now + 2_000)
        .unwrap()
        .is_none());
    assert_eq!(service.counts().unwrap(), EMPTY);
    service.set_collector(kind, false, false, 1).unwrap();
    assert!(
        !service
            .policy(service.control.epoch())
            .unwrap()
            .unwrap()
            .files
            .allowed[0]
    );
}

#[test]
fn recovers_a_foreground_session_at_last_persisted_activity() {
    use super::{
        collectors::{
            self,
            application::{Application, Tracker},
        },
        models::{CollectorKind, HistoryQuery},
    };
    if !collectors::supported() {
        return;
    }
    let (temporary, service) = setup();
    let now = db::utc_now_ms().unwrap() - 60_000;
    service.enable(true, CONSENT_VERSION).unwrap();
    service
        .set_collector(CollectorKind::Applications, true, true, 1)
        .unwrap();
    let epoch = service.control.epoch();
    let policy = service.policy(epoch).unwrap().unwrap();
    let mut tracker = Tracker::default();
    let app = Application::new("editor.exe", "Editor", "windows").unwrap();
    tracker.advance(now, Some((app.clone(), 0)));
    let changes = tracker.advance(now + 2_000, Some((app, 0)));
    service
        .write_samples(epoch, &policy, &changes, &[], now + 2_000)
        .unwrap()
        .unwrap()
        .0
        .unwrap();
    drop(service);

    let service = reopen(temporary.path());
    let page = service
        .history(HistoryQuery {
            from_utc_ms: now - 1,
            to_utc_ms: now + 10_000,
            limit: 10,
            after: None,
        })
        .unwrap();
    assert_eq!(page.records.len(), 1);
    assert_eq!(page.records[0].title.as_deref(), Some("Editor"));
    assert_eq!(page.records[0].ended_at_utc_ms, Some(now + 2_000));
}

#[test]
fn files_and_downloads_follow_consent_grants_and_revoke_queued_data() {
    use super::{
        collectors::{
            self,
            filesystem::{Batch, Change, Notice},
        },
        models::{CollectorKind, HistoryQuery},
    };
    if !collectors::supported() {
        return;
    }
    let temporary = tempfile::tempdir().unwrap();
    let home = temporary.path().canonicalize().unwrap();
    let folder = home.join("selected");
    let downloads = home.join("downloads");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&downloads).unwrap();
    let db_dir = home.join("db");
    let service = MemoryService::new().with_home(Some(home.clone()));
    service.initialize(Ok(db_dir)).unwrap();
    service.enable(true, CONSENT_VERSION).unwrap();
    let folders = service
        .authorize_folder(&folder, CollectorKind::Files)
        .unwrap();
    service
        .authorize_folder(&downloads, CollectorKind::Downloads)
        .unwrap();
    service
        .set_collector(CollectorKind::Files, true, true, 1)
        .unwrap();
    let file = folder.join("document.txt");
    let secret = folder.join(".env");
    let incoming = downloads.join("part.pdf.crdownload");
    let complete = downloads.join("part.pdf");
    fs::write(&file, b"test").unwrap();
    fs::write(&secret, b"secret fixture").unwrap();
    fs::write(&incoming, b"temporary").unwrap();

    let epoch = service.control.epoch();
    let policy = service.policy(epoch).unwrap().unwrap();
    let mut batch = Batch::default();
    let now = db::utc_now_ms().unwrap();
    batch.notice(
        &policy.files,
        Notice::Create,
        &[file.clone(), secret, incoming.clone()],
        now,
    );
    batch.notice(&policy.files, Notice::Modify, &[file.clone()], now + 1);
    let events = batch.ready(&policy.files, now + 900);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].change, Change::Created);
    assert!(service
        .write_samples(epoch, &policy, &[], &events, now + 900)
        .unwrap()
        .unwrap()
        .1
        .unwrap());

    service
        .set_collector(CollectorKind::Downloads, true, true, 1)
        .unwrap();
    let epoch = service.control.epoch();
    let policy = service.policy(epoch).unwrap().unwrap();
    fs::rename(&incoming, &complete).unwrap();
    batch.notice(
        &policy.files,
        Notice::Rename,
        &[incoming, complete.clone()],
        now + 1_000,
    );
    assert!(batch.ready(&policy.files, now + 2_000).is_empty());
    let events = batch.ready(&policy.files, now + 3_000);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].change, Change::NewInDownloads);
    service
        .write_samples(epoch, &policy, &[], &events, now + 3_000)
        .unwrap()
        .unwrap()
        .1
        .unwrap();

    batch.notice(
        &policy.files,
        Notice::Create,
        std::slice::from_ref(&complete),
        now + 3_100,
    );
    assert!(batch.ready(&policy.files, now + 4_700).is_empty());

    let unstable = downloads.join("growing.pdf");
    fs::write(&unstable, b"small").unwrap();
    batch.notice(
        &policy.files,
        Notice::Create,
        std::slice::from_ref(&unstable),
        now + 4_800,
    );
    let changed_during_write = batch.ready(&policy.files, now + 6_400);
    assert_eq!(changed_during_write.len(), 1);
    fs::write(&unstable, b"larger after stability check").unwrap();
    assert!(!service
        .write_samples(epoch, &policy, &[], &changed_during_write, now + 6_400)
        .unwrap()
        .unwrap()
        .1
        .unwrap());

    let page = service
        .history(HistoryQuery {
            from_utc_ms: now - 1,
            to_utc_ms: now + 5_000,
            limit: 10,
            after: None,
        })
        .unwrap();
    assert_eq!(page.records.len(), 2);
    assert_eq!(page.records[1].title.as_deref(), Some("part.pdf"));
    let record = &page.records[0].cursor.id;
    assert!(service.record_location(record).unwrap().unwrap().exists);
    service.revoke_folder(&folders[0].id).unwrap();
    assert!(file.exists() && service.record_location(record).unwrap().is_none());
    assert!(service
        .write_samples(epoch, &policy, &[], &events, now + 4_000)
        .unwrap()
        .is_none());
    assert_eq!(service.counts().unwrap().activity_events, 2);
    service.clear_history(true).unwrap();
    assert_eq!(service.counts().unwrap(), EMPTY);
    assert!(file.exists() && complete.exists());
}

#[test]
fn file_policy_does_not_follow_symlinks_or_watch_the_home_itself() {
    use super::{
        collectors::filesystem::{self, Policy},
        models::{CollectorKind, WatchedFolder},
    };
    let temporary = tempfile::tempdir().unwrap();
    let home = temporary.path().canonicalize().unwrap();
    let root = home.join("allowed");
    let external = home.join("other");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&external).unwrap();
    assert_eq!(
        filesystem::validate_folder(&home, &home),
        Err(MemoryError::InvalidFolder)
    );
    assert_eq!(filesystem::validate_folder(&root, &home).unwrap(), root);
    let policy = Policy {
        home: Some(home.clone()),
        folders: vec![WatchedFolder {
            path: root.to_string_lossy().into_owned(),
            kind: CollectorKind::Files,
            id: "test-folder".into(),
            enabled: true,
        }],
        allowed: [false, true, false],
        ..Default::default()
    };
    assert!(policy
        .locate(&external.join("outside.pdf"), false)
        .is_none());
    assert!(policy.locate(&root.join(".git/config"), false).is_none());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&external, root.join("link")).unwrap();
        fs::write(external.join("file.pdf"), b"isolated").unwrap();
        assert!(policy.locate(&root.join("link/file.pdf"), false).is_none());
    }
}

#[test]
fn native_event_classification_distinguishes_rename_move_delete_and_debounce() {
    use super::{
        collectors::filesystem::{Batch, Change, Notice, Policy},
        models::{CollectorKind, WatchedFolder},
    };
    let temporary = tempfile::tempdir().unwrap();
    let home = temporary.path().canonicalize().unwrap();
    let root = home.join("selected");
    let sub = root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let policy = Policy {
        home: Some(home),
        folders: vec![WatchedFolder {
            enabled: true,
            path: root.to_string_lossy().into_owned(),
            kind: CollectorKind::Files,
            id: "id".into(),
        }],
        allowed: [false, true, false],
        ..Default::default()
    };
    let before = root.join("old.txt");
    let renamed = root.join("renamed.txt");
    let moved = sub.join("renamed.txt");
    fs::write(&before, b"isolated").unwrap();
    fs::rename(&before, &renamed).unwrap();
    let mut batch = Batch::default();
    batch.notice(&policy, Notice::Rename, &[before, renamed.clone()], 1);
    batch.notice(&policy, Notice::Modify, &[renamed.clone()], 2);
    assert_eq!(
        batch
            .ready(&policy, 900)
            .iter()
            .map(|item| item.change)
            .collect::<Vec<_>>(),
        [Change::Renamed]
    );
    fs::rename(&renamed, &moved).unwrap();
    batch.notice(&policy, Notice::Rename, &[renamed, moved.clone()], 1_000);
    assert_eq!(batch.ready(&policy, 2_000)[0].change, Change::Moved);
    fs::remove_file(&moved).unwrap();
    batch.notice(
        &policy,
        Notice::Remove { known_file: false },
        &[moved],
        3_000,
    );
    assert_eq!(batch.ready(&policy, 4_000)[0].change, Change::Removed);
}

fn old_database(directory: &std::path::Path, retention: bool) -> String {
    let connection = Connection::open(directory.join(db::FILE_NAME)).unwrap();
    for schema in [
        include_str!("schema_v1.sql"),
        include_str!("schema_v2.sql"),
        include_str!("schema_v3.sql"),
        include_str!("schema_v4.sql"),
    ] {
        connection.execute_batch(schema).unwrap();
    }
    let device = Uuid::new_v4().to_string();
    connection
        .execute("INSERT INTO devices VALUES (?1,10)", [&device])
        .unwrap();
    connection
        .execute(
            "INSERT INTO memory_settings (singleton,local_device_id,enabled,consent_version,consented_at_utc_ms,retention_days)
             VALUES (1,?1,1,1,20,?2)",
            rusqlite::params![device, retention.then_some(30)],
        )
        .unwrap();
    add_event(&connection, &device, 21);
    connection
        .pragma_update(None, "application_id", 0x53594E43)
        .unwrap();
    connection.pragma_update(None, "user_version", 4).unwrap();
    device
}

#[test]
fn a_database_from_a_newer_version_can_go_back_to_the_copy_made_before_migrating() {
    let temporary = tempfile::tempdir().unwrap();
    let device = old_database(temporary.path(), false);
    let service = reopen(temporary.path());
    let copies = db::copies(temporary.path());
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].schema_version, 4);
    // Um banco aberto nunca é trocado.
    assert!(matches!(
        service.restore_copy(temporary.path(), &copies[0].id),
        Err(MemoryError::RestoreFailed)
    ));
    drop(service);

    let newer = Connection::open(temporary.path().join(db::FILE_NAME)).unwrap();
    newer.pragma_update(None, "user_version", 99).unwrap();
    drop(newer);
    let service = MemoryService::new();
    service
        .initialize(Ok(temporary.path().to_path_buf()))
        .unwrap();
    assert!(matches!(
        service.identity(),
        Err(MemoryError::UnsupportedSchema { found: 99, .. })
    ));
    let status = service
        .restore_copy(temporary.path(), &copies[0].id)
        .unwrap();
    assert!(matches!(status.database, DatabaseStatus::Available { .. }));
    assert_eq!(service.identity().unwrap().id, device);
    assert_eq!(service.counts().unwrap().activity_events, 1);
    // A coleta não recomeça sozinha.
    assert!(status.enabled && status.paused);

    // Apagar o histórico também apaga as cópias dele, inclusive o banco substituído.
    service.clear_history(true).unwrap();
    assert!(db::copies(temporary.path()).is_empty());
    assert_eq!(
        std::fs::read_dir(temporary.path().join("backups"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn migration_does_not_start_without_a_backup() {
    let temporary = tempfile::tempdir().unwrap();
    old_database(temporary.path(), true);
    // Um arquivo no lugar da pasta impede a cópia, como um disco sem espaço ou sem permissão.
    std::fs::write(temporary.path().join("backups"), b"").unwrap();
    let service = MemoryService::new();
    service
        .initialize(Ok(temporary.path().to_path_buf()))
        .unwrap();
    assert!(service.identity().is_err());
    let connection = Connection::open(temporary.path().join(db::FILE_NAME)).unwrap();
    let version: i32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);
    drop(connection);

    std::fs::remove_file(temporary.path().join("backups")).unwrap();
    service
        .initialize(Ok(temporary.path().to_path_buf()))
        .unwrap();
    assert!(service.identity().is_ok());
}

/// Uma Memória com uma pasta indexada, um projeto com Git e um histórico, para outros módulos.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) struct Fixture {
    pub(crate) memory: MemoryService,
    pub(crate) home: std::path::PathBuf,
    data: std::path::PathBuf,
}

#[cfg(any(windows, target_os = "macos"))]
impl Fixture {
    /// `None` quando não há Git nesta máquina.
    pub(crate) fn new(base: &Path, project: &str, files: &[&str]) -> Option<Self> {
        use super::{models::CollectorKind, projects::ProjectSettings};
        let program = super::project_git::git_executable()?;
        let home = base.canonicalize().unwrap().join("perfil");
        let documents = home.join("Documentos");
        let root = documents.join(project);
        let downloads = home.join("Downloads");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        for file in files {
            fs::write(documents.join(file), b"conteudo").unwrap();
        }
        let git = |args: &[&str]| {
            let done = std::process::Command::new(&program)
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=f@example.invalid",
                ])
                .args(args)
                .current_dir(&root)
                .env("HOME", base)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .unwrap();
            assert!(done.success());
        };
        fs::write(root.join("main.rs"), b"um").unwrap();
        git(&["init", "-q", "--initial-branch=main"]);
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "primeiro"]);
        fs::write(root.join("main.rs"), b"dois").unwrap();

        let data = base.join("memoria");
        let memory = super::connect_test_index(&documents, home.clone(), data.clone()).unwrap();
        memory
            .authorize_folder(&documents, CollectorKind::Files)
            .unwrap();
        memory
            .authorize_folder(&downloads, CollectorKind::Downloads)
            .unwrap();
        let authorized = memory.authorize_project(&root).unwrap();
        memory
            .save_project(
                &authorized.id,
                ProjectSettings {
                    name: project.into(),
                    git_enabled: true,
                    git_accepted: true,
                    git_consent_version: 1,
                    git_messages: true,
                    editor: None,
                },
            )
            .unwrap();
        Some(Self { memory, home, data })
    }

    /// Registra um arquivo que já existe, como o coletor faria.
    pub(crate) fn record(&self, download: bool, file: &str, at: i64) {
        let connection = sqlite(&self.data);
        let device = self.memory.identity().unwrap().id;
        let event = add_event(&connection, &device, at);
        let (category, kind) = if download {
            ("download", "file_created")
        } else {
            ("file", "file_modified")
        };
        connection
            .execute(
                "UPDATE activity_events SET category=?2,type=?3,source='filesystem' WHERE id=?1",
                params![event, category, kind],
            )
            .unwrap();
        let folder = self
            .memory
            .watched_folders()
            .unwrap()
            .into_iter()
            .find(|folder| {
                Path::new(&folder.path).ends_with(if download { "Downloads" } else { "Documentos" })
            })
            .unwrap();
        connection
            .execute(
                "INSERT INTO file_activities VALUES (?1,?2,?3,?4)",
                params![
                    event,
                    folder.id,
                    Path::new(file).file_name().unwrap().to_str(),
                    file
                ],
            )
            .unwrap();
    }
}

#[test]
fn a_damaged_memory_without_copies_can_start_over_and_an_intact_one_cannot() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("storage");
    let service = MemoryService::new();
    service.initialize(Ok(directory.clone())).unwrap();
    service.enable(true, CONSENT_VERSION).unwrap();
    assert!(service.start_over(&directory).is_err());
    drop(service);
    let path = directory.join("memory.sqlite3");
    let mut bytes = fs::read(&path).unwrap();
    bytes[..100].fill(0x5a);
    fs::write(&path, &bytes).unwrap();

    let service = MemoryService::new();
    let status = service.initialize(Ok(directory.clone())).unwrap();
    assert!(matches!(
        status.database,
        DatabaseStatus::Unavailable { .. }
    ));
    let status = service.start_over(&directory).unwrap();
    assert!(matches!(status.database, DatabaseStatus::Available { .. }));
    assert!(!status.enabled);
    let kept = fs::read_dir(directory.join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(kept.path()).unwrap(), bytes);
}

#[test]
fn ninety_days_without_closing_the_app_stay_within_the_retention() {
    let (temporary, service) = setup();
    let device = service.identity().unwrap().id;
    service.enable(true, CONSENT_VERSION).unwrap();
    service.set_retention(Some(30)).unwrap();
    // A pausa não suspende o prazo.
    service.set_paused(true).unwrap();
    let start = db::utc_now_ms().unwrap();
    let mut sizes = Vec::new();
    for day in 0..90 {
        let connection = sqlite(temporary.path());
        connection.execute_batch("BEGIN").unwrap();
        for number in 0..400 {
            add_event(&connection, &device, start + day * DAY_MS + number * 60_000);
        }
        connection.execute_batch("COMMIT").unwrap();
        drop(connection);
        service
            .maintain_retention(start + (day + 1) * DAY_MS)
            .unwrap();
        sizes.push(
            fs::metadata(temporary.path().join("memory.sqlite3"))
                .unwrap()
                .len(),
        );
    }
    assert_eq!(service.counts().unwrap().activity_events, 30 * 400);
    // Depois de encher o prazo, o arquivo reaproveita o próprio espaço.
    assert!(sizes[89] <= sizes[35] + sizes[35] / 10, "{sizes:?}");
}
