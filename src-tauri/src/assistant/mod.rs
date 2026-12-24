//! Assistente: conversas com um modelo escolhido pela pessoa, sobre os dados que o SYNC já tem.
//! O principal é o ChatGPT, com a conta e o plano da pessoa, depois de entrar e autorizar o que
//! pode sair. Um modelo do Ollama fica para emergência e só responde quando a pessoa pede.

mod account;
pub(crate) mod commands;
mod engine;
mod model;
mod provider;
mod store;
#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests;
mod time;
mod tools;

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{App, AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::{
    connect,
    core::{
        actions::{approvals::VALID_FOR, effects::Desktop, Action, ActionCore, Cancel},
        diagnostics,
    },
};
use account::Account;
use engine::{Answer, Engine, Person};
use model::{Card, Problem, ProviderId};
use store::Store;
use tools::Policy;

/// Intervalo mínimo entre avisos de texto novo para a tela.
const PACE: Duration = Duration::from_millis(80);

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

struct Pending {
    id: String,
    action: Action,
    card: Card,
    expires: Instant,
    answer: Option<Answer>,
}

/// A resposta em andamento. Uma de cada vez.
struct Live {
    conversation: String,
    text: String,
    tool: Option<String>,
    pending: Option<Pending>,
    cancel: Cancel,
    told: Instant,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveView {
    conversation: String,
    text: String,
    tool: Option<String>,
    proposal: Option<ProposalView>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProposalView {
    id: String,
    card: Card,
    expires_in_ms: u64,
}

pub(crate) struct Assistant {
    directory: Option<PathBuf>,
    /// Abertos no primeiro uso.
    opened: Mutex<Option<(Arc<Store>, Arc<Account>)>>,
    /// A espera pela volta do navegador, uma de cada vez.
    signing: Mutex<Option<Cancel>>,
    live: Mutex<Option<Live>>,
    decided: Condvar,
}

pub(crate) fn setup(app: &mut App) {
    app.manage(Assistant {
        directory: app.path().app_data_dir().ok(),
        opened: Mutex::default(),
        signing: Mutex::default(),
        live: Mutex::default(),
        decided: Condvar::new(),
    });
}

/// Interrompe a resposta ao fechar o SYNC. O texto recebido até ali já foi mostrado.
pub(crate) fn stop(app: &AppHandle) {
    let state = app.state::<Assistant>();
    state.cancel();
    state.cancel_sign_in();
}

/// Só mede um banco que já existe.
pub(crate) fn measure(app: &AppHandle) -> Option<diagnostics::Database> {
    app.state::<Assistant>().existing()?.measure()
}

pub(crate) fn compact(app: &AppHandle) {
    if let Some(store) = app.state::<Assistant>().existing() {
        store.compact();
    }
}

impl Assistant {
    fn directory(&self) -> io::Result<&Path> {
        self.directory
            .as_deref()
            .ok_or_else(|| io::Error::other("no data directory"))
    }

    fn open(&self) -> io::Result<(Arc<Store>, Arc<Account>)> {
        let mut opened = self
            .opened
            .lock()
            .map_err(|_| io::Error::other("assistant unavailable"))?;
        if let Some(opened) = &*opened {
            return Ok(opened.clone());
        }
        let directory = self.directory()?;
        // Uma chamada que ficou sem resultado quando o SYNC fechou é completada na próxima
        // pergunta, por `Engine::repair`.
        let store = Arc::new(Store::open(directory)?);
        let account = Account::new(store.clone(), directory.into())
            .map_err(|_| io::Error::other("no network client"))?;
        Ok(opened.insert((store, Arc::new(account))).clone())
    }

    fn store(&self) -> io::Result<Arc<Store>> {
        Ok(self.open()?.0)
    }

    fn client(&self, provider: ProviderId) -> Result<Box<dyn provider::Provider>, Problem> {
        match provider {
            ProviderId::Chatgpt => provider::chatgpt(self.open().map_err(|_| Problem::Failed)?.1),
            ProviderId::Ollama => provider::ollama(),
        }
    }

    fn signing(&self) -> MutexGuard<'_, Option<Cancel>> {
        self.signing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn cancel_sign_in(&self) {
        if let Some(cancel) = &*self.signing() {
            cancel.cancel();
        }
    }

    fn existing(&self) -> Option<Arc<Store>> {
        store::exists(self.directory.as_deref()?).then_some(())?;
        self.store().ok()
    }

    fn live(&self) -> MutexGuard<'_, Option<Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn cancel(&self) {
        if let Some(live) = &*self.live() {
            live.cancel.cancel();
        }
        self.decided.notify_all();
    }

    fn view(&self) -> Option<LiveView> {
        self.live().as_ref().map(|live| LiveView {
            conversation: live.conversation.clone(),
            text: live.text.clone(),
            tool: live.tool.clone(),
            proposal: live
                .pending
                .as_ref()
                .filter(|pending| pending.answer.is_none())
                .map(|pending| ProposalView {
                    id: pending.id.clone(),
                    card: pending.card.clone(),
                    expires_in_ms: pending
                        .expires
                        .saturating_duration_since(Instant::now())
                        .as_millis() as u64,
                }),
        })
    }

    /// Reserva a única resposta em andamento.
    fn begin(&self, conversation: &str) -> Option<Cancel> {
        let mut live = self.live();
        if live.is_some() {
            return None;
        }
        let cancel = Cancel::default();
        *live = Some(Live {
            conversation: conversation.into(),
            text: String::new(),
            tool: None,
            pending: None,
            cancel: cancel.clone(),
            told: Instant::now(),
        });
        Some(cancel)
    }

    /// O gesto na tela. A aprovação nasce aqui, para a ação exata que o cartão mostrou.
    fn decide(&self, proposal: &str, approved: bool, core: &ActionCore) -> bool {
        let mut live = self.live();
        let Some(pending) =
            live.as_mut()
                .and_then(|live| live.pending.as_mut())
                .filter(|pending| {
                    pending.id == proposal
                        && pending.answer.is_none()
                        && pending.expires > Instant::now()
                })
        else {
            return false;
        };
        let answer = if approved {
            match core.approve(pending.action.clone()) {
                Some(approval) => Answer::Approved(approval),
                None => return false,
            }
        } else {
            Answer::Declined
        };
        pending.answer = Some(answer);
        self.decided.notify_all();
        true
    }
}

fn owners(app: &AppHandle) -> HashSet<String> {
    connect::service(app)
        .and_then(|connect| connect.assistant_owners().ok())
        .unwrap_or_default()
}

fn policy(app: &AppHandle, store: &Store, provider: ProviderId) -> Option<Policy> {
    let consent = store.provider(provider).ok()?.consent;
    engine::policy(provider.external(), consent, || owners(app))
}

/// A janela principal acompanha por eventos e lê o estado completo quando precisa.
struct Screen<'a> {
    app: &'a AppHandle,
    state: &'a Assistant,
}

impl Screen<'_> {
    fn tell(&self) {
        let _ = self
            .app
            .emit_to("main", "assistant:live", self.state.view());
    }

    fn update(&self, change: impl FnOnce(&mut Live)) {
        if let Some(live) = &mut *self.state.live() {
            change(live);
            live.told = Instant::now();
        }
        self.tell();
    }
}

