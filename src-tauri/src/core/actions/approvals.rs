//! Aprovações de uso único. Cada uma vale para uma ação exata, por pouco tempo. Quem pede a
//! ação não consegue aprová-la: a aprovação nasce de um gesto do usuário na tela.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use uuid::Uuid;

use super::Action;

pub(crate) const VALID_FOR: Duration = Duration::from_secs(120);
const LIMIT: usize = 16;

#[derive(Default)]
pub(crate) struct Approvals(HashMap<String, (Action, Instant)>);

impl Approvals {
    pub(crate) fn issue(&mut self, action: Action, now: Instant) -> Option<String> {
        self.0.retain(|_, (_, expires)| *expires > now);
        if self.0.len() >= LIMIT {
            return None;
        }
        let id = Uuid::new_v4().to_string();
        self.0.insert(id.clone(), (action, now + VALID_FOR));
        Some(id)
    }

    /// Consome a aprovação mesmo quando ela não serve, para que não possa ser testada de novo.
    pub(crate) fn consume(&mut self, id: &str, action: &Action, now: Instant) -> bool {
        self.0
            .remove(id)
            .is_some_and(|(approved, expires)| approved == *action && expires > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_approval_works_once_for_the_same_action_and_only_in_time() {
        let mut approvals = Approvals::default();
        let now = Instant::now();
        let game = |id: &str| Action::LaunchGame { game: id.into() };

        let id = approvals.issue(game("a"), now).unwrap();
        assert!(approvals.consume(&id, &game("a"), now));
        assert!(!approvals.consume(&id, &game("a"), now));

        let id = approvals.issue(game("a"), now).unwrap();
        assert!(!approvals.consume(&id, &game("b"), now));
        assert!(!approvals.consume(&id, &game("a"), now));

        let id = approvals.issue(game("a"), now).unwrap();
        assert!(!approvals.consume(&id, &game("a"), now + VALID_FOR));
        assert!(!approvals.consume("missing", &game("a"), now));

        for _ in 0..LIMIT {
            approvals.issue(game("a"), now).unwrap();
        }
        assert!(approvals.issue(game("a"), now).is_none());
        assert!(approvals.issue(game("a"), now + VALID_FOR).is_some());
    }
}
