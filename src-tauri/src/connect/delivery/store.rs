//! Entregas em andamento, guardadas para continuar depois de uma queda ou reinício.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::{Item, Manifest, KEEP_MS};
use crate::connect::transfer::{self, Finished, TransferView};

/// Item do Memory que o outro computador pediu e uma pessoa autorizou aqui.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::connect) struct Shared {
    pub(in crate::connect) entity: String,
    pub(in crate::connect) revision: i64,
    pub(in crate::connect) epoch: i64,
}

#[derive(Clone, Debug)]
pub(in crate::connect) struct Delivery {
    pub(in crate::connect) id: String,
    pub(in crate::connect) fingerprint: String,
    pub(in crate::connect) offer: String,
    pub(in crate::connect) incoming: bool,
    pub(in crate::connect) peer_name: String,
    pub(in crate::connect) title: String,
    pub(in crate::connect) items: u32,
    pub(in crate::connect) size: u64,
    pub(in crate::connect) accepted: bool,
    pub(in crate::connect) next: u32,
    /// Soma dos itens já concluídos.
    pub(in crate::connect) bytes: u64,
    pub(in crate::connect) skipped: u32,
    pub(in crate::connect) closing: bool,
    pub(in crate::connect) created_at: i64,
    pub(in crate::connect) sources: Option<String>,
    pub(in crate::connect) shared: Option<Shared>,
    pub(in crate::connect) directory: Option<PathBuf>,
    pub(in crate::connect) partial: Option<String>,
    /// Nome de cada pasta de primeiro nível na origem e o nome criado aqui.
    pub(in crate::connect) roots: BTreeMap<String, String>,
    pub(in crate::connect) part: Option<(String, u64)>,
    pub(in crate::connect) saved_path: Option<String>,
}

const COLUMNS: &str =
    "id,fingerprint,offer,incoming,peer_name,title,items,size,accepted,next,bytes,skipped,
    closing,created_at,sources,shared,directory,partial,roots,part_path,part_size,saved_path";

fn read(row: &Row<'_>) -> rusqlite::Result<Delivery> {
    Ok(Delivery {
        id: row.get(0)?,
        fingerprint: row.get(1)?,
        offer: row.get(2)?,
        incoming: row.get(3)?,
        peer_name: row.get(4)?,
        title: row.get(5)?,
        items: row.get(6)?,
        size: row.get(7)?,
        accepted: row.get(8)?,
        next: row.get(9)?,
        bytes: row.get(10)?,
        skipped: row.get(11)?,
        closing: row.get(12)?,
        created_at: row.get(13)?,
        sources: row.get(14)?,
        shared: row
            .get::<_, Option<String>>(15)?
            .map(|value| serde_json::from_str(&value).map_err(|_| rusqlite::Error::InvalidQuery))
            .transpose()?,
        directory: row.get::<_, Option<String>>(16)?.map(PathBuf::from),
        partial: row.get(17)?,
        roots: serde_json::from_str(&row.get::<_, String>(18)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        part: row
            .get::<_, Option<String>>(19)?
            .zip(row.get::<_, Option<u64>>(20)?),
        saved_path: row.get(21)?,
    })
}

impl Delivery {
    pub(in crate::connect) fn view(&self, state: &str) -> TransferView {
        let mut view = TransferView::new(
            self.id.clone(),
            self.peer_name.clone(),
            self.title.clone(),
            self.size,
            self.incoming,
            self.created_at,
        );
        view.state = state.into();
        view.bytes = self.bytes;
        view.items = self.items;
        view.items_done = self.next;
        view.skipped = self.skipped;
        view.resumable = true;
        view
    }

    /// Pasta e nome do arquivo parcial, para apagá-lo quando a entrega terminar.
    pub(in crate::connect) fn leftover(&self) -> Option<(PathBuf, String)> {
        self.directory.clone().zip(self.partial.clone())
    }
}

pub(in crate::connect) fn all(db: &Connection) -> rusqlite::Result<Vec<Delivery>> {
    let mut stmt = db.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM connect_deliveries ORDER BY created_at,id"
    ))?;
    let rows = stmt.query_map([], read)?;
    rows.collect()
}