impl Person for Screen<'_> {
    fn text(&self, new: &str) {
        let due = match &mut *self.state.live() {
            Some(live) => {
                live.text.push_str(new);
                let due = live.told.elapsed() >= PACE;
                if due {
                    live.told = Instant::now();
                }
                due
            }
            None => false,
        };
        if due {
            self.tell();
        }
    }

    fn using(&self, tool: Option<&str>) {
        self.update(|live| live.tool = tool.map(str::to_owned));
    }

    fn saved(&self) {
        // O texto gravado passa a vir do histórico.
        self.update(|live| live.text.clear());
        let _ = self.app.emit_to("main", "assistant:changed", ());
    }

    fn ask(&self, action: &Action, card: &Card) -> Answer {
        self.update(|live| {
            live.pending = Some(Pending {
                id: Uuid::new_v4().to_string(),
                action: action.clone(),
                card: card.clone(),
                expires: Instant::now() + VALID_FOR,
                answer: None,
            });
        });
        let mut guard = self.state.live();
        let answer = loop {
            let Some(live) = guard.as_mut() else {
                return Answer::Cancelled;
            };
            let cancelled = live.cancel.is_cancelled();
            let Some(pending) = live.pending.as_mut() else {
                return Answer::Cancelled;
            };
            if let Some(answer) = pending.answer.take() {
                break answer;
            }
            if cancelled {
                break Answer::Cancelled;
            }
            let left = pending.expires.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break Answer::Expired;
            }
            guard = self
                .state
                .decided
                .wait_timeout(guard, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        };
        drop(guard);
        self.update(|live| live.pending = None);
        answer
    }
}

/// Responde fora da linha da interface. `cancel` vem de `Assistant::begin`.
fn respond(app: AppHandle, conversation: String, cancel: Cancel) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Assistant>();
        // Libera a vaga mesmo se algo falhar no caminho.
        struct Finish<'a>(&'a AppHandle, &'a Assistant);
        impl Drop for Finish<'_> {
            fn drop(&mut self) {
                *self.1.live() = None;
                let _ = self.0.emit_to("main", "assistant:live", None::<LiveView>);
                let _ = self.0.emit_to("main", "assistant:changed", ());
            }
        }
        let _finish = Finish(&app, &state);
        let _ = run(&app, &state, &conversation, &cancel);
    });
}

fn run(app: &AppHandle, state: &Assistant, id: &str, cancel: &Cancel) -> io::Result<()> {
    let store = state.store()?;
    let provider = store.conversation(id)?.provider;
    let client = match state.client(provider) {
        Ok(client) => client,
        Err(problem) => return store.append(id, &engine::problem(problem), now_ms()),
    };
    Engine {
        store: &store,
        provider: &*client,
        core: &app.state::<ActionCore>(),
        effects: &Desktop(app.clone()),
        policy: &|| policy(app, &store, provider),
        person: &Screen { app, state },
        cancel,
        now: &now_ms,
    }
    .answer(id)
}
