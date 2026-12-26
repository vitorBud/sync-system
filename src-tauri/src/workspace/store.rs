//! O banco dos workspaces. O que muda na pasta e o que o banco sabe dela andam juntos, com um
//! diário para o intervalo entre os dois.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::Path,
};

use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;

use super::{
    merge::{Known, Version},
    rules::Skip,
    wire::{Link, Offer, PAGE},
};
use crate::{
    core::{backup::Source, database},
    storage::place::Root,
};

pub(super) const SOURCE: Source = Source {
    name: "workspace",
    file: "workspace.sqlite3",
    application_id: 0x5359_574b,
    supported: 1,
};
const HISTORY: i64 = 500;
/// Nomes mostrados no aviso do que ficou de fora. A contagem é sempre completa.
const SHOWN: usize = 200;

pub(super) type Sql<T> = rusqlite::Result<T>;

pub(super) fn open(directory: &Path) -> io::Result<Connection> {
    database::open(directory, &SOURCE, &[include_str!("schema.sql")])
}

fn json<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> Sql<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|problem| {
        rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(problem))
    })
}

fn text(value: &impl Serialize) -> Sql<String> {
    serde_json::to_string(value)
        .map_err(|problem| rusqlite::Error::ToSqlConversionFailure(Box::new(problem)))
}

#[derive(Clone, Debug)]
pub(super) struct Space {
    pub(super) name: String,
    pub(super) root: Root,
    pub(super) replica: String,
    pub(super) written: u64,
    pub(super) reads: u64,
    pub(super) read_at: Option<i64>,
    pub(super) branch: Option<String>,
    pub(super) editor: bool,
    pub(super) note: Option<String>,
    pub(super) paused: bool,
    pub(super) largest: u64,
    pub(super) missing: u32,
    pub(super) skipped: BTreeMap<Skip, u32>,
}

const SPACE: &str = "SELECT id,name,path,volume,replica,written,reads,read_at,branch,editor,note,
    paused,largest,missing,skipped FROM spaces";

fn space(row: &Row<'_>) -> Sql<Space> {
    Ok(Space {
        root: Root {
            id: row.get(0)?,
            path: row.get::<_, String>(2)?.into(),
            volume: row.get(3)?,
        },
        name: row.get(1)?,
        replica: row.get(4)?,
        written: row.get(5)?,
        reads: row.get(6)?,
        read_at: row.get(7)?,
        branch: row.get(8)?,
        editor: row.get(9)?,
        note: row.get(10)?,
        paused: row.get(11)?,
        largest: row.get(12)?,
        missing: row.get(13)?,
        skipped: json(row, 14)?,
    })
}

pub(super) fn spaces(db: &Connection) -> Sql<Vec<Space>> {
    db.prepare_cached(&format!("{SPACE} ORDER BY added_at,id"))?
        .query_map([], space)?
        .collect()
}

pub(super) fn find(db: &Connection, id: &str) -> Sql<Option<Space>> {
    db.prepare_cached(&format!("{SPACE} WHERE id=?1"))?
        .query_row([id], space)
        .optional()
}

pub(super) fn add(
    db: &Connection,
    name: &str,
    root: &Root,
    key: &str,
    largest: u64,
    now: i64,
) -> Sql<()> {
    db.execute(
        "INSERT INTO spaces(id,name,path,path_key,volume,replica,largest,added_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            root.id,
            name,
            root.path.to_string_lossy(),
            key,
            root.volume,
            Uuid::new_v4().simple().to_string(),
            largest,
            now
        ],
    )?;
    Ok(())
}

pub(super) fn remove(db: &Connection, id: &str) -> Sql<bool> {
    Ok(db.execute("DELETE FROM spaces WHERE id=?1", [id])? == 1)
}

pub(super) fn save(db: &Connection, space: &Space) -> Sql<()> {
    db.execute(
        "UPDATE spaces SET name=?2,editor=?3,note=?4,paused=?5,largest=?6 WHERE id=?1",
        params![
            space.root.id,
            space.name,
            space.editor,
            space.note,
            space.paused,
            space.largest
        ],
    )?;
    Ok(())
}

