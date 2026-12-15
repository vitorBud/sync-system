use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    collectors::filesystem,
    models::{MemoryError, MemoryResult},
    project_git::{GitCommit, Snapshot, Worktree},
};

pub(super) const GIT_CONSENT_VERSION: u16 = 1;
const PROJECT_LIMIT: i64 = 24;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Editor {
    Vscode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ProjectSettings {
    pub(super) name: String,
    pub(super) git_enabled: bool,
    pub(super) git_accepted: bool,
    pub(super) git_consent_version: u16,
    pub(super) git_messages: bool,
    pub(super) editor: Option<Editor>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Project {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) path: String,
    pub(super) git_state: String,
    pub(super) git_enabled: bool,
    pub(super) git_messages: bool,
    pub(super) editor: Option<Editor>,
    pub(super) branch: Option<String>,
    pub(super) head_hash: Option<String>,
    pub(super) staged_files: Option<u32>,
    pub(super) last_activity_at_utc_ms: Option<i64>,
    pub(super) device_id: String,
    pub(super) worktree: Option<Worktree>,
    pub(super) worktree_checked_at_utc_ms: Option<i64>,
    pub(super) git_ok_at_utc_ms: Option<i64>,
    #[serde(skip)]
    initialized: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectGit {
    pub(super) state: String,
    pub(super) branch: Option<String>,
    pub(super) staged_files: Option<usize>,
    pub(super) commits: Vec<GitCommit>,
    pub(super) checked_at_utc_ms: i64,
    pub(super) last_success_at_utc_ms: Option<i64>,
    pub(super) worktree: Option<Worktree>,
}

const PROJECT_COLUMNS: &str = "id, name, path, git_state, git_consent_version = 1,
    git_messages, editor, branch, head_hash, staged_files, git_initialized, git_ok_at_utc_ms,
    worktree_checked_at_utc_ms, worktree,
    (SELECT local_device_id FROM memory_settings WHERE singleton=1)";

fn read(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        path: row.get(2)?,
        git_state: row.get(3)?,
        git_enabled: row.get::<_, Option<bool>>(4)?.unwrap_or(false),
        git_messages: row.get(5)?,
        editor: row.get::<_, Option<String>>(6)?.map(|_| Editor::Vscode),
        branch: row.get(7)?,
        head_hash: row.get(8)?,
        staged_files: row.get(9)?,
        initialized: row.get(10)?,
        git_ok_at_utc_ms: row.get(11)?,
        worktree_checked_at_utc_ms: row.get(12)?,
        worktree: row
            .get::<_, Option<String>>(13)?
            .and_then(|data| serde_json::from_str(&data).ok()),
        device_id: row.get(14)?,
        last_activity_at_utc_ms: None,
    })
}

pub(super) fn list(
    connection: &Connection,
    policy: &filesystem::Policy,
) -> MemoryResult<Vec<Project>> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {PROJECT_COLUMNS} FROM memory_projects WHERE revoked=0 ORDER BY name COLLATE NOCASE, id"
    ))?;
    let projects = statement
        .query_map([], read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(projects
        .into_iter()
        .filter(|project| !policy.excluded_path(Path::new(&project.path)))
        .collect())
}

pub(super) fn find(connection: &Connection, id: &str) -> MemoryResult<Project> {
    connection
        .query_row(
            &format!("SELECT {PROJECT_COLUMNS} FROM memory_projects WHERE id=?1 AND revoked=0"),
            [id],
            read,
        )
        .optional()?
        .ok_or(MemoryError::InvalidProject)
}

pub(super) fn next_git(
    connection: &Connection,
    checked_before: i64,
) -> MemoryResult<Option<Project>> {
    Ok(connection
        .query_row(
            &format!(
                "SELECT {PROJECT_COLUMNS} FROM memory_projects
        WHERE revoked=0 AND git_consent_version=?1
          AND (checked_at_utc_ms IS NULL OR checked_at_utc_ms<=?2)
        ORDER BY checked_at_utc_ms, id LIMIT 1"
            ),
            params![GIT_CONSENT_VERSION, checked_before],
            read,
        )
        .optional()?)
}

