//! Histórico opcional, só neste computador. A lista nunca leva o conteúdo para a tela: cada item
//! é lido quando a pessoa pede.

use std::{io, path::Path, sync::Mutex};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;

use super::content::{Content, Kind};
use crate::core::{backup::Source, database, diagnostics};

const SOURCE: Source = Source {
    name: "clipboard",
    file: "clipboard.sqlite3",
    application_id: 0x5359_4342,
    supported: 1,
};
const HOUR_MS: i64 = 3_600_000;
const KEEP_ITEMS: i64 = 200;
const KEEP_BYTES: i64 = 64 * 1024 * 1024;
const MAX_PINNED: i64 = 50;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub(super) id: String,
    pub(super) kind: Kind,
    pub(super) size: i64,
    pub(super) origin: Option<String>,
    pub(super) at_utc_ms: i64,
    pub(super) pinned: bool,
}

pub(super) struct History(Option<(Mutex<Connection>, std::path::PathBuf)>);

fn unavailable() -> io::Error {
    io::Error::other("clipboard history is unavailable")
}

impl History {
    pub(super) fn open(directory: Option<&Path>) -> Self {
        Self(directory.and_then(|path| {
            let db = database::open(path, &SOURCE, &[include_str!("schema.sql")]).ok()?;
            // Uma cópia guardaria o que foi copiado por mais tempo do que a pessoa escolheu.
            let _ = SOURCE.purge(path);
            Some((Mutex::new(db), path.to_owned()))
        }))
    }

    pub(super) fn available(&self) -> bool {
        self.0.is_some()
    }