/// O fim de uma leitura da pasta.
pub(super) fn read(
    db: &Connection,
    id: &str,
    branch: Option<&str>,
    missing: u32,
    skipped: &BTreeMap<String, Skip>,
    now: i64,
) -> Sql<()> {
    let mut counts = BTreeMap::<Skip, u32>::new();
    for reason in skipped.values() {
        *counts.entry(*reason).or_default() += 1;
    }
    db.execute(
        "UPDATE spaces SET reads=reads+1,read_at=?2,branch=?3,missing=?4,skipped=?5 WHERE id=?1",
        params![id, now, branch, missing, text(&counts)?],
    )?;
    db.execute("DELETE FROM skipped WHERE space=?1", [id])?;
    let mut add =
        db.prepare_cached("INSERT OR IGNORE INTO skipped(space,path,reason) VALUES(?1,?2,?3)")?;
    // Os que a pessoa pode resolver aparecem primeiro.
    let mut shown: Vec<_> = skipped.iter().collect();
    shown.sort_by_key(|(_, reason)| {
        !matches!(
            reason,
            Skip::Suspect | Skip::Clash | Skip::Name | Skip::TooLarge | Skip::Unreadable
        )
    });
    for (path, reason) in shown.into_iter().take(SHOWN) {
        add.execute(params![id, path, text(reason)?])?;
    }
    Ok(())
}

pub(super) fn skipped(db: &Connection, id: &str) -> Sql<Vec<(String, Skip)>> {
    db.prepare_cached("SELECT path,reason FROM skipped WHERE space=?1 ORDER BY path")?
        .query_map([id], |row| Ok((row.get(0)?, json(row, 1)?)))?
        .collect()
}

/// O próximo número de versão deste computador.
pub(super) fn write_number(db: &Connection, id: &str) -> Sql<u64> {
    db.query_row(
        "UPDATE spaces SET written=written+1 WHERE id=?1 RETURNING written",
        [id],
        |row| row.get(0),
    )
}

// Arquivos.

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    pub(super) known: Known,
    pub(super) stamp: Option<String>,
}

fn known(row: &Row<'_>, at: usize) -> Sql<Known> {
    Ok(Known {
        path: row.get(at)?,
        hash: row.get(at + 1)?,
        size: row.get(at + 2)?,
        version: json::<Version>(row, at + 3)?,
    })
}

pub(super) fn files(db: &Connection, space: &str) -> Sql<HashMap<String, Entry>> {
    db.prepare_cached("SELECT key,path,hash,size,version,stamp FROM files WHERE space=?1")?
        .query_map([space], |row| {
            Ok((
                row.get(0)?,
                Entry {
                    known: known(row, 1)?,
                    stamp: row.get(5)?,
                },
            ))
        })?
        .collect()
}

pub(super) fn file(db: &Connection, space: &str, key: &str) -> Sql<Option<Entry>> {
    db.prepare_cached("SELECT path,hash,size,version,stamp FROM files WHERE space=?1 AND key=?2")?
        .query_row([space, key], |row| {
            Ok(Entry {
                known: known(row, 0)?,
                stamp: row.get(4)?,
            })
        })
        .optional()
}

/// Uma página de arquivos em ordem, e a chave de onde continuar.
pub(super) fn page(
    db: &Connection,
    space: &str,
    after: Option<&str>,
) -> Sql<(Vec<Known>, Option<String>)> {
    let mut query = db.prepare_cached(
        "SELECT key,path,hash,size,version FROM files WHERE space=?1 AND key>?2 ORDER BY key",
    )?;
    let mut rows = query.query(params![space, after.unwrap_or("")])?;
    let (mut files, mut size, mut last) = (Vec::new(), 0, None);
    while let Some(row) = rows.next()? {
        if size > PAGE {
            return Ok((files, last));
        }
        let item = known(row, 1)?;
        // O nome em JSON pode crescer, e a versão tem tamanho variável.
        size += item.path.len() * 2 + 160 + row.get::<_, String>(4)?.len();
        last = Some(row.get(0)?);
        files.push(item);
    }
    Ok((files, None))
}

