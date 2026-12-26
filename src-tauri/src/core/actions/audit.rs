//! Registro local do que foi executado. Guarda a ação, quem pediu e o resultado, sem alvo,
//! nomes, caminhos ou conteúdo.

use std::{io, path::Path, sync::Mutex};

use rusqlite::{params, Connection};
use serde::Serialize;

use super::CATALOG;
use crate::core::{backup::Source, database, diagnostics};

const SOURCE: Source = Source {
    name: "activity",
    file: "activity.sqlite3",
    application_id: 0x53594e41,
    supported: 1,
};
const KEEP_MS: i64 = 90 * 86_400_000;
const KEEP_ROWS: i64 = 2_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub(crate) id: i64,
    pub(crate) at_utc_ms: i64,
    pub(crate) title: String,
    pub(crate) origin: String,
    pub(crate) result: String,
}

pub(crate) struct Audit(Option<Mutex<Connection>>);

impl Audit {
    pub(crate) fn open(directory: Option<&Path>) -> Self {
        Self(directory.and_then(|path| {
            database::open(path, &SOURCE, &[include_str!("schema.sql")])
                .ok()
                .map(Mutex::new)
        }))
    }

    fn with<T>(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let connection = self
            .0
            .as_ref()
            .ok_or_else(|| io::Error::other("audit unavailable"))?
            .lock()
            .map_err(|_| io::Error::other("audit unavailable"))?;
        run(&connection).map_err(io::Error::other)
    }

    pub(crate) fn measure(&self) -> Option<diagnostics::Database> {
        self.with(|db| {
            let tables = [("actions", "SELECT count(*) FROM action_audit")];
            diagnostics::measure(db, "activity", 0, &tables)
        })
        .ok()
    }

    /// Registra antes de executar: um desligamento não teria outra chance de ser anotado.
    pub(crate) fn begin(&self, action: &str, origin: &str, now: i64) -> io::Result<i64> {
        self.with(|db| {
            db.execute(
                "INSERT INTO action_audit(at_utc_ms,action,origin,result) VALUES (?1,?2,?3,'started')",
                params![now, action, origin],
            )?;
            let id = db.last_insert_rowid();
            db.execute(
                "DELETE FROM action_audit WHERE at_utc_ms<?1 OR id<=?2",
                params![now - KEEP_MS, id - KEEP_ROWS],
            )?;
            Ok(id)
        })
    }

    pub(crate) fn finish(&self, id: i64, result: &str) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "UPDATE action_audit SET result=?2 WHERE id=?1",
                params![id, result],
            )
            .map(|_| ())
        })
    }

    pub(crate) fn recent(&self, limit: u16) -> io::Result<Vec<Entry>> {
        self.with(|db| {
            let mut statement = db.prepare_cached(
                "SELECT id,at_utc_ms,action,origin,result FROM action_audit
                 ORDER BY at_utc_ms DESC,id DESC LIMIT ?1",
            )?;
            let rows = statement.query_map([limit.min(200)], |row| {
                let action: String = row.get(2)?;
                let title = CATALOG
                    .iter()
                    .find(|spec| spec.id == action)
                    .map_or_else(
                        || match action.as_str() {
                            // Fora do catálogo de propósito: só a tela pode limpar.
                            "clean_storage" => "Mandar itens para a Lixeira",
                            // Fora do catálogo: só a tela busca ou envia, com confirmação.
                            "git_fetch" => "Buscar commits do servidor",
                            "git_push" => "Enviar commits ao servidor",
                            // Registros do RustDesk, usado até a 0.7.1.
                            "open_remote_access" => "Abrir acesso remoto",
                            other => other,
                        },
                        |spec| spec.title,
                    )
                    .to_owned();
                Ok(Entry {
                    id: row.get(0)?,
                    at_utc_ms: row.get(1)?,
                    title,
                    origin: row.get(3)?,
                    result: row.get(4)?,
                })
            })?;
            rows.collect()
        })
    }

    pub(crate) fn clear(&self) -> io::Result<()> {
        self.with(|db| db.execute("DELETE FROM action_audit", []).map(|_| ()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_recent_entries_with_titles_and_limits_growth() {
        let directory = tempfile::tempdir().unwrap();
        let audit = Audit::open(Some(directory.path()));
        let day = 86_400_000;
        audit.begin("launch_game", "interface", day).unwrap();
        let id = audit
            .begin("shutdown_this_computer", "automation", 100 * day)
            .unwrap();
        audit.finish(id, "requested").unwrap();
        let entries = audit.recent(10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Desligar este computador");
        assert_eq!(entries[0].result, "requested");
        for _ in 0..KEEP_ROWS + 5 {
            audit.begin("list_devices", "assistant", 100 * day).unwrap();
        }
        let count: i64 = audit
            .with(|db| db.query_row("SELECT count(*) FROM action_audit", [], |row| row.get(0)))
            .unwrap();
        assert_eq!(count, KEEP_ROWS);
        audit.clear().unwrap();
        assert!(audit.recent(10).unwrap().is_empty());
        assert!(Audit::open(None).begin("x", "interface", 0).is_err());
    }
}
