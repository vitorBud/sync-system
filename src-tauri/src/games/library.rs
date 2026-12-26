//! A Biblioteca como a tela mostra: cada jogo uma vez, com as cópias daqui e as dos outros
//! computadores.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;

use super::{
    artwork::{self, GameCover},
    ledger::{self, Collection, Measured, Sql, SteamGame},
    now_ms,
    readers::{Game, Shelf},
    shelf::favorite_key,
    wire::{self, Shared},
    Answer, GameSource, Games, Problem,
};
use crate::storage;

const WEEK: i64 = 7 * 86_400_000;

/// A chave de um jogo: o nome sem acentos, sinais de marca, espaços e pontuação.
pub(super) fn title_key(name: &str) -> Option<String> {
    let key: String = crate::memory::connect_fold(name)
        .chars()
        .filter(|char| char.is_alphanumeric())
        .collect();
    (!key.is_empty()).then_some(key)
}

/// O jogo a que uma cópia pertence. Uma cópia separada pela pessoa é um jogo próprio.
fn key(id: &str, name: &str, apart: &HashSet<String>) -> String {
    if apart.contains(id) {
        return id.to_owned();
    }
    title_key(name).unwrap_or_else(|| id.to_owned())
}

/// De onde veio a data da última atividade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Evidence {
    /// O arquivo ou a API da Steam.
    Steam,
    Measured,
    /// A pessoa pediu para abrir pelo SYNC.
    Opened,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activity {
    pub(super) at_utc_ms: i64,
    pub(super) from: Evidence,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Copy {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) source: GameSource,
    pub(super) size_bytes: Option<u64>,
    /// Quando o espaço foi medido aqui. Vazio se quem informou foi a plataforma.
    pub(super) size_measured_at_utc_ms: Option<i64>,
    /// Dá para medir o espaço e o tempo desta cópia.
    pub(super) measurable: bool,
    pub(super) apart: bool,
    pub(super) running: bool,
}

