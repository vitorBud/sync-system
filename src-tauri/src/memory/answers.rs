//! Consultas da Memória usadas pelo núcleo de ações. Leem só o que já foi autorizado e devolvem
//! nomes e horários, nunca caminhos.

use std::{collections::HashSet, path::Path, time::Duration, time::Instant};

use rusqlite::named_params;

use super::{
    insights::{self, Filter},
    models::{HistoryQuery, HistoryRecord, MemoryError, MemoryResult, DAY_MS},
    personal_index::{fold, IndexKind, IndexQuery},
    project_git::Worktree,
    projects::Project,
    repository,
    service::MemoryService,
};
use crate::core::actions::queries::{Changes, Found, ProjectReport, ProjectTime, Topic};

/// Um intervalo maior que este entre duas evidências conta como pausa.
const PAUSE: i64 = 30 * 60_000;
/// Consultar o Git de muitos projetos não pode prender a resposta.
const GIT_PATIENCE: Duration = Duration::from_secs(12);

impl From<&Worktree> for Changes {
    fn from(tree: &Worktree) -> Self {
        Self {
            staged: tree.staged,
            unstaged: tree.unstaged,
            untracked: tree.untracked,
            conflicted: tree.conflicted,
            uncertain: tree.uncertain,
            ahead: tree.ahead,
            behind: tree.behind,
            incomplete: tree.incomplete,
        }
    }
}

fn describe(record: &HistoryRecord) -> Option<String> {
    let text = match record.record_type.as_deref()? {
        "file_created" => "arquivo criado",
        "file_modified" | "file_changed" => "arquivo alterado",
        "file_renamed" => "arquivo renomeado",
        "file_moved" => "arquivo movido",
        "file_removed" => "arquivo removido",
        _ if record.category.as_deref() == Some("git") => "registro do Git",
        _ if record.category.as_deref() == Some("app") => "aplicativo em uso",
        _ => "atividade",
    };
    let mut parts = vec![if record.category.as_deref() == Some("download") {
        format!("{text} em Downloads")
    } else {
        text.to_owned()
    }];
    if let Some(branch) = &record.git_branch {
        parts.push(format!("ramo {branch}"));
    }
    if let Some(end) = record.ended_at_utc_ms {
        let minutes = (end - record.cursor.started_at_utc_ms).max(0) / 60_000;
        parts.push(format!("{minutes} min"));
    }
    Some(parts.join(", "))
}

impl MemoryService {
    fn ready(&self) -> MemoryResult<()> {
        self.with_connection(|connection| {
            if repository::preferences(connection)?.enabled {
                Ok(())
            } else {
                Err(MemoryError::MemoryDisabled)
            }
        })
    }

    fn record_found(&self, record: HistoryRecord) -> Option<Found> {
        let detail = describe(&record);
        let topic = match record.category.as_deref() {
            Some("file") => Topic::Files,
            Some("download") => Topic::Downloads,
            Some("app") => Topic::Applications,
            _ => Topic::Activity,
        };
        let id = record.cursor.id.clone();
        let location = matches!(topic, Topic::Files | Topic::Downloads)
            .then(|| self.record_location(&id).ok().flatten())
            .flatten();
        Some(Found {
            topic,
            title: record
                .title
                .clone()
                .or_else(|| record.project_name.clone())?,
            detail,
            place: location.as_ref().and_then(|location| {
                let folder = Path::new(&location.path).parent()?.file_name()?;
                Some(folder.to_string_lossy().into_owned())
            }),
            project: record.project_name,
            owner: None,
            observed_at_utc_ms: record.cursor.started_at_utc_ms,
            copied_at_utc_ms: None,
            available: location.map(|location| location.exists),
            revision: None,
            id,
        })
    }

    /// Histórico do período, do mais novo ao mais antigo, sem repetir o mesmo arquivo ou programa.
    pub(crate) fn answer_history(
        &self,
        term: &str,
        category: Option<&str>,
        (from, to): (i64, i64),
        limit: usize,
    ) -> MemoryResult<Vec<Found>> {
        self.ready()?;
        let filter: Filter = serde_json::from_value(serde_json::json!({
            "term": term, "category": category, "newestFirst": true, "includeOverlappingSessions": true,
        }))
        .map_err(|_| MemoryError::InvalidHistoryQuery)?;
        let page = self.search(
            HistoryQuery {
                from_utc_ms: from.max(to - 31 * DAY_MS).max(0),
                to_utc_ms: to,
                limit: 100,
                after: None,
            },
            filter,
        )?;
        let mut seen = HashSet::new();
        Ok(page
            .records
            .into_iter()
            .filter(|record| {
                seen.insert(
                    record
                        .file_key
                        .clone()
                        .or_else(|| record.title.clone())
                        .unwrap_or_else(|| record.cursor.id.clone()),
                )
            })
            .take(limit)
            .filter_map(|record| self.record_found(record))
            .collect())
    }

    /// Índice pessoal: arquivos, aplicativos e jogos das fontes autorizadas.
    pub(crate) fn answer_index(
        &self,
        term: &str,
        topic: Topic,
        limit: usize,
    ) -> MemoryResult<Vec<Found>> {
        self.ready()?;
        let kind = match topic {
            Topic::Applications => IndexKind::Applications,
            Topic::Games => IndexKind::Games,
            _ => IndexKind::Files,
        };
        Ok(self
            .index_search(IndexQuery::simple(term, kind, limit))?
            .into_entities()
            .map(|entity| entity.found(topic))
            .collect())
    }

