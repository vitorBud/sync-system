//! Arquivos soltos na janela. Os caminhos ficam aqui; a tela recebe só um código do gesto e a
//! quantidade, e escolhe para qual computador enviar.

use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{DragDropEvent, Emitter, Manager, Window};
use uuid::Uuid;

const VALID: Duration = Duration::from_secs(600);

struct Gesture {
    ticket: String,
    paths: Vec<PathBuf>,
    at: Instant,
}

#[derive(Default)]
pub(crate) struct Dropped(Mutex<Option<Gesture>>);

impl Dropped {
    fn keep(&self, paths: Vec<PathBuf>) -> Option<String> {
        let ticket = Uuid::new_v4().to_string();
        *self.0.lock().ok()? = Some(Gesture {
            ticket: ticket.clone(),
            paths,
            at: Instant::now(),
        });
        Some(ticket)
    }

    pub(super) fn read(&self, ticket: &str) -> Option<Vec<PathBuf>> {
        self.0
            .lock()
            .ok()?
            .as_ref()
            .filter(|gesture| gesture.ticket == ticket && gesture.at.elapsed() < VALID)
            .map(|gesture| gesture.paths.clone())
    }

    pub(super) fn forget(&self, ticket: &str) {
        if let Ok(mut current) = self.0.lock() {
            if current
                .as_ref()
                .is_some_and(|gesture| gesture.ticket == ticket)
            {
                *current = None;
            }
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
enum Notice {
    Over { count: usize },
    Left,
    Dropped { ticket: String, count: usize },
}

pub(crate) fn handle(window: &Window, event: &DragDropEvent) {
    if window.label() != "main" {
        return;
    }
    let notice = match event {
        DragDropEvent::Enter { paths, .. } if !paths.is_empty() => {
            Notice::Over { count: paths.len() }
        }
        DragDropEvent::Drop { paths, .. } if !paths.is_empty() => {
            let Some(ticket) = window.state::<Dropped>().keep(paths.clone()) else {
                return;
            };
            Notice::Dropped {
                ticket,
                count: paths.len(),
            }
        }
        DragDropEvent::Drop { .. } | DragDropEvent::Leave => Notice::Left,
        _ => return,
    };
    let _ = window.app_handle().emit_to("main", "connect:drop", notice);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_file_is_only_reachable_with_the_code_of_the_last_gesture() {
        let dropped = Dropped::default();
        let first = dropped.keep(vec!["/a".into()]).unwrap();
        let second = dropped.keep(vec!["/b".into()]).unwrap();
        assert!(dropped.read(&first).is_none());
        dropped.forget(&first);
        assert_eq!(dropped.read(&second).unwrap(), [PathBuf::from("/b")]);
        dropped.forget(&second);
        assert!(dropped.read(&second).is_none());
    }
}