/// Uma cópia em outro computador, como ele informou.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Elsewhere {
    pub(super) fingerprint: String,
    pub(super) source: GameSource,
    pub(super) size_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Title {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) favorite: bool,
    pub(super) cover: Option<GameCover>,
    pub(super) copies: Vec<Copy>,
    pub(super) elsewhere: Vec<Elsewhere>,
    pub(super) collections: Vec<String>,
    /// Soma das cópias daqui com tamanho conhecido.
    pub(super) size_bytes: Option<u64>,
    /// Observado pelo SYNC neste computador.
    pub(super) measured: Option<Measured>,
    /// Informado pela conta Steam da pessoa.
    pub(super) steam: Option<SteamGame>,
    pub(super) last_activity: Option<Activity>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Computer {
    pub(super) fingerprint: String,
    pub(super) read_at_utc_ms: i64,
    pub(super) partial: bool,
    pub(super) games: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Totals {
    /// Jogos instalados aqui.
    pub(super) here: usize,
    pub(super) size_bytes: u64,
    /// Cópias daqui sem tamanho conhecido.
    pub(super) unsized_copies: usize,
    pub(super) by_source: BTreeMap<GameSource, usize>,
    pub(super) measured_seconds: u64,
    pub(super) measured_week_seconds: u64,
    /// Toda a conta Steam, inclusive o que não está instalado.
    pub(super) steam_minutes: Option<u64>,
    pub(super) steam_games: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SteamStatus {
    /// O identificador público da conta, escondido na tela.
    pub(super) account: String,
    pub(super) read_at_utc_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct View {
    pub(super) titles: Vec<Title>,
    pub(super) shelves: Vec<Shelf>,
    pub(super) scan_folders: Vec<String>,
    pub(super) collections: Vec<Collection>,
    pub(super) computers: Vec<Computer>,
    pub(super) totals: Totals,
    pub(super) measuring_since_utc_ms: Option<i64>,
    pub(super) steam: Option<SteamStatus>,
    /// O banco não abriu: tempo, coleções e outros computadores ficam de fora.
    pub(super) records_unavailable: bool,
    pub(super) read_at_utc_ms: i64,
}

/// Tudo o que o banco sabe, lido de uma vez.
#[derive(Default)]
struct Records {
    preferences: ledger::Preferences,
    measured: HashMap<String, Measured>,
    week: u64,
    launches: HashMap<String, i64>,
    steam: HashMap<u32, SteamGame>,
    collections: Vec<Collection>,
    collected: HashMap<String, Vec<String>>,
    apart: HashSet<String>,
    sizes: HashMap<String, (u64, i64)>,
    peers: Vec<ledger::PeerLibrary>,
}

impl Records {
    fn read(db: &Connection) -> Sql<Self> {
        Ok(Self {
            preferences: ledger::preferences(db)?,
            measured: ledger::measured(db)?,
            week: ledger::measured_since(db, now_ms() - WEEK)?,
            launches: ledger::launches(db)?,
            steam: ledger::steam_games(db)?,
            collections: ledger::collections(db)?,
            collected: ledger::collected(db)?,
            apart: ledger::apart(db)?,
            sizes: ledger::sizes(db)?,
            peers: ledger::peers(db)?,
        })
    }
}

/// As cópias de um jogo antes de virarem uma linha da tela.
#[derive(Default)]
struct Group<'a> {
    here: Vec<&'a Game>,
    there: Vec<(&'a str, &'a Shared)>,
}

fn title(
    key: String,
    group: Group<'_>,
    records: &Records,
    favorites: &BTreeSet<String>,
    running: &HashSet<String>,
) -> Title {
    let copies: Vec<_> = group
        .here
        .iter()
        .map(|game| {
            let own = records
                .sizes
                .get(&game.id)
                .filter(|_| game.size_bytes.is_none());
            Copy {
                id: game.id.clone(),
                name: game.name.clone(),
                source: game.source,
                size_bytes: game.size_bytes.or(own.map(|(bytes, _)| *bytes)),
                size_measured_at_utc_ms: own.map(|(_, at)| *at),
                measurable: game.place.is_some(),
                apart: records.apart.contains(&game.id),
                running: running.contains(&game.id),
            }
        })
        .collect();
    let elsewhere: Vec<_> = group
        .there
        .iter()
        .map(|(peer, game)| Elsewhere {
            fingerprint: (*peer).to_owned(),
            source: game.source,
            size_bytes: game.size_bytes,
        })
        .collect();
    let apps: BTreeSet<_> = group
        .here
        .iter()
        .filter_map(|game| game.steam_app)
        .chain(group.there.iter().filter_map(|(_, game)| game.steam_app))
        .collect();
    let steam = apps.iter().find_map(|app| records.steam.get(app)).copied();
    let measured = records.measured.get(&key).copied();
    let local = group
        .here
        .iter()
        .filter_map(|game| game.last_played_utc_ms)
        .max();
    let last_activity = [
        (measured.map(|own| own.last_at_utc_ms), Evidence::Measured),
        (
            local.max(steam.and_then(|game| game.last_played_utc_ms)),
            Evidence::Steam,
        ),
        (records.launches.get(&key).copied(), Evidence::Opened),
    ]
    .into_iter()
    .filter_map(|(at, from)| {
        Some(Activity {
            at_utc_ms: at?,
            from,
        })
    })
    .max_by_key(|activity| activity.at_utc_ms);
    let cover = group
        .here
        .iter()
        .find_map(|game| {
            game.local_cover
                .as_deref()
                .and_then(artwork::local_image)
                .or_else(|| game.cover.clone())
        })
        .or_else(|| {
            apps.first()
                .and_then(|app| artwork::steam_cover(&app.to_string(), &[]).1)
        });
    let sizes: Vec<_> = copies.iter().filter_map(|copy| copy.size_bytes).collect();
    let name = group
        .here
        .first()
        .map(|game| &game.name)
        .or_else(|| group.there.first().map(|(_, game)| &game.name))
        .cloned()
        .unwrap_or_default();
    Title {
        favorite: favorites.contains(&favorite_key(&key))
            || copies.iter().any(|copy| favorites.contains(&copy.id)),
        collections: records.collected.get(&key).cloned().unwrap_or_default(),
        size_bytes: (!sizes.is_empty()).then(|| sizes.iter().sum()),
        name,
        cover,
        copies,
        elsewhere,
        measured,
        steam,
        last_activity,
        key,
    }
}

impl Games {
    /// `paired` traz os computadores pareados agora. `None` quando o Connect não abriu.
    pub(super) fn view(&self, fresh: bool, paired: Option<&[String]>) -> Answer<View> {
        let catalog = if fresh { self.read()? } else { self.recent()? };
        let config = self.0.store.load()?;
        let records = self.db().and_then(|db| {
            // Um computador que não é mais pareado não deixa a lista dele aqui.
            if let Some(paired) = paired {
                for known in ledger::peers(&db)? {
                    if !paired.contains(&known.peer) {
                        ledger::forget_peer(&db, &known.peer)?;
                    }
                }
            }
            Ok(Records::read(&db)?)
        });
        let records_unavailable = records.is_err();
        let mut records = records.unwrap_or_default();
        let peers = std::mem::take(&mut records.peers);
        let running = self.0.tracker.running();

        let mut groups: BTreeMap<String, Group<'_>> = BTreeMap::new();
        for game in &catalog.games {
            let key = key(&game.id, &game.name, &records.apart);
            groups.entry(key).or_default().here.push(game);
        }
        for library in &peers {
            for game in &library.games {
                if let Some(key) = title_key(&game.name) {
                    groups
                        .entry(key)
                        .or_default()
                        .there
                        .push((&library.peer, game));
                }
            }
        }

        let mut totals = Totals {
            measured_seconds: records.measured.values().map(|own| own.seconds).sum(),
            measured_week_seconds: records.week,
            steam_games: records.steam.len(),
            steam_minutes: records
                .preferences
                .steam_read_at
                .map(|_| records.steam.values().map(|game| game.minutes).sum()),
            ..Totals::default()
        };
        let mut titles: Vec<_> = groups
            .into_iter()
            .map(|(key, group)| title(key, group, &records, &config.favorites, &running))
            .collect();
        for title in &titles {
            totals.here += usize::from(!title.copies.is_empty());
            totals.size_bytes += title.size_bytes.unwrap_or_default();
            for copy in &title.copies {
                totals.unsized_copies += usize::from(copy.size_bytes.is_none());
                *totals.by_source.entry(copy.source).or_default() += 1;
            }
        }
        titles.sort_by_cached_key(|title| crate::memory::connect_fold(&title.name));
        Ok(View {
            titles,
            shelves: catalog.shelves.clone(),
            scan_folders: config.scan_folders,
            collections: records.collections,
            computers: peers
                .iter()
                .map(|library| Computer {
                    fingerprint: library.peer.clone(),
                    read_at_utc_ms: library.at_utc_ms,
                    partial: library.partial,
                    games: library.games.len(),
                })
                .collect(),
            totals,
            measuring_since_utc_ms: records.preferences.measuring_since,
            steam: records
                .preferences
                .steam_account
                .map(|account| SteamStatus {
                    account,
                    read_at_utc_ms: records.preferences.steam_read_at,
                }),
            records_unavailable,
            read_at_utc_ms: catalog.read_at_utc_ms,
        })
    }

    pub(super) fn title_of(&self, db: &Connection, game: &Game) -> Sql<String> {
        Ok(key(&game.id, &game.name, &ledger::apart(db)?))
    }

    /// As cópias daqui de um jogo.
    pub(super) fn copies(&self, title: &str) -> Answer<Vec<String>> {
        let catalog = self.recent()?;
        let apart = self
            .db()
            .and_then(|db| Ok(ledger::apart(&db)?))
            .unwrap_or_default();
        Ok(catalog
            .games
            .iter()
            .filter(|game| key(&game.id, &game.name, &apart) == title)
            .map(|game| game.id.clone())
            .collect())
    }

    pub(super) fn set_apart(&self, id: &str, apart: bool) -> Answer<()> {
        let catalog = self.recent()?;
        let game = catalog
            .games
            .iter()
            .find(|game| game.id == id)
            .ok_or(Problem::NotFound)?;
        let title = if apart { None } else { title_key(&game.name) };
        let title = title.as_deref().unwrap_or(id);
        Ok(ledger::set_apart(&mut *self.db()?, id, title, apart)?)
    }

    /// Mede o espaço de uma cópia do mesmo jeito que o Armazenamento: blocos do disco, sem
    /// seguir links.
    pub(super) fn measure_size(&self, id: &str) -> Answer<u64> {
        let catalog = self.recent()?;
        let game = catalog
            .games
            .iter()
            .find(|game| game.id == id)
            .ok_or(Problem::NotFound)?;
        let place = game.place.as_deref().ok_or(Problem::Unmeasurable)?;
        let bytes = storage::disk::folder_size(place).map_err(|_| Problem::NoFile)?;
        ledger::set_size(&*self.db()?, id, bytes, now_ms())?;
        Ok(bytes)
    }

    pub(super) fn save_collection(&self, id: Option<&str>, name: &str) -> Answer<String> {
        let name = name.trim();
        let folded = crate::memory::connect_fold(name);
        if !super::readers::clean(name) || name.chars().count() > 60 {
            return Err(Problem::Name);
        }
        let db = self.db()?;
        let known = ledger::collections(&db)?;
        let taken = known
            .iter()
            .any(|item| Some(&*item.id) != id && crate::memory::connect_fold(&item.name) == folded);
        if taken {
            return Err(Problem::Taken);
        }
        let id = match id {
            Some(id) if known.iter().any(|item| item.id == id) => id.to_owned(),
            Some(_) => return Err(Problem::NotFound),
            None if known.len() >= ledger::COLLECTIONS => return Err(Problem::TooMany),
            None => uuid::Uuid::new_v4().to_string(),
        };
        ledger::save_collection(&db, &id, name, &folded)?;
        Ok(id)
    }

    pub(super) fn remove_collection(&self, id: &str) -> Answer<()> {
        Ok(ledger::remove_collection(&*self.db()?, id)?)
    }

    pub(super) fn collect(&self, collection: &str, title: &str, on: bool) -> Answer<()> {
        if title.is_empty() || title.len() > 4_096 {
            return Err(Problem::NotFound);
        }
        ledger::collect(&*self.db()?, collection, title, on)?
            .then_some(())
            .ok_or(Problem::NotFound)
    }

    /// O que os computadores permitidos recebem.
    pub(crate) fn shared(&self) -> Answer<wire::Library> {
        let catalog = self.recent()?;
        let sizes = self
            .db()
            .and_then(|db| Ok(ledger::sizes(&db)?))
            .unwrap_or_default();
        Ok(wire::Library::new(catalog.games.iter().map(|game| {
            Shared {
                name: game.name.clone(),
                source: game.source,
                size_bytes: game
                    .size_bytes
                    .or_else(|| sizes.get(&game.id).map(|(bytes, _)| *bytes)),
                steam_app: game.steam_app,
            }
        })))
    }

    /// Guarda a lista de outro computador. `None` quando ele não permite mais: a cópia sai.
    pub(super) fn received(&self, peer: &str, library: Option<&wire::Library>) -> Answer<()> {
        let mut db = self.db()?;
        match library {
            Some(library) => ledger::save_peer(&mut db, peer, library, now_ms())?,
            None => {
                ledger::forget_peer(&db, peer)?;
            }
        }
        Ok(())
    }
}
