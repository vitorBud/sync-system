use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use super::protocol::{valid_fingerprint, valid_id};

pub(crate) const ITEM_LIMIT: usize = 1600;
pub(crate) const FILE_LIMIT: usize = 1000;
const PAGE: usize = 48;
const JOURNAL_LIMIT: i64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Category {
    Files,
    Projects,
    Applications,
    Device,
    Games,
    Activities,
    Git,
    Continuity,
}

impl Category {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Projects => "projects",
            Self::Applications => "applications",
            Self::Device => "device",
            Self::Games => "games",
            Self::Activities => "activities",
            Self::Git => "git",
            Self::Continuity => "continuity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Scope {
    pub(crate) id: String,
    pub(crate) authorized_at_utc_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Grant {
    pub(crate) categories: BTreeSet<Category>,
    pub(crate) folders: BTreeSet<Scope>,
    pub(crate) projects: BTreeSet<Scope>,
}
impl Grant {
    pub(crate) fn valid(&self) -> bool {
        self.folders.len() <= 24
            && self.projects.len() <= 24
            && self
                .folders
                .iter()
                .chain(&self.projects)
                .all(|item| valid_id(&item.id) && valid_time(item.authorized_at_utc_ms))
            && (self.folders.is_empty() || self.categories.contains(&Category::Files))
            && (self.projects.is_empty()
                || self.categories.iter().any(|kind| {
                    matches!(
                        kind,
                        Category::Projects | Category::Git | Category::Continuity
                    )
                }))
    }
    fn includes(&self, other: &Self) -> bool {
        self.categories.is_superset(&other.categories)
            && self.folders.is_superset(&other.folders)
            && self.projects.is_superset(&other.projects)
    }
}

// A saved grant that cannot deliver what it promises. The interface names the missing step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Gap {
    MemoryOff,
    SourceChanged,
    NoFolder,
    NoProject,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Choice {
    pub(crate) scope: Scope,
    pub(crate) label: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Choices {
    pub(crate) folders: Vec<Choice>,
    pub(crate) projects: Vec<Choice>,
}
impl Choices {
    pub(crate) fn gap(&self, grant: &Grant) -> Option<Gap> {
        if !self.allows(grant) {
            Some(Gap::SourceChanged)
        } else if grant.categories.contains(&Category::Files) && grant.folders.is_empty() {
            Some(Gap::NoFolder)
        } else if grant.projects.is_empty()
            && [Category::Projects, Category::Git, Category::Continuity]
                .iter()
                .any(|category| grant.categories.contains(category))
        {
            Some(Gap::NoProject)
        } else {
            None
        }
    }
    pub(crate) fn allows(&self, grant: &Grant) -> bool {
        grant.valid()
            && grant.folders.iter().all(|scope| {
                self.folders
                    .iter()
                    .any(|available| &available.scope == scope)
            })
            && grant.projects.iter().all(|scope| {
                self.projects
                    .iter()
                    .any(|available| &available.scope == scope)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) category: Category,
    pub(crate) title: String,
    pub(crate) detail: Option<String>,
    pub(crate) observed_at_utc_ms: i64,
    pub(crate) revision: i64,
}
fn valid_time(value: i64) -> bool {
    (0..8_640_000_000_000_000).contains(&value)
}
fn safe_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.len() <= limit
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}
impl Item {
    fn valid(&self) -> bool {
        valid_id(&self.id)
            && safe_text(&self.title, 240)
            && self
                .detail
                .as_ref()
                .is_none_or(|value| safe_text(value, 320))
            && valid_time(self.observed_at_utc_ms)
            && self.revision >= 0
    }
    fn key(&self) -> String {
        format!("{}:{}", self.category.key(), self.id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Cursor {
    pub(super) epoch: i64,
    pub(super) sequence: i64,
}
impl Cursor {
    pub(super) fn valid(self) -> bool {
        self.epoch >= 0 && self.sequence >= 0
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Page {
    pub(super) cursor: Cursor,
    pub(super) more: bool,
    changes: Vec<Change>,
}

impl Page {
    pub(super) fn has_changes(&self) -> bool {
        !self.changes.is_empty()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Change {
    Put { item: Item },
    Remove { category: Category, id: String },
}
impl Change {
    fn valid(&self) -> bool {
        match self {
            Self::Put { item } => item.valid(),
            Self::Remove { id, .. } => valid_id(id),
        }
    }
}

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;

fn invalid() -> rusqlite::Error {
    rusqlite::Error::InvalidQuery
}
fn pack<T: Serialize>(value: &T) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(|_| invalid())
}
fn unpack<T: serde::de::DeserializeOwned>(value: &str) -> rusqlite::Result<T> {
    serde_json::from_str(value).map_err(|_| invalid())
}

pub(super) fn read_grant(db: &Connection, peer: &str) -> rusqlite::Result<(Grant, i64)> {
    let row: (String, i64) = db
        .query_row(
            "SELECT policy,epoch FROM connect_policy WHERE peer=?1",
            [peer],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_else(|| {
            (
                "{\"categories\":[],\"folders\":[],\"projects\":[]}".into(),
                1,
            )
        });
    Ok((unpack(&row.0)?, row.1))
}

pub(super) fn save_grant(db: &mut Connection, peer: &str, grant: &Grant) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    let (previous, epoch) = read_grant(&tx, peer)?;
    if previous == *grant {
        return Ok(());
    }
    // Adding sources revokes nothing, so the next page only carries the new records.
    // Any removal rotates the epoch, which discards the copy held by the peer.
    if !previous.categories.is_empty() && grant.includes(&previous) {
        tx.execute(
            "UPDATE connect_policy SET policy=?2 WHERE peer=?1",
            params![peer, pack(grant)?],
        )?;
        return tx.commit();
    }
    tx.execute(
        "INSERT INTO connect_policy(peer,policy,epoch,sequence) VALUES (?1,?2,?3,0)
        ON CONFLICT(peer) DO UPDATE SET policy=excluded.policy,epoch=excluded.epoch,sequence=0",
        params![
            peer,
            pack(grant)?,
            epoch.checked_add(1).ok_or_else(invalid)?
        ],
    )?;
    tx.execute("DELETE FROM connect_export WHERE peer=?1", [peer])?;
    tx.execute("DELETE FROM connect_changes WHERE peer=?1", [peer])?;
    tx.commit()
}

pub(super) fn journal(
    db: &mut Connection,
    peer: &str,
    items: Option<Vec<Item>>,
    from: Cursor,
) -> rusqlite::Result<Page> {
    if !from.valid() || items.as_ref().is_some_and(|items| items.len() > ITEM_LIMIT) {
        return Err(invalid());
    }
    let tx = db.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO connect_policy(peer,policy,epoch,sequence)
        VALUES (?1,'{\"categories\":[],\"folders\":[],\"projects\":[]}',1,0)",
        [peer],
    )?;
    let (mut epoch, mut sequence): (i64, i64) = tx.query_row(
        "SELECT epoch,sequence FROM connect_policy WHERE peer=?1",
        [peer],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if from.epoch > epoch {
        return Err(invalid());
    }
    let restarting = from.epoch != epoch && sequence > 0;
    if items.is_some() || restarting {
        let existing: BTreeMap<String, String> = {
            let mut statement =
                tx.prepare_cached("SELECT item_key,payload FROM connect_export WHERE peer=?1")?;
            let rows = statement.query_map([peer], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let desired = if let Some(items) = items {
            items
                .into_iter()
                .filter(Item::valid)
                .map(|item| (item.key(), item))
                .collect::<BTreeMap<_, _>>()
        } else {
            existing
                .iter()
                .map(|(key, payload)| Ok((key.clone(), unpack::<Item>(payload)?)))
                .collect::<rusqlite::Result<_>>()?
        };
        let mut changes = Vec::new();
        for (key, payload) in &existing {
            if !desired.contains_key(key) {
                let item: Item = unpack(payload)?;
                changes.push(Change::Remove {
                    category: item.category,
                    id: item.id,
                });
            }
        }
        for (key, item) in &desired {
            if existing.get(key) != Some(&pack(item)?) {
                changes.push(Change::Put { item: item.clone() });
            }
        }
        let updated_sequence = sequence.saturating_add(changes.len() as i64);
        // Rebuilding must offer the current selection, without superseded or deleted records.
        if updated_sequence > JOURNAL_LIMIT || restarting && updated_sequence > desired.len() as i64
        {
            epoch = epoch.checked_add(1).ok_or_else(invalid)?;
            sequence = 0;
            tx.execute("DELETE FROM connect_changes WHERE peer=?1", [peer])?;
            tx.execute("DELETE FROM connect_export WHERE peer=?1", [peer])?;
            changes = desired
                .into_values()
                .map(|item| Change::Put { item })
                .collect();
        }
        for change in &changes {
            sequence += 1;
            tx.execute(
                "INSERT INTO connect_changes(peer,sequence,payload) VALUES (?1,?2,?3)",
                params![peer, sequence, pack(change)?],
            )?;
            match change {
                Change::Put { item } => {
                    tx.execute(
                        "INSERT INTO connect_export(peer,item_key,payload) VALUES (?1,?2,?3)
                    ON CONFLICT(peer,item_key) DO UPDATE SET payload=excluded.payload",
                        params![peer, item.key(), pack(item)?],
                    )?;
                }
                Change::Remove { category, id } => {
                    tx.execute(
                        "DELETE FROM connect_export WHERE peer=?1 AND item_key=?2",
                        params![peer, format!("{}:{id}", category.key())],
                    )?;
                }
            }
        }
        tx.execute(
            "UPDATE connect_policy SET epoch=?2,sequence=?3 WHERE peer=?1",
            params![peer, epoch, sequence],
        )?;
    }
    let start = if from.epoch == epoch {
        from.sequence
    } else {
        0
    };
    if start > sequence {
        return Err(invalid());
    }
    if from.epoch == epoch && start > 0 {
        let (acknowledged, records) = tx
            .query_row(
                "SELECT sequence,records FROM connect_acknowledged WHERE peer=?1 AND epoch=?2",
                params![peer, epoch],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, u32>(1)?)),
            )
            .optional()?
            .unwrap_or_default();
        if start > acknowledged {
            let puts: u32 = tx.query_row(
                "SELECT count(*) FROM connect_changes WHERE peer=?1 AND sequence>?2 AND sequence<=?3
                 AND json_extract(payload,'$.kind')='put'",
                params![peer, acknowledged, start], |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO connect_acknowledged(peer,epoch,sequence,records) VALUES (?1,?2,?3,?4)
                 ON CONFLICT(peer) DO UPDATE SET epoch=excluded.epoch,sequence=excluded.sequence,records=excluded.records",
                params![peer, epoch, start, records.saturating_add(puts)],
            )?;
        }
    }
    let changes = {
        let mut statement = tx.prepare_cached("SELECT payload FROM connect_changes WHERE peer=?1 AND sequence>?2 ORDER BY sequence LIMIT ?3")?;
        let rows = statement.query_map(params![peer, start, PAGE], |r| r.get::<_, String>(0))?;
        rows.map(|data| data.and_then(|data| unpack(&data)))
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let end = start + changes.len() as i64;
    tx.commit()?;
    Ok(Page {
        cursor: Cursor {
            epoch,
            sequence: end,
        },
        more: end < sequence,
        changes,
    })
}

pub(super) fn read_cursor(db: &Connection, peer: &str) -> rusqlite::Result<Cursor> {
    Ok(db
        .query_row(
            "SELECT epoch,sequence FROM connect_received WHERE peer=?1",
            [peer],
            |r| {
                Ok(Cursor {
                    epoch: r.get(0)?,
                    sequence: r.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub(super) fn clear_received(db: &Connection, peer: &str) -> rusqlite::Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM connect_inbox WHERE peer=?1", [peer])?;
    tx.execute("DELETE FROM connect_inbox_stage WHERE peer=?1", [peer])?;
    tx.commit()
}

pub(super) fn apply(
    db: &mut Connection,
    peer: &str,
    current: Cursor,
    requested: Cursor,
    page: Page,
    now: i64,
) -> rusqlite::Result<bool> {
    let tx = db.transaction()?;
    if read_cursor(&tx, peer)? != current
        || requested != current && requested != Cursor::default()
        || !page.cursor.valid()
        || page.cursor.epoch == 0
        || page.cursor.epoch < requested.epoch
        || page.changes.len() > PAGE
        || page.changes.iter().any(|change| !change.valid())
    {
        return Err(invalid());
    }
    let rotated = page.cursor.epoch != requested.epoch;
    let expected = (if rotated { 0 } else { requested.sequence }) + page.changes.len() as i64;
    if expected != page.cursor.sequence || page.more && page.changes.is_empty() {
        return Err(invalid());
    }
    let replace = rotated || current != requested;
    if replace {
        // A new epoch may follow a revocation. Repeating the same epoch keeps the
        // known copy searchable until the replacement is complete.
        if page.cursor.epoch != current.epoch {
            tx.execute("DELETE FROM connect_inbox WHERE peer=?1", [peer])?;
        }
        tx.execute("DELETE FROM connect_inbox_stage WHERE peer=?1", [peer])?;
    }
    let rebuilding = replace
        || tx.query_row(
            "SELECT COALESCE((SELECT rebuilding FROM connect_received WHERE peer=?1),0)",
            [peer],
            |row| row.get::<_, bool>(0),
        )?;
    let target = if rebuilding {
        "connect_inbox_stage"
    } else {
        "connect_inbox"
    };
    let mut put = tx.prepare_cached(&format!(
        "INSERT INTO {target}(peer,item_key,category,search_text,observed,payload) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(peer,item_key) DO UPDATE SET search_text=excluded.search_text,observed=excluded.observed,payload=excluded.payload"
    ))?;
    let mut remove = tx.prepare_cached(&format!(
        "DELETE FROM {target} WHERE peer=?1 AND item_key=?2"
    ))?;
    for change in &page.changes {
        match change {
            Change::Put { item } => {
                let term = crate::memory::connect_fold(&format!(
                    "{} {} {}",
                    item.title,
                    item.detail.as_deref().unwrap_or(""),
                    item.category.key()
                ));
                put.execute(params![
                    peer,
                    item.key(),
                    item.category.key(),
                    term,
                    item.observed_at_utc_ms,
                    pack(item)?
                ])?;
            }
            Change::Remove { category, id } => {
                remove.execute(params![peer, format!("{}:{id}", category.key())])?;
            }
        }
    }
    drop(put);
    drop(remove);
    let size: usize = tx.query_row(
        &format!("SELECT count(*) FROM {target} WHERE peer=?1"),
        [peer],
        |r| r.get(0),
    )?;
    if size > ITEM_LIMIT {
        return Err(invalid());
    }
    if rebuilding && !page.more {
        tx.execute("DELETE FROM connect_inbox WHERE peer=?1", [peer])?;
        tx.execute("INSERT INTO connect_inbox(peer,item_key,category,search_text,observed,payload)
            SELECT peer,item_key,category,search_text,observed,payload FROM connect_inbox_stage WHERE peer=?1", [peer])?;
        tx.execute("DELETE FROM connect_inbox_stage WHERE peer=?1", [peer])?;
    }
    tx.execute("INSERT INTO connect_received(peer,epoch,sequence,synced_at,completed_at,rebuilding) VALUES (?1,?2,?3,?4,?5,?6)
        ON CONFLICT(peer) DO UPDATE SET epoch=excluded.epoch,sequence=excluded.sequence,synced_at=excluded.synced_at,
            completed_at=COALESCE(excluded.completed_at,connect_received.completed_at),rebuilding=excluded.rebuilding",
        params![peer,page.cursor.epoch,page.cursor.sequence,now,(!page.more).then_some(now),rebuilding && page.more])?;
    tx.commit()?;
    Ok(replace || rebuilding && !page.more || !rebuilding && page.has_changes())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SyncCounts {
    pub(super) last_success_at_utc_ms: Option<i64>,
    sent_records: u32,
    received_records: u32,
    received_files: u32,
    shared_files: u32,
    file_limit: usize,
}

pub(super) fn sync_counts(db: &Connection, peer: &str) -> rusqlite::Result<SyncCounts> {
    db.prepare_cached(
        "SELECT (SELECT completed_at FROM connect_received WHERE peer=?1),
                COALESCE((SELECT a.records FROM connect_acknowledged a JOIN connect_policy p
                          ON p.peer=a.peer AND p.epoch=a.epoch WHERE a.peer=?1),0),
                (SELECT count(*) FROM connect_inbox WHERE peer=?1),
                (SELECT count(*) FROM connect_inbox WHERE peer=?1 AND category='files'),
                (SELECT count(*) FROM connect_export WHERE peer=?1 AND item_key GLOB 'files:*')",
    )?
    .query_row([peer], |row| {
        Ok(SyncCounts {
            last_success_at_utc_ms: row.get(0)?,
            sent_records: row.get(1)?,
            received_records: row.get(2)?,
            received_files: row.get(3)?,
            shared_files: row.get(4)?,
            file_limit: FILE_LIMIT,
        })
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Search {
    pub(crate) term: String,
    pub(crate) fingerprint: Option<String>,
    pub(crate) category: Option<Category>,
    pub(crate) offset: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Hit {
    pub(crate) fingerprint: String,
    pub(super) name: String,
    pub(super) synced_at_utc_ms: i64,
    pub(super) item: Item,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchPage {
    pub(super) hits: Vec<Hit>,
    next_offset: Option<usize>,
}
pub(super) fn search(db: &Connection, query: Search) -> rusqlite::Result<SearchPage> {
    if query.offset > 5000
        || query.term.chars().count() > 120
        || query.term.chars().any(char::is_control)
        || query
            .fingerprint
            .as_deref()
            .is_some_and(|value| !valid_fingerprint(value))
    {
        return Err(invalid());
    }
    db.create_scalar_function(
        "connect_matches",
        2,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8
            | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |args| {
            let text = args.get::<String>(0)?;
            Ok(args
                .get::<String>(1)?
                .split_whitespace()
                .all(|term| text.contains(term)))
        },
    )?;
    let mut statement = db.prepare(
        "SELECT p.fingerprint,p.name,r.synced_at,i.payload
         FROM connect_inbox i JOIN connect_received r ON r.peer=i.peer JOIN connect_peers p ON p.fingerprint=i.peer
         WHERE (?1 IS NULL OR i.peer=?1) AND (?2 IS NULL OR i.category=?2) AND connect_matches(i.search_text,?3)
         ORDER BY (instr(i.search_text,?3)=1) DESC,i.observed DESC,i.peer,i.item_key LIMIT 17 OFFSET ?4",
    )?;
    let rows = statement.query_map(
        params![
            query.fingerprint,
            query.category.map(Category::key),
            crate::memory::connect_fold(&query.term),
            query.offset
        ],
        |r| {
            Ok(Hit {
                fingerprint: r.get(0)?,
                name: r.get(1)?,
                synced_at_utc_ms: r.get(2)?,
                item: unpack(&r.get::<_, String>(3)?)?,
            })
        },
    )?;
    let mut hits = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let next_offset = (hits.len() > 16).then_some(query.offset + 16);
    hits.truncate(16);
    Ok(SearchPage { hits, next_offset })
}

pub(super) fn received_revision(
    db: &Connection,
    peer: &str,
    entity: &str,
) -> rusqlite::Result<Option<i64>> {
    db.query_row(
        "SELECT json_extract(payload,'$.revision') FROM connect_inbox WHERE peer=?1 AND item_key=?2",
        params![peer, format!("files:{entity}")],
        |row| row.get(0),
    )
    .optional()
}

pub(super) fn received_file(
    db: &Connection,
    peer: &str,
    entity: &str,
    revision: i64,
) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM connect_inbox WHERE peer=?1 AND item_key=?2
        AND json_extract(payload,'$.revision')=?3)",
        params![peer, format!("files:{entity}"), revision],
        |row| row.get(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::store::{self, Peer};
    use uuid::Uuid;

    fn database(path: &std::path::Path, key: &str) -> Connection {
        let mut db = store::open(path).unwrap();
        store::remember(
            &mut db,
            &Peer {
                fingerprint: key.to_owned(),
                installation: Uuid::new_v4().to_string(),
                name: "Fixture".into(),
                address: "127.0.0.1:4444".into(),
                last_seen: None,
                private_endpoint: None,
                previous: None,
                internet: Default::default(),
            },
        )
        .unwrap();
        db
    }

    fn scope() -> Scope {
        Scope {
            id: Uuid::new_v4().to_string(),
            authorized_at_utc_ms: 1,
        }
    }

    fn files(range: std::ops::Range<i64>) -> Vec<Item> {
        range
            .map(|number| Item {
                id: Uuid::new_v4().to_string(),
                category: Category::Files,
                title: format!("arquivo-{number}.txt"),
                detail: None,
                observed_at_utc_ms: number,
                revision: 1,
            })
            .collect()
    }

    #[test]
    fn a_grant_that_delivers_nothing_names_the_missing_step() {
        let (folder, project) = (scope(), scope());
        let choices = Choices {
            folders: vec![Choice {
                scope: folder.clone(),
                label: "Documentos".into(),
            }],
            projects: vec![Choice {
                scope: project.clone(),
                label: "Sync".into(),
            }],
        };
        let mut grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            ..Grant::default()
        };
        assert_eq!(choices.gap(&Grant::default()), None);
        assert_eq!(choices.gap(&grant), Some(Gap::NoFolder));
        grant.folders.insert(folder.clone());
        assert_eq!(choices.gap(&grant), None);
        grant.categories.insert(Category::Git);
        assert_eq!(choices.gap(&grant), Some(Gap::NoProject));
        grant.projects.insert(project);
        assert_eq!(choices.gap(&grant), None);
        // Authorizing the same folder again creates another scope.
        grant.folders = BTreeSet::from([Scope {
            authorized_at_utc_ms: 2,
            ..folder
        }]);
        assert_eq!(choices.gap(&grant), Some(Gap::SourceChanged));
    }

    #[test]
    fn known_copy_survives_additions_and_replays_but_not_a_revocation() {
        let server = tempfile::tempdir().unwrap();
        let receiver = tempfile::tempdir().unwrap();
        let key = "c".repeat(64);
        let mut outgoing = database(server.path(), &key);
        let mut inbox = database(receiver.path(), &key);
        let received = |db: &Connection| sync_counts(db, &key).unwrap().received_files;
        let (first, second) = (scope(), scope());
        let mut grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            folders: BTreeSet::from([first.clone()]),
            ..Grant::default()
        };
        save_grant(&mut outgoing, &key, &grant).unwrap();
        let mut items = files(0..60);
        let mut offered = Some(items.clone());
        let pull = |outgoing: &mut Connection,
                    inbox: &mut Connection,
                    offered: Option<Vec<Item>>,
                    replay: bool| {
            let current = read_cursor(inbox, &key).unwrap();
            let requested = if replay { Cursor::default() } else { current };
            let page = journal(outgoing, &key, offered, requested).unwrap();
            let more = page.more;
            apply(inbox, &key, current, requested, page, 1).unwrap();
            more
        };
        while pull(&mut outgoing, &mut inbox, offered.take(), false) {}
        assert_eq!(received(&inbox), 60);

        // Receiving everything again keeps the copy searchable halfway through.
        assert!(pull(&mut outgoing, &mut inbox, None, true));
        assert_eq!(received(&inbox), 60);
        while pull(&mut outgoing, &mut inbox, None, false) {}
        assert_eq!(received(&inbox), 60);

        let epoch = read_grant(&outgoing, &key).unwrap().1;
        grant.folders.insert(second);
        save_grant(&mut outgoing, &key, &grant).unwrap();
        assert_eq!(read_grant(&outgoing, &key).unwrap(), (grant.clone(), epoch));
        items.extend(files(60..130));
        assert!(pull(&mut outgoing, &mut inbox, Some(items.clone()), false));
        assert_eq!(received(&inbox), 108);
        while pull(&mut outgoing, &mut inbox, None, false) {}
        assert_eq!(received(&inbox), 130);

        grant.folders.remove(&first);
        save_grant(&mut outgoing, &key, &grant).unwrap();
        assert!(read_grant(&outgoing, &key).unwrap().1 > epoch);
        let remaining = items.split_off(60);
        assert!(pull(&mut outgoing, &mut inbox, Some(remaining), false));
        assert_eq!(received(&inbox), 0);
        while pull(&mut outgoing, &mut inbox, None, false) {}
        assert_eq!(received(&inbox), 70);
    }

    #[test]
    fn changes_page_deduplicate_and_tombstones_survive_offline_reconnect() {
        let server = tempfile::tempdir().unwrap();
        let receiver = tempfile::tempdir().unwrap();
        let key = "b".repeat(64);
        let mut outgoing = database(server.path(), &key);
        let mut inbox = database(receiver.path(), &key);
        assert!(read_grant(&outgoing, &key).unwrap().0.categories.is_empty());
        let grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            ..Grant::default()
        };
        save_grant(&mut outgoing, &key, &grant).unwrap();
        let mut items = (0..60)
            .map(|number| Item {
                id: Uuid::new_v4().to_string(),
                category: Category::Files,
                title: format!("Relatório {number}.pdf"),
                detail: Some("pdf".into()),
                observed_at_utc_ms: number,
                revision: 1,
            })
            .collect::<Vec<_>>();
        let cursor = Cursor::default();
        let first = journal(&mut outgoing, &key, Some(items.clone()), cursor).unwrap();
        assert!(first.more);
        assert_eq!(first.changes.len(), 48);
        apply(&mut inbox, &key, cursor, cursor, first.clone(), 100).unwrap();
        assert!(apply(&mut inbox, &key, cursor, cursor, first, 100).is_err());
        assert_eq!(
            sync_counts(&inbox, &key).unwrap().last_success_at_utc_ms,
            None
        );
        assert_eq!(sync_counts(&inbox, &key).unwrap().received_records, 0);
        drop(inbox);
        let mut inbox = store::open(receiver.path()).unwrap();
        let cursor = read_cursor(&inbox, &key).unwrap();
        let second = journal(&mut outgoing, &key, None, cursor).unwrap();
        assert!(!second.more);
        apply(&mut inbox, &key, cursor, cursor, second, 100).unwrap();
        assert_eq!(
            sync_counts(&inbox, &key).unwrap().last_success_at_utc_ms,
            Some(100)
        );
        let cursor = read_cursor(&inbox, &key).unwrap();
        let hit = search(
            &inbox,
            Search {
                term: "relatorio 59".into(),
                fingerprint: Some(key.clone()),
                category: Some(Category::Files),
                offset: 0,
            },
        )
        .unwrap();
        assert_eq!(hit.hits[0].item.title, items[59].title);
        let stable_id = items[0].id.clone();
        items[0].title = "Relatório revisado.pdf".into();
        items[0].revision = 2;
        items.pop();
        let delta = journal(&mut outgoing, &key, Some(items), cursor).unwrap();
        assert_eq!(delta.changes.len(), 2);
        apply(&mut inbox, &key, cursor, cursor, delta.clone(), 110).unwrap();
        assert_eq!(sync_counts(&outgoing, &key).unwrap().sent_records, 60);
        let updated: String = inbox
            .query_row(
                "SELECT payload FROM connect_inbox WHERE item_key=?1",
                [format!("files:{stable_id}")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unpack::<Item>(&updated).unwrap().revision, 2);
        let current = read_cursor(&inbox, &key).unwrap();
        let first = journal(&mut outgoing, &key, None, Cursor::default()).unwrap();
        assert!(first.cursor.epoch > current.epoch);
        assert_eq!(first.changes.len(), PAGE);
        apply(&mut inbox, &key, current, Cursor::default(), first, 115).unwrap();
        let cursor = read_cursor(&inbox, &key).unwrap();
        let second = journal(&mut outgoing, &key, None, cursor).unwrap();
        apply(&mut inbox, &key, cursor, cursor, second, 115).unwrap();
        assert_eq!(sync_counts(&inbox, &key).unwrap().received_records, 59);
        assert_eq!(
            sync_counts(&inbox, &key).unwrap().last_success_at_utc_ms,
            Some(115)
        );
        assert!(search(
            &inbox,
            Search {
                term: "Relatório 59.pdf".into(),
                fingerprint: None,
                category: Some(Category::Files),
                offset: 0
            }
        )
        .unwrap()
        .hits
        .is_empty());
        save_grant(&mut outgoing, &key, &Grant::default()).unwrap();
        let cursor = read_cursor(&inbox, &key).unwrap();
        let revoked = journal(&mut outgoing, &key, Some(vec![]), cursor).unwrap();
        apply(&mut inbox, &key, cursor, cursor, revoked, 120).unwrap();
        let cursor = read_cursor(&inbox, &key).unwrap();
        assert!(apply(&mut inbox, &key, cursor, cursor, delta, 130).is_err());
        assert_eq!(
            inbox
                .query_row("SELECT count(*) FROM connect_inbox", [], |row| row
                    .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }
}