pub(super) fn put(
    db: &Connection,
    space: &str,
    key: &str,
    known: &Known,
    stamp: Option<&str>,
) -> Sql<()> {
    db.prepare_cached(
        "INSERT INTO files(space,key,path,hash,size,version,stamp) VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(space,key) DO UPDATE SET path=excluded.path,hash=excluded.hash,
         size=excluded.size,version=excluded.version,stamp=excluded.stamp",
    )?
    .execute(params![
        space,
        key,
        known.path,
        known.hash,
        known.size,
        text(&known.version)?,
        stamp
    ])?;
    Ok(())
}

pub(super) fn drop_file(db: &Connection, space: &str, key: &str) -> Sql<()> {
    db.prepare_cached("DELETE FROM files WHERE space=?1 AND key=?2")?
        .execute([space, key])?;
    Ok(())
}

pub(super) fn totals(db: &Connection, space: &str) -> Sql<(u32, u64)> {
    db.query_row(
        "SELECT count(*),coalesce(sum(size),0) FROM files WHERE space=?1 AND hash IS NOT NULL",
        [space],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

// Com quem dividir.

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shared {
    pub(super) peer: String,
    pub(super) sends: bool,
    pub(super) receives: bool,
    pub(super) started: bool,
    pub(super) accepted: Option<String>,
    /// O último resultado, em JSON.
    pub(super) state: Option<String>,
    pub(super) at: Option<i64>,
}

fn shared(row: &Row<'_>) -> Sql<Shared> {
    Ok(Shared {
        peer: row.get(0)?,
        sends: row.get(1)?,
        receives: row.get(2)?,
        started: row.get(3)?,
        accepted: row.get(4)?,
        state: row.get(5)?,
        at: row.get(6)?,
    })
}

const SHARED: &str = "SELECT peer,sends,receives,started,accepted,state,at FROM links";

pub(super) fn links(db: &Connection, space: &str) -> Sql<Vec<Shared>> {
    db.prepare_cached(&format!("{SHARED} WHERE space=?1 ORDER BY peer"))?
        .query_map([space], shared)?
        .collect()
}

pub(super) fn link(db: &Connection, space: &str, peer: &str) -> Sql<Option<Shared>> {
    db.prepare_cached(&format!("{SHARED} WHERE space=?1 AND peer=?2"))?
        .query_row([space, peer], shared)
        .optional()
}

/// Muda o sentido da troca. Voltar a receber pede a prévia de novo.
pub(super) fn set_link(
    db: &Connection,
    space: &str,
    peer: &str,
    sends: bool,
    receives: bool,
) -> Sql<()> {
    db.execute(
        "INSERT INTO links(space,peer,sends,receives) VALUES(?1,?2,?3,?4)
         ON CONFLICT(space,peer) DO UPDATE SET sends=excluded.sends,receives=excluded.receives,
         started=started AND receives AND excluded.receives,accepted=NULL,
         state=CASE WHEN receives=excluded.receives THEN state END",
        params![space, peer, sends, receives],
    )?;
    Ok(())
}

pub(super) fn unlink(db: &Connection, space: &str, peer: &str) -> Sql<bool> {
    Ok(db.execute(
        "DELETE FROM links WHERE space=?1 AND peer=?2",
        [space, peer],
    )? == 1)
}

/// Um par que não está mais pareado não deixa permissão nem contexto para trás.
pub(super) fn forget_peer(db: &Connection, peer: &str) -> Sql<usize> {
    let links = db.execute("DELETE FROM links WHERE peer=?1", [peer])?;
    Ok(links + db.execute("DELETE FROM offers WHERE peer=?1", [peer])?)
}

pub(super) fn known_peers(db: &Connection) -> Sql<Vec<String>> {
    db.prepare_cached("SELECT peer FROM links UNION SELECT peer FROM offers")?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub(super) fn start(db: &Connection, space: &str, peer: &str) -> Sql<bool> {
    Ok(db.execute(
        "UPDATE links SET started=1 WHERE space=?1 AND peer=?2 AND receives=1",
        [space, peer],
    )? == 1)
}

pub(super) fn accept(db: &Connection, space: &str, peer: &str, set: Option<&str>) -> Sql<()> {
    db.execute(
        "UPDATE links SET accepted=?3 WHERE space=?1 AND peer=?2",
        params![space, peer, set],
    )?;
    Ok(())
}

pub(super) fn set_state(
    db: &Connection,
    space: &str,
    peer: &str,
    state: &impl Serialize,
    now: i64,
) -> Sql<()> {
    db.execute(
        "UPDATE links SET state=?3,at=?4 WHERE space=?1 AND peer=?2",
        params![space, peer, text(state)?, now],
    )?;
    Ok(())
}

// Escolhas da pessoa.

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Choice {
    Excluded,
    Allowed,
}

impl Choice {
    fn name(self) -> &'static str {
        match self {
            Self::Excluded => "excluded",
            Self::Allowed => "allowed",
        }
    }
}

pub(super) fn choices(db: &Connection, space: &str, kind: Choice) -> Sql<Vec<(String, String)>> {
    db.prepare_cached("SELECT key,path FROM choices WHERE space=?1 AND kind=?2 ORDER BY key")?
        .query_map([space, kind.name()], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub(super) fn choose(
    db: &Connection,
    space: &str,
    kind: Choice,
    (key, path): (&str, &str),
    on: bool,
) -> Sql<()> {
    if on {
        db.execute(
            "INSERT OR REPLACE INTO choices(space,key,path,kind) VALUES(?1,?2,?3,?4)",
            params![space, key, path, kind.name()],
        )?;
    } else {
        db.execute(
            "DELETE FROM choices WHERE space=?1 AND kind=?2 AND key=?3",
            params![space, kind.name(), key],
        )?;
    }
    Ok(())
}

// Conflitos.

#[derive(Clone, Debug)]
pub(super) struct Clash {
    pub(super) id: String,
    pub(super) space: String,
    pub(super) key: String,
    pub(super) peer: String,
    pub(super) theirs: Known,
    pub(super) at: i64,
}

fn clash(row: &Row<'_>) -> Sql<Clash> {
    Ok(Clash {
        id: row.get(0)?,
        space: row.get(1)?,
        key: row.get(2)?,
        peer: row.get(3)?,
        theirs: known(row, 4)?,
        at: row.get(8)?,
    })
}

const CLASH: &str = "SELECT id,space,key,peer,path,hash,size,version,at FROM conflicts";

pub(super) fn conflicts(db: &Connection, space: &str) -> Sql<Vec<Clash>> {
    db.prepare_cached(&format!("{CLASH} WHERE space=?1 ORDER BY key,peer"))?
        .query_map([space], clash)?
        .collect()
}

pub(super) fn conflict(db: &Connection, id: &str) -> Sql<Option<Clash>> {
    db.prepare_cached(&format!("{CLASH} WHERE id=?1"))?
        .query_row([id], clash)
        .optional()
}

pub(super) fn add_conflict(db: &Connection, item: &Clash) -> Sql<()> {
    db.execute(
        "INSERT INTO conflicts(id,space,key,peer,path,hash,size,version,at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            item.id,
            item.space,
            item.key,
            item.peer,
            item.theirs.path,
            item.theirs.hash,
            item.theirs.size,
            text(&item.theirs.version)?,
            item.at
        ],
    )?;
    Ok(())
}

pub(super) fn drop_conflict(db: &Connection, id: &str) -> Sql<()> {
    db.execute("DELETE FROM conflicts WHERE id=?1", [id])?;
    Ok(())
}

// Área recuperável.

#[derive(Clone, Debug)]
pub(super) struct Kept {
    pub(super) id: String,
    pub(super) space: String,
    pub(super) path: String,
    pub(super) size: u64,
    pub(super) reason: String,
    pub(super) peer: Option<String>,
    pub(super) at: i64,
}

fn one_kept(row: &Row<'_>) -> Sql<Kept> {
    Ok(Kept {
        id: row.get(0)?,
        space: row.get(1)?,
        path: row.get(2)?,
        size: row.get(3)?,
        reason: row.get(4)?,
        peer: row.get(5)?,
        at: row.get(6)?,
    })
}

const KEPT: &str = "SELECT id,space,path,size,reason,peer,at FROM kept";

pub(super) fn kept(db: &Connection, space: &str, limit: u32) -> Sql<Vec<Kept>> {
    db.prepare_cached(&format!(
        "{KEPT} WHERE space=?1 ORDER BY at DESC,id LIMIT ?2"
    ))?
    .query_map(params![space, limit], one_kept)?
    .collect()
}

pub(super) fn kept_totals(db: &Connection, space: &str) -> Sql<(u32, u64)> {
    db.query_row(
        "SELECT count(*),coalesce(sum(size),0) FROM kept WHERE space=?1",
        [space],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

pub(super) fn find_kept(db: &Connection, id: &str) -> Sql<Option<Kept>> {
    db.prepare_cached(&format!("{KEPT} WHERE id=?1"))?
        .query_row([id], one_kept)
        .optional()
}

pub(super) fn old_kept(db: &Connection, space: &str, before: i64) -> Sql<Vec<Kept>> {
    db.prepare_cached(&format!("{KEPT} WHERE space=?1 AND at<?2 LIMIT 500"))?
        .query_map(params![space, before], one_kept)?
        .collect()
}

pub(super) fn add_kept(db: &Connection, item: &Kept) -> Sql<()> {
    db.execute(
        "INSERT INTO kept(id,space,path,size,reason,peer,at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            item.id,
            item.space,
            item.path,
            item.size,
            item.reason,
            item.peer,
            item.at
        ],
    )?;
    Ok(())
}

pub(super) fn drop_kept(db: &Connection, id: &str) -> Sql<()> {
    db.execute("DELETE FROM kept WHERE id=?1", [id])?;
    Ok(())
}

// Diário.

/// Uma troca que começou: o que o arquivo passa a ser, de onde vem e para onde vai o antigo.
#[derive(Clone, Debug)]
pub(super) struct Swap {
    pub(super) key: String,
    pub(super) file: Known,
    pub(super) partial: Option<String>,
    pub(super) kept: Option<(String, String, u64)>,
    pub(super) peer: Option<String>,
}

pub(super) fn begin(db: &Connection, space: &str, swap: &Swap) -> Sql<()> {
    let (id, path, size) = match &swap.kept {
        Some((id, path, size)) => (Some(id), Some(path), Some(size)),
        None => (None, None, None),
    };
    db.execute(
        "INSERT INTO journal(space,key,file,partial,kept,kept_path,kept_size,peer)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            space,
            swap.key,
            text(&swap.file)?,
            swap.partial,
            id,
            path,
            size,
            swap.peer
        ],
    )?;
    Ok(())
}

pub(super) fn unfinished(db: &Connection, space: &str) -> Sql<Vec<Swap>> {
    db.prepare_cached(
        "SELECT key,file,partial,kept,kept_path,kept_size,peer FROM journal WHERE space=?1",
    )?
    .query_map([space], |row| {
        let kept: Option<String> = row.get(3)?;
        Ok(Swap {
            key: row.get(0)?,
            file: json(row, 1)?,
            partial: row.get(2)?,
            kept: match kept {
                Some(id) => Some((id, row.get(4)?, row.get(5)?)),
                None => None,
            },
            peer: row.get(6)?,
        })
    })?
    .collect()
}

pub(super) fn end(db: &Connection, space: &str, key: &str) -> Sql<()> {
    db.execute(
        "DELETE FROM journal WHERE space=?1 AND key=?2",
        [space, key],
    )?;
    Ok(())
}

// Histórico.

pub(super) struct Event {
    pub(super) at: i64,
    pub(super) peer: Option<String>,
    pub(super) kind: String,
    pub(super) path: Option<String>,
}

pub(super) fn note(
    db: &Connection,
    space: &str,
    peer: Option<&str>,
    kind: &str,
    path: Option<&str>,
    now: i64,
) -> Sql<()> {
    db.prepare_cached("INSERT INTO history(space,at,peer,kind,path) VALUES(?1,?2,?3,?4,?5)")?
        .execute(params![space, now, peer, kind, path])?;
    // Só de vez em quando, para não apagar uma linha a cada arquivo.
    if db.last_insert_rowid() % 50 == 0 {
        db.execute(
            "DELETE FROM history WHERE space=?1 AND id NOT IN
             (SELECT id FROM history WHERE space=?1 ORDER BY id DESC LIMIT ?2)",
            params![space, HISTORY],
        )?;
    }
    Ok(())
}

pub(super) fn history(db: &Connection, space: &str, limit: u32) -> Sql<Vec<Event>> {
    db.prepare_cached(
        "SELECT at,peer,kind,path FROM history WHERE space=?1 ORDER BY id DESC LIMIT ?2",
    )?
    .query_map(params![space, limit], |row| {
        Ok(Event {
            at: row.get(0)?,
            peer: row.get(1)?,
            kind: row.get(2)?,
            path: row.get(3)?,
        })
    })?
    .collect()
}

// O que reabrir.

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shelved {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) label: String,
    /// O caminho de um aplicativo não vai para a tela.
    pub(super) value: String,
}

pub(super) fn shelf(db: &Connection, space: &str) -> Sql<Vec<Shelved>> {
    db.prepare_cached("SELECT id,kind,label,value FROM shelf WHERE space=?1 ORDER BY kind,label")?
        .query_map([space], |row| {
            Ok(Shelved {
                id: row.get(0)?,
                kind: row.get(1)?,
                label: row.get(2)?,
                value: row.get(3)?,
            })
        })?
        .collect()
}

pub(super) fn shelve(
    db: &Connection,
    space: &str,
    kind: &str,
    label: &str,
    value: &str,
) -> Sql<()> {
    db.execute(
        "INSERT INTO shelf(id,space,kind,label,value) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(space,kind,value) DO UPDATE SET label=excluded.label",
        params![Uuid::new_v4().to_string(), space, kind, label, value],
    )?;
    Ok(())
}

pub(super) fn unshelve(db: &Connection, space: &str, id: &str) -> Sql<bool> {
    Ok(db.execute("DELETE FROM shelf WHERE space=?1 AND id=?2", [space, id])? == 1)
}

pub(super) fn page_links(db: &Connection, space: &str) -> Sql<Vec<Link>> {
    Ok(shelf(db, space)?
        .into_iter()
        .filter(|item| item.kind == "link")
        .map(|item| Link {
            label: item.label,
            url: item.value,
        })
        .collect())
}

// Contexto recebido.

pub(super) fn set_offers(db: &mut Connection, peer: &str, offers: &[Offer], now: i64) -> Sql<bool> {
    let before: Vec<Offer> = offers_of(db, peer)?;
    let tx = db.transaction()?;
    tx.execute("DELETE FROM offers WHERE peer=?1", [peer])?;
    for offer in offers {
        tx.execute(
            "INSERT OR REPLACE INTO offers(peer,space,offer,at) VALUES(?1,?2,?3,?4)",
            params![peer, offer.id, text(offer)?, now],
        )?;
    }
    tx.commit()?;
    let mut after = offers.to_vec();
    after.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(before != after)
}

fn offers_of(db: &Connection, peer: &str) -> Sql<Vec<Offer>> {
    db.prepare_cached("SELECT offer FROM offers WHERE peer=?1 ORDER BY space")?
        .query_map([peer], |row| json(row, 0))?
        .collect()
}

pub(super) fn offers(db: &Connection) -> Sql<Vec<(String, Offer, i64)>> {
    db.prepare_cached("SELECT peer,offer,at FROM offers ORDER BY at DESC,space")?
        .query_map([], |row| Ok((row.get(0)?, json(row, 1)?, row.get(2)?)))?
        .collect()
}
