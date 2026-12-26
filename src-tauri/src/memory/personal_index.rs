use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rusqlite::{named_params, params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    collection_store,
    collectors::filesystem,
    db,
    models::{MemoryError, MemoryResult},
    repository,
    service::MemoryService,
};
use crate::core::actions::queries::{Found, Topic};

mod inventory;
mod worker;
pub(super) use worker::run;
#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) use worker::{connect_test_file_change, connect_test_index};

const CONSENT: u16 = 1;
const MAX_FOLDERS: usize = 24;
const MAX_PAGE: usize = 48;
const MAX_ENTRIES: usize = 50_000;
/// Somando todas as pastas. Mantém a busca rápida e o banco em centenas de megabytes.
const MAX_TOTAL: usize = 300_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum IndexKind {
    Files,
    Applications,
    Device,
    Games,
}

impl IndexKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Applications => "applications",
            Self::Device => "device",
            Self::Games => "games",
        }
    }
    fn read(value: &str) -> rusqlite::Result<Self> {
        match value {
            "files" => Ok(Self::Files),
            "applications" => Ok(Self::Applications),
            "device" => Ok(Self::Device),
            "games" => Ok(Self::Games),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Files => "Arquivos",
            Self::Applications => "Aplicativos instalados",
            Self::Device => "Informações do computador",
            Self::Games => "Biblioteca de jogos",
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexSource {
    id: String,
    kind: IndexKind,
    label: String,
    root: Option<String>,
    #[serde(skip)]
    generation: i64,
    state: String,
    reconciliation_pending: bool,
    scanned: i64,
    updated_at_utc_ms: Option<i64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum IndexAction {
    Refresh,
    Pause,
    Cancel,
    Revoke,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IndexQuery {
    #[serde(default)]
    term: String,
    kind: Option<IndexKind>,
    project_id: Option<String>,
    device_id: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

impl IndexQuery {
    pub(super) fn simple(term: &str, kind: IndexKind, limit: usize) -> Self {
        Self {
            term: term.to_owned(),
            kind: Some(kind),
            limit: Some(limit),
            ..Self::default()
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexPage {
    entities: Vec<Entity>,
    next_offset: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entity {
    id: String,
    kind: IndexKind,
    source_id: String,
    source_label: String,
    name: String,
    extension: Option<String>,
    byte_size: Option<i64>,
    created_at_utc_ms: Option<i64>,
    modified_at_utc_ms: Option<i64>,
    discovered_at_utc_ms: i64,
    observed_at_utc_ms: i64,
    available: bool,
    device_id: String,
    project_id: Option<String>,
    project_name: Option<String>,
    metadata: serde_json::Value,
    revision: i64,
}

impl IndexPage {
    pub(super) fn into_entities(self) -> impl Iterator<Item = Entity> {
        self.entities.into_iter()
    }
}

impl Entity {
    pub(super) fn found(self, topic: Topic) -> Found {
        Found {
            topic,
            id: self.id,
            title: self.name,
            detail: None,
            place: (self.kind == IndexKind::Files).then_some(self.source_label),
            project: self.project_name,
            owner: None,
            observed_at_utc_ms: self.modified_at_utc_ms.unwrap_or(self.observed_at_utc_ms),
            copied_at_utc_ms: None,
            available: Some(self.available),
            revision: Some(self.revision),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IndexDetail {
    entity: Entity,
    location: Option<String>,
    availability: &'static str,
    relations: Vec<Relation>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Relation {
    id: String,
    from_id: String,
    to_id: String,
    kind: &'static str,
    nature: &'static str,
    evidence: &'static str,
    observed_at_utc_ms: i64,
    device_id: String,
}

struct Entry {
    key: String,
    name: String,
    relative: Option<String>,
    path_key: Option<String>,
    native_key: Option<String>,
    extension: Option<String>,
    bytes: Option<i64>,
    created: Option<i64>,
    modified: Option<i64>,
    metadata: serde_json::Value,
}

impl Entry {
    fn inventory(key: String, name: String, metadata: serde_json::Value) -> Self {
        Self {
            key,
            name,
            relative: None,
            path_key: None,
            native_key: None,
            extension: None,
            bytes: None,
            created: None,
            modified: None,
            metadata,
        }
    }
}

fn source(row: &Row<'_>) -> rusqlite::Result<IndexSource> {
    Ok(IndexSource {
        id: row.get(0)?,
        kind: IndexKind::read(row.get_ref(1)?.as_str()?)?,
        label: row.get(2)?,
        root: row.get(3)?,
        generation: row.get(4)?,
        state: row.get(5)?,
        scanned: row.get(6)?,
        updated_at_utc_ms: row.get(7)?,
        reconciliation_pending: row.get(8)?,
    })
}

const SOURCES: &str = "SELECT id,kind,label,root,generation,state,scanned,updated_at_utc_ms,
    reconcile_after_utc_ms IS NOT NULL FROM memory_index_sources";
const ENTITIES: &str = "
    WITH eligible AS (
        SELECT e.*, s.kind, s.label AS source_label, m.local_device_id AS device,
            e.available AND s.state<>'unavailable' AS live,
            (SELECT p.id FROM memory_projects p WHERE p.revoked=0
             AND memory_under(e.path_key,p.path_key)
             AND NOT EXISTS (SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
                AND memory_under(p.path_key,memory_file_key('',x.value)))
             ORDER BY length(p.path_key) DESC LIMIT 1) AS project
        FROM memory_index_entities e JOIN memory_index_sources s ON s.id=e.source_id
        CROSS JOIN memory_settings m
        WHERE m.singleton=1 AND NOT EXISTS (
            SELECT 1 FROM privacy_exclusions x WHERE
            (x.kind='folder' AND memory_under(e.path_key,memory_file_key('',x.value)))
            OR (x.kind='app' AND s.kind='applications'
              AND (lower(e.name)=lower(x.value) OR lower(e.entry_key)=lower(x.value)
                OR CASE WHEN json_valid(e.metadata)
                   THEN lower(json_extract(e.metadata,'$.identifier'))=lower(x.value) END))
        )
    )
    SELECT e.id,e.kind,e.source_id,e.source_label,e.name,e.extension,e.byte_size,
      e.created_at_utc_ms,e.modified_at_utc_ms,e.discovered_at_utc_ms,e.observed_at_utc_ms,
      e.live,e.device,e.project,p.name,e.metadata, e.revision
    FROM eligible e LEFT JOIN memory_projects p ON p.id=e.project";

fn entity(row: &Row<'_>) -> rusqlite::Result<Entity> {
    let extra: String = row.get(15)?;
    Ok(Entity {
        id: row.get(0)?,
        kind: IndexKind::read(row.get_ref(1)?.as_str()?)?,
        source_id: row.get(2)?,
        source_label: row.get(3)?,
        name: row.get(4)?,
        extension: row.get(5)?,
        byte_size: row.get(6)?,
        created_at_utc_ms: row.get(7)?,
        modified_at_utc_ms: row.get(8)?,
        discovered_at_utc_ms: row.get(9)?,
        observed_at_utc_ms: row.get(10)?,
        available: row.get(11)?,
        device_id: row.get(12)?,
        project_id: row.get(13)?,
        project_name: row.get(14)?,
        metadata: serde_json::from_str(&extra).unwrap_or(serde_json::Value::Null),
        revision: row.get(16)?,
    })
}

fn validate_id(id: &str) -> MemoryResult<()> {
    Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| MemoryError::InvalidIndexQuery)
}

// Normalize common Portuguese diacritics as well as case in the searchable metadata.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|letter| match letter {
            'á' | 'à' | 'ã' | 'â' | 'ä' => Some('a'),
            'é' | 'ê' | 'è' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'õ' | 'ô' | 'ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            '\u{0300}'..='\u{036f}' => None,
            letter => Some(letter),
        })
        .collect()
}

fn get_source(connection: &Connection, id: &str) -> MemoryResult<IndexSource> {
    connection
        .query_row(&format!("{SOURCES} WHERE id=?1"), [id], source)
        .optional()?
        .ok_or(MemoryError::IndexSourceUnavailable)
}

pub(super) fn list_sources(connection: &Connection) -> MemoryResult<Vec<IndexSource>> {
    let mut statement =
        connection.prepare_cached(&format!("{SOURCES} ORDER BY authorized_at_utc_ms,id"))?;
    let rows = statement.query_map([], source)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn folder_label(root: &Path) -> String {
    root.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Pasta autorizada")
        .to_owned()
}

/// Inclui uma pasta já validada. A mesma pasta não vira duas fontes.
pub(super) fn add_folder(tx: &Connection, root: &Path) -> MemoryResult<IndexSource> {
    let key = filesystem::path_key(root);
    let existing = list_sources(tx)?;
    let mut count = 0;
    for source in &existing {
        let Some(other) = source.root.as_deref().map(Path::new) else {
            continue;
        };
        let other = filesystem::path_key(other);
        if other == key {
            return Ok(source.clone());
        }
        if filesystem::under(&key, &other) || filesystem::under(&other, &key) {
            return Err(MemoryError::FolderOverlap);
        }
        count += 1;
    }
    if count >= MAX_FOLDERS {
        return Err(MemoryError::IndexSourceLimit);
    }
    let path = root.to_str().ok_or(MemoryError::InvalidFolder)?;
    insert_source(
        tx,
        IndexKind::Files,
        &folder_label(root),
        Some((path, &key)),
    )
}

fn insert_source(
    tx: &Connection,
    kind: IndexKind,
    label: &str,
    folder: Option<(&str, &str)>,
) -> MemoryResult<IndexSource> {
    let id = Uuid::new_v4().to_string();
    let (root, key) = folder.unzip();
    tx.execute(
        "INSERT INTO memory_index_sources
        (id,kind,label,root,root_key,consent_version,authorized_at_utc_ms,state)
        VALUES (?1,?2,?3,?4,?5,?6,?7,'queued')",
        params![
            id,
            kind.as_str(),
            label,
            root,
            key,
            CONSENT,
            db::utc_now_ms()?
        ],
    )?;
    get_source(tx, &id)
}

/// Subpastas que a última indexação deixou de fora, agrupadas por motivo.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skipped {
    reason: String,
    total: i64,
    examples: Vec<String>,
}

pub(super) fn skipped(connection: &Connection) -> MemoryResult<HashMap<String, Vec<Skipped>>> {
    let mut statement = connection.prepare_cached(
        "SELECT source_id,reason,total,examples FROM memory_index_skipped ORDER BY source_id,total DESC,reason",
    )?;
    let mut rows = statement.query([])?;
    let mut result = HashMap::<_, Vec<_>>::new();
    while let Some(row) = rows.next()? {
        result.entry(row.get(0)?).or_default().push(Skipped {
            reason: row.get(1)?,
            total: row.get(2)?,
            examples: serde_json::from_str(row.get_ref(3)?.as_str().unwrap_or("[]"))
                .unwrap_or_default(),
        });
    }
    Ok(result)
}

impl IndexSource {
    pub(super) fn id(&self) -> &str {
        &self.id
    }
    pub(super) fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }
}

impl MemoryService {
    pub(crate) fn index_sources(&self) -> MemoryResult<Vec<IndexSource>> {
        self.with_connection(|connection| list_sources(connection))
    }

    pub(crate) fn authorize_index(
        &self,
        kind: IndexKind,
        selected: Option<&Path>,
        accepted: bool,
        version: u16,
    ) -> MemoryResult<IndexSource> {
        if !accepted || version != CONSENT {
            return Err(MemoryError::InvalidConsent);
        }
        self.with_connection(|connection| {
            let settings = repository::preferences(connection)?;
            if !settings.enabled {
                return Err(MemoryError::MemoryDisabled);
            }
            let tx = connection.transaction()?;
            let result = match (kind, selected) {
                (IndexKind::Files, Some(path)) => {
                    let home = self.home.as_deref().ok_or(MemoryError::FolderUnavailable)?;
                    let root = filesystem::validate_folder(path, home)?;
                    collection_store::policy(&tx, self.home.clone())?
                        .files
                        .validate_root(&root)?;
                    add_folder(&tx, &root)?
                }
                (IndexKind::Files, None) | (_, Some(_)) => return Err(MemoryError::InvalidFolder),
                _ => match list_sources(&tx)?
                    .into_iter()
                    .find(|item| item.kind == kind)
                {
                    Some(current) => return Ok(current),
                    None => insert_source(&tx, kind, kind.label(), None)?,
                },
            };
            tx.commit()?;
            Ok(result)
        })
    }

    pub(crate) fn index_action(
        &self,
        id: &str,
        action: IndexAction,
    ) -> MemoryResult<Vec<IndexSource>> {
        validate_id(id)?;
        self.with_connection(|connection| {
            let tx = connection.transaction()?;
            get_source(&tx, id)?;
            match action {
                IndexAction::Revoke => {
                    tx.execute("DELETE FROM memory_index_sources WHERE id=?1", [id])?;
                }
                other => {
                    let state = match other {
                        IndexAction::Refresh => "queued",
                        IndexAction::Pause => "paused",
                        IndexAction::Cancel => "cancelled",
                        IndexAction::Revoke => unreachable!(),
                    };
                    tx.execute(
                        "UPDATE memory_index_sources SET state=?2,generation=generation+1,
                        reconcile_after_utc_ms=NULL,
                        scanned=CASE WHEN ?2='queued' THEN 0 ELSE scanned END WHERE id=?1",
                        params![id, state],
                    )?;
                }
            }
            let result = list_sources(&tx)?;
            tx.commit()?;
            if matches!(action, IndexAction::Revoke) {
                let _ = super::db::forget_copies(connection);
            }
            Ok(result)
        })
    }

    pub(crate) fn index_search(&self, query: IndexQuery) -> MemoryResult<IndexPage> {
        let limit = query.limit.unwrap_or(24);
        let offset = query.offset.unwrap_or(0);
        if !(1..=MAX_PAGE).contains(&limit)
            || offset > 100_000
            || query.term.chars().count() > 120
            || query.term.chars().any(char::is_control)
        {
            return Err(MemoryError::InvalidIndexQuery);
        }
        for id in [&query.project_id, &query.device_id].into_iter().flatten() {
            validate_id(id)?;
        }
        let term = fold(query.term.trim());
        self.with_connection(|connection| {
            let mut statement = connection.prepare_cached(&format!(
                "{ENTITIES} WHERE (:kind IS NULL OR e.kind=:kind) AND (:project IS NULL OR e.project=:project)
                AND (:device IS NULL OR e.device=:device)
                AND (:term='' OR memory_index_matches(e.search_text,:term)
                    OR p.name IS NOT NULL AND memory_index_matches(e.search_text || ' ' || memory_index_fold(p.name),:term))
                ORDER BY CASE WHEN :term='' THEN 0 WHEN coalesce(e.name_folded,memory_index_fold(e.name))=:term THEN 0
                    WHEN instr(coalesce(e.name_folded,memory_index_fold(e.name)),:term)=1 THEN 1
                    WHEN instr(coalesce(e.name_folded,memory_index_fold(e.name)),:term)>0 THEN 2 ELSE 3 END,
                    e.live DESC, e.observed_at_utc_ms DESC, e.id LIMIT :limit OFFSET :offset"
            ))?;
            let rows = statement.query_map(named_params! {":kind":query.kind.map(IndexKind::as_str),
                ":project":query.project_id, ":device":query.device_id, ":term":term,
                ":limit":limit as i64+1, ":offset":offset as i64 }, entity)?;
            let mut entities = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            let next_offset = (entities.len()>limit && offset+limit<=100_000).then_some(offset+limit);
            entities.truncate(limit);
            Ok(IndexPage { entities, next_offset })
        })
    }

    pub(crate) fn index_detail(&self, id: &str) -> MemoryResult<IndexDetail> {
        validate_id(id)?;
        self.with_connection(|connection| {
            let mut entity = connection
                .query_row(&format!("{ENTITIES} WHERE e.id=?1"), [id], entity)
                .optional()?
                .ok_or(MemoryError::IndexSourceUnavailable)?;
            let (location, availability) = if entity.kind == IndexKind::Files {
                match self.index_file(connection, id) {
                    Ok(Some(path)) => (Some(path.to_string_lossy().into_owned()), "available"),
                    Ok(None) => (None, "missing"),
                    Err(MemoryError::FolderPermissionRequired | MemoryError::FolderUnavailable) => {
                        (None, "unavailable")
                    }
                    Err(error) => return Err(error),
                }
            } else if entity.available {
                (None, "available")
            } else {
                (None, "unavailable")
            };
            entity.available = availability == "available";
            let edge = |from: &str, kind, evidence| Relation {
                id: format!("{kind}:{from}:{}", entity.id),
                from_id: from.to_owned(),
                to_id: entity.id.clone(),
                kind,
                nature: "structural",
                evidence,
                observed_at_utc_ms: entity.observed_at_utc_ms,
                device_id: entity.device_id.clone(),
            };
            let mut relations = vec![
                edge(&entity.source_id, "authorizedSource", "explicitConsent"),
                edge(&entity.device_id, "deviceEntity", "localInstallation"),
            ];
            if let Some(project) = entity.project_id.as_deref() {
                relations.push(edge(project, "projectFile", "authorizedDirectory"));
            }
            Ok(IndexDetail {
                entity,
                location,
                availability,
                relations,
            })
        })
    }

    pub(super) fn index_file(
        &self,
        connection: &Connection,
        id: &str,
    ) -> MemoryResult<Option<PathBuf>> {
        let (root, relative, identity): (String,String,Option<String>) = connection.query_row(
            "SELECT s.root,e.relative_path,e.native_key FROM memory_index_entities e JOIN memory_index_sources s
             ON e.source_id=s.id WHERE e.id=?1 AND s.kind='files'", [id],
             |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)))
            .optional()?.ok_or(MemoryError::IndexSourceUnavailable)?;
        let root = PathBuf::from(root);
        let relative = Path::new(&relative);
        let policy = collection_store::policy(connection, self.home.clone())?.files;
        policy.validate_root(&root)?;
        if policy.excluded_path(&root.join(relative)) {
            return Err(MemoryError::IndexSourceUnavailable);
        }
        let path = root.join(relative);
        Ok(filesystem::index_metadata(&root, relative)?
            .filter(|item| {
                item.is_file()
                    && identity.is_some()
                    && worker::file_identity(&path, item) == identity
            })
            .map(|_| path))
    }

    pub(crate) fn with_index_file<T>(
        &self,
        id: &str,
        action: impl FnOnce(&Path) -> MemoryResult<T>,
    ) -> MemoryResult<T> {
        validate_id(id)?;
        self.with_connection(|connection| {
            let path = self
                .index_file(connection, id)?
                .ok_or(MemoryError::ProjectActionUnavailable)?;
            action(&path)
        })
    }
}

pub(super) fn register_functions(connection: &Connection) -> MemoryResult<()> {
    use rusqlite::functions::FunctionFlags;
    connection.create_scalar_function(
        "memory_index_fold",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |args| Ok(fold(&args.get::<String>(0)?)),
    )?;
    // O índice guarda o texto já normalizado. Repetir isso em cada item triplicava a busca.
    connection.create_scalar_function(
        "memory_index_matches",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |args| {
            let text = args.get_raw(0).as_str()?;
            let term = args.get_raw(1).as_str()?;
            Ok(term.split_whitespace().all(|part| text.contains(part)))
        },
    )?;
    Ok(())
}
