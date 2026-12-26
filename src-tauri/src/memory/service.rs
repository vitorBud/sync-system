use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::{
    collection_store,
    collectors::{self, application, filesystem, Control, KINDS},
    db, insights,
    models::{
        CollectorKind, CollectorState, CollectorStatus, DatabaseStatus, DeviceIdentity, Exclusion,
        FileLocation, HistoryPage, HistoryQuery, MemoryError, MemoryResult, MemoryStatus,
        Preferences, RecordCounts, COLLECTOR_CONSENT_VERSION, CONSENT_VERSION, SCHEMA_VERSION,
    },
    privacy, repository,
};

enum Database {
    Initializing,
    Available(Connection),
    Unavailable(MemoryError),
}

#[derive(Clone)]
pub(crate) struct MemoryService {
    database: Arc<Mutex<Database>>,
    pub(super) control: Arc<Control>,
    pub(super) home: Option<PathBuf>,
    pub(super) git_monitor: Arc<Mutex<()>>,
}

impl MemoryService {
    pub(crate) fn new() -> Self {
        Self {
            database: Arc::new(Mutex::new(Database::Initializing)),
            control: Arc::default(),
            home: None,
            git_monitor: Arc::default(),
        }
    }

    pub(super) fn with_home(mut self, home: Option<PathBuf>) -> Self {
        self.home = home;
        self
    }

