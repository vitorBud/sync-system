use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
};

use notify::{
    event::{ModifyKind, RemoveKind, RenameMode},
    Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};

use super::{filesystem, folder_state, CollectorState, KINDS};

pub(super) struct Observer {
    watch: Option<RecommendedWatcher>,
    pending: Receiver<notify::Result<Event>>,
    overflow: Arc<AtomicBool>,
}

impl Observer {
    pub(super) fn open(policy: &filesystem::Policy, states: &mut [CollectorState; 3]) -> Self {
        let (send, pending) = mpsc::sync_channel(256);
        let overflow = Arc::new(AtomicBool::new(false));
        let mut result = Self {
            watch: None,
            pending,
            overflow: overflow.clone(),
        };
        let mut roots = Vec::new();
        for kind in KINDS[1..]
            .iter()
            .filter(|kind| policy.allowed[kind.index()])
        {
            states[kind.index()] = CollectorState::NoFolders;
            for folder in policy.folders.iter().filter(|folder| folder.kind == *kind) {
                let root = Path::new(&folder.path);
                match folder_state(policy, *kind, root) {
                    Ok(()) => roots.push((root, *kind)),
                    Err(CollectorState::NoFolders) => {}
                    Err(state) => states[kind.index()] = state,
                }
            }
        }
        if roots.is_empty() {
            return result;
        }
        let watcher = RecommendedWatcher::new(
            move |event| {
                if send.try_send(event).is_err() {
                    overflow.store(true, Ordering::Release);
                }
            },
            Config::default().with_follow_symlinks(false),
        );
        let Ok(mut watcher) = watcher else {
            for (_, kind) in roots {
                states[kind.index()] = CollectorState::Error;
            }
            return result;
        };
        roots.sort_by_key(|(root, _)| root.components().count());
        let mut watched: Vec<PathBuf> = Vec::new();
        for (root, kind) in roots {
            if watched.iter().any(|path| root.starts_with(path)) {
                states[kind.index()] = CollectorState::Recording;
                continue;
            }
            match watcher.watch(root, RecursiveMode::Recursive) {
                Ok(()) => {
                    states[kind.index()] = CollectorState::Recording;
                    watched.push(root.to_owned());
                }
                Err(error) => {
                    if states[kind.index()] != CollectorState::Recording {
                        states[kind.index()] = match error.kind {
                            notify::ErrorKind::Io(error)
                                if error.kind() == ErrorKind::PermissionDenied =>
                            {
                                CollectorState::PermissionRequired
                            }
                            _ => CollectorState::Error,
                        };
                    }
                }
            }
        }
        if !watched.is_empty() {
            result.watch = Some(watcher);
        }
        result
    }

    pub(super) fn watching(&self) -> bool {
        self.watch.is_some()
    }

    pub(super) fn drain(
        &mut self,
        policy: &filesystem::Policy,
        batch: &mut filesystem::Batch,
        now: i64,
    ) -> bool {
        let mut error = self.overflow.swap(false, Ordering::AcqRel);
        for event in self.pending.try_iter().take(256) {
            let Ok(event) = event else {
                error = true;
                continue;
            };
            if event.need_rescan() {
                error = true;
                continue;
            }
            if let Some(notice) = notice(event.kind) {
                batch.notice(policy, notice, &event.paths, now);
            }
        }
        error
    }
}

fn notice(kind: EventKind) -> Option<filesystem::Notice> {
    use filesystem::Notice;
    match kind {
        EventKind::Create(_) => Some(Notice::Create),
        EventKind::Modify(ModifyKind::Data(_)) => Some(Notice::Modify),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => Some(Notice::Rename),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => None,
        EventKind::Modify(ModifyKind::Name(_) | ModifyKind::Any | ModifyKind::Other) => {
            Some(Notice::Unknown)
        }
        EventKind::Remove(RemoveKind::Folder) => None,
        EventKind::Remove(kind) => Some(Notice::Remove {
            known_file: kind == RemoveKind::File,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs, thread,
        time::{Duration, Instant},
    };

    use super::*;
    use crate::memory::{
        db,
        models::{CollectorKind, HistoryQuery, CONSENT_VERSION},
        service::MemoryService,
    };

    #[test]
    fn native_watcher_persists_a_temporary_file_and_stops_after_pause() {
        let home = tempfile::tempdir().unwrap();
        let selected = home.path().join("selected");
        fs::create_dir(&selected).unwrap();
        let service = MemoryService::new().with_home(Some(home.path().to_owned()));
        service.initialize(Ok(home.path().join("storage"))).unwrap();
        service.enable(true, CONSENT_VERSION).unwrap();
        service
            .authorize_folder(&selected, CollectorKind::Files)
            .unwrap();
        service
            .set_collector(CollectorKind::Files, true, true, 1)
            .unwrap();
        let epoch = service.control.epoch();
        let policy = service.policy(epoch).unwrap().unwrap();
        let mut states = [CollectorState::Disabled; 3];
        let mut observer = Observer::open(&policy.files, &mut states);
        assert_eq!(
            states[CollectorKind::Files.index()],
            CollectorState::Recording
        );
        assert!(observer.watching());

        let mut batch = filesystem::Batch::default();
        let started = db::utc_now_ms().unwrap();
        fs::write(selected.join("activity.txt"), b"synthetic data").unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let now = db::utc_now_ms().unwrap();
            assert!(!observer.drain(&policy.files, &mut batch, now));
            let entries = batch.ready(&policy.files, now);
            if !entries.is_empty() {
                assert!(service
                    .write_samples(epoch, &policy, &[], &entries, now)
                    .unwrap()
                    .unwrap()
                    .1
                    .unwrap());
                break;
            }
            assert!(
                Instant::now() < deadline,
                "native observer delivered no file event"
            );
            thread::sleep(Duration::from_millis(50));
        }

        drop(observer);
        service.set_paused(true).unwrap();
        let paused = service.policy(service.control.epoch()).unwrap().unwrap();
        let observer = Observer::open(&paused.files, &mut states);
        assert!(!observer.watching());
        assert_eq!(service.counts().unwrap().activity_events, 1);
        let history = service
            .history(HistoryQuery {
                from_utc_ms: started,
                to_utc_ms: db::utc_now_ms().unwrap() + 1,
                after: None,
                limit: 10,
            })
            .unwrap();
        let record = &history.records[0];
        assert_eq!(record.title.as_deref(), Some("activity.txt"));
        assert!(
            service
                .record_location(&record.cursor.id)
                .unwrap()
                .unwrap()
                .exists
        );
    }
}
