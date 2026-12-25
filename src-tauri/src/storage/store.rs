//! O banco da análise: pastas autorizadas, o último resultado e os totais ao longo do tempo.

use std::{collections::BTreeMap, io, path::Path};

use rusqlite::{params, Connection, OptionalExtension, Row};

use super::{
    found::{group, Group, Item, Reason, Sizes, Spot, Summary},
    place::Root,
};
use crate::{
    core::{backup::Source, database},
    memory::collectors::filesystem::{path_key, under},
};

pub(super) const SOURCE: Source = Source {
    name: "storage",
    file: "storage.sqlite3",
    application_id: 0x5359_5354,
    supported: 1,
};
/// Análises guardadas no histórico de cada pasta.
const GROWTH: i64 = 400;
pub(super) const PAGE: u32 = 60;

pub(super) fn open(directory: &Path) -> io::Result<Connection> {
    database::open(directory, &SOURCE, &[include_str!("schema.sql")])
}

type Sql<T> = rusqlite::Result<T>;

fn json<T: serde::de::DeserializeOwned>(row: &Row<'_>, index: usize) -> Sql<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|problem| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(problem),
        )
    })
}

fn text(value: &impl serde::Serialize) -> Sql<String> {
    serde_json::to_string(value)
        .map_err(|problem| rusqlite::Error::ToSqlConversionFailure(Box::new(problem)))
}

pub(super) fn roots(db: &Connection) -> Sql<Vec<Root>> {
    db.prepare_cached("SELECT id,path,volume FROM folders ORDER BY added_at,id")?
        .query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                path: row.get::<_, String>(1)?.into(),
                volume: row.get(2)?,
            })
        })?
        .collect()
}

/// Inclui uma pasta. Falso quando ela já está dentro de outra. As que ficam dentro dela saem da
/// lista, para nada ser contado duas vezes.
pub(super) fn add(db: &mut Connection, root: &Root, now: i64) -> Sql<bool> {
    let tx = db.transaction()?;
    let key = path_key(&root.path);
    for known in roots(&tx)? {
        let other = path_key(&known.path);
        if under(&key, &other) {
            return Ok(false);
        }
        if under(&other, &key) {
            forget_folder(&tx, &known.id)?;
        }
    }
    tx.execute(
        "INSERT INTO folders(id,path,path_key,volume,added_at) VALUES(?1,?2,?3,?4,?5)",
        params![root.id, root.path.to_string_lossy(), key, root.volume, now],
    )?;
    tx.commit()?;
    Ok(true)
}

/// Um item sem outra cópia na lista perde essa evidência. Se era a única, sai da lista.
fn lonely(db: &Connection) -> Sql<()> {
    let alone: Vec<Item> = db
        .prepare(&format!(
            "{ITEM} WHERE twin IN
             (SELECT twin FROM items WHERE twin IS NOT NULL GROUP BY twin HAVING count(*) < 2)"
        ))?
        .query_map([], item)?
        .collect::<Sql<_>>()?;
    for mut item in alone {
        item.reasons
            .retain(|reason| !matches!(reason, Reason::Twin { .. }));
        let left = item
            .reasons
            .iter()
            .any(|reason| !matches!(reason, Reason::Synced | Reason::SharedBlocks));
        if left {
            db.execute(
                "UPDATE items SET twin=NULL,grp=?2,reasons=?3 WHERE id=?1",
                params![item.id, code(group(&item.reasons)), text(&item.reasons)?],
            )?;
        } else {
            db.execute("DELETE FROM items WHERE id=?1", [item.id])?;
        }
    }
    Ok(())
}

fn forget_folder(db: &Connection, id: &str) -> Sql<bool> {
    let removed = db.execute("DELETE FROM folders WHERE id=?1", [id])? == 1;
    lonely(db)?;
    Ok(removed)
}

pub(super) fn remove(db: &mut Connection, id: &str) -> Sql<bool> {
    let tx = db.transaction()?;
    let removed = forget_folder(&tx, id)?;
    tx.commit()?;
    Ok(removed)
}

/// Apaga resultados e histórico. As pastas continuam autorizadas.
pub(super) fn forget(db: &mut Connection) -> Sql<()> {
    let tx = db.transaction()?;
    tx.execute_batch("DELETE FROM items; DELETE FROM results; DELETE FROM growth;")?;
    tx.commit()
}

fn code(group: Group) -> &'static str {
    match group {
        Group::Candidate => "candidate",
        Group::Review => "review",
        Group::Keep => "keep",
    }
}

