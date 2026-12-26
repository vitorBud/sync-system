use std::path::Path;

use rusqlite::{functions::FunctionFlags, named_params, Connection, Row};
use serde::{Deserialize, Serialize};

use crate::core::language::tr;

use super::{
    collectors::filesystem,
    models::{
        HistoryCursor, HistoryPage, HistoryQuery, HistoryRecord, MemoryError, MemoryResult,
        RecordKind, MAX_DATE_MS,
    },
    personal_index::fold,
    project_git::Worktree,
    projects::Project,
};

const ROWS: &str = include_str!("history_rows.sql");
const RECORD: &str = "start_ms, id, kind_order, end_ms, category, record_type, source, local_device, title,
       device_id, project_id, project_name, file_identity, branch, commit_hash, committed_at_utc_ms, previous_branch";
const FILE_CHANGES: &str =
    "record_type IN ('file_modified','file_changed','file_created','file_renamed','file_moved')";
const DURATION: &str =
    "CASE WHEN kind_order=1 THEN max(0, min(evidence_end, :to_ms) - max(start_ms, :from_ms)) ELSE 0 END";

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Filter {
    #[serde(default)]
    term: String,
    category: Option<Category>,
    project_id: Option<String>,
    #[serde(default)]
    newest_first: bool,
    #[serde(default)]
    include_overlapping_sessions: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Category {
    App,
    File,
    Download,
    Git,
}

impl Filter {
    fn validate(&self) -> MemoryResult<()> {
        if self.term.chars().count() > 120
            || self.term.chars().any(char::is_control)
            || self
                .project_id
                .as_ref()
                .is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Err(MemoryError::InvalidHistoryQuery);
        }
        Ok(())
    }

    fn category(&self) -> Option<&'static str> {
        self.category.as_ref().map(|category| match category {
            Category::App => "app",
            Category::File => "file",
            Category::Download => "download",
            Category::Git => "git",
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Rank {
    /// Só projetos: um aplicativo é procurado pelo nome.
    project_id: Option<String>,
    name: String,
    count: u64,
    duration_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    records: u64,
    sessions: u64,
    files: u64,
    commits: u64,
    duration_ms: i64,
    apps: Vec<Rank>,
    projects: Vec<Rank>,
    attention_sources: u64,
    pending_projects: Vec<Pending>,
}

impl Summary {
    pub(super) fn sentence(&self) -> String {
        let count = |value: u64, one: &str, many: &str| match value {
            0 => None,
            1 => Some(format!("1 {}", tr(one))),
            _ => Some(format!("{value} {}", tr(many))),
        };
        let filled = |text: &str, hours: i64, minutes: i64| {
            tr(text)
                .replace("{hours}", &hours.to_string())
                .replace("{minutes}", &minutes.to_string())
        };
        let minutes = self.duration_ms.max(0) / 60_000;
        let time = match (minutes / 60, minutes % 60) {
            (0, 0) => None,
            (0, minutes) => Some(filled("{minutes} min de uso", 0, minutes)),
            (hours, 0) => Some(filled("{hours} h de uso", hours, 0)),
            (hours, minutes) => Some(filled("{hours} h {minutes} min de uso", hours, minutes)),
        };
        let parts: Vec<_> = [
            time,
            count(self.files, "arquivo alterado", "arquivos alterados"),
            count(self.commits, "commit", "commits"),
            count(
                self.pending_projects.len() as u64,
                "projeto com alterações pendentes",
                "projetos com alterações pendentes",
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            return tr("Hoje a Memória não registrou atividade.").into();
        }
        tr("Hoje: {}.").replace("{}", &parts.join(", "))
    }
}

/// Projeto com trabalho local ainda não registrado ou não enviado, na última leitura do Git.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pending {
    project_id: String,
    name: String,
    worktree: Worktree,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Recovery {
    projects: Vec<Project>,
    files: Vec<HistoryRecord>,
    apps: Vec<HistoryRecord>,
    latest: Option<HistoryRecord>,
    resume: Option<ResumeContext>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResumeContext {
    id: String,
    project_id: String,
    device_id: String,
    observed_at_utc_ms: i64,
    evidence: Vec<HistoryRecord>,
    actions: Vec<&'static str>,
}

pub(super) fn register_functions(connection: &Connection) -> MemoryResult<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("memory_file_key", 2, flags, |args| {
        let base = args.get::<String>(0)?;
        let relative = args.get::<String>(1)?;
        Ok(filesystem::path_key(&Path::new(&base).join(relative)))
    })?;
    connection.create_scalar_function("memory_under", 2, flags, |args| {
        let path = args.get::<Option<String>>(0)?;
        let root = args.get::<String>(1)?;
        Ok(path.is_some_and(|path| filesystem::under(&path, root.trim_end_matches('/'))))
    })?;
    connection.create_scalar_function("memory_matches", 2, flags, |args| {
        let text = fold(&args.get::<String>(0)?);
        let term = args.get::<String>(1)?;
        Ok(term.split_whitespace().all(|part| text.contains(part)))
    })?;
    Ok(())
}

fn label(value: String) -> Option<String> {
    value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        .then_some(value)
}

fn record(row: &Row<'_>) -> rusqlite::Result<HistoryRecord> {
    Ok(HistoryRecord {
        cursor: HistoryCursor {
            started_at_utc_ms: row.get(0)?,
            id: row.get(1)?,
            kind: if row.get::<_, i64>(2)? == 0 {
                RecordKind::Event
            } else {
                RecordKind::Session
            },
        },
        ended_at_utc_ms: row
            .get::<_, Option<i64>>(3)?
            .filter(|end| *end <= MAX_DATE_MS),
        category: label(row.get(4)?),
        record_type: label(row.get(5)?),
        source: label(row.get(6)?),
        local_device: row.get(7)?,
        title: row.get(8)?,
        device_id: row.get(9)?,
        project_id: row.get(10)?,
        project_name: row.get(11)?,
        file_key: row.get(12)?,
        git_branch: row.get(13)?,
        commit_hash: row.get(14)?,
        committed_at_utc_ms: row
            .get::<_, Option<i64>>(15)?
            .filter(|time| (0..=MAX_DATE_MS).contains(time)),
        previous_git_branch: row.get(16)?,
    })
}

pub(super) fn history(
    connection: &Connection,
    query: HistoryQuery,
    filter: &Filter,
) -> MemoryResult<HistoryPage> {
    query.validate()?;
    filter.validate()?;
    let (limit, cursor) = (usize::from(query.limit), query.after.as_ref());
    let (operator, order) = if filter.newest_first {
        ("<", "DESC")
    } else {
        (">", "ASC")
    };
    let position = if filter.include_overlapping_sessions {
        "max(start_ms, :from_ms)"
    } else {
        "start_ms"
    };
    let mut statement = connection.prepare_cached(&format!(
        "{ROWS} SELECT {RECORD} FROM records
        WHERE :cursor_ms IS NULL OR ({position}, kind_order, id) {operator} (:cursor_ms, :cursor_kind, :cursor_id)
        ORDER BY {position} {order}, kind_order {order}, id {order} LIMIT :limit"
    ))?;
    let rows = statement.query_map(named_params! {
        ":from_ms": query.from_utc_ms, ":to_ms": query.to_utc_ms,
        ":include_overlap": filter.include_overlapping_sessions,
        ":project": filter.project_id, ":category": filter.category(), ":term": fold(filter.term.trim()),
        ":cursor_ms": cursor.map(|value| value.started_at_utc_ms),
        ":cursor_kind": cursor.map(|value| value.kind.sort_order()),
        ":cursor_id": cursor.map(|value| value.id.as_str()), ":limit": limit as i64 + 1,
    }, record)?;
    let mut records = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let next_cursor = if records.len() > limit {
        records.truncate(limit);
        records.last().map(|entry| {
            let mut cursor = entry.cursor.clone();
            cursor.started_at_utc_ms = cursor.started_at_utc_ms.max(query.from_utc_ms);
            cursor
        })
    } else {
        None
    };
    Ok(HistoryPage {
        records,
        next_cursor,
    })
}

pub(super) fn summary(
    connection: &Connection,
    query: &HistoryQuery,
    filter: &Filter,
) -> MemoryResult<Summary> {
    query.validate()?;
    filter.validate()?;
    let term = fold(filter.term.trim());
    let category = filter.category();
    let parameters = named_params! {
        ":from_ms": query.from_utc_ms, ":to_ms": query.to_utc_ms,
        ":include_overlap": 1,
        ":project": filter.project_id, ":category": category, ":term": term,
    };
    let mut result = connection.query_row(
        &format!(
            "{ROWS} SELECT count(*), count(CASE WHEN kind_order=1 THEN 1 END),
            count(DISTINCT CASE WHEN {FILE_CHANGES} THEN file_identity END),
            count(commit_hash), coalesce(sum({DURATION}), 0) FROM records"
        ),
        parameters,
        |row| {
            Ok(Summary {
                records: row.get(0)?,
                sessions: row.get(1)?,
                files: row.get(2)?,
                commits: row.get(3)?,
                duration_ms: row.get(4)?,
                apps: vec![],
                projects: vec![],
                attention_sources: 0,
                pending_projects: vec![],
            })
        },
    )?;
    for (key, name, id, output) in [
        ("app_key", "title", "NULL", &mut result.apps),
        (
            "project_id",
            "project_name",
            "project_id",
            &mut result.projects,
        ),
    ] {
        let mut statement = connection.prepare_cached(&format!(
            "{ROWS} SELECT min({name}), count(*), coalesce(sum({DURATION}), 0) AS duration, {id}
            FROM records WHERE {key} IS NOT NULL GROUP BY {key}
            ORDER BY duration DESC, count(*) DESC, min({name}) LIMIT 6"
        ))?;
        *output = statement
            .query_map(parameters, |row| {
                Ok(Rank {
                    name: row.get(0)?,
                    count: row.get(1)?,
                    duration_ms: row.get(2)?,
                    project_id: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    result.attention_sources = connection.query_row(
        "SELECT count(*) FROM memory_index_sources WHERE state IN ('partial','unavailable')
         OR (kind<>'files' AND state='ready' AND updated_at_utc_ms<?1)",
        [super::db::utc_now_ms()?.saturating_sub(7 * super::models::DAY_MS)],
        |row| row.get(0),
    )?;
    if category.is_none() || category == Some("git") {
        let mut pending = connection.prepare_cached(
            "SELECT p.id,p.name,p.worktree FROM memory_projects p
             WHERE p.revoked=0 AND p.git_consent_version=1
             AND p.git_state IN ('ready','detached','unborn')
             AND p.worktree_checked_at_utc_ms>=?1 AND json_valid(p.worktree)
             AND (?2 IS NULL OR p.id=?2) AND NOT EXISTS (
                 SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
                 AND memory_under(p.path_key,memory_file_key('',x.value)))
             ORDER BY p.worktree_checked_at_utc_ms DESC,p.id",
        )?;
        let mut rows = pending.query(rusqlite::params![
            super::db::utc_now_ms()?.saturating_sub(10 * 60_000),
            filter.project_id
        ])?;
        while let Some(row) = rows.next()? {
            if result.pending_projects.len() == 5 {
                break;
            }
            let Ok(worktree) = serde_json::from_str::<Worktree>(&row.get::<_, String>(2)?) else {
                continue;
            };
            if worktree.pending() {
                result.pending_projects.push(Pending {
                    project_id: row.get(0)?,
                    name: row.get(1)?,
                    worktree,
                });
            }
        }
    }
    Ok(result)
}

impl Recovery {
    /// Projetos recentes e os registros em volta deles, sem repetição.
    pub(super) fn into_parts(self) -> (Vec<Project>, Vec<HistoryRecord>) {
        let mut records: Vec<_> = self.latest.into_iter().collect();
        for record in self
            .files
            .into_iter()
            .chain(self.apps)
            .chain(self.resume.into_iter().flat_map(|resume| resume.evidence))
        {
            if records
                .iter()
                .all(|other| other.cursor.id != record.cursor.id)
            {
                records.push(record);
            }
        }
        (self.projects, records)
    }
}

/// Horário de cada evidência de um projeto, em ordem.
pub(super) fn project_moments() -> String {
    format!("{ROWS} SELECT start_ms FROM records WHERE kind_order=0 ORDER BY start_ms LIMIT 20000")
}

pub(super) fn attach_activity(
    connection: &Connection,
    projects: &mut [Project],
    now: i64,
) -> MemoryResult<()> {
    if projects.is_empty() {
        return Ok(());
    }
    let mut statement = connection.prepare_cached(&format!(
        "{ROWS} SELECT project_id, max(start_ms) FROM records WHERE project_id IS NOT NULL GROUP BY project_id"
    ))?;
    let times = statement.query_map(named_params! {
        ":from_ms": 0, ":to_ms": now + 1, ":include_overlap": 0, ":project": None::<String>, ":category": None::<String>, ":term": "",
    }, |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?;
    for time in times {
        let (id, time) = time?;
        if let Some(project) = projects.iter_mut().find(|project| project.id == id) {
            project.last_activity_at_utc_ms = Some(time);
        }
    }
    Ok(())
}

pub(super) fn recovery(
    connection: &Connection,
    mut projects: Vec<Project>,
    now: i64,
) -> MemoryResult<Recovery> {
    let to = now + 1;
    let from = now.saturating_sub(30 * super::models::DAY_MS).max(0);
    let recent = |where_sql: &str,
                  partition: &str,
                  limit: usize,
                  project_id: Option<&str>|
     -> MemoryResult<Vec<HistoryRecord>> {
        let sql = format!("{ROWS}, recent AS (
            SELECT *, row_number() OVER (PARTITION BY {partition} ORDER BY start_ms DESC, id) AS position
            FROM records WHERE {where_sql}
        ) SELECT {RECORD} FROM recent WHERE position=1 ORDER BY start_ms DESC, id LIMIT {limit}");
        let mut statement = connection.prepare_cached(&sql)?;
        let rows = statement
            .query_map(
                named_params! {
                    ":from_ms": from, ":to_ms": to, ":include_overlap": 0,
                    ":project": project_id, ":category": None::<String>, ":term": "",
                },
                record,
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    };
    projects.retain(|project| {
        project
            .last_activity_at_utc_ms
            .is_some_and(|time| time >= from)
    });
    projects.sort_by_key(|project| std::cmp::Reverse(project.last_activity_at_utc_ms));
    projects.truncate(5);
    let permitted_file = "file_key IS NOT NULL AND NOT EXISTS (
        SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
        AND memory_under(records.file_key, memory_file_key('', x.value))
    )";
    let files = recent(
        &format!("{permitted_file} AND {FILE_CHANGES}"),
        "device_id, file_key",
        5,
        None,
    )?;
    let mut apps = recent("app_key IS NOT NULL", "device_id, app_key", 5, None)?;
    let latest = recent(
        &format!("project_id IS NOT NULL OR ({permitted_file})"),
        "id",
        1,
        None,
    )?
    .pop()
    .or_else(|| (!apps.is_empty()).then(|| apps.remove(0)));
    let resume = projects
        .first()
        .map(|project| {
            let evidence = recent(
                &format!("source='git' OR ({permitted_file})"),
                "coalesce(file_key,id)",
                5,
                Some(&project.id),
            )?;
            let mut actions = vec!["openFolder", "showTimeline"];
            if project.editor.is_some() {
                actions.push("openEditor");
            }
            if project.git_enabled {
                actions.push("showGit");
            }
            Ok::<_, MemoryError>(ResumeContext {
                id: format!("project:{}", project.id),
                project_id: project.id.clone(),
                device_id: project.device_id.clone(),
                observed_at_utc_ms: project.last_activity_at_utc_ms.unwrap_or(now),
                evidence,
                actions,
            })
        })
        .transpose()?;
    Ok(Recovery {
        projects,
        files,
        apps,
        latest,
        resume,
    })
}

#[cfg(test)]
mod sentence_tests {
    use super::*;

    #[test]
    fn the_summary_of_the_day_only_has_totals() {
        let mut summary = Summary {
            records: 9,
            sessions: 2,
            files: 1,
            commits: 3,
            duration_ms: 125 * 60_000,
            apps: vec![Rank {
                project_id: None,
                name: "Segredo".into(),
                count: 1,
                duration_ms: 1,
            }],
            projects: vec![],
            attention_sources: 0,
            pending_projects: vec![],
        };
        assert_eq!(
            summary.sentence(),
            "Hoje: 2 h 5 min de uso, 1 arquivo alterado, 3 commits."
        );
        (summary.files, summary.commits, summary.duration_ms) = (0, 0, 0);
        assert_eq!(
            summary.sentence(),
            "Hoje a Memória não registrou atividade."
        );
    }
}
