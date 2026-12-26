use std::{
    fs::{DirBuilder, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};

use super::{
    collection_store, migrations,
    models::{MemoryError, MemoryResult, SCHEMA_VERSION},
    repository,
};
use crate::core::{
    backup::{Copy, Source},
    diagnostics,
};

pub(super) const FILE_NAME: &str = "memory.sqlite3";
const COPIES: Source = Source {
    name: "memory",
    file: FILE_NAME,
    application_id: migrations::APPLICATION_ID,
    supported: SCHEMA_VERSION,
};

pub(super) fn utc_now_ms() -> MemoryResult<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| MemoryError::Clock)?;
    i64::try_from(elapsed.as_millis()).map_err(|_| MemoryError::Clock)
}

pub(super) fn open(directory: &Path) -> MemoryResult<Connection> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    let mut file = OpenOptions::new();
    file.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        file.mode(0o600);
    }
    builder
        .create(directory)
        .map_err(|_| MemoryError::StorageUnavailable)?;
    #[cfg(unix)]
    let directory = directory
        .canonicalize()
        .map_err(|_| MemoryError::StorageUnavailable)?;
    let path = directory.join(FILE_NAME);
    match file.open(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let metadata = path
                .symlink_metadata()
                .map_err(|_| MemoryError::StorageUnavailable)?;
            if !metadata.is_file() {
                return Err(MemoryError::StorageUnavailable);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 {
                    return Err(MemoryError::StorageUnavailable);
                }
            }
        }
        Err(_) => return Err(MemoryError::StorageUnavailable),
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NOFOLLOW
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(&path, flags)?;
    connection.busy_timeout(Duration::from_secs(3))?;
    connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;")?;
    super::insights::register_functions(&connection)?;
    super::personal_index::register_functions(&connection)?;
    let now = utc_now_ms()?;
    back_up(&connection)?;
    migrations::migrate(&mut connection, now)?;

    // Only configure the journal and apply retention after identifying a supported schema.
    let journal: String =
        connection.query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))?;
    if journal != "delete" {
        return Err(MemoryError::Database);
    }
    connection.pragma_update(None, "secure_delete", true)?;
    let identity = repository::identity(&connection)?;
    let uuid = uuid::Uuid::parse_str(&identity.id).map_err(|_| MemoryError::InvalidSchema)?;
    if uuid.get_version_num() != 4 {
        return Err(MemoryError::InvalidSchema);
    }
    let preferences = repository::preferences(&connection)?;
    // Prepare reads before taking any retention action on an existing database.
    repository::counts(&connection)?;
    connection.prepare("SELECT kind, value FROM privacy_exclusions")?;
    let transaction = connection.transaction()?;
    collection_store::close_open(&transaction)?;
    if let Some(days) = preferences.retention_days {
        repository::expire(&transaction, now, days)?;
    }
    transaction.commit()?;
    diagnostics::compact_if_worthwhile(&connection);
    if let Some(directory) = directory_of(&connection) {
        COPIES.expire(&directory);
    }
    Ok(connection)
}

fn directory_of(connection: &Connection) -> Option<PathBuf> {
    Path::new(connection.path()?)
        .parent()
        .map(Path::to_path_buf)
}

/// Guarda uma cópia antes de mudar um banco existente de versão. Sem ela, a migração não começa.
fn back_up(connection: &Connection) -> MemoryResult<()> {
    let version: i32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let application: i32 =
        connection.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if application != COPIES.application_id || !(1..SCHEMA_VERSION).contains(&version) {
        return Ok(());
    }
    let directory = directory_of(connection).ok_or(MemoryError::BackupFailed)?;
    COPIES
        .before_migration(connection, &directory, version)
        .map_err(|error| match error.kind() {
            ErrorKind::InvalidData => MemoryError::Database,
            _ => MemoryError::BackupFailed,
        })
}

pub(super) fn measure(connection: &Connection) -> MemoryResult<diagnostics::Database> {
    let copies = directory_of(connection).map_or(0, |directory| COPIES.bytes(&directory));
    Ok(diagnostics::measure(
        connection,
        "memory",
        copies,
        &[
            ("events", "SELECT count(*) FROM activity_events"),
            ("sessions", "SELECT count(*) FROM usage_sessions"),
            (
                "indexed",
                "SELECT count(*) FROM memory_index_entities WHERE available=1",
            ),
            (
                "folders",
                "SELECT count(*) FROM memory_index_sources WHERE kind='files'",
            ),
            (
                "projects",
                "SELECT count(*) FROM memory_projects WHERE revoked=0",
            ),
        ],
    )?)
}

pub(super) fn copies(directory: &Path) -> Vec<Copy> {
    COPIES.list(directory)
}

/// O histórico restaurado volta pausado: a coleta só continua quando o usuário decidir.
pub(super) fn restore(directory: &Path, id: &str) -> MemoryResult<()> {
    COPIES
        .restore(directory, id, |copy| {
            copy.execute("UPDATE memory_settings SET paused=1 WHERE enabled=1", [])
                .map(|_| ())
        })
        .map_err(|_| MemoryError::RestoreFailed)
}

pub(super) fn is_damaged(directory: &Path) -> bool {
    crate::core::database::is_damaged(directory, &COPIES)
}

pub(super) fn start_over(directory: &Path) -> MemoryResult<()> {
    crate::core::database::start_over(directory, &COPIES).map_err(|_| MemoryError::RestoreFailed)
}

/// Dados apagados ou revogados não podem continuar nas cópias de segurança.
pub(super) fn forget_copies(connection: &Connection) -> MemoryResult<()> {
    let directory = directory_of(connection).ok_or(MemoryError::StorageUnavailable)?;
    COPIES
        .purge(&directory)
        .map_err(|_| MemoryError::StorageUnavailable)
}
