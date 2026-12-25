pub(super) mod application;
pub(crate) mod filesystem;
mod platform;
pub(crate) mod volume;
mod worker;

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Condvar, Mutex,
};
use std::time::Duration;

pub(crate) use worker::{start, Worker};

use super::models::{ActiveApplication, CollectorKind, CollectorState};

#[derive(Clone)]
pub(super) struct Live {
    pub(super) epoch: u64,
    pub(super) states: [CollectorState; 3],
    pub(super) active: Option<ActiveApplication>,
}

#[derive(Default)]
pub(super) struct Control {
    epoch: AtomicU64,
    stopping: AtomicBool,
    worker_failed: AtomicBool,
    changed: Condvar,
    boundary: Mutex<()>,
    live: Mutex<Option<Live>>,
}

impl Control {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub(super) fn stopped(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    pub(super) fn worker_failed(&self) -> bool {
        self.worker_failed.load(Ordering::Acquire)
    }

    pub(super) fn invalidate(&self) {
        let _guard = self.boundary.lock().ok();
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.changed.notify_all();
    }

    fn stop(&self) {
        self.stopping.store(true, Ordering::Release);
        self.invalidate();
    }

    pub(super) fn wait(&self, epoch: u64, timeout: Option<Duration>) {
        let Ok(guard) = self.boundary.lock() else {
            return;
        };
        let unchanged = |_: &mut ()| !self.stopped() && self.epoch() == epoch;
        match timeout {
            Some(timeout) => drop(self.changed.wait_timeout_while(guard, timeout, unchanged)),
            None => drop(self.changed.wait_while(guard, unchanged)),
        }
    }

    pub(super) fn live(&self, epoch: u64) -> Option<Live> {
        self.live
            .lock()
            .ok()?
            .as_ref()
            .filter(|live| live.epoch == epoch)
            .cloned()
    }

    fn publish(&self, live: Live) -> bool {
        let Ok(mut current) = self.live.lock() else {
            return false;
        };
        let changed = current.as_ref().is_none_or(|old| {
            fn estimate(active: &ActiveApplication) -> i64 {
                (active.last_activity_at_utc_ms - active.started_at_utc_ms) / 20_000
            }
            let active_changed = match (&old.active, &live.active) {
                (Some(previous), Some(next)) => {
                    previous.id != next.id || estimate(previous) != estimate(next)
                }
                (None, None) => false,
                _ => true,
            };
            old.epoch != live.epoch || old.states != live.states || active_changed
        });
        *current = Some(live);
        changed
    }
}

pub(super) const KINDS: [CollectorKind; 3] = [
    CollectorKind::Applications,
    CollectorKind::Files,
    CollectorKind::Downloads,
];

pub(super) fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}
