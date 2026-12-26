use std::{
    path::Path,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager};

use super::{application, filesystem, platform, Control, Live, KINDS};
use crate::core::events::{Event, Events};
use crate::memory::{
    db,
    models::{CollectorKind, CollectorState, MemoryError},
    service::MemoryService,
};

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod observer;

pub(crate) struct Worker {
    control: Arc<Control>,
    joins: Mutex<Vec<JoinHandle<()>>>,
}

impl Worker {
    pub(crate) fn stop(&self) {
        self.control.stop();
        if let Ok(mut handles) = self.joins.lock() {
            for handle in handles.drain(..) {
                let _ = handle.join();
            }
        }
    }
}

pub(crate) fn start(app: AppHandle, service: MemoryService) -> Worker {
    let control = service.control.clone();
    let join = super::supported().then(|| {
        thread::Builder::new().name("sync-memory".into()).spawn({
            let app = app.clone();
            let service = service.clone();
            move || run(app, service)
        })
    });
    if join.as_ref().is_some_and(|join| join.is_err()) {
        control
            .worker_failed
            .store(true, std::sync::atomic::Ordering::Release);
        let _ = app.emit("memory:changed", false);
    }
    let mut joins: Vec<_> = join.and_then(Result::ok).into_iter().collect();
    if super::supported() {
        if let Ok(index) = thread::Builder::new()
            .name("sync-memory-index".into())
            .spawn({
                let app = app.clone();
                let service = service.clone();
                move || crate::memory::personal_index::run(app, service)
            })
        {
            joins.push(index);
        }
        if let Ok(git) = thread::Builder::new()
            .name("sync-memory-git".into())
            .spawn(move || run_git(app, service))
        {
            joins.push(git);
        }
    }
    Worker {
        control,
        joins: Mutex::new(joins),
    }
}

