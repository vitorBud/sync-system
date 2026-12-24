//! Tempos medidos neste processo. Só números: nada identifica o computador, a pasta ou o par.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Timing {
    /// Receber as mudanças de um par, do contato à última página.
    Sync,
    /// Preparar a lista compartilhada com um par.
    Share,
    FolderScan,
    GitRead,
}

const ALL: [Timing; 4] = [
    Timing::Sync,
    Timing::Share,
    Timing::FolderScan,
    Timing::GitRead,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Stat {
    pub(crate) count: u64,
    pub(crate) last_ms: u64,
    pub(crate) average_ms: u64,
    pub(crate) longest_ms: u64,
    #[serde(skip)]
    total_ms: u64,
}

impl Stat {
    const EMPTY: Self = Self {
        count: 0,
        last_ms: 0,
        average_ms: 0,
        longest_ms: 0,
        total_ms: 0,
    };

    fn add(&mut self, spent: Duration) {
        let spent = u64::try_from(spent.as_millis()).unwrap_or(u64::MAX);
        self.count += 1;
        self.last_ms = spent;
        self.longest_ms = self.longest_ms.max(spent);
        self.total_ms = self.total_ms.saturating_add(spent);
        self.average_ms = self.total_ms / self.count;
    }
}

static STATS: Mutex<[Stat; ALL.len()]> = Mutex::new([Stat::EMPTY; ALL.len()]);

pub(crate) fn record(timing: Timing, since: Instant) {
    if let Ok(mut stats) = STATS.lock() {
        stats[timing as usize].add(since.elapsed());
    }
}

pub(crate) fn read() -> Vec<(Timing, Stat)> {
    let stats = STATS
        .lock()
        .map_or([Stat::EMPTY; ALL.len()], |stats| *stats);
    ALL.into_iter().zip(stats).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_last_average_and_longest() {
        let mut stat = Stat::EMPTY;
        for spent in [10, 50, 30] {
            stat.add(Duration::from_millis(spent));
        }
        assert_eq!((stat.count, stat.last_ms), (3, 30));
        assert_eq!((stat.average_ms, stat.longest_ms), (30, 50));
        assert!(ALL.iter().enumerate().all(|(i, item)| *item as usize == i));
    }
}