pub(in crate::connect) fn find(db: &Connection, id: &str) -> rusqlite::Result<Option<Delivery>> {
    db.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM connect_deliveries WHERE id=?1"
    ))?
    .query_row([id], read)
    .optional()
}

pub(in crate::connect) fn received(
    db: &Connection,
    fingerprint: &str,
    offer: &str,
    now: i64,
) -> rusqlite::Result<Option<Delivery>> {
    db.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM connect_deliveries
         WHERE fingerprint=?1 AND offer=?2 AND incoming=1 AND updated_at>?3"
    ))?
    .query_row(params![fingerprint, offer, now - KEEP_MS], read)
    .optional()
}

/// Resultado de uma oferta que já terminou aqui, para quem envia não ficar sem resposta.
pub(in crate::connect) fn past(
    db: &Connection,
    fingerprint: &str,
    offer: &str,
) -> rusqlite::Result<Option<(String, u32)>> {
    db.query_row(
        "SELECT result,skipped FROM connect_transfers WHERE fingerprint=?1 AND offer=?2 AND incoming=1",
        [fingerprint, offer],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

pub(in crate::connect) fn queue(
    db: &mut Connection,
    id: &str,
    peer: (&str, &str),
    manifest: &Manifest,
    sources: Option<&str>,
    shared: Option<&Shared>,
    now: i64,
) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    let shared = shared
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    tx.execute(
        "INSERT INTO connect_deliveries(id,fingerprint,offer,incoming,peer_name,title,items,size,skipped,created_at,updated_at,sources,shared)
         VALUES (?1,?2,?1,0,?3,?4,?5,?6,?7,?8,?8,?9,?10)",
        params![id, peer.0, peer.1, manifest.title, manifest.items.len(), manifest.size,
            manifest.ignored, now, sources, shared],
    )?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO connect_delivery_items(delivery,position,path,source,size,modified) VALUES (?1,?2,?3,?4,?5,?6)",
        )?;
        for (position, item) in manifest.items.iter().enumerate() {
            let source = item.source.to_str().ok_or(rusqlite::Error::InvalidQuery)?;
            insert.execute(params![
                id,
                position,
                item.path,
                source,
                item.size,
                item.modified
            ])?;
        }
    }
    tx.commit()
}

pub(in crate::connect) fn accept(
    db: &Connection,
    delivery: &Delivery,
    now: i64,
) -> rusqlite::Result<()> {
    let directory = delivery
        .directory
        .as_deref()
        .and_then(Path::to_str)
        .ok_or(rusqlite::Error::InvalidQuery)?;
    db.execute(
        "INSERT INTO connect_deliveries(id,fingerprint,offer,incoming,peer_name,title,items,size,accepted,created_at,updated_at,directory,partial)
         VALUES (?1,?2,?3,1,?4,?5,?6,?7,1,?8,?8,?9,?10)",
        params![delivery.id, delivery.fingerprint, delivery.offer, delivery.peer_name, delivery.title,
            delivery.items, delivery.size, now, directory, delivery.partial],
    )?;
    Ok(())
}

pub(in crate::connect) fn accepted(db: &Connection, id: &str, now: i64) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_deliveries SET accepted=1,updated_at=?2 WHERE id=?1",
        params![id, now],
    )
    .map(|_| ())
}

/// Itens a partir de uma posição, em porções pequenas.
pub(in crate::connect) fn items(
    db: &Connection,
    id: &str,
    from: u32,
) -> rusqlite::Result<Vec<Item>> {
    let mut stmt = db.prepare_cached(
        "SELECT path,source,size,modified FROM connect_delivery_items
         WHERE delivery=?1 AND position>=?2 ORDER BY position LIMIT 256",
    )?;
    let rows = stmt.query_map(params![id, from], |row| {
        Ok(Item {
            path: row.get(0)?,
            source: PathBuf::from(row.get::<_, String>(1)?),
            size: row.get(2)?,
            modified: row.get(3)?,
        })
    })?;
    rows.collect()
}

pub(in crate::connect) fn size_before(
    db: &Connection,
    id: &str,
    next: u32,
) -> rusqlite::Result<u64> {
    db.query_row(
        "SELECT coalesce(sum(size),0) FROM connect_delivery_items WHERE delivery=?1 AND position<?2",
        params![id, next],
        |row| row.get(0),
    )
}

