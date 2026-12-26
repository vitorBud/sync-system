//! Abertura dos bancos locais novos do SYNC: arquivo privado, sem links no caminho, esquema
//! versionado e cópia de segurança antes de cada migração.

use std::{fs, io, path::Path, sync::Mutex, time::Duration};

use rusqlite::{ffi, Connection, ErrorCode, OpenFlags, TransactionBehavior};

use super::backup::Source;

/// Acima disto a conferência atrasaria a abertura do aplicativo.
const CHECKED_BYTES: u64 = 32 * 1024 * 1024;
/// Bancos que recomeçaram vazios nesta execução, para a pessoa ser avisada.
static RESTARTED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Bancos danificados que foram guardados e recomeçaram vazios desde que o SYNC abriu.
#[tauri::command]
pub(crate) fn storage_restarted() -> Vec<&'static str> {
    RESTARTED
        .lock()
        .unwrap_or_else(|broken| broken.into_inner())
        .clone()
}

/// Só o conteúdo do arquivo conta como dano. Disco cheio, permissão ou arquivo em uso não contam.
fn damaged(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<rusqlite::Error>())
        .is_some_and(is_damage)
}

fn is_damage(error: &rusqlite::Error) -> bool {
    error
        .sqlite_error_code()
        .is_some_and(|code| matches!(code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}

/// O arquivo está danificado? Um banco de versão mais nova, em uso ou sem permissão não está.
pub(crate) fn is_damaged(directory: &Path, source: &Source) -> bool {
    let read = || {
        #[cfg(unix)]
        let directory = &directory.canonicalize().ok()?;
        let connection = Connection::open_with_flags(
            directory.join(source.file),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .ok()?;
        Some(is_damage(&check(&connection, u64::MAX).err()?))
    };
    read().unwrap_or(false)
}

/// Guarda o arquivo danificado para o banco recomeçar vazio. Só depois de a pessoa confirmar.
pub(crate) fn start_over(directory: &Path, source: &Source) -> io::Result<()> {
    if !is_damaged(directory, source) {
        return Err(io::Error::other("the database is not damaged"));
    }
    source.set_aside(directory).map(|_| ())
}

/// Abre ou cria o banco e aplica os esquemas que faltam. `schemas[n]` leva da versão `n` à
/// `n + 1`. Um banco de outro programa ou de uma versão mais nova é recusado sem alteração.
///
/// Um banco danificado é guardado em `backups/` e outro começa vazio, com as permissões desligadas.
/// Uma cópia antiga não volta sozinha: ela poderia trazer uma permissão que a pessoa já retirou.
pub(crate) fn open(directory: &Path, source: &Source, schemas: &[&str]) -> io::Result<Connection> {
    match open_file(directory, source, schemas) {
        Err(error) if damaged(&error) => {
            #[cfg(unix)]
            let directory = &directory.canonicalize()?;
            source.set_aside(directory)?;
            let connection = open_file(directory, source, schemas)?;
            RESTARTED
                .lock()
                .unwrap_or_else(|broken| broken.into_inner())
                .push(source.name);
            Ok(connection)
        }
        result => result,
    }
}

fn open_file(directory: &Path, source: &Source, schemas: &[&str]) -> io::Result<Connection> {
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
    if !fresh {
        check(connection, CHECKED_BYTES).map_err(sql)?;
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

/// Dano no meio do arquivo só apareceria no uso, e reabrir não resolveria.
fn check(connection: &Connection, limit: u64) -> rusqlite::Result<()> {
    let bytes: u64 = connection.query_row(
        "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count",
        [],
        |row| row.get(0),
    )?;
    if bytes > limit {
        return Ok(());
    }
    let result: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if result == "ok" {
        return Ok(());
    }
    Err(rusqlite::Error::SqliteFailure(
        ffi::Error::new(ffi::SQLITE_CORRUPT),
        None,
    ))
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

    fn kept(directory: &Path) -> Vec<Vec<u8>> {
        let Ok(folder) = fs::read_dir(directory.join("backups")) else {
            return Vec::new();
        };
        folder
            .map(|entry| fs::read(entry.unwrap().path()).unwrap())
            .collect()
    }

    #[test]
    fn a_damaged_file_is_kept_and_a_fresh_database_takes_its_place() {
        // Cabeçalho ilegível, dano no meio e arquivo cortado, como numa queda de energia.
        let harm: [fn(&mut Vec<u8>); 3] = [
            |bytes| bytes[..100].fill(0x5a),
            |bytes| {
                let middle = bytes.len() / 2;
                bytes[middle..middle + 4096].fill(0x5a);
            },
            |bytes| bytes.truncate(bytes.len() / 2),
        ];
        for harm in harm {
            let directory = tempfile::tempdir().unwrap();
            let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
            for number in 0..500 {
                connection
                    .execute(
                        "INSERT INTO item VALUES (?1)",
                        [format!("{number}{}", "x".repeat(90))],
                    )
                    .unwrap();
            }
            drop(connection);
            let path = directory.path().join(V1.file);
            let mut bytes = fs::read(&path).unwrap();
            harm(&mut bytes);
            assert!(!is_damaged(directory.path(), &V1));
            assert!(start_over(directory.path(), &V1).is_err());
            fs::write(&path, &bytes).unwrap();
            assert!(is_damaged(directory.path(), &V1));

            let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
            let count: i64 = connection
                .query_row("SELECT count(*) FROM item", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 0);
            drop(connection);
            assert_eq!(kept(directory.path()), [bytes]);
            assert!(storage_restarted().contains(&V1.name));
            // Na abertura seguinte está tudo bem e nada mais é guardado.
            drop(open(directory.path(), &V1, &[FIRST]).unwrap());
            assert_eq!(kept(directory.path()).len(), 1);
        }
    }

    #[test]
    fn a_full_disk_is_not_treated_as_damage() {
        let directory = tempfile::tempdir().unwrap();
        let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
        connection
            .execute("INSERT INTO item VALUES ('mantido')", [])
            .unwrap();
        connection.pragma_update(None, "max_page_count", 2).unwrap();
        let full = connection
            .execute("INSERT INTO item VALUES (?1)", ["x".repeat(100_000)])
            .unwrap_err();
        assert_eq!(full.sqlite_error_code(), Some(ErrorCode::DiskFull));
        assert!(!damaged(&io::Error::other(full)));
        drop(connection);
        let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
        let value: String = connection
            .query_row("SELECT value FROM item", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "mantido");
        assert!(kept(directory.path()).is_empty());
    }

    #[test]
    fn a_crash_in_the_middle_of_a_migration_goes_back_to_the_previous_version() {
        let directory = tempfile::tempdir().unwrap();
        let connection = open(directory.path(), &V1, &[FIRST]).unwrap();
        connection
            .execute("INSERT INTO item VALUES ('mantido')", [])
            .unwrap();
        // O arquivo e o diário como ficam se o processo morre depois de gravar e antes de concluir.
        connection
            .execute_batch(&format!(
                "PRAGMA cache_size=1; PRAGMA cache_spill=1; BEGIN IMMEDIATE; {SECOND}
                 CREATE TABLE filler(value BLOB);
                 INSERT INTO filler SELECT randomblob(4000) FROM
                   (WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<200) SELECT i FROM n);"
            ))
            .unwrap();
        let crashed = tempfile::tempdir().unwrap();
        let mut journal = false;
        for entry in fs::read_dir(directory.path()).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                journal |= entry.file_name().to_string_lossy().ends_with("-journal");
                fs::copy(entry.path(), crashed.path().join(entry.file_name())).unwrap();
            }
        }
        assert!(journal);
        let connection = open(crashed.path(), &V2, &[FIRST, SECOND]).unwrap();
        let row: (String, i64) = connection
            .query_row("SELECT value,extra FROM item", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("mantido".into(), 7));
        assert_eq!(V2.list(crashed.path())[0].schema_version, 1);
    }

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
