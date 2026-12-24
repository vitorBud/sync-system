//! Abertura dos bancos locais novos do SYNC: arquivo privado, sem links no caminho, esquema
//! versionado e cópia de segurança antes de cada migração.

use std::{fs, io, path::Path, time::Duration};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use super::backup::Source;

/// Abre ou cria o banco e aplica os esquemas que faltam. `schemas[n]` leva da versão `n` à
/// `n + 1`. Um banco de outro programa ou de uma versão mais nova é recusado sem alteração.
pub(crate) fn open(directory: &Path, source: &Source, schemas: &[&str]) -> io::Result<Connection> {
    debug_assert_eq!(schemas.len(), source.supported as usize);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    let mut file = fs::OpenOptions::new();
    file.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        file.mode(0o600);
    }
    builder.create(directory)?;
    #[cfg(unix)]
    let directory = &directory.canonicalize()?;
    let path = directory.join(source.file);
    match file.open(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = path.symlink_metadata()?;
            #[cfg(windows)]
            let redirected = {
                use std::os::windows::fs::MetadataExt;
                metadata.file_attributes() & 0x400 != 0
            };
            #[cfg(not(windows))]
            let redirected = false;
            if !metadata.is_file() || redirected {
                return Err(io::Error::other("redirected database"));
            }
        }
        Err(error) => return Err(error),
    }
    let mut connection = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(io::Error::other)?;
    prepare(&mut connection, directory, source, schemas)?;
    super::diagnostics::compact_if_worthwhile(&connection);
    source.expire(directory);
    Ok(connection)
}

fn prepare(
    connection: &mut Connection,
    directory: &Path,
    source: &Source,
    schemas: &[&str],
) -> io::Result<()> {
    let sql = |error: rusqlite::Error| io::Error::other(error);
    connection
        .busy_timeout(Duration::from_secs(3))
        .map_err(sql)?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;",
        )
        .map_err(sql)?;
    let (application, version, objects): (i32, i32, i64) = connection
        .query_row(
            "SELECT application_id,user_version,
             (SELECT count(*) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*')
             FROM pragma_application_id,pragma_user_version",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(sql)?;
    let fresh = application == 0 && version == 0 && objects == 0;
    if !fresh
        && (application != source.application_id || !(1..=source.supported).contains(&version))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported database",
        ));
    }
    if version == source.supported {
        return Ok(());
    }
    if !fresh {
        source.before_migration(connection, directory, version)?;
    }
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)?;
    for schema in &schemas[version as usize..] {
        transaction.execute_batch(schema).map_err(sql)?;
    }
    transaction
        .pragma_update(None, "application_id", source.application_id)
        .map_err(sql)?;
    transaction
        .pragma_update(None, "user_version", source.supported)
        .map_err(sql)?;
    transaction.commit().map_err(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: Source = Source {
        name: "fixture",
        file: "fixture.sqlite3",
        application_id: 91,
        supported: 1,
    };
    const V2: Source = Source { supported: 2, ..V1 };
    const FIRST: &str = "CREATE TABLE item(value TEXT NOT NULL) STRICT;";
    const SECOND: &str = "ALTER TABLE item ADD COLUMN extra INTEGER NOT NULL DEFAULT 7;";

    #[test]
    fn migrates_with_a_copy_and_refuses_newer_or_foreign_files() {
        let directory = tempfile::tempdir().unwrap();
        let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
        connection
            .execute("INSERT INTO item VALUES ('mantido')", [])
            .unwrap();
        drop(connection);
        assert!(V1.list(directory.path()).is_empty());

        // Um esquema com erro não deixa o banco pela metade.
        assert!(open(directory.path(), &V2, &[FIRST, "ALTER TABLE missing ADD x"]).is_err());
        let connection = open(directory.path(), &V2, &[FIRST, SECOND]).unwrap();
        let row: (String, i64) = connection
            .query_row("SELECT value,extra FROM item", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("mantido".into(), 7));
        drop(connection);
        assert_eq!(V2.list(directory.path())[0].schema_version, 1);
        assert!(open(directory.path(), &V1, &[FIRST]).is_err());

        let other = tempfile::tempdir().unwrap();
        Connection::open(other.path().join(V1.file))
            .unwrap()
            .execute_batch("CREATE TABLE theirs(value TEXT)")
            .unwrap();
        assert!(open(other.path(), &V1, &[FIRST]).is_err());
    }
}