    fn lock(&self) -> MemoryResult<MutexGuard<'_, Database>> {
        self.database.lock().map_err(|_| MemoryError::Database)
    }

    // Synchronous domain operations. The startup and IPC adapters schedule them on blocking workers.
    pub(crate) fn initialize(
        &self,
        directory: MemoryResult<PathBuf>,
    ) -> MemoryResult<MemoryStatus> {
        let mut state = self.lock()?;
        if !matches!(*state, Database::Available(_)) {
            *state = match directory.and_then(|path| db::open(&path)) {
                Ok(connection) => Database::Available(connection),
                Err(reason) => Database::Unavailable(reason),
            };
            self.control.invalidate();
        }
        self.snapshot(&state)
    }

    /// Uma revogação já vale antes desta limpeza. Se ela falhar, a cópia expira em 30 dias.
    pub(super) fn forget_copies(&self) {
        let _ = self.with_connection(|connection| db::forget_copies(connection));
    }

    /// Troca um banco que não abre por uma cópia de segurança e tenta abrir de novo.
    pub(crate) fn restore_copy(&self, directory: &Path, id: &str) -> MemoryResult<MemoryStatus> {
        self.replace(directory, || db::restore(directory, id))
    }

    /// Recomeça vazio e desligado. Só um arquivo danificado pode ser trocado assim.
    pub(crate) fn start_over(&self, directory: &Path) -> MemoryResult<MemoryStatus> {
        self.replace(directory, || db::start_over(directory))
    }

    fn replace(
        &self,
        directory: &Path,
        change: impl FnOnce() -> MemoryResult<()>,
    ) -> MemoryResult<MemoryStatus> {
        {
            let state = self.lock()?;
            if !matches!(*state, Database::Unavailable(_)) {
                return Err(MemoryError::RestoreFailed);
            }
            change()?;
        }
        self.initialize(Ok(directory.to_owned()))
    }

    pub(crate) fn status(&self) -> MemoryResult<MemoryStatus> {
        let state = self.lock()?;
        self.snapshot(&state)
    }

    fn snapshot(&self, state: &Database) -> MemoryResult<MemoryStatus> {
        let (database, enabled, paused) = match state {
            Database::Initializing => (DatabaseStatus::Initializing, false, false),
            Database::Unavailable(reason) => (
                DatabaseStatus::Unavailable {
                    reason: reason.clone(),
                },
                false,
                false,
            ),
            Database::Available(connection) => {
                let preferences = repository::preferences(connection)?;
                (
                    DatabaseStatus::Available {
                        schema_version: SCHEMA_VERSION,
                    },
                    preferences.enabled,
                    preferences.paused,
                )
            }
        };
        let ready = matches!(database, DatabaseStatus::Available { .. });
        let live = self.control.live(self.control.epoch());
        let permissions = match state {
            Database::Available(connection) => collection_store::permissions(connection)?,
            _ => [(false, false); 3],
        };
        let collectors = KINDS
            .into_iter()
            .map(|kind| {
                let (authorized, accepted) = permissions[kind.index()];
                let state = if !collectors::supported() {
                    CollectorState::Unavailable
                } else if !ready {
                    CollectorState::Initializing
                } else if !enabled || (accepted && !authorized) {
                    CollectorState::Disabled
                } else if !authorized {
                    CollectorState::AwaitingConsent
                } else if paused {
                    CollectorState::Paused
                } else if self.control.worker_failed() {
                    CollectorState::Error
                } else {
                    live.as_ref().map_or(CollectorState::Initializing, |state| {
                        state.states[kind.index()]
                    })
                };
                CollectorStatus {
                    kind,
                    authorized,
                    state,
                    required_consent_version: COLLECTOR_CONSENT_VERSION,
                }
            })
            .collect();
        Ok(MemoryStatus {
            database,
            enabled,
            paused,
            collection_available: ready && collectors::supported(),
            collectors,
            active_application: if enabled && !paused && permissions[0].0 {
                live.and_then(|live| live.active)
            } else {
                None
            },
            required_consent_version: CONSENT_VERSION,
        })
    }

    pub(super) fn with_connection<T>(
        &self,
        run: impl FnOnce(&mut Connection) -> MemoryResult<T>,
    ) -> MemoryResult<T> {
        match &mut *self.lock()? {
            Database::Initializing => Err(MemoryError::Initializing),
            Database::Unavailable(reason) => Err(reason.clone()),
            Database::Available(connection) => run(connection),
        }
    }

    pub(crate) fn identity(&self) -> MemoryResult<DeviceIdentity> {
        self.with_connection(|connection| repository::identity(connection))
    }

    pub(crate) fn installation_id(&self) -> MemoryResult<String> {
        self.identity().map(|identity| identity.id)
    }

    pub(crate) fn preferences(&self) -> MemoryResult<Preferences> {
        self.with_connection(|connection| repository::preferences(connection))
    }

    pub(crate) fn counts(&self) -> MemoryResult<RecordCounts> {
        self.with_connection(|connection| repository::counts(connection))
    }

    pub(crate) fn history(&self, query: HistoryQuery) -> MemoryResult<HistoryPage> {
        self.search(query, insights::Filter::default())
    }

    pub(crate) fn search(
        &self,
        query: HistoryQuery,
        filter: insights::Filter,
    ) -> MemoryResult<HistoryPage> {
        self.with_connection(|connection| insights::history(connection, query, &filter))
    }

    pub(crate) fn enabled(&self) -> bool {
        self.preferences()
            .is_ok_and(|preferences| preferences.enabled)
    }

    /// Totais de hoje em uma frase, sem nomes: ela pode aparecer na tela bloqueada.
    pub(crate) fn today(&self, minutes: i64) -> MemoryResult<String> {
        if !self.enabled() {
            return Err(MemoryError::MemoryDisabled);
        }
        let now = db::utc_now_ms()?;
        let query = HistoryQuery {
            from_utc_ms: now - minutes * 60_000,
            to_utc_ms: now + 1,
            limit: 1,
            after: None,
        };
        Ok(self.summary(query, insights::Filter::default())?.sentence())
    }

    pub(crate) fn summary(
        &self,
        query: HistoryQuery,
        filter: insights::Filter,
    ) -> MemoryResult<insights::Summary> {
        self.with_connection(|connection| insights::summary(connection, &query, &filter))
    }

    pub(super) fn change_privacy<T>(
        &self,
        operation: impl FnOnce(&Transaction<'_>) -> MemoryResult<T>,
    ) -> MemoryResult<T> {
        self.with_connection(|connection| {
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let result = operation(&tx)?;
            if let Some(active) = self
                .control
                .live(self.control.epoch())
                .and_then(|live| live.active)
            {
                collection_store::checkpoint(&tx, &active.id, active.last_activity_at_utc_ms)?;
            }
            collection_store::close_open(&tx)?;
            tx.commit()?;
            self.control.invalidate();
            Ok(result)
        })
    }

    #[cfg(test)]
    pub(crate) fn watched_folders(&self) -> MemoryResult<Vec<super::models::WatchedFolder>> {
        self.with_connection(|connection| collection_store::folders(connection))
    }

    #[cfg(test)]
    pub(crate) fn authorize_folder(
        &self,
        path: &Path,
        kind: CollectorKind,
    ) -> MemoryResult<Vec<super::models::WatchedFolder>> {
        if !collectors::supported() || kind == CollectorKind::Applications {
            return Err(MemoryError::CollectorUnavailable);
        }
        let home = self.home.as_deref().ok_or(MemoryError::FolderUnavailable)?;
        let path = filesystem::validate_folder(path, home)?;
        self.change_privacy(|tx| {
            let policy = collection_store::policy(tx, self.home.clone())?;
            policy.files.validate_root(&path)?;
            collection_store::add_folder(tx, &path, kind, db::utc_now_ms()?)?;
            collection_store::folders(tx)
        })
    }

    #[cfg(test)]
    pub(crate) fn revoke_folder(
        &self,
        id: &str,
    ) -> MemoryResult<Vec<super::models::WatchedFolder>> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(MemoryError::InvalidFolder);
        }
        let folders = self.change_privacy(|tx| {
            collection_store::remove_folder(tx, id)?;
            collection_store::folders(tx)
        })?;
        self.forget_copies();
        Ok(folders)
    }

    pub(crate) fn set_collector(
        &self,
        kind: CollectorKind,
        enabled: bool,
        accepted: bool,
        version: u16,
    ) -> MemoryResult<MemoryStatus> {
        if enabled && (!accepted || version != COLLECTOR_CONSENT_VERSION) {
            return Err(MemoryError::InvalidConsent);
        }
        if enabled && !collectors::supported() {
            return Err(MemoryError::CollectorUnavailable);
        }
        self.change_privacy(|tx| {
            collection_store::set_permission(tx, kind, enabled, db::utc_now_ms()?)
        })?;
        self.status()
    }

    pub(crate) fn record_location(&self, id: &str) -> MemoryResult<Option<FileLocation>> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Ok(None);
        }
        self.with_connection(|connection| {
            collection_store::location(connection, id, self.home.clone())
        })
    }

    pub(super) fn policy(&self, epoch: u64) -> MemoryResult<Option<collection_store::Policy>> {
        self.with_connection(|connection| {
            if self.control.epoch() != epoch || self.control.stopped() {
                return Ok(None);
            }
            collection_store::policy(connection, self.home.clone()).map(Some)
        })
    }

    pub(super) fn write_samples(
        &self,
        epoch: u64,
        policy: &collection_store::Policy,
        applications: &[application::Change],
        files: &[filesystem::Entry],
        now: i64,
    ) -> MemoryResult<Option<(MemoryResult<bool>, MemoryResult<bool>)>> {
        self.with_connection(|connection| {
            if self.control.epoch() != epoch || self.control.stopped() {
                return Ok(None);
            }
            let apps = (|| {
                if applications.is_empty() || !policy.files.allowed[0] {
                    return Ok(false);
                }
                let tx = connection.transaction()?;
                let changed =
                    collection_store::app_changes(&tx, applications, &policy.excluded_apps)?;
                tx.commit()?;
                Ok(changed)
            })();
            let files = (|| {
                if files.is_empty() {
                    return Ok(false);
                }
                let tx = connection.transaction()?;
                let changed = collection_store::store_files(&tx, files, &policy.files, now)?;
                tx.commit()?;
                Ok(changed)
            })();
            Ok(Some((apps, files)))
        })
    }

    pub(super) fn finish_sessions(&self, changes: &[application::Change]) -> MemoryResult<()> {
        self.with_connection(|connection| {
            let tx = connection.transaction()?;
            for change in changes {
                if let application::Change::Close(session) = change {
                    collection_store::checkpoint(&tx, &session.id, session.evidence)?;
                }
            }
            collection_store::close_open(&tx)?;
            tx.commit()?;
            Ok(())
        })
    }

    pub(super) fn maintain_retention(&self, now: i64) -> MemoryResult<bool> {
        self.with_connection(|connection| {
            let Some(days) = repository::preferences(connection)?.retention_days else {
                return Ok(false);
            };
            let tx = connection.transaction()?;
            let count = repository::expire(&tx, now, days)?;
            tx.commit()?;
            Ok(count != 0)
        })
    }

    pub(crate) fn enable(&self, accepted: bool, version: u16) -> MemoryResult<Preferences> {
        if !accepted || version != CONSENT_VERSION {
            return Err(MemoryError::InvalidConsent);
        }
        self.change_privacy(|connection| {
            let current = repository::preferences(connection)?;
            if current.enabled && current.consent_version == Some(version) {
                return Ok(current);
            }
            repository::enable(connection, version, db::utc_now_ms()?)?;
            repository::preferences(connection)
        })
    }

    pub(crate) fn disable(&self) -> MemoryResult<Preferences> {
        self.change_privacy(|connection| {
            repository::disable(connection)?;
            repository::preferences(connection)
        })
    }

    pub(crate) fn set_paused(&self, paused: bool) -> MemoryResult<Preferences> {
        self.change_privacy(|connection| {
            repository::set_paused(connection, paused)?;
            repository::preferences(connection)
        })
    }

    pub(crate) fn set_retention(&self, days: Option<u16>) -> MemoryResult<Preferences> {
        privacy::validate_retention(days)?;
        self.with_connection(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            repository::set_retention(&transaction, days)?;
            if let Some(days) = days {
                repository::expire(&transaction, db::utc_now_ms()?, days)?;
            }
            let preferences = repository::preferences(&transaction)?;
            transaction.commit()?;
            if days.is_some() {
                let _ = db::forget_copies(connection);
            }
            Ok(preferences)
        })
    }

    pub(crate) fn exclusions(&self) -> MemoryResult<Vec<Exclusion>> {
        self.with_connection(|connection| repository::exclusions(connection))
    }

    pub(crate) fn add_exclusion(&self, exclusion: Exclusion) -> MemoryResult<Exclusion> {
        let exclusion = privacy::normalize_exclusion(exclusion)?;
        let exclusion = privacy::canonical_folder_exclusion(&exclusion).unwrap_or(exclusion);
        self.change_privacy(|connection| repository::add_exclusion(connection, &exclusion))?;
        Ok(exclusion)
    }

    pub(crate) fn remove_exclusion(&self, exclusion: Exclusion) -> MemoryResult<bool> {
        let exclusion = privacy::normalize_exclusion(exclusion)?;
        let canonical = privacy::canonical_folder_exclusion(&exclusion);
        self.change_privacy(|connection| {
            if repository::remove_exclusion(connection, &exclusion)? {
                return Ok(true);
            }
            match canonical {
                Some(candidate) if candidate.value != exclusion.value => {
                    repository::remove_exclusion(connection, &candidate)
                }
                _ => Ok(false),
            }
        })
    }

    pub(crate) fn clear_history(&self, confirmed: bool) -> MemoryResult<RecordCounts> {
        if !confirmed {
            return Err(MemoryError::ConfirmationRequired);
        }
        let counts = self.change_privacy(repository::clear)?;
        // Quem apaga o histórico precisa saber se uma cópia dele continuou no disco.
        self.with_connection(|connection| db::forget_copies(connection))?;
        Ok(counts)
    }
}
