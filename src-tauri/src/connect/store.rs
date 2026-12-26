use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{fs, io, path::Path};

use crate::{
    clipboard::offer::Permission as ClipboardPermission,
    core::{backup::Source, diagnostics},
    remote::{
        guard::{Enrollment, Here, Route},
        wire::{End, Guest, Permission, Standing},
    },
};

const APP_ID: i32 = 0x5359434e;
const SCHEMA_VERSION: i32 = 14;
pub(super) const COPIES: Source = Source {
    name: "connect",
    file: "connect.sqlite3",
    application_id: APP_ID,
    supported: SCHEMA_VERSION,
};
const LIMIT: usize = 32;
/// Sessões de acesso remoto guardadas no registro.
const SESSIONS: i64 = 200;

#[derive(Clone, Debug)]
pub(super) struct Peer {
    pub(super) fingerprint: String,
    pub(super) installation: String,
    pub(super) name: String,
    pub(super) address: String,
    pub(super) last_seen: Option<i64>,
    pub(super) private_endpoint: Option<String>,
    /// Chave que o mesmo computador usava antes do último pareamento.
    pub(super) previous: Option<String>,
    pub(super) internet: Internet,
}

/// A rota pela internet com um par: a escolha daqui e o que ele informou de lá.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Internet {
    pub(super) allowed: bool,
    pub(super) id: Option<String>,
    pub(super) server: Option<String>,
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
    let path = directory.join(COPIES.file);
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
    let existing: (i32, i32) = db
        .query_row(
            "SELECT application_id,user_version FROM pragma_application_id,pragma_user_version",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(io::Error::other)?;
    if existing.0 == APP_ID && (1..SCHEMA_VERSION).contains(&existing.1) {
        COPIES.before_migration(&db, path.parent().unwrap_or(&path), existing.1)?;
    }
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
    } else if app != APP_ID || !(1..=SCHEMA_VERSION).contains(&version) {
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
    if version < 4 {
        tx.execute_batch(include_str!("schema_v4.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 4)
            .map_err(io::Error::other)?;
    }
    if version < 5 {
        tx.execute_batch(include_str!("schema_v5.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 5)
            .map_err(io::Error::other)?;
    }
    if version < 6 {
        tx.execute_batch(include_str!("schema_v6.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 6)
            .map_err(io::Error::other)?;
    }
    if version < 7 {
        tx.execute_batch(include_str!("schema_v7.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 7)
            .map_err(io::Error::other)?;
    }
    if version < 8 {
        tx.execute_batch(include_str!("schema_v8.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 8)
            .map_err(io::Error::other)?;
    }
    if version < 9 {
        tx.execute_batch(include_str!("schema_v9.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 9)
            .map_err(io::Error::other)?;
    }
    if version < 10 {
        tx.execute_batch(include_str!("schema_v10.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 10)
            .map_err(io::Error::other)?;
    }
    if version < 11 {
        tx.execute_batch(include_str!("schema_v11.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 11)
            .map_err(io::Error::other)?;
    }
    if version < 12 {
        tx.execute_batch(include_str!("schema_v12.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 12)
            .map_err(io::Error::other)?;
    }
    if version < 13 {
        tx.execute_batch(include_str!("schema_v13.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 13)
            .map_err(io::Error::other)?;
    }
    if version < 14 {
        tx.execute_batch(include_str!("schema_v14.sql"))
            .map_err(io::Error::other)?;
        tx.pragma_update(None, "user_version", 14)
            .map_err(io::Error::other)?;
    }
    tx.commit().map_err(io::Error::other)?;
    db.pragma_update(None, "secure_delete", true)
        .map_err(io::Error::other)?;
    diagnostics::compact_if_worthwhile(&db);
    COPIES.expire(path.parent().unwrap_or(&path));
    Ok(db)
}

pub(super) fn measure(
    db: &Connection,
    directory: &Path,
) -> rusqlite::Result<diagnostics::Database> {
    diagnostics::measure(
        db,
        "connect",
        COPIES.bytes(directory),
        &[
            ("received", "SELECT count(*) FROM connect_inbox"),
            ("shared", "SELECT count(*) FROM connect_export"),
            ("changes", "SELECT count(*) FROM connect_changes"),
            ("transfers", "SELECT count(*) FROM connect_transfers"),
            ("deliveries", "SELECT count(*) FROM connect_deliveries"),
        ],
    )
}

/// Prepara uma cópia para voltar ao uso. O pareamento volta, mas nada é compartilhado até
/// nova escolha: uma permissão retirada depois da cópia não pode reaparecer. A época avança
/// para que o outro computador não fique com um ponto de sincronização à frente do nosso.
pub(super) fn without_permissions(copy: &mut Connection) -> rusqlite::Result<()> {
    let tx = copy.transaction()?;
    let version: i32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    tx.execute_batch(
        "INSERT INTO connect_policy(peer,policy,epoch,sequence)
         SELECT fingerprint,'{\"categories\":[],\"folders\":[],\"projects\":[]}',1000001,0
         FROM connect_peers WHERE true
         ON CONFLICT(peer) DO UPDATE SET policy=excluded.policy,epoch=epoch+1000000,sequence=0;
         DELETE FROM connect_export;
         DELETE FROM connect_changes;",
    )?;
    if version >= 3 {
        tx.execute_batch(
            "UPDATE connect_bridge SET enabled=0; DELETE FROM connect_bridge_grants;",
        )?;
    }
    if version >= 6 {
        // Um aceite antigo também não volta. Vencidas, as entregas saem com o arquivo parcial.
        tx.execute_batch("UPDATE connect_deliveries SET updated_at=0;")?;
    }
    if version >= 7 {
        tx.execute_batch("UPDATE connect_peers SET assistant_allowed=0,assistant_granted=0;")?;
    }
    if version >= 8 {
        tx.execute_batch("UPDATE connect_peers SET clipboard_send=0,clipboard_receive=0;")?;
    }
    if version >= 9 {
        tx.execute_batch(
            "UPDATE connect_settings SET internet_enabled=0;
             UPDATE connect_peers SET internet_allowed=0;",
        )?;
    }
    if version >= 10 {
        tx.execute_batch(
            "UPDATE connect_peers SET remote_view=0,remote_control=0,remote_audio=0,
             remote_unattended_since=NULL,remote_unattended_until=NULL;",
        )?;
    }
    if version >= 11 {
        tx.execute_batch("UPDATE connect_peers SET storage_view=0;")?;
    }
    if version >= 12 {
        tx.execute_batch("UPDATE connect_peers SET workspace=0;")?;
    }
    if version >= 13 {
        tx.execute_batch("UPDATE connect_peers SET games_view=0;")?;
    }
    if version >= 14 {
        tx.execute_batch(
            "UPDATE connect_peers SET remote_password=NULL,remote_password_failures=0,
             remote_password_blocked_until=NULL;",
        )?;
    }
    tx.commit()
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

/// Identidade que o Connect já usa neste computador.
pub(super) fn installation(db: &Connection) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT installation FROM connect_settings WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn set_installation(db: &Connection, installation: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET installation=?1 WHERE singleton=1",
        [installation],
    )
    .map(|_| ())
}

/// Registra a identidade atual da Memória. A primeira vista já conta como reconhecida.
pub(super) fn note_memory(db: &Connection, id: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET memory_now=?1,memory_seen=coalesce(memory_seen,?1) WHERE singleton=1",
        [id],
    )
    .map(|_| ())
}

pub(super) fn memory_recreated(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT memory_now IS NOT memory_seen FROM connect_settings WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn acknowledge_memory(db: &Connection) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET memory_seen=memory_now WHERE singleton=1",
        [],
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
        previous: row.get(6)?,
        internet: Internet {
            allowed: row.get(7)?,
            id: row.get(8)?,
            server: row.get(9)?,
        },
    })
}

const PEER: &str = "SELECT fingerprint,installation,name,address,last_seen,private_endpoint,previous,internet_allowed,internet_id,internet_server FROM connect_peers";

pub(super) fn peers(db: &Connection) -> rusqlite::Result<Vec<Peer>> {
    let mut stmt = db.prepare_cached(&format!("{PEER} ORDER BY name,fingerprint LIMIT 32"))?;
    let rows = stmt.query_map([], peer)?;
    rows.collect()
}

pub(super) fn find(db: &Connection, fingerprint: &str) -> rusqlite::Result<Option<Peer>> {
    db.query_row(&format!("{PEER} WHERE fingerprint=?1"), [fingerprint], peer)
        .optional()
}

/// A chave geral da rota pela internet e o servidor de passagem.
pub(super) fn internet(db: &Connection) -> rusqlite::Result<(bool, Option<String>)> {
    db.query_row(
        "SELECT internet_enabled,internet_server FROM connect_settings WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

pub(super) fn set_internet(
    db: &Connection,
    enabled: bool,
    server: Option<&str>,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET internet_enabled=?1,internet_server=?2 WHERE singleton=1",
        params![enabled, server],
    )
    .map(|_| ())
}

pub(super) fn allow_internet(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET internet_allowed=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Guarda o que o par informou. `None` quando ele não aceita mais a internet com este computador.
pub(super) fn note_internet(
    db: &Connection,
    fingerprint: &str,
    address: Option<(&str, &str)>,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_peers SET internet_id=?2,internet_server=?3 WHERE fingerprint=?1",
        params![
            fingerprint,
            address.map(|(id, _)| id),
            address.map(|(_, server)| server)
        ],
    )
    .map(|_| ())
}

pub(super) fn clipboard(
    db: &Connection,
    fingerprint: &str,
) -> rusqlite::Result<Option<ClipboardPermission>> {
    db.query_row(
        "SELECT clipboard_send,clipboard_receive FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| {
            Ok(ClipboardPermission {
                send: row.get(0)?,
                receive: row.get(1)?,
            })
        },
    )
    .optional()
}

pub(super) fn set_clipboard(
    db: &Connection,
    fingerprint: &str,
    permission: ClipboardPermission,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET clipboard_send=?2,clipboard_receive=?3 WHERE fingerprint=?1",
        params![fingerprint, permission.send, permission.receive],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Falso também para quem não está pareado.
pub(super) fn storage_view(db: &Connection, fingerprint: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT storage_view FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| row.get(0),
    )
    .optional()
    .map(Option::unwrap_or_default)
}

pub(super) fn set_storage_view(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET storage_view=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Falso também para quem não está pareado.
pub(super) fn games_view(db: &Connection, fingerprint: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT games_view FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| row.get(0),
    )
    .optional()
    .map(Option::unwrap_or_default)
}

pub(super) fn set_games_view(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET games_view=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Falso também para quem não está pareado.
pub(super) fn workspace(db: &Connection, fingerprint: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT workspace FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| row.get(0),
    )
    .optional()
    .map(Option::unwrap_or_default)
}

pub(super) fn set_workspace(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET workspace=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// O que um par pode fazer com a tela daqui, agora. O prazo sem aceite é conferido aqui.
pub(super) fn remote_standing(
    db: &Connection,
    fingerprint: &str,
    now: i64,
) -> rusqlite::Result<Option<Standing>> {
    db.query_row(
        "SELECT remote_view,remote_control,remote_audio,remote_unattended_since,remote_unattended_until,
         remote_password IS NOT NULL
         FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| {
            let (since, until): (Option<i64>, Option<i64>) = (row.get(3)?, row.get(4)?);
            let (view, sealed): (bool, bool) = (row.get(0)?, row.get(5)?);
            Ok(Standing {
                permission: Permission {
                    view,
                    control: row.get(1)?,
                    audio: row.get(2)?,
                },
                // Um relógio atrasado não estende o prazo.
                unattended: since.filter(|since| {
                    view && sealed && *since <= now && until.is_none_or(|until| now < until)
                }),
            })
        },
    )
    .optional()
}

/// A entrada com senha de um par.
pub(super) struct Entry {
    pub(super) until: Option<i64>,
    pub(super) sealed: Option<Vec<u8>>,
    /// Erros seguidos desde a última senha certa.
    pub(super) failures: u32,
    pub(super) blocked_until: Option<i64>,
}

pub(super) fn remote_entry(db: &Connection, fingerprint: &str) -> rusqlite::Result<Entry> {
    db.query_row(
        "SELECT remote_unattended_until,remote_password,remote_password_failures,
         remote_password_blocked_until FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| {
            Ok(Entry {
                until: row.get(0)?,
                sealed: row.get(1)?,
                failures: row.get(2)?,
                blocked_until: row.get(3)?,
            })
        },
    )
}

pub(super) fn password_tried(
    db: &Connection,
    fingerprint: &str,
    failures: u32,
    blocked_until: Option<i64>,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET remote_password_failures=?2,remote_password_blocked_until=?3
         WHERE fingerprint=?1",
        params![fingerprint, failures, blocked_until],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Esquece os erros. Falso quando a senha foi trocada ou desligada durante a conferência.
pub(super) fn password_right(
    db: &Connection,
    fingerprint: &str,
    since: i64,
) -> rusqlite::Result<bool> {
    db.execute(
        "UPDATE connect_peers SET remote_password_failures=0,remote_password_blocked_until=NULL
         WHERE fingerprint=?1 AND remote_unattended_since=?2",
        params![fingerprint, since],
    )
    .map(|changed| changed == 1)
}

/// Sem ver, não há controle, som nem entrada com senha.
pub(super) fn set_remote(
    db: &Connection,
    fingerprint: &str,
    permission: Permission,
) -> rusqlite::Result<()> {
    let view = permission.view;
    if db.execute(
        "UPDATE connect_peers SET remote_view=?2,remote_control=?3,remote_audio=?4,
         remote_unattended_since=CASE WHEN ?2 THEN remote_unattended_since END,
         remote_unattended_until=CASE WHEN ?2 THEN remote_unattended_until END,
         remote_password=CASE WHEN ?2 THEN remote_password END
         WHERE fingerprint=?1",
        params![
            fingerprint,
            view,
            view && permission.control,
            view && permission.audio
        ],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

/// Desde quando, até quando e com qual senha. `None` volta a exigir o aceite e apaga a senha.
/// Ligar só vale para quem já pode ver.
pub(super) fn set_unattended(
    db: &Connection,
    fingerprint: &str,
    choice: Option<(i64, Option<i64>, &[u8])>,
) -> rusqlite::Result<()> {
    let (since, until, sealed) = choice.map_or((None, None, None), |(since, until, sealed)| {
        (Some(since), until, Some(sealed))
    });
    if db.execute(
        "UPDATE connect_peers SET remote_unattended_since=?2,remote_unattended_until=?3,
         remote_password=?4,remote_password_failures=0,remote_password_blocked_until=NULL
         WHERE fingerprint=?1 AND (?2 IS NULL OR remote_view=1)",
        params![fingerprint, since, until, sealed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteRecord {
    id: String,
    fingerprint: String,
    pub(super) name: String,
    pub(super) control: bool,
    audio: bool,
    pub(super) unattended: bool,
    started_at_utc_ms: i64,
    ended_at_utc_ms: Option<i64>,
    pub(super) ending: Option<String>,
}

pub(super) fn remote_started(
    db: &Connection,
    session: &str,
    guest: &Guest,
    used: Permission,
    unattended: bool,
    now: i64,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO remote_sessions(id,fingerprint,name,control,audio,unattended,started_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            session,
            guest.fingerprint,
            guest.name,
            used.control,
            used.audio,
            unattended,
            now
        ],
    )?;
    db.execute(
        "DELETE FROM remote_sessions WHERE id NOT IN
         (SELECT id FROM remote_sessions ORDER BY started_at DESC,rowid DESC LIMIT ?1)",
        [SESSIONS],
    )
    .map(|_| ())
}

pub(super) fn remote_ended(
    db: &Connection,
    session: &str,
    end: End,
    now: i64,
) -> rusqlite::Result<()> {
    let ending = serde_json::to_value(end)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned));
    db.execute(
        "UPDATE remote_sessions SET ended_at=?2,ending=?3 WHERE id=?1",
        params![session, now, ending],
    )
    .map(|_| ())
}

/// Junta sessões registradas pelo serviço do sistema. Verdadeiro quando algo mudou.
pub(super) fn remote_import(db: &Connection, records: &[RemoteRecord]) -> rusqlite::Result<bool> {
    let mut changed = 0;
    for record in records {
        changed += db.execute(
            "INSERT INTO remote_sessions(id,fingerprint,name,control,audio,unattended,started_at,ended_at,ending)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET ended_at=excluded.ended_at,ending=excluded.ending
             WHERE remote_sessions.ended_at IS NULL AND excluded.ended_at IS NOT NULL",
            params![
                record.id,
                record.fingerprint,
                record.name,
                record.control,
                record.audio,
                record.unattended,
                record.started_at_utc_ms,
                record.ended_at_utc_ms,
                record.ending
            ],
        )?;
    }
    Ok(changed > 0)
}

pub(super) fn set_here(db: &Connection, here: &Here) -> rusqlite::Result<()> {
    set_enabled(db, true, &here.name)?;
    set_internet(db, here.server.is_some(), here.server.as_deref())?;
    set_private_listener(db, here.private_listener.as_deref())
}

pub(super) fn set_routes(
    db: &Connection,
    fingerprint: &str,
    route: &Route,
) -> rusqlite::Result<()> {
    set_private_endpoint(db, fingerprint, route.private_endpoint.as_deref())?;
    allow_internet(db, fingerprint, route.internet.is_some())?;
    let internet = route.internet.as_ref();
    note_internet(
        db,
        fingerprint,
        internet.map(|(id, server)| (id.as_str(), server.as_str())),
    )
}

/// Guarda um par no banco do serviço do sistema, com a senha e as permissões que ele já tem.
/// Uma instalação diferente recomeça a lista: só o SYNC de uma conta usa o serviço.
pub(super) fn enroll(db: &mut Connection, value: &Enrollment) -> rusqlite::Result<()> {
    if installation(db)?.as_ref() != Some(&value.installation) {
        db.execute("DELETE FROM connect_peers", [])?;
        db.execute("DELETE FROM remote_sessions", [])?;
        set_installation(db, &value.installation)?;
    }
    let key = &value.peer.fingerprint;
    revoke(db, key)?;
    remember(
        db,
        &Peer {
            fingerprint: key.clone(),
            installation: value.peer_installation.clone(),
            name: value.peer_name.clone(),
            address: value.peer.route.address.clone(),
            last_seen: None,
            private_endpoint: None,
            previous: None,
            internet: Internet::default(),
        },
    )?;
    set_routes(db, key, &value.peer.route)?;
    set_remote(db, key, value.peer.permission)?;
    set_unattended(
        db,
        key,
        Some((value.peer.since, value.until, &value.sealed)),
    )?;
    set_here(db, &value.here)
}

pub(super) fn remote_sessions(db: &Connection) -> rusqlite::Result<Vec<RemoteRecord>> {
    db.prepare(
        "SELECT id,fingerprint,name,control,audio,unattended,started_at,ended_at,ending
         FROM remote_sessions ORDER BY started_at DESC,rowid DESC",
    )?
    .query_map([], |row| {
        Ok(RemoteRecord {
            id: row.get(0)?,
            fingerprint: row.get(1)?,
            name: row.get(2)?,
            control: row.get(3)?,
            audio: row.get(4)?,
            unattended: row.get(5)?,
            started_at_utc_ms: row.get(6)?,
            ended_at_utc_ms: row.get(7)?,
            ending: row.get(8)?,
        })
    })?
    .collect()
}

pub(super) fn assistant_allowed(
    db: &Connection,
    fingerprint: &str,
) -> rusqlite::Result<Option<bool>> {
    db.query_row(
        "SELECT assistant_allowed FROM connect_peers WHERE fingerprint=?1",
        [fingerprint],
        |row| row.get(0),
    )
    .optional()
}

pub(super) fn allow_assistant(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    if db.execute(
        "UPDATE connect_peers SET assistant_allowed=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )? != 1
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

pub(super) fn note_assistant_grant(
    db: &Connection,
    fingerprint: &str,
    allowed: bool,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_peers SET assistant_granted=?2 WHERE fingerprint=?1",
        params![fingerprint, allowed],
    )
    .map(|_| ())
}

pub(super) fn assistant_owners(
    db: &Connection,
) -> rusqlite::Result<std::collections::HashSet<String>> {
    db.prepare_cached("SELECT fingerprint FROM connect_peers WHERE assistant_granted=1")?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub(super) fn private_listener(db: &Connection) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT private_listener FROM connect_settings WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

/// Porta da rede local usada da última vez. Mantê-la evita que os pares precisem redescobrir
/// este computador, e deixa valer uma regra de firewall já criada.
pub(super) fn lan_port(db: &Connection) -> rusqlite::Result<Option<u16>> {
    db.query_row(
        "SELECT lan_port FROM connect_settings WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn set_lan_port(db: &Connection, port: u16) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_settings SET lan_port=?1 WHERE singleton=1",
        [port],
    )
    .map(|_| ())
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
    let previous: Option<String> = tx
        .query_row(
            "DELETE FROM connect_peers WHERE installation=?1 AND fingerprint<>?2 RETURNING fingerprint",
            params![value.installation, value.fingerprint],
            |row| row.get(0),
        )
        .optional()?;
    if find(&tx, &value.fingerprint)?.is_none()
        && tx.query_row("SELECT count(*) FROM connect_peers", [], |row| {
            row.get::<_, usize>(0)
        })? >= LIMIT
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(
        "INSERT INTO connect_peers(fingerprint,installation,name,address,last_seen,previous) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(fingerprint) DO UPDATE SET name=excluded.name,address=excluded.address,last_seen=excluded.last_seen",
        params![value.fingerprint, value.installation, value.name, value.address, value.last_seen, previous],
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
        assert_eq!(COPIES.list(directory.path())[0].schema_version, 1);
        let version: i32 = migrated
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        assert_eq!(lan_port(&migrated).unwrap(), None);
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

    #[test]
    fn a_restored_copy_keeps_pairing_but_shares_nothing_until_chosen_again() {
        use super::super::{bridge, shared};
        let directory = tempfile::tempdir().unwrap();
        let mut db = open(directory.path()).unwrap();
        let (peer, relay) = ("a".repeat(64), "b".repeat(64));
        for key in [&peer, &relay] {
            db.execute(
                "INSERT INTO connect_peers(fingerprint,installation,name,address) VALUES (?1,?2,'Peer','')",
                params![key, uuid::Uuid::new_v4().to_string()],
            )
            .unwrap();
        }
        let grant = shared::Grant {
            categories: [shared::Category::Device].into_iter().collect(),
            ..Default::default()
        };
        shared::save_grant(&mut db, &peer, &grant).unwrap();
        let (_, epoch) = shared::read_grant(&db, &peer).unwrap();
        bridge::set_enabled(&db, true).unwrap();
        set_internet(&db, true, Some("https://casa.example")).unwrap();
        allow_internet(&db, &peer, true).unwrap();
        note_internet(&db, &peer, Some(("id", "https://casa.example"))).unwrap();
        let everything = Permission {
            view: true,
            control: true,
            audio: true,
        };
        set_remote(&db, &peer, everything).unwrap();
        set_storage_view(&db, &peer, true).unwrap();
        set_workspace(&db, &peer, true).unwrap();
        set_games_view(&db, &peer, true).unwrap();
        set_unattended(&db, &peer, Some((1, None, b"resumo"))).unwrap();
        password_tried(&db, &peer, 5, Some(9)).unwrap();
        let standing = remote_standing(&db, &peer, 2).unwrap().unwrap();
        assert_eq!(standing.unattended, Some(1));
        COPIES
            .before_migration(&db, directory.path(), SCHEMA_VERSION)
            .unwrap();
        db.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(db);
        assert!(open(directory.path()).is_err());

        let copy = COPIES.list(directory.path()).remove(0);
        COPIES
            .restore(directory.path(), &copy.id, without_permissions)
            .unwrap();
        let mut db = open(directory.path()).unwrap();
        assert_eq!(peers(&db).unwrap().len(), 2);
        let (restored, advanced) = shared::read_grant(&db, &peer).unwrap();
        assert_eq!(restored, shared::Grant::default());
        assert!(advanced > epoch + 1000);
        let enabled: bool = db
            .query_row("SELECT enabled FROM connect_bridge", [], |row| row.get(0))
            .unwrap();
        assert!(!enabled);
        assert!(!internet(&db).unwrap().0);
        assert!(!storage_view(&db, &peer).unwrap());
        assert!(!workspace(&db, &peer).unwrap());
        assert!(!games_view(&db, &peer).unwrap());
        assert_eq!(
            remote_standing(&db, &peer, 2).unwrap(),
            Some(Standing::default())
        );
        let entry = remote_entry(&db, &peer).unwrap();
        assert!(entry.sealed.is_none() && entry.failures == 0 && entry.blocked_until.is_none());
        assert!(peers(&db)
            .unwrap()
            .iter()
            .all(|peer| !peer.internet.allowed));
        // O outro computador pode ter avançado depois da cópia: o ponto dele continua aceito.
        let ahead = shared::Cursor {
            epoch: epoch + 40,
            sequence: 7,
        };
        assert!(shared::journal(&mut db, &peer, Some(Vec::new()), ahead).is_ok());
    }

    #[test]
    fn entering_without_a_password_ends_with_the_update() {
        let directory = tempfile::tempdir().unwrap();
        let db = open(directory.path()).unwrap();
        let peer = "a".repeat(64);
        db.execute_batch(
            "ALTER TABLE connect_peers DROP COLUMN remote_password;
             ALTER TABLE connect_peers DROP COLUMN remote_password_failures;
             ALTER TABLE connect_peers DROP COLUMN remote_password_blocked_until;
             PRAGMA user_version=13;",
        )
        .unwrap();
        db.execute(
            "INSERT INTO connect_peers(fingerprint,installation,name,address,remote_view,
             remote_control,remote_unattended_since) VALUES (?1,?2,'Peer','',1,1,1)",
            params![peer, uuid::Uuid::new_v4().to_string()],
        )
        .unwrap();
        drop(db);
        let db = open(directory.path()).unwrap();
        let standing = remote_standing(&db, &peer, 2).unwrap().unwrap();
        assert!(standing.permission.view && standing.permission.control);
        assert_eq!(standing.unattended, None);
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