pub(super) fn authorize(
    tx: &Transaction<'_>,
    path: &Path,
    state: &str,
    now: i64,
) -> MemoryResult<Project> {
    let path_text = path.to_str().ok_or(MemoryError::InvalidProject)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(MemoryError::InvalidProject)?;
    let name: String = name.chars().take(80).collect();
    let key = filesystem::path_key(path);
    let existing: Option<(String, bool)> = tx
        .query_row(
            "SELECT id, revoked FROM memory_projects WHERE path_key=?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((id, false)) = existing.as_ref() {
        return find(tx, id);
    }
    let count: i64 = tx.query_row(
        "SELECT count(*) FROM memory_projects WHERE revoked=0",
        [],
        |row| row.get(0),
    )?;
    if count >= PROJECT_LIMIT {
        return Err(MemoryError::ProjectLimit);
    }
    let id = existing
        .map(|(id, _)| id)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    tx.execute(
        "INSERT INTO memory_projects (id, path, path_key, name, authorized_at_utc_ms, git_state)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET path=excluded.path, revoked=0,
           authorized_at_utc_ms=excluded.authorized_at_utc_ms, git_state=excluded.git_state",
        params![id, path_text, key, name, now, state],
    )?;
    find(tx, &id)
}

pub(super) fn save(
    tx: &Transaction<'_>,
    project: &Project,
    change: &ProjectSettings,
) -> MemoryResult<Project> {
    let name = change.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(MemoryError::InvalidProject);
    }
    if change.git_enabled
        && (change.git_consent_version != GIT_CONSENT_VERSION
            || (!project.git_enabled && !change.git_accepted)
            || (change.git_messages && !project.git_messages && !change.git_accepted))
    {
        return Err(MemoryError::InvalidConsent);
    }
    let version = change.git_enabled.then_some(GIT_CONSENT_VERSION);
    let messages = change.git_enabled && change.git_messages;
    if !messages {
        tx.execute(
            "UPDATE project_git_events SET subject=NULL WHERE project_id=?1",
            [&project.id],
        )?;
    }
    tx.execute(
        "UPDATE memory_projects SET name=?2, git_consent_version=?3, git_messages=?4, editor=?5,
         git_initialized=CASE WHEN ?3 IS NULL THEN 0 ELSE git_initialized END,
         checked_at_utc_ms=CASE WHEN ?3 IS NULL OR git_consent_version IS NULL THEN NULL ELSE checked_at_utc_ms END,
         branch=CASE WHEN ?3 IS NULL THEN NULL ELSE branch END,
         head_hash=CASE WHEN ?3 IS NULL THEN NULL ELSE head_hash END,
         staged_files=CASE WHEN ?3 IS NULL THEN NULL ELSE staged_files END,
         git_ok_at_utc_ms=CASE WHEN ?3 IS NULL THEN NULL ELSE git_ok_at_utc_ms END,
         worktree_checked_at_utc_ms=CASE WHEN ?3 IS NULL THEN NULL ELSE worktree_checked_at_utc_ms END,
         worktree=CASE WHEN ?3 IS NULL THEN NULL ELSE worktree END
         WHERE id=?1",
        params![project.id, name, version, messages, change.editor.map(|_| "vscode")],
    )?;
    find(tx, &project.id)
}

pub(super) fn revoke(tx: &Transaction<'_>, id: &str) -> MemoryResult<()> {
    find(tx, id)?;
    tx.execute(
        "UPDATE project_git_events SET subject=NULL WHERE project_id=?1",
        [id],
    )?;
    tx.execute(
        "UPDATE memory_projects SET revoked=1, git_consent_version=NULL, git_messages=0, editor=NULL,
          git_initialized=0, checked_at_utc_ms=NULL, branch=NULL, head_hash=NULL, staged_files=NULL,
          git_ok_at_utc_ms=NULL, worktree_checked_at_utc_ms=NULL, worktree=NULL
         WHERE id=?1",
        [id],
    )?;
    Ok(())
}

pub(super) fn mark_checked(
    connection: &Connection,
    id: &str,
    now: i64,
    state: &str,
) -> MemoryResult<()> {
    connection.execute(
        "UPDATE memory_projects SET checked_at_utc_ms=?2, git_state=?3 WHERE id=?1",
        params![id, now, state],
    )?;
    Ok(())
}

