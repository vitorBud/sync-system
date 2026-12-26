//! Histórico das execuções, com o resultado de cada passo. Guarda o nome da regra, o tipo do passo
//! e uma mensagem do SYNC, sem caminhos, endereços ou conteúdo de arquivos.

use std::{io, path::Path, sync::Mutex};

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::core::{backup::Source, database, diagnostics};

const SOURCE: Source = Source {
    name: "automations",
    file: "automations.sqlite3",
    application_id: 0x53594e52,
    supported: 1,
};
const DAY_MS: i64 = 86_400_000;
const KEEP_RUNS: i64 = 2_000;

/// Como uma execução terminou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunState {
    Running,
    Completed,
    /// Algum passo falhou, e a regra pediu para continuar.
    Partial,
    Failed,
    Cancelled,
    /// A pessoa respondeu que não.
    Declined,
    /// Ninguém respondeu a tempo.
    Unanswered,
    /// A regra estava disparando a si mesma.
    Loop,
    Limited,
    Unauthorized,
}

impl RunState {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Declined => "declined",
            Self::Unanswered => "unanswered",
            Self::Loop => "loop",
            Self::Limited => "limited",
            Self::Unauthorized => "unauthorized",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepState {
    /// O efeito foi observado.
    Completed,
    /// O pedido saiu, sem confirmação do efeito.
    Requested,
    Failed,
    /// Passou do prazo. O pedido pode ter sido feito mesmo assim.
    TimedOut,
    Cancelled,
    Declined,
    Unanswered,
    Skipped,
}

impl StepState {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Requested => "requested",
            Self::Failed => "failed",
            Self::TimedOut => "timedOut",
            Self::Cancelled => "cancelled",
            Self::Declined => "declined",
            Self::Unanswered => "unanswered",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StepEntry {
    pub(super) task: String,
    pub(super) state: String,
    pub(super) message: String,
    pub(super) attempts: u8,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunEntry {
    pub(super) id: String,
    pub(super) rule: String,
    pub(super) name: String,
    pub(super) cause: String,
    pub(super) started_at_utc_ms: i64,
    pub(super) finished_at_utc_ms: Option<i64>,
    pub(super) state: String,
    pub(super) steps: Vec<StepEntry>,
}

pub(super) struct NewRun<'a> {
    pub(super) id: &'a str,
    pub(super) rule: &'a str,
    pub(super) name: &'a str,
    pub(super) cause: &'a str,
    pub(super) at: i64,
    pub(super) state: RunState,
}

pub(super) struct NewStep<'a> {
    pub(super) position: usize,
    pub(super) task: &'a str,
    pub(super) state: StepState,
    pub(super) message: &'a str,
    pub(super) attempts: u8,
}

pub(super) struct History(Option<Mutex<Connection>>);

impl History {
    pub(super) fn open(directory: Option<&Path>) -> Self {
        let history = Self(directory.and_then(|path| {
            database::open(path, &SOURCE, &[include_str!("schema.sql")])
                .ok()
                .map(Mutex::new)
        }));
        // Uma execução aberta ficou de um encerramento no meio, como um desligamento.
        let _ = history.with(|db| {
            db.execute(
                "UPDATE run SET state='interrupted' WHERE state='running'",
                [],
            )
        });
        history
    }

    fn with<T>(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let unavailable = || io::Error::other("automation history unavailable");
        let connection = self
            .0
            .as_ref()
            .ok_or_else(unavailable)?
            .lock()
            .map_err(|_| unavailable())?;
        run(&connection).map_err(io::Error::other)
    }

    pub(super) fn measure(&self) -> Option<diagnostics::Database> {
        self.with(|db| {
            let tables = [
                ("runs", "SELECT count(*) FROM run"),
                ("steps", "SELECT count(*) FROM step"),
            ];
            diagnostics::measure(db, "automations", 0, &tables)
        })
        .ok()
    }

    pub(super) fn begin(&self, run: &NewRun<'_>) -> io::Result<()> {
        let finished = (run.state != RunState::Running).then_some(run.at);
        self.with(|db| {
            db.execute(
                "INSERT INTO run(id,rule,name,cause,started_at_utc_ms,finished_at_utc_ms,state)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    run.id,
                    run.rule,
                    run.name,
                    run.cause,
                    run.at,
                    finished,
                    run.state.key()
                ],
            )
            .map(|_| ())
        })
    }