    pub(crate) fn answer_projects(&self, term: &str) -> MemoryResult<Vec<Found>> {
        self.ready()?;
        let term = fold(term.trim());
        let mut projects = self.projects()?;
        projects.retain(|project| {
            let name = fold(&project.name);
            term.split_whitespace().all(|part| name.contains(part))
        });
        projects.sort_by_key(|project| std::cmp::Reverse(project.last_activity_at_utc_ms));
        Ok(projects.into_iter().map(project_found).collect())
    }

    /// O que estava em uso por último neste computador.
    pub(crate) fn answer_recent(&self) -> MemoryResult<Vec<Found>> {
        self.ready()?;
        let (projects, records) = self.recovery()?.into_parts();
        let mut found: Vec<_> = records
            .into_iter()
            .filter_map(|record| self.record_found(record))
            .collect();
        found.extend(projects.into_iter().map(project_found));
        found.sort_by_key(|item| std::cmp::Reverse(item.observed_at_utc_ms));
        Ok(found)
    }

    pub(crate) fn answer_project(&self, id: &str) -> MemoryResult<ProjectReport> {
        let project = self
            .projects()?
            .into_iter()
            .find(|project| project.id == id)
            .ok_or(MemoryError::InvalidProject)?;
        if !project.git_enabled {
            return Ok(report(project));
        }
        let current = match self.project_git(id, true) {
            Ok(current) if current.worktree.is_some() => current,
            // Sem leitura agora, vale a última, com o horário dela.
            _ => return Ok(report(project)),
        };
        Ok(ProjectReport {
            branch: current.branch,
            changes: current.worktree.as_ref().map(Changes::from),
            commits: current
                .commits
                .into_iter()
                .filter_map(|commit| commit.subject)
                .take(5)
                .collect(),
            checked_at_utc_ms: Some(current.checked_at_utc_ms),
            live: true,
            ..report(project)
        })
    }

    /// Projetos autorizados com alterações locais ou commits por enviar. O segundo valor conta os
    /// que não puderam ser conferidos.
    pub(crate) fn answer_uncommitted(
        &self,
        cancelled: impl Fn() -> bool,
    ) -> MemoryResult<(Vec<ProjectReport>, usize)> {
        let started = Instant::now();
        let (mut pending, mut unchecked) = (Vec::new(), 0);
        for project in self.projects()? {
            if !project.git_enabled {
                unchecked += 1;
                continue;
            }
            let report = if cancelled() || started.elapsed() > GIT_PATIENCE {
                report(project)
            } else {
                self.answer_project(&project.id)?
            };
            match &report.changes {
                Some(changes)
                    if changes.staged
                        + changes.unstaged
                        + changes.untracked
                        + changes.conflicted
                        > 0
                        || changes.ahead.is_some_and(|ahead| ahead > 0) =>
                {
                    pending.push(report)
                }
                Some(changes) if !changes.incomplete => {}
                _ => unchecked += 1,
            }
        }
        Ok((pending, unchecked))
    }

    pub(crate) fn answer_project_time(
        &self,
        id: &str,
        (from, to): (i64, i64),
    ) -> MemoryResult<ProjectTime> {
        self.ready()?;
        let name = self
            .projects()?
            .into_iter()
            .find(|project| project.id == id)
            .ok_or(MemoryError::InvalidProject)?
            .name;
        let times = self.with_connection(|connection| {
            let mut statement = connection.prepare_cached(&insights::project_moments())?;
            let rows = statement.query_map(
                named_params! {
                    ":from_ms": from, ":to_ms": to, ":include_overlap": 0,
                    ":project": id, ":category": None::<String>, ":term": "",
                },
                |row| row.get::<_, i64>(0),
            )?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(ProjectTime {
            id: id.to_owned(),
            name,
            from_utc_ms: from,
            to_utc_ms: to,
            estimated_ms: worked(&times),
            records: times.len() as u32,
            first_at_utc_ms: times.first().copied(),
            last_at_utc_ms: times.last().copied(),
        })
    }
}

/// Soma os intervalos entre evidências seguidas, sem contar as pausas.
fn worked(times: &[i64]) -> i64 {
    times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|gap| (0..=PAUSE).contains(gap))
        .sum()
}

fn report(project: Project) -> ProjectReport {
    ProjectReport {
        changes: project.worktree.as_ref().map(Changes::from),
        id: project.id,
        name: project.name,
        owner: None,
        git: project.git_enabled,
        branch: project.branch,
        commits: Vec::new(),
        last_activity_at_utc_ms: project.last_activity_at_utc_ms,
        checked_at_utc_ms: project.worktree_checked_at_utc_ms,
        copied_at_utc_ms: None,
        live: false,
        detail: None,
    }
}

fn project_found(project: Project) -> Found {
    Found {
        topic: Topic::Projects,
        id: project.id,
        title: project.name,
        detail: project.branch.map(|branch| format!("ramo {branch}")),
        place: None,
        project: None,
        owner: None,
        observed_at_utc_ms: project.last_activity_at_utc_ms.unwrap_or(0),
        copied_at_utc_ms: None,
        available: None,
        revision: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_gap_is_a_pause_and_a_lone_record_adds_no_time() {
        let minute = 60_000;
        assert_eq!(worked(&[]), 0);
        assert_eq!(worked(&[5]), 0);
        assert_eq!(
            worked(&[0, 10 * minute, 40 * minute, 240 * minute, 245 * minute]),
            45 * minute
        );
    }
}