fn record(
    tx: &Transaction<'_>,
    project: &Project,
    kind: &str,
    branch: Option<&str>,
    commit: Option<&GitCommit>,
    now: i64,
) -> MemoryResult<bool> {
    if let Some(commit) = commit {
        let seen: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_git_events WHERE project_id=?1 AND commit_hash=?2)",
            params![project.id, commit.hash], |row| row.get(0),
        )?;
        if seen {
            return Ok(false);
        }
    }
    let event = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO activity_events (id, device_id, category, type, source, occurred_at_utc_ms)
         SELECT ?1, local_device_id, 'git', ?2, 'git', ?3 FROM memory_settings WHERE singleton=1",
        params![event, kind, now],
    )?;
    tx.execute(
        "INSERT INTO project_git_events VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            event,
            project.id,
            branch,
            (kind == "git_branch_changed")
                .then_some(project.branch.as_deref())
                .flatten(),
            commit.map(|entry| &entry.hash),
            commit.map(|entry| entry.committed_at_utc_ms),
            commit.and_then(|entry| entry.subject.as_ref())
        ],
    )?;
    Ok(true)
}

pub(super) fn apply_snapshot(
    tx: &Transaction<'_>,
    project: &Project,
    snapshot: &Snapshot,
    now: i64,
) -> MemoryResult<bool> {
    if !matches!(snapshot.state, "ready" | "detached" | "unborn") {
        mark_checked(tx, &project.id, now, snapshot.state)?;
        return Ok(project.git_state != snapshot.state);
    }
    let branch = snapshot.branch.as_deref();
    let head = snapshot.commits.first().map(|commit| commit.hash.as_str());
    let mut changed = project.git_state != snapshot.state
        || project.branch.as_deref() != branch
        || project.head_hash.as_deref() != head
        || project.staged_files.map(|count| count as usize) != snapshot.staged_files;
    let worktree_changed = match (&project.worktree, &snapshot.worktree) {
        (Some(previous), Some(current)) if !previous.incomplete && !current.incomplete => {
            (
                previous.staged,
                previous.unstaged,
                previous.untracked,
                previous.removed,
                previous.renamed,
                previous.conflicted,
            ) != (
                current.staged,
                current.unstaged,
                current.untracked,
                current.removed,
                current.renamed,
                current.conflicted,
            )
        }
        _ => false,
    };
    changed |= snapshot
        .worktree
        .as_ref()
        .is_some_and(|state| project.worktree.as_ref() != Some(state));
    if project.initialized {
        if project.branch.as_deref() != branch {
            changed |= record(tx, project, "git_branch_changed", branch, None, now)?;
        } else if project.head_hash.as_deref() != head {
            let previous = project.head_hash.as_ref().and_then(|hash| {
                snapshot
                    .commits
                    .iter()
                    .position(|commit| &commit.hash == hash)
            });
            match previous {
                Some(index) => {
                    for commit in snapshot.commits[..index].iter().rev() {
                        changed |= record(
                            tx,
                            project,
                            "git_commit_identified",
                            branch,
                            Some(commit),
                            now,
                        )?;
                    }
                }
                None if project.head_hash.is_none() && head.is_some() => {
                    if let Some(commit) = snapshot.commits.first() {
                        changed |= record(
                            tx,
                            project,
                            "git_commit_identified",
                            branch,
                            Some(commit),
                            now,
                        )?;
                    }
                }
                None => {
                    changed |= record(tx, project, "git_reference_changed", branch, None, now)?;
                }
            }
        }
        if worktree_changed {
            changed |= record(tx, project, "git_worktree_changed", branch, None, now)?;
        }
    }
    let worktree = snapshot
        .worktree
        .as_ref()
        .and_then(|state| serde_json::to_string(state).ok());
    tx.execute(
        "UPDATE memory_projects SET git_state=?2, branch=?3, head_hash=?4, staged_files=?5,
         checked_at_utc_ms=?6, git_ok_at_utc_ms=?6, git_initialized=1,
         worktree=coalesce(?7, worktree),
         worktree_checked_at_utc_ms=CASE WHEN ?7 IS NULL THEN worktree_checked_at_utc_ms ELSE ?6 END
         WHERE id=?1",
        params![
            project.id,
            snapshot.state,
            branch,
            head,
            snapshot.staged_files.map(|n| n as i64),
            now,
            worktree
        ],
    )?;
    Ok(changed)
}