    fn with<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let (db, _) = self.0.as_ref().ok_or_else(unavailable)?;
        let db = db.lock().map_err(|_| unavailable())?;
        work(&db).map_err(io::Error::other)
    }

    /// Guarda um item. O mesmo conteúdo volta ao topo em vez de se repetir.
    pub(super) fn add(
        &self,
        content: &Content,
        origin: Option<&str>,
        now: i64,
        keep_hours: u16,
    ) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "INSERT INTO item(id,digest,kind,body,origin,at_utc_ms) VALUES (?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(digest) DO UPDATE SET at_utc_ms=excluded.at_utc_ms,origin=excluded.origin",
                params![
                    Uuid::new_v4().to_string(),
                    content.digest(),
                    content.kind().key(),
                    content.bytes(),
                    origin,
                    now
                ],
            )?;
            // Os mais antigos saem primeiro, por quantidade ou por espaço. Os fixados ficam.
            db.execute(
                "DELETE FROM item WHERE id IN (SELECT id FROM (
                   SELECT id,row_number() OVER recent AS position,sum(length(body)) OVER recent AS bytes
                   FROM item WHERE pinned=0 WINDOW recent AS (ORDER BY at_utc_ms DESC,id)
                 ) WHERE position>?1 OR bytes>?2)",
                [KEEP_ITEMS, KEEP_BYTES],
            )
        })?;
        self.expire(now, keep_hours)
    }

    pub(super) fn expire(&self, now: i64, keep_hours: u16) -> io::Result<()> {
        self.with(|db| {
            // Copiado com o relógio adiantado: o prazo passa a contar de agora.
            db.execute("UPDATE item SET at_utc_ms=?1 WHERE at_utc_ms>?1", [now])?;
            db.execute(
                "DELETE FROM item WHERE pinned=0 AND at_utc_ms<=?1",
                [now - i64::from(keep_hours) * HOUR_MS],
            )
        })
        .map(|_| ())
    }

    pub(super) fn list(&self, search: &str) -> io::Result<Vec<Entry>> {
        let search = search.trim().to_lowercase();
        self.with(|db| {
            db.prepare_cached(
                "SELECT id,kind,length(body),origin,at_utc_ms,pinned,
                 CASE WHEN ?1 AND kind<>'image' THEN body END
                 FROM item ORDER BY pinned DESC,at_utc_ms DESC,id",
            )?
            .query_map([!search.is_empty()], |row| {
                let body: Option<Vec<u8>> = row.get(6)?;
                let matches = search.is_empty()
                    || body.is_some_and(|body| {
                        String::from_utf8_lossy(&body)
                            .to_lowercase()
                            .contains(&search)
                    });
                Ok(matches.then_some(Entry {
                    id: row.get(0)?,
                    kind: Kind::from_key(&row.get::<_, String>(1)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    size: row.get(2)?,
                    origin: row.get(3)?,
                    at_utc_ms: row.get(4)?,
                    pinned: row.get(5)?,
                }))
            })?
            .filter_map(Result::transpose)
            .collect()
        })
    }

    pub(super) fn read(&self, id: &str) -> io::Result<Option<Content>> {
        let found = self.with(|db| {
            db.query_row("SELECT kind,body FROM item WHERE id=?1", [id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .optional()
        })?;
        Ok(found.and_then(|(kind, body)| Content::checked(Kind::from_key(&kind)?, body).ok()))
    }

    /// `false` quando o item sumiu ou já há fixados demais.
    pub(super) fn pin(&self, id: &str, pinned: bool) -> io::Result<bool> {
        self.with(|db| {
            db.execute(
                "UPDATE item SET pinned=?2 WHERE id=?1
                 AND (?2=0 OR (SELECT count(*) FROM item WHERE pinned=1 AND id<>?1)<?3)",
                params![id, pinned, MAX_PINNED],
            )
        })
        .map(|changed| changed == 1)
    }

    pub(super) fn forget(&self, id: &str) -> io::Result<()> {
        self.with(|db| db.execute("DELETE FROM item WHERE id=?1", [id]))
            .map(|_| ())
    }

    /// Um computador que deixou de ser pareado não deixa cópias, a não ser as que a pessoa fixou.
    pub(super) fn forget_origin(&self, origin: &str) -> io::Result<()> {
        self.with(|db| {
            db.execute("DELETE FROM item WHERE origin=?1 AND pinned=0", [origin])?;
            db.execute("UPDATE item SET origin=NULL WHERE origin=?1", [origin])
        })
        .map(|_| ())
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        self.with(|db| db.execute_batch("DELETE FROM item; VACUUM;"))?;
        let (_, directory) = self.0.as_ref().ok_or_else(unavailable)?;
        SOURCE.purge(directory)
    }

    pub(super) fn measure(&self) -> Option<diagnostics::Database> {
        let (_, directory) = self.0.as_ref()?;
        self.with(|db| {
            diagnostics::measure(
                db,
                SOURCE.name,
                SOURCE.bytes(directory),
                &[("items", "SELECT count(*) FROM item")],
            )
        })
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Content {
        Content::text(value).ok().unwrap()
    }

    #[test]
    fn items_are_found_pinned_erased_and_expire() {
        let directory = tempfile::tempdir().unwrap();
        let history = History::open(Some(directory.path()));
        history.add(&text("Relatório ÁGUA"), None, 1, 24).unwrap();
        history
            .add(&text("https://exemplo.com"), Some("peer"), 2, 24)
            .unwrap();
        history.add(&text("Relatório ÁGUA"), None, 3, 24).unwrap();
        let all = history.list("").unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].at_utc_ms, all[1].kind), (3, Kind::Link));
        let found = history.list("água").unwrap();
        assert_eq!(found.len(), 1);
        let id = &found[0].id;
        assert_eq!(
            history.read(id).unwrap().unwrap().as_text(),
            Some("Relatório ÁGUA")
        );

        assert!(history.pin(id, true).unwrap());
        history.expire(25 * HOUR_MS, 24).unwrap();
        assert_eq!(history.list("").unwrap().len(), 1);
        history.forget(id).unwrap();
        assert!(history.list("").unwrap().is_empty());
        assert!(history.read(id).unwrap().is_none());
        assert!(!history.pin(id, true).unwrap());

        // Copiado com o relógio um ano adiantado: some no prazo contado da correção.
        history
            .add(&text("do futuro"), None, 9_000 * HOUR_MS, 24)
            .unwrap();
        history.expire(HOUR_MS, 24).unwrap();
        assert_eq!(history.list("").unwrap()[0].at_utc_ms, HOUR_MS);
        history.expire(25 * HOUR_MS, 24).unwrap();
        assert!(history.list("").unwrap().is_empty());
    }

    #[test]
    fn the_history_is_limited_and_an_unpaired_computer_leaves_only_what_was_pinned() {
        let directory = tempfile::tempdir().unwrap();
        let history = History::open(Some(directory.path()));
        for index in 0..KEEP_ITEMS + 5 {
            let origin = (index % 2 == 0).then_some("peer");
            history
                .add(&text(&format!("item {index}")), origin, index, 24)
                .unwrap();
        }
        let all = history.list("").unwrap();
        assert_eq!(all.len() as i64, KEEP_ITEMS);
        assert_eq!(all.last().unwrap().at_utc_ms, 5);
        let kept = all.iter().find(|item| item.origin.is_some()).unwrap();
        history.pin(&kept.id, true).unwrap();
        history.forget_origin("peer").unwrap();
        let left = history.list("").unwrap();
        assert!(left.iter().all(|item| item.origin.is_none()));
        assert_eq!(left[0].id, kept.id);
        history.clear().unwrap();
        assert!(history.list("").unwrap().is_empty());
    }
}
