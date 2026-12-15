use std::{
    fs::{DirBuilder, OpenOptions},
    io::ErrorKind,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};

use super::{
    collection_store, migrations,
    models::{MemoryError, MemoryResult},
    repository,
};

pub(super) const FILE_NAME: &str = "memory.sqlite3";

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
    Ok(connection)
}