/// Troca o resultado anterior pelo novo, de uma vez. Uma pasta que não pôde ser lida agora, como a
/// de um disco desconectado, mantém o resultado que tinha.
pub(super) fn save(
    db: &mut Connection,
    results: &[(String, Summary, Vec<Spot>)],
    items: Vec<Item>,
    now: i64,
) -> Sql<()> {
    let tx = db.transaction()?;
    let twins: i64 = tx.query_row("SELECT COALESCE(max(twin),-1)+1 FROM items", [], |row| {
        row.get(0)
    })?;
    let mut known = Vec::new();
    for (folder, summary, map) in results {
        // A pessoa pode ter retirado a pasta durante a análise.
        let here: Option<i64> = tx
            .query_row("SELECT 1 FROM folders WHERE id=?1", [folder], |row| {
                row.get(0)
            })
            .optional()?;
        if here.is_none() {
            continue;
        }
        known.push(folder.as_str());
        tx.execute("DELETE FROM items WHERE folder=?1", [folder])?;
        tx.execute(
            "INSERT INTO results(folder,at,summary,map) VALUES(?1,?2,?3,?4)
             ON CONFLICT(folder) DO UPDATE SET at=excluded.at,summary=excluded.summary,map=excluded.map",
            params![folder, now, text(summary)?, text(map)?],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO growth(folder,at,bytes,sizes) VALUES(?1,?2,?3,?4)",
            params![folder, now, summary.total() as i64, text(&summary.sizes)?],
        )?;
        tx.execute(
            "DELETE FROM growth WHERE folder=?1 AND at NOT IN
             (SELECT at FROM growth WHERE folder=?1 ORDER BY at DESC LIMIT ?2)",
            params![folder, GROWTH],
        )?;
    }
    {
        let mut insert = tx.prepare(
            "INSERT INTO items(folder,relative,grp,reasons,used,frees,modified_at,mark,twin)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        )?;
        for item in items
            .iter()
            .filter(|item| known.contains(&item.root.as_str()))
        {
            insert.execute(params![
                item.root,
                item.relative,
                code(group(&item.reasons)),
                text(&item.reasons)?,
                item.used as i64,
                item.frees as i64,
                item.modified_at_utc_ms,
                text(&item.mark)?,
                item.twin.map(|twin| twins + twin),
            ])?;
        }
    }
    lonely(&tx)?;
    tx.commit()
}

const ITEM: &str = "SELECT id,folder,relative,reasons,used,frees,modified_at,mark,twin FROM items";

fn item(row: &Row<'_>) -> Sql<Item> {
    Ok(Item {
        id: row.get(0)?,
        root: row.get(1)?,
        relative: row.get(2)?,
        reasons: json(row, 3)?,
        used: row.get::<_, i64>(4)? as u64,
        frees: row.get::<_, i64>(5)? as u64,
        modified_at_utc_ms: row.get(6)?,
        mark: json(row, 7)?,
        twin: row.get(8)?,
    })
}

/// Cópias iguais ficam juntas, na posição da maior delas.
pub(super) fn page(db: &Connection, group: Group, offset: u32) -> Sql<Vec<Item>> {
    db.prepare_cached(&format!(
        "{ITEM} i WHERE grp=?1 ORDER BY
         CASE WHEN twin IS NULL THEN used ELSE (SELECT max(used) FROM items t WHERE t.twin=i.twin) END DESC,
         COALESCE(twin,-id),used DESC,id LIMIT ?2 OFFSET ?3"
    ))?
    .query_map(params![code(group), PAGE, offset], item)?
    .collect()
}

pub(super) fn find(db: &Connection, id: i64) -> Sql<Option<Item>> {
    db.prepare_cached(&format!("{ITEM} WHERE id=?1"))?
        .query_row([id], item)
        .optional()
}

pub(super) fn copies(db: &Connection, twin: i64) -> Sql<Vec<Item>> {
    db.prepare_cached(&format!("{ITEM} WHERE twin=?1 ORDER BY id"))?
        .query_map([twin], item)?
        .collect()
}

pub(super) fn drop_item(db: &mut Connection, id: i64) -> Sql<()> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM items WHERE id=?1", [id])?;
    lonely(&tx)?;
    tx.commit()
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Tally {
    pub(crate) items: u32,
    pub(crate) used: u64,
    /// Sem contar a cópia que precisa ficar.
    pub(crate) frees: u64,
}

pub(super) fn tallies(db: &Connection) -> Sql<BTreeMap<Group, Tally>> {
    [Group::Candidate, Group::Review, Group::Keep]
        .into_iter()
        .map(|group| {
            let tally = db.query_row(
                "SELECT count(*),COALESCE(sum(used),0),COALESCE(sum(frees),0)-(
                   SELECT COALESCE(sum(top),0) FROM (
                     SELECT max(frees) top FROM items WHERE twin IS NOT NULL
                     GROUP BY twin HAVING min(grp)=?1 AND max(grp)=?1))
                 FROM items WHERE grp=?1",
                [code(group)],
                |row| {
                    Ok(Tally {
                        items: row.get(0)?,
                        used: row.get::<_, i64>(1)? as u64,
                        frees: row.get::<_, i64>(2)?.max(0) as u64,
                    })
                },
            )?;
            Ok((group, tally))
        })
        .collect()
}

pub(super) struct Last {
    pub(super) at_utc_ms: i64,
    pub(super) summary: Summary,
}

pub(super) fn last(db: &Connection, folder: &str) -> Sql<Option<Last>> {
    db.prepare_cached("SELECT at,summary FROM results WHERE folder=?1")?
        .query_row([folder], |row| {
            Ok(Last {
                at_utc_ms: row.get(0)?,
                summary: json(row, 1)?,
            })
        })
        .optional()
}

pub(super) fn map(db: &Connection, folder: &str) -> Sql<Option<Vec<Spot>>> {
    db.prepare_cached("SELECT map FROM results WHERE folder=?1")?
        .query_row([folder], |row| json(row, 0))
        .optional()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Point {
    pub(crate) at_utc_ms: i64,
    pub(crate) bytes: u64,
    pub(crate) sizes: Sizes,
}

/// Do mais antigo para o mais novo.
pub(super) fn growth(db: &Connection, folder: &str, limit: u32) -> Sql<Vec<Point>> {
    let mut points: Vec<_> = db
        .prepare_cached(
            "SELECT at,bytes,sizes FROM growth WHERE folder=?1 ORDER BY at DESC LIMIT ?2",
        )?
        .query_map(params![folder, limit], |row| {
            Ok(Point {
                at_utc_ms: row.get(0)?,
                bytes: row.get::<_, i64>(1)? as u64,
                sizes: json(row, 2)?,
            })
        })?
        .collect::<Sql<_>>()?;
    points.reverse();
    Ok(points)
}
