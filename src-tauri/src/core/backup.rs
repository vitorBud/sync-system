//! Cópias de segurança dos bancos, feitas antes de cada migração.
//!
//! As cópias ficam em `backups/`, ao lado do banco, com as mesmas permissões. Elas guardam o
//! mesmo tipo de dado que o banco, então são poucas, expiram e são apagadas quando o usuário
//! apaga o histórico ou revoga uma autorização.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{backup::Backup, Connection, OpenFlags};
use serde::Serialize;

const FOLDER: &str = "backups";
const KEEP: usize = 3;
const MAX_AGE_MS: i64 = 30 * 86_400_000;

/// Identificação de um banco do SYNC.
#[derive(Clone, Copy)]
pub(crate) struct Source {
    pub(crate) name: &'static str,
    pub(crate) file: &'static str,
    pub(crate) application_id: i32,
    pub(crate) supported: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Copy {
    pub(crate) id: String,
    pub(crate) schema_version: i32,
    pub(crate) at_utc_ms: i64,
    pub(crate) size: u64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn refused(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

fn new_file(path: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map(|_| ())
}

/// Grava no disco. O Windows só aceita isso num arquivo aberto para escrita.
fn flush(path: &Path) -> io::Result<()> {
    fs::OpenOptions::new().write(true).open(path)?.sync_all()
}

fn open(path: &Path, flags: OpenFlags) -> io::Result<Connection> {
    let connection = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)
        .map_err(io::Error::other)?;
    connection
        .busy_timeout(Duration::from_secs(3))
        .map_err(io::Error::other)?;
    Ok(connection)
}

impl Source {
    fn folder(&self, directory: &Path, create: bool) -> io::Result<PathBuf> {
        // SQLite recusa qualquer link no caminho; pastas do sistema como /var são resolvidas antes.
        #[cfg(unix)]
        let directory = directory.canonicalize()?;
        let folder = directory.join(FOLDER);
        if create {
            #[cfg_attr(windows, allow(unused_mut))]
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&folder) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
        }
        let metadata = folder.symlink_metadata()?;
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(refused("invalid backup folder"));
        }
        Ok(folder)
    }

    fn parse(&self, id: &str) -> Option<(i32, i64)> {
        let (version, at) = id
            .strip_prefix(self.name)?
            .strip_prefix("-v")?
            .strip_suffix(".sqlite3")?
            .split_once('-')?;
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        (digits(version) && digits(at)).then_some(())?;
        Some((version.parse().ok()?, at.parse().ok()?))
    }

    /// Cópias que esta versão consegue abrir, da mais nova para a mais antiga.
    pub(crate) fn list(&self, directory: &Path) -> Vec<Copy> {
        let mut copies = self.all(directory);
        copies.retain(|copy| (1..=self.supported).contains(&copy.schema_version));
        copies
    }

    /// Espaço usado pelas cópias deste banco.
    pub(crate) fn bytes(&self, directory: &Path) -> u64 {
        self.all(directory).iter().map(|copy| copy.size).sum()
    }

