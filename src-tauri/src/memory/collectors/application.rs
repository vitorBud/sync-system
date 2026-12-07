use uuid::Uuid;

use crate::memory::models::ActiveApplication;

pub(crate) const IDLE_LIMIT_MS: i64 = 300_000;
const SWITCH_CONFIRM_MS: i64 = 1_800;
const CHECKPOINT_MS: i64 = 20_000;
const INTERRUPTED_MS: i64 = 7_000;

#[derive(Clone, Debug)]
pub(crate) struct Application {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) platform: &'static str,
}

impl Application {
    pub(crate) fn new(key: &str, name: &str, platform: &'static str) -> Option<Self> {
        let clean = |text: &str| -> Option<String> {
            let text = text.trim();
            (!text.is_empty()
                && text.len() <= 255
                && !text.chars().any(char::is_control)
                && !text.contains(['/', '\\', ':']))
            .then(|| text.to_string())
        };
        Some(Self {
            key: clean(key)?.to_lowercase(),
            name: clean(name)?,
            platform,
        })
    }

    pub(crate) fn excluded(&self, exclusions: &[String]) -> bool {
        let name = self.name.to_lowercase();
        exclusions.iter().any(|item| {
            item == &self.key
                || item == &name
                || self.key.strip_suffix(".exe") == Some(item.as_str())
        })
    }
}

#[derive(Clone)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) app: Application,
    pub(crate) start: i64,
    pub(crate) evidence: i64,
    checkpoint: i64,
}

pub(crate) enum Change {
    Open(Session),
    Checkpoint(Session),
    Close(Session),
}

#[derive(Default)]
pub(crate) struct Tracker {
    candidate: Option<(Application, i64)>,
    session: Option<Session>,
    last_sample: Option<i64>,
}

impl Tracker {
    pub(crate) fn active(&self) -> Option<ActiveApplication> {
        self.session.as_ref().map(|session| ActiveApplication {
            id: session.id.clone(),
            name: session.app.name.clone(),
            started_at_utc_ms: session.start,
            last_activity_at_utc_ms: session.evidence,
        })
    }

    pub(crate) fn advance(&mut self, now: i64, sample: Option<(Application, i64)>) -> Vec<Change> {
        let mut changes = Vec::new();
        let interrupted = self
            .last_sample
            .is_some_and(|last| now < last || now.saturating_sub(last) > INTERRUPTED_MS);
        self.last_sample = Some(now);
        if interrupted {
            self.candidate = None;
            changes.extend(self.session.take().map(Change::Close));
        }

        let Some((app, idle)) = sample.filter(|(_, idle)| (0..IDLE_LIMIT_MS).contains(idle)) else {
            self.candidate = None;
            changes.extend(self.session.take().map(Change::Close));
            return changes;
        };

        if let Some(session) = self
            .session
            .as_mut()
            .filter(|session| session.app.key == app.key)
        {
            let evidence = (now - idle).max(session.start).max(session.evidence);
            session.evidence = evidence;
            if evidence - session.checkpoint >= CHECKPOINT_MS {
                session.checkpoint = evidence;
                changes.push(Change::Checkpoint(session.clone()));
            }
            return changes;
        }

        changes.extend(self.session.take().map(Change::Close));
        match self.candidate.take() {
            Some((previous, start))
                if previous.key == app.key && now - start >= SWITCH_CONFIRM_MS =>
            {
                let evidence = (now - idle).max(start);
                let session = Session {
                    id: Uuid::new_v4().to_string(),
                    app,
                    start,
                    evidence,
                    checkpoint: evidence,
                };
                changes.push(Change::Open(session.clone()));
                self.session = Some(session);
            }
            Some((previous, start)) if previous.key == app.key => {
                self.candidate = Some((app, start))
            }
            _ => self.candidate = Some((app, now)),
        }
        changes
    }
}
