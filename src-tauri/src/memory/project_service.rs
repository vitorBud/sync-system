use std::{path::Path, time::Instant};

use rusqlite::Connection;

use crate::core::metrics::{self, Timing};

use super::{
    collection_store,
    collectors::filesystem,
    db, insights,
    models::{MemoryError, MemoryResult},
    project_git,
    projects::{self, Editor, Project, ProjectGit, ProjectSettings},
    repository,
    service::MemoryService,
};

impl MemoryService {
    fn project_home(&self) -> MemoryResult<&Path> {
        self.home.as_deref().ok_or(MemoryError::FolderUnavailable)
    }

    fn path_policy(&self, connection: &Connection) -> MemoryResult<filesystem::Policy> {
        Ok(collection_store::policy(connection, self.home.clone())?.files)
    }

    fn project_list(&self, connection: &Connection, now: i64) -> MemoryResult<Vec<Project>> {
        let mut projects = projects::list(connection, &self.path_policy(connection)?)?;
        insights::attach_activity(connection, &mut projects, now)?;
        Ok(projects)
    }

    pub(crate) fn projects(&self) -> MemoryResult<Vec<Project>> {
        self.with_connection(|connection| self.project_list(connection, db::utc_now_ms()?))
    }

    pub(crate) fn recovery(&self) -> MemoryResult<insights::Recovery> {
        self.with_connection(|connection| {
            let now = db::utc_now_ms()?;
            insights::recovery(connection, self.project_list(connection, now)?, now)
        })
    }

    pub(crate) fn authorize_project(&self, selected: &Path) -> MemoryResult<Project> {
        let home = self.project_home()?;
        self.change_privacy(|tx| {
            let path = filesystem::validate_folder(selected, home)?;
            self.path_policy(tx)?.validate_root(&path)?;
            let state = project_git::detect(&path, home);
            projects::authorize(tx, &path, state, db::utc_now_ms()?)
        })
    }

    pub(crate) fn save_project(&self, id: &str, change: ProjectSettings) -> MemoryResult<Project> {
        let (saved, first_git) = self.change_privacy(|tx| {
            let project = projects::find(tx, id)?;
            let root = Path::new(&project.path);
            self.path_policy(tx)?.validate_root(root)?;
            if change.git_enabled
                && !project.git_enabled
                && project_git::detect(root, self.project_home()?) != "repository"
            {
                return Err(MemoryError::InvalidProject);
            }
            let first_git = change.git_enabled && !project.git_enabled;
            Ok((projects::save(tx, &project, &change)?, first_git))
        })?;
        if first_git {
            // Observe the reference at authorization, before leaving it to the periodic worker.
            let _ = self.project_git(id, true);
        }
        Ok(saved)
    }

    pub(crate) fn revoke_project(&self, id: &str, delete_git_history: bool) -> MemoryResult<()> {
        self.change_privacy(|tx| {
            projects::revoke(tx, id)?;
            if delete_git_history {
                tx.execute(
                    "DELETE FROM activity_events WHERE id IN
                     (SELECT event_id FROM project_git_events WHERE project_id=?1)",
                    [id],
                )?;
            }
            Ok(())
        })?;
        self.forget_copies();
        Ok(())
    }

    pub(crate) fn with_project_path<T>(
        &self,
        id: &str,
        action: impl FnOnce(&Path, Option<Editor>) -> MemoryResult<T>,
    ) -> MemoryResult<T> {
        self.with_connection(|connection| {
            let project = projects::find(connection, id)?;
            let root = Path::new(&project.path);
            self.path_policy(connection)?.validate_root(root)?;
            action(root, project.editor)
        })
    }

    pub(crate) fn with_file_path<T>(
        &self,
        id: &str,
        action: impl FnOnce(&Path) -> MemoryResult<T>,
    ) -> MemoryResult<T> {
        self.with_connection(|connection| {
            let location = collection_store::location(connection, id, self.home.clone())?
                .filter(|location| location.exists)
                .ok_or(MemoryError::ProjectActionUnavailable)?;
            action(Path::new(&location.path))
        })
    }

    pub(crate) fn project_git(&self, id: &str, include_worktree: bool) -> MemoryResult<ProjectGit> {
        let _read = self.git_monitor.lock().map_err(|_| MemoryError::Database)?;
        let (project, epoch) = self.with_connection(|connection| {
            let project = projects::find(connection, id)?;
            let root = Path::new(&project.path);
            self.path_policy(connection)?.validate_root(root)?;
            if !project.git_enabled {
                return Err(MemoryError::InvalidConsent);
            }
            Ok((project, self.control.epoch()))
        })?;
        let started = Instant::now();
        let snapshot = project_git::snapshot(
            Path::new(&project.path),
            self.project_home()?,
            project.git_messages,
            include_worktree,
        );
        metrics::record(Timing::GitRead, started);
        let now = db::utc_now_ms()?;
        self.with_connection(|connection| {
            if epoch != self.control.epoch() {
                return Err(MemoryError::InvalidConsent);
            }
            self.path_policy(connection)?
                .validate_root(Path::new(&project.path))?;
            let settings = repository::preferences(connection)?;
            if settings.enabled && !settings.paused {
                let tx = connection.transaction()?;
                projects::apply_snapshot(&tx, &project, &snapshot, now)?;
                tx.commit()?;
            }
            Ok(())
        })?;
        Ok(ProjectGit {
            state: snapshot.state.into(),
            branch: snapshot.branch,
            staged_files: snapshot.staged_files,
            commits: snapshot.commits,
            checked_at_utc_ms: now,
            last_success_at_utc_ms: matches!(snapshot.state, "ready" | "detached" | "unborn")
                .then_some(now)
                .or(project.git_ok_at_utc_ms),
            worktree: snapshot.worktree,
        })
    }

    pub(crate) fn poll_project_git(&self, epoch: u64, now: i64) -> MemoryResult<bool> {
        let Ok(_read) = self.git_monitor.try_lock() else {
            return Ok(false);
        };
        let candidate = self.with_connection(|connection| {
            let preferences = repository::preferences(connection)?;
            if !preferences.enabled
                || preferences.paused
                || self.control.epoch() != epoch
                || self.control.stopped()
            {
                return Ok(None);
            }
            Ok(
                projects::next_git(connection, now.saturating_sub(20_000))?.map(|project| {
                    let allowed = self
                        .path_policy(connection)
                        .and_then(|policy| policy.validate_root(Path::new(&project.path)))
                        .is_ok();
                    (project, allowed)
                }),
            )
        })?;
        let Some((project, allowed)) = candidate else {
            return Ok(false);
        };
        let started = Instant::now();
        let snapshot = if allowed {
            project_git::snapshot(
                Path::new(&project.path),
                self.project_home()?,
                project.git_messages,
                project
                    .worktree_checked_at_utc_ms
                    .is_none_or(|checked| now.saturating_sub(checked) >= 120_000),
            )
        } else {
            project_git::Snapshot {
                state: "metadataUnavailable",
                branch: None,
                commits: vec![],
                staged_files: None,
                worktree: None,
            }
        };
        if allowed {
            metrics::record(Timing::GitRead, started);
        }
        self.with_connection(|connection| {
            if self.control.epoch() != epoch || self.control.stopped() {
                return Ok(false);
            }
            let tx = connection.transaction()?;
            let changed = projects::apply_snapshot(&tx, &project, &snapshot, now)?;
            tx.commit()?;
            Ok(changed)
        })
    }
}
