//! Tempo medido pelo SYNC. Desligado até a pessoa ligar. A cada intervalo, confere quais jogos
//! da Biblioteca têm um programa aberto, pelo caminho dele, e soma só o que observou.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

use super::{
    ledger, now_ms,
    readers::{ignored, Game},
    Answer, Games,
};
use crate::{
    core::processes,
    memory::collectors::filesystem::{path_key, under},
};

const INTERVAL: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    on: bool,
    stopped: bool,
    running: HashSet<String>,
}

#[derive(Default)]
pub(super) struct Tracker(Mutex<State>, Condvar);

/// Uma sessão aberta no banco.
struct Play {
    row: i64,
    title: String,
}

/// O que está sendo medido agora.
#[derive(Default)]
pub(super) struct Session {
    open: HashMap<String, Play>,
    last: Option<Instant>,
}

/// Os jogos com um programa aberto dentro da pasta deles.
pub(super) fn playing<'a>(games: &'a [Game], programs: &HashSet<PathBuf>) -> Vec<&'a Game> {
    // Instaladores, atualizadores e auxiliares não são o jogo.
    let programs: Vec<_> = programs
        .iter()
        .filter(|path| !ignored(path))
        .map(|path| path_key(path))
        .collect();
    games
        .iter()
        .filter(|game| {
            game.place.as_deref().is_some_and(|place| {
                let place = path_key(&place.canonicalize().unwrap_or_else(|_| place.to_owned()));
                programs.iter().any(|program| under(program, &place))
            })
        })
        .collect()
}

impl Tracker {
    pub(super) fn running(&self) -> HashSet<String> {
        self.0
            .lock()
            .map(|state| state.running.clone())
            .unwrap_or_default()
    }

    fn set(&self, change: impl FnOnce(&mut State)) {
        if let Ok(mut state) = self.0.lock() {
            change(&mut state);
            self.1.notify_all();
        }
    }

    pub(super) fn stop(&self) {
        self.set(|state| state.stopped = true);
    }
}

impl Session {
    /// Uma observação. Devolve se a lista de jogos abertos mudou.
    pub(super) fn observe(
        &mut self,
        games: &Games,
        playing: &[&Game],
        now: Instant,
    ) -> Answer<bool> {
        // Suspensão e atrasos não viram tempo de jogo.
        let passed = self
            .last
            .replace(now)
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last))
            .min(INTERVAL * 2);
        let db = games.db()?;
        let at = now_ms();
        let before = self.open.len();
        self.open
            .retain(|id, _| playing.iter().any(|game| game.id == *id));
        let mut changed = before != self.open.len();
        // Duas cópias do mesmo jogo abertas ao mesmo tempo contam uma vez.
        let mut counted = HashSet::new();
        for game in playing {
            if let Some(play) = self.open.get(&game.id) {
                if !counted.insert(play.title.clone())
                    || ledger::extend(&db, play.row, passed.as_secs(), at)?
                {
                    continue;
                }
            }
            let title = games.title_of(&db, game)?;
            let row = ledger::begin(&db, &title, &game.id, at)?;
            self.open.insert(game.id.clone(), Play { row, title });
            changed = true;
        }
        Ok(changed)
    }
}

impl Games {
    /// Liga a thread da medição. Ela dorme enquanto a medição está desligada.
    pub(super) fn track(&self) {
        let on = self.db().is_ok_and(|db| {
            ledger::preferences(&db).is_ok_and(|own| own.measuring_since.is_some())
        });
        self.0.tracker.set(|state| state.on = on);
        let games = self.clone();
        let _ = std::thread::Builder::new()
            .name("sync-games".into())
            .spawn(move || games.follow());
    }

    fn follow(&self) {
        let tracker = &self.0.tracker;
        let mut session = Session::default();
        loop {
            {
                let Ok(state) = tracker.0.lock() else { return };
                let Ok(state) = tracker
                    .1
                    .wait_while(state, |state| !state.on && !state.stopped)
                else {
                    return;
                };
                if state.stopped {
                    return;
                }
            }
            // Uma leitura que falhou não encerra nem soma nada.
            if let (Ok(catalog), Some(programs)) = (self.recent(), processes::paths()) {
                let playing = playing(&catalog.games, &programs);
                let changed = session.observe(self, &playing, Instant::now());
                let ids = playing.iter().map(|game| game.id.clone()).collect();
                tracker.set(|state| state.running = ids);
                if changed == Ok(true) {
                    self.changed();
                }
            } else {
                session.last = None;
            }
            let Ok(state) = tracker.0.lock() else { return };
            let waited = tracker
                .1
                .wait_timeout_while(state, INTERVAL, |state| state.on && !state.stopped);
            let Ok((mut state, _)) = waited else { return };
            if !state.on {
                state.running.clear();
                session = Session::default();
            }
        }
    }

    pub(super) fn set_measuring(&self, on: bool) -> Answer<()> {
        {
            let db = self.db()?;
            let since = ledger::preferences(&db)?.measuring_since;
            ledger::set_measuring(&db, on.then(|| since.unwrap_or_else(now_ms)))?;
        }
        self.0.tracker.set(|state| state.on = on);
        Ok(())
    }

    pub(super) fn clear_measured(&self) -> Answer<()> {
        Ok(ledger::clear_plays(&*self.db()?)?)
    }
}