    pub(super) fn step(&self, run: &str, step: &NewStep<'_>) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "INSERT OR REPLACE INTO step(run,position,task,state,message,attempts) VALUES (?1,?2,?3,?4,?5,?6)",
                params![run, step.position as i64, step.task, step.state.key(), step.message, step.attempts],
            )
            .map(|_| ())
        })
    }

    pub(super) fn finish(&self, run: &str, state: RunState, now: i64) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "UPDATE run SET state=?2,finished_at_utc_ms=?3 WHERE id=?1",
                params![run, state.key(), now],
            )
            .map(|_| ())
        })
    }

    /// Execuções automáticas e manuais que começaram de fato desde um instante.
    pub(super) fn started_between(&self, rule: &str, after: i64, until: i64) -> io::Result<u32> {
        self.with(|db| {
            db.query_row(
                "SELECT count(*) FROM run WHERE rule=?1 AND started_at_utc_ms>?2 AND started_at_utc_ms<=?3
                 AND state NOT IN ('loop','limited','unauthorized')",
                params![rule, after, until],
                |row| row.get(0),
            )
        })
    }

    pub(super) fn recent(&self, limit: u16) -> io::Result<Vec<RunEntry>> {
        self.with(|db| {
            let mut runs = db.prepare_cached(
                "SELECT id,rule,name,cause,started_at_utc_ms,finished_at_utc_ms,state FROM run
                 ORDER BY started_at_utc_ms DESC,rowid DESC LIMIT ?1",
            )?;
            let mut entries = runs
                .query_map([limit.min(200)], |row| {
                    Ok(RunEntry {
                        id: row.get(0)?,
                        rule: row.get(1)?,
                        name: row.get(2)?,
                        cause: row.get(3)?,
                        started_at_utc_ms: row.get(4)?,
                        finished_at_utc_ms: row.get(5)?,
                        state: row.get(6)?,
                        steps: Vec::new(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut steps = db.prepare_cached(
                "SELECT task,state,message,attempts FROM step WHERE run=?1 ORDER BY position",
            )?;
            for entry in &mut entries {
                entry.steps = steps
                    .query_map([&entry.id], |row| {
                        Ok(StepEntry {
                            task: row.get(0)?,
                            state: row.get(1)?,
                            message: row.get(2)?,
                            attempts: row.get(3)?,
                        })
                    })?
                    .collect::<rusqlite::Result<_>>()?;
            }
            Ok(entries)
        })
    }

    pub(super) fn expire(&self, days: u16, now: i64) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "DELETE FROM run WHERE state<>'running' AND (started_at_utc_ms<?1 OR id NOT IN
                 (SELECT id FROM run ORDER BY started_at_utc_ms DESC,rowid DESC LIMIT ?2))",
                params![now - i64::from(days) * DAY_MS, KEEP_RUNS],
            )
            .map(|_| ())
        })
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        self.with(|db| {
            db.execute("DELETE FROM run WHERE state<>'running'", [])
                .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_each_step_marks_interruptions_and_forgets_on_time() {
        let directory = tempfile::tempdir().unwrap();
        let history = History::open(Some(directory.path()));
        let run = |id, at, state| NewRun {
            id,
            rule: "r",
            name: "Noite",
            cause: "manual",
            at,
            state,
        };
        history.begin(&run("a", DAY_MS, RunState::Running)).unwrap();
        history.finish("a", RunState::Partial, DAY_MS + 5).unwrap();
        history
            .begin(&run("b", 20 * DAY_MS, RunState::Running))
            .unwrap();
        let step = NewStep {
            position: 0,
            task: "notify",
            state: StepState::Failed,
            message: "Não deu.",
            attempts: 3,
        };
        history.step("b", &step).unwrap();
        history
            .begin(&run("c", 20 * DAY_MS, RunState::Loop))
            .unwrap();
        assert_eq!(history.started_between("r", 0, i64::MAX).unwrap(), 2);
        assert_eq!(
            history.started_between("r", 10 * DAY_MS, i64::MAX).unwrap(),
            1
        );

        // O aplicativo fechou no meio da execução "b".
        drop(history);
        let history = History::open(Some(directory.path()));
        let entries = history.recent(10).unwrap();
        let states: Vec<_> = entries.iter().map(|entry| entry.state.as_str()).collect();
        assert_eq!(states, ["loop", "interrupted", "partial"]);
        assert_eq!(entries[1].steps[0].attempts, 3);
        assert_eq!(entries[1].steps[0].state, "failed");

        history.expire(7, 21 * DAY_MS).unwrap();
        assert_eq!(history.recent(10).unwrap().len(), 2);
        history.clear().unwrap();
        assert!(history.recent(10).unwrap().is_empty());
        let left: i64 = history
            .with(|db| db.query_row("SELECT count(*) FROM step", [], |row| row.get(0)))
            .unwrap();
        assert_eq!(left, 0);
        assert!(History::open(None).recent(1).is_err());
    }
}