fn run_git(app: AppHandle, service: MemoryService) {
    let control = &service.control;
    while !control.stopped() {
        let epoch = control.epoch();
        let enabled = service
            .policy(epoch)
            .ok()
            .flatten()
            .is_some_and(|policy| policy.collect_git);
        if enabled {
            let next = Instant::now() + Duration::from_secs(20);
            let mut changed = false;
            if let Ok(now) = db::utc_now_ms() {
                for _ in 0..3 {
                    if control.stopped() || control.epoch() != epoch || Instant::now() >= next {
                        break;
                    }
                    changed |= service.poll_project_git(epoch, now).unwrap_or(false);
                }
            }
            if changed {
                let _ = app.emit("memory:changed", true);
            }
            control.wait(epoch, Some(next.saturating_duration_since(Instant::now())));
        } else {
            control.wait(epoch, None);
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
use observer::Observer;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
struct Observer;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
impl Observer {
    fn open(_: &filesystem::Policy, _: &mut [CollectorState; 3]) -> Self {
        Self
    }
    fn drain(&mut self, _: &filesystem::Policy, _: &mut filesystem::Batch, _: i64) -> bool {
        false
    }
    fn watching(&self) -> bool {
        false
    }
}

fn storage_state(error: MemoryError) -> CollectorState {
    if error == MemoryError::FolderPermissionRequired {
        CollectorState::PermissionRequired
    } else {
        CollectorState::Error
    }
}

/// Avisa a troca de aplicativo depois que o Memory a registrou.
fn announce(events: &Events, changes: &[application::Change]) {
    for change in changes {
        let (session, active) = match change {
            application::Change::Open(session) => (session, true),
            application::Change::Close(session) => (session, false),
            application::Change::Checkpoint(_) => continue,
        };
        events.publish(Event::Application {
            key: session.app.key.clone(),
            active,
        });
    }
}

fn run(app: AppHandle, service: MemoryService) {
    let control = &service.control;
    let events = app.state::<Events>().inner().clone();
    let mut retention_due = Instant::now() + Duration::from_secs(3600);
    'configuration: while !control.stopped() {
        let epoch = control.epoch();
        let policy = match service.policy(epoch) {
            Ok(Some(policy)) => policy,
            _ => {
                // Pausada ou desligada, a Memória continua obedecendo ao tempo de retenção.
                let left = retention_due.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    retention_due = Instant::now() + Duration::from_secs(3600);
                    let removed = db::utc_now_ms()
                        .and_then(|now| service.maintain_retention(now))
                        .unwrap_or(false);
                    if removed {
                        let _ = app.emit("memory:changed", true);
                    }
                } else {
                    control.wait(epoch, Some(left));
                }
                continue;
            }
        };
        let mut states = [CollectorState::Disabled; 3];
        let wants_files = KINDS[1..]
            .iter()
            .any(|kind| policy.files.allowed[kind.index()]);
        let use_apps = policy.files.allowed[CollectorKind::Applications.index()];
        if use_apps {
            states[0] = CollectorState::Initializing;
        }
        let mut observer = Observer::open(&policy.files, &mut states);
        let mut batch = filesystem::Batch::default();
        let mut tracker = application::Tracker::default();
        let mut app_due = Instant::now();
        let mut watch_retry = Instant::now() + Duration::from_secs(20);
        let mut recover_apps = false;
        let mut configuration_changed = true;

        loop {
            if control.stopped() {
                let changes =
                    db::utc_now_ms().map_or_else(|_| Vec::new(), |now| tracker.advance(now, None));
                let _ = service.finish_sessions(&changes);
                break 'configuration;
            }
            if control.epoch() != epoch {
                continue 'configuration;
            }

            let Ok(now) = db::utc_now_ms() else {
                control.wait(epoch, Some(Duration::from_secs(3)));
                continue;
            };
            let tick = Instant::now();
            let mut recorded = configuration_changed;
            configuration_changed = false;
            if tick >= retention_due {
                recorded |= service.maintain_retention(now).unwrap_or(false);
                retention_due = tick + Duration::from_secs(3600);
            }

            let mut changes = Vec::new();
            if use_apps && tick >= app_due {
                app_due = tick + Duration::from_secs(2);
                if recover_apps {
                    recover_apps = service.finish_sessions(&[]).is_err();
                }
                if !recover_apps {
                    let (sample, blocked) = match platform::sample() {
                        platform::Sample::Active(app, idle)
                            if !app.excluded(&policy.excluded_apps) =>
                        {
                            (Some((app, idle)), false)
                        }
                        platform::Sample::PermissionRequired => (None, true),
                        _ => (None, false),
                    };
                    changes = tracker.advance(now, sample);
                    states[0] = if blocked {
                        CollectorState::PermissionRequired
                    } else if tracker.active().is_some() {
                        CollectorState::Recording
                    } else {
                        CollectorState::Idle
                    };
                }
            }

            let watch_error = observer.drain(&policy.files, &mut batch, now);
            let entries = batch.ready(&policy.files, now);
            if watch_error || batch.saturated {
                for kind in KINDS[1..]
                    .iter()
                    .filter(|kind| policy.files.allowed[kind.index()])
                {
                    states[kind.index()] = CollectorState::Error;
                }
            }
            if !changes.is_empty() || !entries.is_empty() {
                match service.write_samples(epoch, &policy, &changes, &entries, now) {
                    Ok(Some((apps, files))) => {
                        if apps.is_ok() {
                            announce(&events, &changes);
                        }
                        if apps.is_err() {
                            tracker = application::Tracker::default();
                            recover_apps = true;
                            states[0] = CollectorState::Error;
                        }
                        if files.is_err() {
                            for kind in KINDS[1..]
                                .iter()
                                .filter(|kind| policy.files.allowed[kind.index()])
                            {
                                states[kind.index()] = CollectorState::Error;
                            }
                        }
                        recorded |= apps.unwrap_or(false) || files.unwrap_or(false);
                    }
                    Ok(None) if control.stopped() => continue,
                    Ok(None) => continue 'configuration,
                    Err(_) => {
                        if !changes.is_empty() {
                            tracker = application::Tracker::default();
                            recover_apps = true;
                            states[0] = CollectorState::Error;
                        }
                        if !entries.is_empty() {
                            for kind in KINDS[1..]
                                .iter()
                                .filter(|kind| policy.files.allowed[kind.index()])
                            {
                                states[kind.index()] = CollectorState::Error;
                            }
                        }
                    }
                }
            }
            if wants_files && tick >= watch_retry {
                if KINDS[1..].iter().any(|kind| {
                    matches!(
                        states[kind.index()],
                        CollectorState::Error | CollectorState::PermissionRequired
                    )
                }) {
                    observer = Observer::open(&policy.files, &mut states);
                    batch = filesystem::Batch::default();
                }
                watch_retry = tick + Duration::from_secs(20);
            }
            if control.epoch() == epoch {
                let status_changed = control.publish(Live {
                    epoch,
                    states,
                    active: tracker.active(),
                });
                if recorded || status_changed {
                    let _ = app.emit("memory:changed", recorded);
                }
            }

            let next = if observer.watching() {
                tick + Duration::from_millis(500)
            } else if wants_files {
                watch_retry
            } else {
                retention_due
            };
            let next = if use_apps { next.min(app_due) } else { next };
            control.wait(
                epoch,
                Some(
                    next.min(retention_due)
                        .saturating_duration_since(Instant::now()),
                ),
            );
        }
    }
    let _ = service.finish_sessions(&[]);
}

fn folder_state(
    policy: &filesystem::Policy,
    kind: CollectorKind,
    root: &Path,
) -> Result<(), CollectorState> {
    if !policy.allowed[kind.index()] || policy.excluded_path(root) {
        return Err(CollectorState::NoFolders);
    }
    policy.validate_root(root).map_err(storage_state)
}