/// Grava o andamento. `false` quando a entrega não existe mais, por revogação ou cancelamento.
pub(in crate::connect) fn save(
    db: &Connection,
    delivery: &Delivery,
    now: i64,
) -> rusqlite::Result<bool> {
    let roots =
        serde_json::to_string(&delivery.roots).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let (path, size) = delivery.part.clone().unzip();
    Ok(db
        .prepare_cached(
            "UPDATE connect_deliveries SET next=?2,bytes=?3,skipped=?4,roots=?5,part_path=?6,part_size=?7,
             saved_path=?8,updated_at=?9 WHERE id=?1 AND closing=0",
        )?
        .execute(params![
            delivery.id,
            delivery.next,
            delivery.bytes,
            delivery.skipped,
            roots,
            path,
            size,
            delivery.saved_path,
            now
        ])?
        == 1)
}

/// Leva a entrega para o histórico. Com `notify`, guarda só o suficiente para avisar o outro
/// computador na próxima conexão.
pub(in crate::connect) fn finish(
    db: &mut Connection,
    delivery: &Delivery,
    result: &str,
    notify: bool,
    now: i64,
) -> rusqlite::Result<bool> {
    let tx = db.transaction()?;
    let changed = if notify {
        tx.execute(
            "DELETE FROM connect_delivery_items WHERE delivery=?1",
            [&delivery.id],
        )?;
        tx.execute(
            "UPDATE connect_deliveries SET closing=1,sources=NULL,updated_at=?2 WHERE id=?1 AND closing=0",
            params![delivery.id, now],
        )?
    } else {
        tx.execute(
            "DELETE FROM connect_deliveries WHERE id=?1 AND closing=0",
            [&delivery.id],
        )?
    };
    if changed == 1 {
        let mut view = delivery.view(result);
        if matches!(result, "complete" | "partial") {
            view.bytes = view.size;
        }
        transfer::record(
            &tx,
            &Finished {
                id: &delivery.id,
                fingerprint: &delivery.fingerprint,
                view: &view,
                result,
                saved_path: delivery.saved_path.as_deref(),
                offer: Some(&delivery.offer),
                sources: delivery.sources.as_deref(),
            },
            now,
        )?;
    }
    tx.commit()?;
    Ok(changed == 1)
}

pub(in crate::connect) fn drop_notice(db: &Connection, id: &str) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM connect_deliveries WHERE id=?1 AND closing=1",
        [id],
    )
    .map(|_| ())
}

pub(in crate::connect) fn expired(db: &Connection, now: i64) -> rusqlite::Result<Vec<Delivery>> {
    let mut stmt = db.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM connect_deliveries WHERE updated_at<=?1"
    ))?;
    let rows = stmt.query_map([now - KEEP_MS], read)?;
    rows.collect()
}

/// Esquece as entregas de um par e devolve os arquivos parciais que precisam ser apagados.
pub(in crate::connect) fn forget(
    db: &Connection,
    fingerprint: &str,
) -> rusqlite::Result<Vec<(PathBuf, String)>> {
    let leftovers = all(db)?
        .into_iter()
        .filter(|delivery| delivery.fingerprint == fingerprint)
        .filter_map(|delivery| delivery.leftover())
        .collect();
    db.execute(
        "DELETE FROM connect_deliveries WHERE fingerprint=?1",
        [fingerprint],
    )?;
    Ok(leftovers)
}

/// O que uma pessoa escolheu enviar, para tentar de novo.
pub(in crate::connect) fn sources(
    db: &Connection,
    id: &str,
) -> rusqlite::Result<Option<(String, Vec<PathBuf>)>> {
    db.query_row(
        "SELECT fingerprint,sources FROM connect_transfers
         WHERE id=?1 AND incoming=0 AND sources IS NOT NULL",
        [id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )
    .optional()?
    .map(|(fingerprint, sources)| {
        serde_json::from_str(&sources)
            .map(|paths| (fingerprint, paths))
            .map_err(|_| rusqlite::Error::InvalidQuery)
    })
    .transpose()
}
