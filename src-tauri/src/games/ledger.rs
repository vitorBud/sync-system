//! O banco de jogos: tempo medido, coleções, o que a Steam informou e as listas recebidas.

use std::{collections::HashMap, io, path::Path};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{
    wire::{Library, Shared},
    GameSource,
};
use crate::core::{backup::Source, database};

pub(super) const SOURCE: Source = Source {
    name: "games",
    file: "games.sqlite3",
    application_id: 0x5359_474d,
    supported: 1,
};
/// Sessões guardadas. As mais antigas saem primeiro.
const PLAYS: i64 = 20_000;
pub(super) const COLLECTIONS: usize = 100;

pub(super) type Sql<T> = rusqlite::Result<T>;

pub(super) fn open(directory: &Path) -> io::Result<Connection> {
    database::open(directory, &SOURCE, &[include_str!("schema.sql")])
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Preferences {
    pub(super) measuring_since: Option<i64>,
    pub(super) steam_account: Option<String>,
    pub(super) steam_read_at: Option<i64>,
}

pub(super) fn preferences(db: &Connection) -> Sql<Preferences> {
    db.query_row(
        "SELECT measuring_since,steam_account,steam_read_at FROM preferences",
        [],
        |row| {
            Ok(Preferences {
                measuring_since: row.get(0)?,
                steam_account: row.get(1)?,
                steam_read_at: row.get(2)?,
            })
        },
    )
}

pub(super) fn set_measuring(db: &Connection, since: Option<i64>) -> Sql<()> {
    db.execute("UPDATE preferences SET measuring_since=?1", [since])
        .map(drop)
}

/// Abre uma sessão medida.
pub(super) fn begin(db: &Connection, title: &str, game: &str, now: i64) -> Sql<i64> {
    db.execute(
        "INSERT INTO plays(title,game,started_at,ended_at,seconds) VALUES(?1,?2,?3,?3,0)",
        params![title, game, now],
    )?;
    let id = db.last_insert_rowid();
    db.execute(
        "DELETE FROM plays WHERE id<=(SELECT id FROM plays ORDER BY id DESC LIMIT 1 OFFSET ?1)",
        [PLAYS],
    )?;
    Ok(id)
}

/// Soma o que foi observado agora. Uma queda perde no máximo um intervalo. Falso quando a
/// pessoa apagou o registro no meio da sessão.
pub(super) fn extend(db: &Connection, play: i64, seconds: u64, now: i64) -> Sql<bool> {
    db.execute(
        "UPDATE plays SET seconds=seconds+?2,ended_at=max(ended_at,?3) WHERE id=?1",
        params![play, seconds, now],
    )
    .map(|changed| changed == 1)
}

/// Sessões vistas uma única vez não têm duração conhecida.
pub(super) fn drop_empty(db: &Connection) -> Sql<()> {
    db.execute("DELETE FROM plays WHERE seconds=0", [])
        .map(drop)
}

pub(super) fn clear_plays(db: &Connection) -> Sql<()> {
    db.execute("DELETE FROM plays", []).map(drop)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Measured {
    pub(super) seconds: u64,
    pub(super) sessions: u32,
    pub(super) last_at_utc_ms: i64,
}

pub(super) fn measured(db: &Connection) -> Sql<HashMap<String, Measured>> {
    db.prepare_cached(
        "SELECT title,sum(seconds),count(*),max(ended_at) FROM plays WHERE seconds>0 GROUP BY title",
    )?
    .query_map([], |row| {
        Ok((
            row.get(0)?,
            Measured {
                seconds: row.get(1)?,
                sessions: row.get(2)?,
                last_at_utc_ms: row.get(3)?,
            },
        ))
    })?
    .collect()
}

/// Segundos medidos em sessões que terminaram depois de `since`.
pub(super) fn measured_since(db: &Connection, since: i64) -> Sql<u64> {
    db.query_row(
        "SELECT coalesce(sum(seconds),0) FROM plays WHERE ended_at>=?1",
        [since],
        |row| row.get(0),
    )
}

pub(super) fn launched(db: &Connection, title: &str, now: i64) -> Sql<()> {
    db.execute(
        "INSERT INTO launches(title,at) VALUES(?1,?2)
         ON CONFLICT(title) DO UPDATE SET at=excluded.at",
        params![title, now],
    )
    .map(drop)
}

pub(super) fn launches(db: &Connection) -> Sql<HashMap<String, i64>> {
    db.prepare_cached("SELECT title,at FROM launches")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub(super) fn apart(db: &Connection) -> Sql<std::collections::HashSet<String>> {
    db.prepare_cached("SELECT game FROM apart")?
        .query_map([], |row| row.get(0))?
        .collect()
}

/// Separa uma cópia, ou a junta de novo. O tempo medido dela a acompanha.
pub(super) fn set_apart(db: &mut Connection, game: &str, title: &str, apart: bool) -> Sql<()> {
    let tx = db.transaction()?;
    if apart {
        tx.execute("INSERT OR IGNORE INTO apart(game) VALUES(?1)", [game])?;
    } else {
        tx.execute("DELETE FROM apart WHERE game=?1", [game])?;
        // O que era só dela passa ao jogo de que ela volta a fazer parte.
        tx.execute(
            "INSERT OR IGNORE INTO collection_titles(collection,title)
             SELECT collection,?2 FROM collection_titles WHERE title=?1",
            params![game, title],
        )?;
        tx.execute("DELETE FROM collection_titles WHERE title=?1", [game])?;
        tx.execute("DELETE FROM launches WHERE title=?1", [game])?;
    }
    tx.execute(
        "UPDATE plays SET title=?2 WHERE game=?1",
        params![game, title],
    )?;
    tx.commit()
}

pub(super) fn set_size(db: &Connection, game: &str, bytes: u64, now: i64) -> Sql<()> {
    db.execute(
        "INSERT INTO sizes(game,bytes,at) VALUES(?1,?2,?3)
         ON CONFLICT(game) DO UPDATE SET bytes=excluded.bytes,at=excluded.at",
        params![game, bytes, now],
    )
    .map(drop)
}

/// Bytes e a hora da medida.
pub(super) fn sizes(db: &Connection) -> Sql<HashMap<String, (u64, i64)>> {
    db.prepare_cached("SELECT game,bytes,at FROM sizes")?
        .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Collection {
    pub(super) id: String,
    pub(super) name: String,
}

pub(super) fn collections(db: &Connection) -> Sql<Vec<Collection>> {
    db.prepare_cached("SELECT id,name FROM collections ORDER BY folded")?
        .query_map([], |row| {
            Ok(Collection {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect()
}

pub(super) fn save_collection(db: &Connection, id: &str, name: &str, folded: &str) -> Sql<()> {
    db.execute(
        "INSERT INTO collections(id,name,folded) VALUES(?1,?2,?3)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name,folded=excluded.folded",
        params![id, name, folded],
    )
    .map(drop)
}

pub(super) fn remove_collection(db: &Connection, id: &str) -> Sql<()> {
    db.execute("DELETE FROM collections WHERE id=?1", [id])
        .map(drop)
}

pub(super) fn collect(db: &Connection, collection: &str, title: &str, on: bool) -> Sql<bool> {
    let known = db
        .query_row(
            "SELECT 1 FROM collections WHERE id=?1",
            [collection],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if known {
        db.execute(
            if on {
                "INSERT OR IGNORE INTO collection_titles(collection,title) VALUES(?1,?2)"
            } else {
                "DELETE FROM collection_titles WHERE collection=?1 AND title=?2"
            },
            [collection, title],
        )?;
    }
    Ok(known)
}

/// As coleções de cada jogo.
pub(super) fn collected(db: &Connection) -> Sql<HashMap<String, Vec<String>>> {
    let mut all: HashMap<_, Vec<_>> = HashMap::new();
    let mut statement = db.prepare_cached("SELECT title,collection FROM collection_titles")?;
    for row in statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
        let (title, collection): (String, String) = row?;
        all.entry(title).or_default().push(collection);
    }
    Ok(all)
}

/// O que a Steam informou sobre um jogo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SteamGame {
    pub(super) minutes: u64,
    pub(super) last_played_utc_ms: Option<i64>,
    pub(super) achieved: Option<u32>,
    /// Zero quando o jogo não tem conquistas. `None` quando ainda não foi consultado.
    pub(super) achievements: Option<u32>,
    #[serde(skip)]
    pub(super) achievements_at: Option<i64>,
}

pub(super) fn steam_games(db: &Connection) -> Sql<HashMap<u32, SteamGame>> {
    db.prepare_cached(
        "SELECT app,minutes,last_played_at,achieved,achievements,achievements_at FROM steam_games",
    )?
    .query_map([], |row| {
        Ok((
            row.get(0)?,
            SteamGame {
                minutes: row.get(1)?,
                last_played_utc_ms: row.get(2)?,
                achieved: row.get(3)?,
                achievements: row.get(4)?,
                achievements_at: row.get(5)?,
            },
        ))
    })?
    .collect()
}

/// Troca a lista de horas. As conquistas já consultadas ficam, se o jogo continua nela.
pub(super) fn save_steam(
    db: &mut Connection,
    account: &str,
    games: &[(u32, u64, Option<i64>)],
    now: i64,
) -> Sql<()> {
    let tx = db.transaction()?;
    let known: Option<String> =
        tx.query_row("SELECT steam_account FROM preferences", [], |row| {
            row.get(0)
        })?;
    if known.as_deref() != Some(account) {
        tx.execute("DELETE FROM steam_games", [])?;
    }
    tx.execute_batch("CREATE TEMP TABLE current_apps(app INTEGER PRIMARY KEY)")?;
    for (app, minutes, last_played) in games {
        tx.prepare_cached(
            "INSERT INTO steam_games(app,minutes,last_played_at) VALUES(?1,?2,?3)
             ON CONFLICT(app) DO UPDATE SET minutes=excluded.minutes,last_played_at=excluded.last_played_at",
        )?
        .execute(params![app, minutes, last_played])?;
        tx.prepare_cached("INSERT OR IGNORE INTO current_apps VALUES(?1)")?
            .execute([app])?;
    }
    tx.execute_batch(
        "DELETE FROM steam_games WHERE app NOT IN (SELECT app FROM current_apps);
         DROP TABLE current_apps;",
    )?;
    tx.execute(
        "UPDATE preferences SET steam_account=?1,steam_read_at=?2",
        params![account, now],
    )?;
    tx.commit()
}

pub(super) fn save_achievements(
    db: &Connection,
    app: u32,
    achieved: u32,
    total: u32,
    now: i64,
) -> Sql<()> {
    db.execute(
        "UPDATE steam_games SET achieved=?2,achievements=?3,achievements_at=?4 WHERE app=?1",
        params![app, achieved, total, now],
    )
    .map(drop)
}

/// Apaga tudo o que veio da Steam.
pub(super) fn forget_steam(db: &mut Connection) -> Sql<()> {
    let tx = db.transaction()?;
    tx.execute_batch(
        "DELETE FROM steam_games;
         UPDATE preferences SET steam_account=NULL,steam_read_at=NULL;",
    )?;
    tx.commit()
}

#[derive(Clone, Debug)]
pub(super) struct PeerLibrary {
    pub(super) peer: String,
    pub(super) at_utc_ms: i64,
    pub(super) partial: bool,
    pub(super) games: Vec<Shared>,
}

fn code(source: GameSource) -> Sql<String> {
    match serde_json::to_value(source) {
        Ok(serde_json::Value::String(code)) => Ok(code),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

pub(super) fn save_peer(db: &mut Connection, peer: &str, library: &Library, now: i64) -> Sql<()> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM peer_libraries WHERE peer=?1", [peer])?;
    tx.execute(
        "INSERT INTO peer_libraries(peer,at,partial) VALUES(?1,?2,?3)",
        params![peer, now, library.partial],
    )?;
    for game in &library.games {
        tx.prepare_cached(
            "INSERT INTO peer_games(peer,name,source,size_bytes,steam_app) VALUES(?1,?2,?3,?4,?5)",
        )?
        .execute(params![
            peer,
            game.name,
            code(game.source)?,
            game.size_bytes,
            game.steam_app
        ])?;
    }
    tx.commit()
}

pub(super) fn forget_peer(db: &Connection, peer: &str) -> Sql<bool> {
    db.execute("DELETE FROM peer_libraries WHERE peer=?1", [peer])
        .map(|removed| removed > 0)
}

pub(super) fn peers(db: &Connection) -> Sql<Vec<PeerLibrary>> {
    let mut all: Vec<_> = db
        .prepare_cached("SELECT peer,at,partial FROM peer_libraries ORDER BY peer")?
        .query_map([], |row| {
            Ok(PeerLibrary {
                peer: row.get(0)?,
                at_utc_ms: row.get(1)?,
                partial: row.get(2)?,
                games: Vec::new(),
            })
        })?
        .collect::<Sql<_>>()?;
    for library in &mut all {
        library.games = db
            .prepare_cached(
                "SELECT name,source,size_bytes,steam_app FROM peer_games WHERE peer=?1 ORDER BY rowid",
            )?
            .query_map([&library.peer], |row| {
                Ok(Shared {
                    name: row.get(0)?,
                    source: serde_json::from_value(row.get::<_, String>(1)?.into())
                        .unwrap_or(GameSource::Other),
                    size_bytes: row.get(2)?,
                    steam_app: row.get(3)?,
                })
            })?
            .collect::<Sql<_>>()?;
    }
    Ok(all)
}
