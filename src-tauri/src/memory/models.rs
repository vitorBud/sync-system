use serde::{Deserialize, Serialize};

pub(crate) const SCHEMA_VERSION: i32 = 6;
pub(crate) const CONSENT_VERSION: u16 = 1;
pub(crate) const COLLECTOR_CONSENT_VERSION: u16 = 1;
pub(super) const DAY_MS: i64 = 86_400_000;
pub(super) const MAX_DATE_MS: i64 = 8_640_000_000_000_000;

pub(crate) type MemoryResult<T> = Result<T, MemoryError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub(crate) enum MemoryError {
    StorageUnavailable,
    Database,
    /// A cópia de segurança antes da migração não pôde ser feita. O banco não foi alterado.
    BackupFailed,
    RestoreFailed,
    InvalidSchema,
    UnsupportedSchema {
        found: i32,
        supported: i32,
    },
    Initializing,
    InvalidConsent,
    MemoryDisabled,
    InvalidRetention,
    InvalidHistoryQuery,
    InvalidIndexQuery,
    IndexSourceLimit,
    IndexSourceUnavailable,
    InvalidProject,
    ProjectLimit,
    ProjectActionUnavailable,
    InvalidFolder,
    FolderLimit,
    FolderOverlap,
    FolderUnavailable,
    FolderPermissionRequired,
    /// Pasta grande demais: a do usuário inteira ou um disco inteiro.
    FolderRoot,
    FolderProtected,
    FolderLinked,
    FolderExcluded,
    FolderOutsideHome,
    /// Está em outro disco fixo e a pessoa não autorizou isso.
    FolderOtherDisk,
    FolderNotFixed,
    CollectorUnavailable,
    InvalidExclusion,
    DuplicateExclusion,
    ConfirmationRequired,
    Clock,
    Forbidden,
}

impl MemoryError {
    /// A pasta autorizada não pode ser lida agora, ao contrário de uma falha do banco.
    pub(super) fn about_folder(&self) -> bool {
        matches!(
            self,
            Self::InvalidFolder
                | Self::FolderUnavailable
                | Self::FolderPermissionRequired
                | Self::FolderRoot
                | Self::FolderProtected
                | Self::FolderLinked
                | Self::FolderExcluded
                | Self::FolderOutsideHome
                | Self::FolderOtherDisk
                | Self::FolderNotFixed
        )
    }
}

impl From<rusqlite::Error> for MemoryError {
    fn from(_: rusqlite::Error) -> Self {
        // SQLite diagnostics can contain local paths or values from the database.
        Self::Database
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceIdentity {
    pub(super) id: String,
    pub(super) created_at_utc_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preferences {
    pub(super) enabled: bool,
    pub(super) paused: bool,
    pub(super) consent_version: Option<u16>,
    pub(super) consented_at_utc_ms: Option<i64>,
    pub(super) retention_days: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordCounts {
    pub(super) activity_events: u64,
    pub(super) usage_sessions: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(crate) enum DatabaseStatus {
    Initializing,
    Available {
        #[serde(rename = "schemaVersion")]
        schema_version: i32,
    },
    Unavailable {
        reason: MemoryError,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryStatus {
    pub(super) database: DatabaseStatus,
    pub(super) enabled: bool,
    pub(super) paused: bool,
    pub(super) collection_available: bool,
    pub(super) required_consent_version: u16,
    pub(super) collectors: Vec<CollectorStatus>,
    pub(super) active_application: Option<ActiveApplication>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CollectorKind {
    Applications,
    Files,
    Downloads,
}

impl CollectorKind {
    pub(super) fn index(self) -> usize {
        match self {
            Self::Applications => 0,
            Self::Files => 1,
            Self::Downloads => 2,
        }
    }
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Applications => "applications",
            Self::Files => "files",
            Self::Downloads => "downloads",
        }
    }
    pub(super) fn from_storage(value: &str) -> MemoryResult<Self> {
        match value {
            "applications" => Ok(Self::Applications),
            "files" => Ok(Self::Files),
            "downloads" => Ok(Self::Downloads),
            _ => Err(MemoryError::InvalidSchema),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CollectorState {
    Disabled,
    AwaitingConsent,
    Initializing,
    Recording,
    Idle,
    Paused,
    Unavailable,
    PermissionRequired,
    Error,
    NoFolders,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CollectorStatus {
    pub(super) kind: CollectorKind,
    pub(super) authorized: bool,
    pub(super) state: CollectorState,
    pub(super) required_consent_version: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveApplication {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) started_at_utc_ms: i64,
    pub(super) last_activity_at_utc_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WatchedFolder {
    pub(super) id: String,
    pub(super) path: String,
    pub(super) kind: CollectorKind,
    pub(super) enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileLocation {
    pub(super) path: String,
    pub(super) exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ExclusionKind {
    App,
    Folder,
}

impl ExclusionKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Folder => "folder",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exclusion {
    pub(super) kind: ExclusionKind,
    pub(super) value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RecordKind {
    Event,
    Session,
}

impl RecordKind {
    pub(super) fn sort_order(self) -> i64 {
        match self {
            Self::Event => 0,
            Self::Session => 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct HistoryCursor {
    pub(super) started_at_utc_ms: i64,
    pub(super) kind: RecordKind,
    pub(super) id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct HistoryQuery {
    pub(super) from_utc_ms: i64,
    pub(super) to_utc_ms: i64,
    pub(super) limit: u16,
    pub(super) after: Option<HistoryCursor>,
}

impl HistoryQuery {
    pub(super) fn validate(&self) -> MemoryResult<()> {
        let period = self.from_utc_ms..self.to_utc_ms;
        if self.from_utc_ms < 0
            || self.to_utc_ms > MAX_DATE_MS
            || period.is_empty()
            || self.to_utc_ms - self.from_utc_ms > 32 * DAY_MS
            || !(1..=100).contains(&self.limit)
            || self.after.as_ref().is_some_and(|cursor| {
                !period.contains(&cursor.started_at_utc_ms) || cursor.id.len() != 36
            })
        {
            return Err(MemoryError::InvalidHistoryQuery);
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryRecord {
    #[serde(flatten)]
    pub(super) cursor: HistoryCursor,
    pub(super) ended_at_utc_ms: Option<i64>,
    pub(super) category: Option<String>,
    pub(super) record_type: Option<String>,
    pub(super) source: Option<String>,
    pub(super) local_device: bool,
    pub(super) title: Option<String>,
    pub(super) device_id: String,
    pub(super) project_id: Option<String>,
    pub(super) project_name: Option<String>,
    pub(super) file_key: Option<String>,
    pub(super) git_branch: Option<String>,
    pub(super) commit_hash: Option<String>,
    pub(super) committed_at_utc_ms: Option<i64>,
    pub(super) previous_git_branch: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryPage {
    pub(super) records: Vec<HistoryRecord>,
    pub(super) next_cursor: Option<HistoryCursor>,
}
