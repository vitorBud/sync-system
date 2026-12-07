use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use rusqlite::{Connection, TransactionBehavior};

use super::{
    db,
    models::{
        DatabaseStatus, DeviceIdentity, Exclusion, HistoryPage, HistoryQuery, MemoryError,
        MemoryResult, MemoryStatus, Preferences, RecordCounts, CONSENT_VERSION, SCHEMA_VERSION,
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
}

impl MemoryService {
    pub(crate) fn new() -> Self {
        Self {
            database: Arc::new(Mutex::new(Database::Initializing)),
        }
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
        }
        Self::snapshot(&state)
    }

    pub(crate) fn status(&self) -> MemoryResult<MemoryStatus> {
        let state = self.lock()?;
        Self::snapshot(&state)
    }

    fn snapshot(state: &Database) -> MemoryResult<MemoryStatus> {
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
        Ok(MemoryStatus {
            database,
            enabled,
            paused,
            collection_available: false,
            required_consent_version: CONSENT_VERSION,
        })
    }

    fn with_connection<T>(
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

    pub(crate) fn preferences(&self) -> MemoryResult<Preferences> {
        self.with_connection(|connection| repository::preferences(connection))
    }

    pub(crate) fn counts(&self) -> MemoryResult<RecordCounts> {
        self.with_connection(|connection| repository::counts(connection))
    }

    pub(crate) fn history(&self, query: HistoryQuery) -> MemoryResult<HistoryPage> {
        query.validate()?;
        self.with_connection(|connection| repository::history(connection, query))
    }

    pub(crate) fn enable(&self, accepted: bool, version: u16) -> MemoryResult<Preferences> {
        if !accepted || version != CONSENT_VERSION {
            return Err(MemoryError::InvalidConsent);
        }
        self.with_connection(|connection| {
            let current = repository::preferences(connection)?;
            if current.enabled && current.consent_version == Some(version) {
                return Ok(current);
            }
            repository::enable(connection, version, db::utc_now_ms()?)?;
            repository::preferences(connection)
        })
    }

    pub(crate) fn disable(&self) -> MemoryResult<Preferences> {
        self.with_connection(|connection| {
            repository::disable(connection)?;
            repository::preferences(connection)
        })
    }

    pub(crate) fn set_paused(&self, paused: bool) -> MemoryResult<Preferences> {
        self.with_connection(|connection| {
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
            Ok(preferences)
        })
    }

    pub(crate) fn exclusions(&self) -> MemoryResult<Vec<Exclusion>> {
        self.with_connection(|connection| repository::exclusions(connection))
    }

    pub(crate) fn add_exclusion(&self, exclusion: Exclusion) -> MemoryResult<Exclusion> {
        let exclusion = privacy::normalize_exclusion(exclusion)?;
        self.with_connection(|connection| repository::add_exclusion(connection, &exclusion))?;
        Ok(exclusion)
    }

    pub(crate) fn remove_exclusion(&self, exclusion: Exclusion) -> MemoryResult<bool> {
        let exclusion = privacy::normalize_exclusion(exclusion)?;
        self.with_connection(|connection| repository::remove_exclusion(connection, &exclusion))
    }

    pub(crate) fn clear_history(&self, confirmed: bool) -> MemoryResult<RecordCounts> {
        if !confirmed {
            return Err(MemoryError::ConfirmationRequired);
        }
        self.with_connection(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let deleted = repository::clear(&transaction)?;
            transaction.commit()?;
            Ok(deleted)
        })
    }
}