    fn all(&self, directory: &Path) -> Vec<Copy> {
        let Ok(entries) = self.folder(directory, false).and_then(fs::read_dir) else {
            return Vec::new();
        };
        let mut copies: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok()?;
                let (schema_version, at_utc_ms) = self.parse(&id)?;
                let metadata = entry.path().symlink_metadata().ok()?;
                (metadata.is_file() && !is_link(&metadata)).then_some(Copy {
                    id,
                    schema_version,
                    at_utc_ms,
                    size: metadata.len(),
                })
            })
            .collect();
        copies.sort_by(|a, b| b.at_utc_ms.cmp(&a.at_utc_ms).then(b.id.cmp(&a.id)));
        copies
    }

    /// Copia o banco pela API de backup do SQLite e confere a integridade. A migração só
    /// começa depois que a cópia existe.
    pub(crate) fn before_migration(
        &self,
        connection: &Connection,
        directory: &Path,
        version: i32,
    ) -> io::Result<()> {
        let folder = self.folder(directory, true)?;
        let at = now_ms();
        let path = folder.join(format!("{}-v{version}-{at}.sqlite3", self.name));
        let partial = path.with_extension("partial");
        let result = (|| {
            new_file(&partial)?;
            let mut copy = open(&partial, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            Backup::new(connection, &mut copy)
                .and_then(|backup| backup.run_to_completion(512, Duration::ZERO, None))
                .map_err(io::Error::other)?;
            self.verify(&copy)?;
            copy.close().map_err(|(_, error)| io::Error::other(error))?;
            flush(&partial)?;
            fs::rename(&partial, &path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&partial);
            return result;
        }
        for old in self.all(directory).into_iter().skip(KEEP) {
            let _ = fs::remove_file(folder.join(old.id));
        }
        Ok(())
    }

    fn verify(&self, connection: &Connection) -> io::Result<i32> {
        let pragma = |name| {
            connection
                .pragma_query_value(None, name, |row| row.get::<_, i32>(0))
                .map_err(io::Error::other)
        };
        if pragma("application_id")? != self.application_id {
            return Err(refused("foreign database"));
        }
        let check: String = connection
            .query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        if check != "ok" {
            return Err(refused("damaged database"));
        }
        pragma("user_version")
    }

    /// Troca o banco que não abre por uma cópia. O arquivo atual é guardado, nunca apagado
    /// aqui. `adjust` roda na cópia antes da troca, para retirar o que não deve voltar sozinho.
    pub(crate) fn restore(
        &self,
        directory: &Path,
        id: &str,
        adjust: impl FnOnce(&mut Connection) -> rusqlite::Result<()>,
    ) -> io::Result<()> {
        if !self.list(directory).iter().any(|copy| copy.id == id) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let folder = self.folder(directory, false)?;
        #[cfg(unix)]
        let directory = &directory.canonicalize()?;
        let prepared = folder.join(format!("{}.preparing", self.name));
        let _ = fs::remove_file(&prepared);
        let result = (|| {
            new_file(&prepared)?;
            let source = open(&folder.join(id), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let mut copy = open(&prepared, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            Backup::new(&source, &mut copy)
                .and_then(|backup| backup.run_to_completion(512, Duration::ZERO, None))
                .map_err(io::Error::other)?;
            if !(1..=self.supported).contains(&self.verify(&copy)?) {
                return Err(refused("unsupported database"));
            }
            adjust(&mut copy).map_err(io::Error::other)?;
            copy.close().map_err(|(_, error)| io::Error::other(error))?;
            flush(&prepared)?;

            let current = directory.join(self.file);
            let aside = self.set_aside(directory)?;
            fs::rename(&prepared, &current).inspect_err(|_| {
                let _ = fs::rename(&aside, &current);
            })
        })();
        if result.is_err() {
            let _ = fs::remove_file(&prepared);
        }
        result
    }

    /// Guarda o banco atual entre as cópias, junto com o diário dele. Nada é apagado aqui.
    pub(crate) fn set_aside(&self, directory: &Path) -> io::Result<PathBuf> {
        let folder = self.folder(directory, true)?;
        let current = directory.join(self.file);
        let aside = folder.join(format!("{}-replaced-{}.sqlite3", self.name, now_ms()));
        // Um diário pendente pertence ao banco antigo e corromperia o que entrar no lugar.
        for suffix in ["-journal", "-wal", "-shm", ""] {
            let name = |path: &Path| {
                let mut value = path.as_os_str().to_owned();
                value.push(suffix);
                PathBuf::from(value)
            };
            match fs::rename(name(&current), name(&aside)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(aside)
    }

    /// Apaga todas as cópias deste banco, inclusive os arquivos substituídos numa restauração.
    pub(crate) fn purge(&self, directory: &Path) -> io::Result<()> {
        self.remove(directory, |_| true)
    }

    /// Cópias antigas deixam de ser úteis e não devem guardar dados além do necessário.
    pub(crate) fn expire(&self, directory: &Path) {
        let limit = now_ms() - MAX_AGE_MS;
        let _ = self.remove(directory, |at| at < limit);
    }

    fn remove(&self, directory: &Path, matches: impl Fn(i64) -> bool) -> io::Result<()> {
        let folder = match self.folder(directory, false) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        };
        let replaced = format!("{}-replaced-", self.name);
        let own = format!("{}-v", self.name);
        let preparing = format!("{}.preparing", self.name);
        for entry in fs::read_dir(&folder)?.flatten() {
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            let at = self.parse(&id).map(|(_, at)| at).or_else(|| {
                let rest = id.strip_prefix(&replaced)?;
                rest.split('.').next()?.parse().ok()
            });
            // Sobras de uma cópia interrompida nunca servem.
            let leftover = id == preparing || id.starts_with(&own) && id.ends_with(".partial");
            if leftover || at.is_some_and(&matches) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: Source = Source {
        name: "fixture",
        file: "fixture.sqlite3",
        application_id: 77,
        supported: 2,
    };

    fn database(directory: &Path, version: i32, note: &str) -> Connection {
        let connection = Connection::open(directory.join(SOURCE.file)).unwrap();
        connection
            .execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS notes(value TEXT);
                 DELETE FROM notes; INSERT INTO notes VALUES ('{note}');
                 PRAGMA application_id=77; PRAGMA user_version={version};"
            ))
            .unwrap();
        connection
    }

    fn note(directory: &Path) -> String {
        Connection::open(directory.join(SOURCE.file))
            .unwrap()
            .query_row("SELECT value FROM notes", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn restores_a_verified_copy_and_keeps_the_replaced_file() {
        let directory = tempfile::tempdir().unwrap();
        let connection = database(directory.path(), 2, "antes");
        SOURCE
            .before_migration(&connection, directory.path(), 2)
            .unwrap();
        drop(connection);
        drop(database(directory.path(), 9, "versão mais nova"));

        let copies = SOURCE.list(directory.path());
        assert_eq!(copies.len(), 1);
        SOURCE
            .restore(directory.path(), &copies[0].id, |copy| {
                copy.execute("UPDATE notes SET value=value || ' ajustado'", [])
                    .map(|_| ())
            })
            .unwrap();
        assert_eq!(note(directory.path()), "antes ajustado");
        let kept = fs::read_dir(directory.path().join(FOLDER))
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().contains("replaced"))
            .unwrap();
        let newer: String = Connection::open(kept.path())
            .unwrap()
            .query_row("SELECT value FROM notes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(newer, "versão mais nova");
    }

    #[test]
    fn a_damaged_or_foreign_copy_never_replaces_the_current_database() {
        let directory = tempfile::tempdir().unwrap();
        let connection = database(directory.path(), 2, "atual");
        SOURCE
            .before_migration(&connection, directory.path(), 2)
            .unwrap();
        drop(connection);
        let id = SOURCE.list(directory.path())[0].id.clone();
        fs::write(directory.path().join(FOLDER).join(&id), b"truncated").unwrap();
        assert!(SOURCE.restore(directory.path(), &id, |_| Ok(())).is_err());
        for id in [
            "../fixture.sqlite3",
            "fixture-v2-1.sqlite3",
            "other-v2-1.sqlite3",
        ] {
            assert!(SOURCE.restore(directory.path(), id, |_| Ok(())).is_err());
        }
        assert_eq!(note(directory.path()), "atual");
    }

    #[test]
    fn copies_are_limited_expire_and_can_be_purged() {
        let directory = tempfile::tempdir().unwrap();
        let connection = database(directory.path(), 1, "x");
        let folder = directory.path().join(FOLDER);
        for _ in 0..KEEP + 2 {
            SOURCE
                .before_migration(&connection, directory.path(), 1)
                .unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        assert_eq!(SOURCE.list(directory.path()).len(), KEEP);
        fs::write(folder.join("fixture-v1-1000.sqlite3"), b"old").unwrap();
        fs::write(folder.join("fixture-replaced-1000.sqlite3"), b"old").unwrap();
        fs::write(folder.join("neighbour-v1-1000.sqlite3"), b"other").unwrap();
        fs::write(folder.join("fixture-v1-1000.partial"), b"half").unwrap();
        SOURCE.expire(directory.path());
        assert_eq!(SOURCE.list(directory.path()).len(), KEEP);
        assert!(!folder.join("fixture-replaced-1000.sqlite3").exists());
        assert!(!folder.join("fixture-v1-1000.partial").exists());
        SOURCE.purge(directory.path()).unwrap();
        assert!(SOURCE.list(directory.path()).is_empty());
        assert!(folder.join("neighbour-v1-1000.sqlite3").exists());
    }
}
