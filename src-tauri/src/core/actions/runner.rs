//! Checagem, execução, cancelamento e auditoria, iguais para todo mundo que pede uma ação.

use std::{
    path::Path,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Serialize, Serializer};
use serde_json::Value;

use super::{approvals::Approvals, audit::Audit, Action, Risk};

/// Quem pede a ação e com que autorização.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Authority<'a> {
    /// Um gesto do usuário na tela. `confirmed` vem da confirmação própria da ação sensível.
    Interface { confirmed: bool },
    /// Uma regra que o usuário ativou. Ação sensível exige autorização na regra.
    Automation { allows_sensitive: bool },
    /// O Assistente. Só consulta livremente; todo efeito exige aprovação de uso único.
    Assistant { approval: Option<&'a str> },
}

impl Authority<'_> {
    fn name(self) -> &'static str {
        match self {
            Self::Interface { .. } => "interface",
            Self::Automation { .. } => "automation",
            Self::Assistant { .. } => "assistant",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Stage {
    /// O efeito foi observado aqui.
    Completed,
    /// O pedido foi entregue; o efeito ainda não foi confirmado.
    Requested,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Outcome {
    pub(crate) stage: Stage,
    pub(crate) message: String,
    pub(crate) data: Value,
}

impl Outcome {
    pub(crate) fn completed(message: impl Into<String>, data: Value) -> Self {
        Self {
            stage: Stage::Completed,
            message: message.into(),
            data,
        }
    }

    pub(crate) fn requested(message: impl Into<String>, data: Value) -> Self {
        Self {
            stage: Stage::Requested,
            message: message.into(),
            data,
        }
    }
}

impl Outcome {
    /// O que dizer depois da ação. `false` quando o efeito pedido não aconteceu.
    pub(crate) fn verdict(&self, action: &Action) -> (bool, String) {
        match action {
            Action::RequestWake { .. } => {
                let received = self.data["received"] == true;
                let text = match self.data["outcome"].as_str() {
                    Some("sent") => {
                        return (
                            true,
                            "O outro computador enviou o Wake-on-LAN. Ainda não há confirmação de que o destino ligou.".into(),
                        )
                    }
                    Some("denied") => "O outro computador recusou: ele não autoriza este pedido.",
                    Some("noLocalLink") => "O outro computador não está na rede do destino. Nada foi enviado.",
                    Some("ambiguousLink") => "O outro computador tem mais de uma rede possível. Escolha a rede nas configurações do Bridge dele.",
                    Some("duplicate") => "Este pedido já tinha sido recebido. Nada novo foi enviado.",
                    Some("rateLimited") => "Houve pedidos demais em pouco tempo. Espere um pouco e tente de novo.",
                    Some("clockSkew") => "Os relógios dos dois computadores estão muito diferentes. Acerte a hora e tente de novo.",
                    Some("failed") => "O outro computador não conseguiu enviar o Wake-on-LAN.",
                    _ if received => "O outro computador recebeu o pedido, mas não confirmou o envio.",
                    _ => "Não há confirmação de que o outro computador recebeu o pedido.",
                };
                (false, text.into())
            }
            Action::RequestFile { .. } => (self.data == true, self.message.clone()),
            _ => (true, self.message.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    NeedsConfirmation,
    Unauthorized,
    Cancelled,
    Failed,
}

/// Falha de uma ação. Serializa como o código do módulo de origem, quando houver, para que as
/// telas mantenham as mensagens que já têm; senão, como o texto.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failure {
    pub(crate) reason: Reason,
    pub(crate) message: String,
    pub(crate) code: Option<Value>,
}

impl Failure {
    pub(crate) fn new(reason: Reason, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
            code: None,
        }
    }

    pub(crate) fn coded(code: &impl Serialize) -> Self {
        Self {
            reason: Reason::Failed,
            message: "O SYNC não conseguiu concluir a ação.".into(),
            code: serde_json::to_value(code).ok(),
        }
    }
}

impl Failure {
    /// Texto claro para um código do Connect ou da Memória.
    pub(crate) fn explain(&self) -> String {
        let text = match self.code.as_ref().and_then(Value::as_str) {
            Some("connectDenied") => "O outro computador recusou o pedido, ou a permissão não vale mais. Confira o pareamento e o compartilhamento em Dispositivos.",
            Some("connectUnavailable") => "O outro computador não respondeu pelo SYNC. Confira se o SYNC está aberto nele e se os dois estão na mesma rede.",
            Some("connectUpdateRequired") => "O outro computador usa uma versão do SYNC sem esta função. Atualize o SYNC nele.",
            Some("connectOtherNetwork") => "O outro computador está em outra rede, e esta função só vale na rede local.",
            Some("connectQueueFull") => "Há pedidos demais em espera. Tente de novo em instantes.",
            Some("connectFileMissing") => "O arquivo não está mais disponível na origem.",
            Some("connectInvalidFile") => "O arquivo não pode ser enviado. Atalhos e pastas protegidas ficam de fora.",
            Some("connectTooLarge") => "O arquivo passa do limite de envio.",
            Some("storageUnavailable") => "O armazenamento local do SYNC está indisponível.",
            Some("memoryDisabled") => "A Memória está desativada. Ative a Memória para usar esta ação.",
            Some("indexSourceUnavailable") => "O arquivo saiu da pasta autorizada, ou a pasta não está mais disponível.",
            Some("folderUnavailable") => "A pasta autorizada não pode ser lida agora.",
            Some("folderPermissionRequired") => "O sistema não deixou o SYNC ler a pasta. Confira a permissão dela.",
            Some("invalidProject") => "O projeto não está mais autorizado.",
            Some("projectActionUnavailable") => "O projeto não pôde ser aberto. Confira a pasta e o editor em Memória.",
            _ => return self.message.clone(),
        };
        text.to_owned()
    }

    /// Mantém o código e troca o texto por um mais claro.
    pub(crate) fn saying(self, message: &str) -> Self {
        Self {
            message: message.into(),
            ..self
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::new(Reason::Failed, message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::new(Reason::Failed, message)
    }
}

impl Serialize for Failure {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.code {
            Some(code) => code.serialize(serializer),
            None => serializer.serialize_str(&self.message),
        }
    }
}

/// Pedido de cancelamento, compartilhado entre quem pede e quem executa.
#[derive(Clone, Default)]
pub(crate) struct Cancel(Arc<(Mutex<bool>, Condvar)>);

impl Cancel {
    pub(crate) fn cancel(&self) {
        if let Ok(mut cancelled) = self.0 .0.lock() {
            *cancelled = true;
        }
        self.0 .1.notify_all();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0 .0.lock().is_ok_and(|cancelled| *cancelled)
    }

    /// Espera o tempo pedido. Devolve `false` se foi cancelado antes.
    pub(crate) fn wait(&self, duration: Duration) -> bool {
        let deadline = Instant::now() + duration;
        let Ok(mut cancelled) = self.0 .0.lock() else {
            return false;
        };
        while !*cancelled {
            let Some(left) = deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
            else {
                return true;
            };
            match self.0 .1.wait_timeout(cancelled, left) {
                Ok((guard, _)) => cancelled = guard,
                Err(_) => return false,
            }
        }
        false
    }
}

/// O efeito real de cada ação. Os testes usam um substituto, sem tocar em nada.
pub(crate) trait Effects {
    fn perform(&self, action: &Action, cancel: &Cancel) -> Result<Outcome, Failure>;
}

pub(crate) struct ActionCore {
    approvals: Mutex<Approvals>,
    pub(crate) audit: Audit,
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

impl ActionCore {
    pub(crate) fn new(directory: Option<&Path>) -> Self {
        Self {
            approvals: Mutex::default(),
            audit: Audit::open(directory),
        }
    }

    /// Cria a aprovação de uma ação exata. Só um gesto do usuário na tela chama isto.
    pub(crate) fn approve(&self, action: Action) -> Option<String> {
        self.approvals.lock().ok()?.issue(action, Instant::now())
    }

    fn authorize(&self, action: &Action, authority: Authority<'_>) -> Result<(), Failure> {
        let risk = action.spec().risk;
        let allowed = match authority {
            _ if risk == Risk::Query => true,
            Authority::Interface { confirmed } => risk != Risk::Sensitive || confirmed,
            Authority::Automation { allows_sensitive } => {
                risk != Risk::Sensitive || allows_sensitive
            }
            Authority::Assistant { approval } => approval.is_some_and(|id| {
                self.approvals
                    .lock()
                    .is_ok_and(|mut approvals| approvals.consume(id, action, Instant::now()))
            }),
        };
        if allowed {
            return Ok(());
        }
        Err(match authority {
            Authority::Automation { .. } => Failure::new(
                Reason::Unauthorized,
                format!(
                    "“{}” precisa de autorização nesta automação.",
                    action.spec().title
                ),
            ),
            _ => Failure::new(
                Reason::NeedsConfirmation,
                format!("Confirme “{}” antes de continuar.", action.spec().title),
            ),
        })
    }

    pub(crate) fn run(
        &self,
        effects: &dyn Effects,
        action: &Action,
        authority: Authority<'_>,
        cancel: &Cancel,
    ) -> Result<Outcome, Failure> {
        let risk = action.spec().risk;
        let interface = matches!(authority, Authority::Interface { .. });
        // Consultas da própria tela não são ações do usuário e só encheriam o registro.
        let entry = if risk == Risk::Query && interface {
            None
        } else {
            match self.audit.begin(action.id(), authority.name(), now_ms()) {
                Ok(id) => Some(id),
                // Sem registro, nada sensível roda sozinho.
                Err(_) if risk == Risk::Sensitive && !interface => {
                    return Err(
                        "O registro de ações está indisponível. A ação não foi feita.".into(),
                    )
                }
                Err(_) => None,
            }
        };
        let result = self.authorize(action, authority).and_then(|()| {
            if cancel.is_cancelled() {
                return Err(Failure::new(Reason::Cancelled, "Cancelado."));
            }
            effects.perform(action, cancel)
        });
        if let Some(id) = entry {
            let text = match &result {
                Ok(outcome) if outcome.stage == Stage::Requested => "requested",
                Ok(_) => "completed",
                Err(failure) => match failure.reason {
                    Reason::NeedsConfirmation | Reason::Unauthorized => "refused",
                    Reason::Cancelled => "cancelled",
                    Reason::Failed => "failed",
                },
            };
            let _ = self.audit.finish(id, text);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Fake(AtomicUsize);
    impl Effects for Fake {
        fn perform(&self, _: &Action, _: &Cancel) -> Result<Outcome, Failure> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(Outcome::requested("feito", Value::Null))
        }
    }

    fn core() -> (tempfile::TempDir, ActionCore) {
        let directory = tempfile::tempdir().unwrap();
        let core = ActionCore::new(Some(directory.path()));
        (directory, core)
    }

    const SHUTDOWN: Action = Action::ShutdownThisComputer {};

    #[test]
    fn sensitive_actions_need_their_own_authorization_from_every_origin() {
        let (_directory, core) = core();
        let effects = Fake::default();
        let cancel = Cancel::default();
        let run = |action: &Action, authority| core.run(&effects, action, authority, &cancel);
        for refused in [
            Authority::Interface { confirmed: false },
            Authority::Automation {
                allows_sensitive: false,
            },
            Authority::Assistant { approval: None },
            Authority::Assistant {
                approval: Some("inventada"),
            },
        ] {
            assert!(run(&SHUTDOWN, refused).is_err());
        }
        assert_eq!(effects.0.load(Ordering::Relaxed), 0);
        run(&SHUTDOWN, Authority::Interface { confirmed: true }).unwrap();
        run(
            &SHUTDOWN,
            Authority::Automation {
                allows_sensitive: true,
            },
        )
        .unwrap();

        // Para o Assistente, até uma ação reversível pede aprovação, válida uma vez.
        let game = Action::LaunchGame { game: "a".into() };
        assert!(run(&game, Authority::Assistant { approval: None }).is_err());
        let approval = core.approve(game.clone()).unwrap();
        let authority = Authority::Assistant {
            approval: Some(&approval),
        };
        run(&game, authority).unwrap();
        assert!(run(&game, authority).is_err());
        run(
            &Action::ListDevices {},
            Authority::Assistant { approval: None },
        )
        .unwrap();
        assert_eq!(effects.0.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn the_audit_tells_a_refusal_from_a_request_and_never_stores_the_target() {
        let (directory, core) = core();
        let effects = Fake::default();
        let secret = Action::OpenRemoteAccess {
            device: "alvo-privado".into(),
        };
        core.run(
            &effects,
            &secret,
            Authority::Interface { confirmed: false },
            &Cancel::default(),
        )
        .unwrap();
        let _ = core.run(
            &effects,
            &SHUTDOWN,
            Authority::Interface { confirmed: false },
            &Cancel::default(),
        );
        let results: Vec<_> = core
            .audit
            .recent(5)
            .unwrap()
            .into_iter()
            .map(|entry| entry.result)
            .collect();
        assert_eq!(results, ["refused", "requested"]);
        let bytes = std::fs::read(directory.path().join("activity.sqlite3")).unwrap();
        assert!(!bytes
            .windows("alvo-privado".len())
            .any(|part| part == b"alvo-privado"));
    }

    #[test]
    fn without_an_audit_nothing_sensitive_runs_unattended() {
        let core = ActionCore::new(None);
        let effects = Fake::default();
        let cancel = Cancel::default();
        let unattended = Authority::Automation {
            allows_sensitive: true,
        };
        assert!(core.run(&effects, &SHUTDOWN, unattended, &cancel).is_err());
        assert!(core
            .run(
                &effects,
                &SHUTDOWN,
                Authority::Interface { confirmed: true },
                &cancel
            )
            .is_ok());
    }

    #[test]
    fn cancelling_stops_before_the_effect_and_interrupts_a_wait() {
        let (_directory, core) = core();
        let effects = Fake::default();
        let cancel = Cancel::default();
        let waiting = {
            let cancel = cancel.clone();
            std::thread::spawn(move || cancel.wait(Duration::from_secs(30)))
        };
        cancel.cancel();
        assert!(!waiting.join().unwrap());
        assert!(Cancel::default().wait(Duration::from_millis(5)));
        let result = core.run(
            &effects,
            &Action::LaunchGame { game: "a".into() },
            Authority::Interface { confirmed: false },
            &cancel,
        );
        assert_eq!(result.unwrap_err().reason, Reason::Cancelled);
        assert_eq!(effects.0.load(Ordering::Relaxed), 0);
    }
}
