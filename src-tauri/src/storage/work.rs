//! Uma análise em andamento: quanto já foi lido, pausa e cancelamento.

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Condvar, Mutex,
};

use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Phase {
    #[default]
    Reading,
    /// Comparando o conteúdo de arquivos do mesmo tamanho.
    Comparing,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    phase: Phase,
    paused: bool,
    files: u64,
    bytes: u64,
    /// Só na comparação, quando já se sabe quanto falta.
    compare_total: u64,
    compared: u64,
}

#[derive(Default)]
pub(super) struct Work {
    cancelled: AtomicBool,
    paused: Mutex<bool>,
    resumed: Condvar,
    comparing: AtomicBool,
    files: AtomicU64,
    bytes: AtomicU64,
    compare_total: AtomicU64,
    compared: AtomicU64,
}

/// A pessoa cancelou. Nada do que foi lido é guardado.
#[derive(Debug, PartialEq)]
pub(super) struct Cancelled;

impl Work {
    /// Chamado a cada arquivo e a cada pedaço lido. Espera enquanto estiver em pausa.
    pub(super) fn step(&self) -> Result<(), Cancelled> {
        let mut paused = self.paused.lock().unwrap_or_else(|held| held.into_inner());
        while *paused && !self.cancelled.load(Ordering::Acquire) {
            paused = self
                .resumed
                .wait(paused)
                .unwrap_or_else(|held| held.into_inner());
        }
        if self.cancelled.load(Ordering::Acquire) {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.pause(false);
    }

    pub(super) fn pause(&self, on: bool) {
        *self.paused.lock().unwrap_or_else(|held| held.into_inner()) = on;
        self.resumed.notify_all();
    }

    pub(super) fn read(&self, bytes: u64) {
        self.files.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(super) fn compare(&self, total: u64) {
        self.compare_total.store(total, Ordering::Relaxed);
        self.comparing.store(true, Ordering::Release);
    }

    pub(super) fn compared(&self, bytes: u64) {
        self.compared.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(super) fn progress(&self) -> Progress {
        let compare_total = self.compare_total.load(Ordering::Relaxed);
        Progress {
            phase: if self.comparing.load(Ordering::Acquire) {
                Phase::Comparing
            } else {
                Phase::Reading
            },
            paused: *self.paused.lock().unwrap_or_else(|held| held.into_inner()),
            files: self.files.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            compare_total,
            compared: self.compared.load(Ordering::Relaxed).min(compare_total),
        }
    }
}
