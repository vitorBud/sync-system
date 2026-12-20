use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{fs, io, path::Path};

const APP_ID: i32 = 0x5359434e;
const LIMIT: usize = 32;

#[derive(Clone, Debug)]
pub(super) struct Peer {
    pub(super) fingerprint: String,
    pub(super) installation: String,
    pub(super) name: String,
    pub(super) address: String,
    pub(super) last_seen: Option<i64>,
    pub(super) private_endpoint: Option<String>,
}

pub(super) fn open(directory: &Path) -> io::Result<Connection> {
    fs::create_dir_all(directory)?;
    #[cfg(unix)]
    let directory = {
        if !directory.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("invalid Connect storage directory"));
        }
        // SQLite checks every component with NOFOLLOW. Resolve system aliases such as /var first.
        directory.canonicalize()?
    };
    let path = directory.join("connect.sqlite3");
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let meta = path.symlink_metadata()?;
            if !meta.is_file() {
                return Err(io::Error::other("invalid Connect storage path"));
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return Err(io::Error::other("redirected Connect database"));
                }
            }
        }
        Err(error) => return Err(error),
    }
    let mut db = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(io::Error::other)?;
    db.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(io::Error::other)?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .map_err(io::Error::other)?;
    let tx = db.transaction().map_err(io::Error::other)?;
    let app: i32 = tx
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(io::Error::other)?;
    let version: i32 = tx
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(io::Error::other)?;
    if app == 0 && version == 0 {
        let occupied: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%')",
                [],
                |r| r.get(0),
            )
            .map_err(io::Error::other)?;
        if occupied {
            return Err(io::Error::other("foreign Connect database"));
        }
        tx.execute_batch(include_str!("schema.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "application_id", APP_ID)
            .map_err(io::Error::other)?;
    } else if app != APP_ID || !(1..=3).contains(&version) {
        return Err(io::Error::other("unsupported Connect database"));
    }
    if version < 2 {
        tx.execute_batch(include_str!("schema_v2.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 2)
            .map_err(io::Error::other)?;
    }
    if version < 3 {
        tx.execute_batch(include_str!("schema_v3.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 3)
            .map_err(io::Error::other)?;
    }
    tx.commit().map_err(io::Error::other)?;
    db.pragma_update(None, "secure_delete", true)
        .map_err(io::Error::other)?;
    Ok(db)
}

pub(super) fn preferences(db: &Connection) -> rusqlite::Result<(bool, String)> {
    db.query_row(
        "SELECT enabled, name FROM connect_settings WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

pub(super) fn set_enabled(db: &Connection, enabled: bool, name: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET enabled=?1, name=?2 WHERE singleton=1",
        params![enabled, name],
    )
    .map(|_| ())
}

fn peer(row: &rusqlite::Row<'_>) -> rusqlite::Result<Peer> {
    Ok(Peer {
        fingerprint: row.get(0)?,
        installation: row.get(1)?,
        name: row.get(2)?,
        address: row.get(3)?,
        last_seen: row.get(4)?,
        private_endpoint: row.get(5)?,
    })
}

pub(super) fn peers(db: &Connection) -> rusqlite::Result<Vec<Peer>> {
    let mut stmt = db.prepare_cached("SELECT fingerprint,installation,name,address,last_seen,private_endpoint FROM connect_peers ORDER BY name,fingerprint LIMIT 32")?;
    let rows = stmt.query_map([], peer)?;
    rows.collect()
}

pub(super) fn find(db: &Connection, fingerprint: &str) -> rusqlite::Result<Option<Peer>> {
    db.query_row("SELECT fingerprint,installation,name,address,last_seen,private_endpoint FROM connect_peers WHERE fingerprint=?1", [fingerprint], peer).optional()
}

pub(super) fn private_listener(db: &Connection) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT private_listener FROM connect_settings WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn set_private_listener(
    db: &Connection,
    endpoint: Option<&str>,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET private_listener=?1 WHERE singleton=1",
        [endpoint],
    )?;
    Ok(())
}

pub(super) fn set_private_endpoint(
    db: &Connection,
    fingerprint: &str,
    endpoint: Option<&str>,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET private_endpoint=?2 WHERE fingerprint=?1",
        params![fingerprint, endpoint],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

pub(super) fn remember(db: &mut Connection, value: &Peer) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    if find(&tx, &value.fingerprint)?.is_some_and(|old| old.installation != value.installation) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(
        "DELETE FROM connect_peers WHERE installation=?1 AND fingerprint<>?2",
        params![value.installation, value.fingerprint],
    )?;
    if find(&tx, &value.fingerprint)?.is_none()
        && tx.query_row("SELECT count(*) FROM connect_peers", [], |row| {
            row.get::<_, usize>(0)
        })? >= LIMIT
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(
        "INSERT INTO connect_peers(fingerprint,installation,name,address,last_seen) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(fingerprint) DO UPDATE SET name=excluded.name,address=excluded.address,last_seen=excluded.last_seen",
        params![value.fingerprint, value.installation, value.name, value.address, value.last_seen],
    )?;
    tx.execute(
        "DELETE FROM connect_inbox WHERE peer=?1",
        [&value.fingerprint],
    )?;
    tx.execute(
        "DELETE FROM connect_inbox_stage WHERE peer=?1",
        [&value.fingerprint],
    )?;
    tx.execute(
        "DELETE FROM connect_received WHERE peer=?1",
        [&value.fingerprint],
    )?;
    tx.commit()
}

pub(super) fn seen(db: &Connection, value: &Peer) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_peers SET last_seen=?2,address=?3,name=?4
        WHERE fingerprint=?1 AND installation=?5",
        params![
            value.fingerprint,
            value.last_seen,
            value.address,
            value.name,
            value.installation
        ],
    )?;
    Ok(())
}

pub(super) fn revoke(db: &Connection, fingerprint: &str) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_v1_without_replacing_pairing_or_received_checkpoint() {
        let directory = tempfile::tempdir().unwrap();
        let db = Connection::open(directory.path().join("connect.sqlite3")).unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.pragma_update(None, "application_id", APP_ID).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        let key = "a".repeat(64);
        db.execute(
            "INSERT INTO connect_peers(fingerprint,installation,name,address) VALUES (?1,?2,'Peer','127.0.0.1:45000')",
            params![key, uuid::Uuid::new_v4().to_string()],
        ).unwrap();
        db.execute("INSERT INTO connect_received VALUES (?1,2,51,100)", [&key])
            .unwrap();
        db.execute(
            "INSERT INTO connect_inbox VALUES (?1,'test-item','files','teste txt',100,'{}')",
            [&key],
        )
        .unwrap();
        drop(db);

        let migrated = open(directory.path()).unwrap();
        let version: i32 = migrated
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        assert_eq!(private_listener(&migrated).unwrap(), None);
        assert_eq!(
            find(&migrated, &key).unwrap().unwrap().private_endpoint,
            None
        );
        assert!(find(&migrated, &key).unwrap().is_some());
        let cursor = super::super::shared::read_cursor(&migrated, &key).unwrap();
        assert_eq!((cursor.epoch, cursor.sequence), (2, 51));
        assert_eq!(
            super::super::shared::sync_counts(&migrated, &key)
                .unwrap()
                .last_success_at_utc_ms,
            None
        );
        let count: u32 = migrated
            .query_row(
                "SELECT count(*) FROM connect_inbox WHERE peer=?1",
                [&key],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[cfg(unix)]
    #[test]
    fn opens_database_below_alias_but_rejects_redirected_storage() {
        use std::os::unix::fs::symlink;

        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let storage = root.join("storage");
        fs::create_dir(&storage).unwrap();
        let alias = root.join("alias");
        symlink(&storage, &alias).unwrap();

        let connection = open(&alias.join("connect")).unwrap();
        assert!(!preferences(&connection).unwrap().0);
        assert!(open(&alias).is_err());

        let redirected = root.join("redirected");
        fs::create_dir(&redirected).unwrap();
        symlink(
            storage.join("connect/connect.sqlite3"),
            redirected.join("connect.sqlite3"),
        )
        .unwrap();
        assert!(open(&redirected).is_err());
    }
}
