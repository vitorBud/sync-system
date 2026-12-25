//! Acesso à área de transferência de cada sistema. O motor só conhece `Board`, e os testes usam
//! uma área de mentira ou uma área privada, nunca a da pessoa.

use std::{
    sync::{Condvar, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::content::{Content, Refusal};

#[cfg(any(windows, test))]
mod dib;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub(super) use macos::General as System;
#[cfg(windows)]
pub(super) use windows::General as System;

/// Um aplicativo, pelo identificador do sistema: o pacote no macOS, o executável no Windows.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Application {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// O que o sistema permite ao SYNC sem um gesto de colar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Access {
    Allowed,
    /// O sistema pergunta à pessoa a cada leitura.
    Asks,
    Denied,
}

pub(super) struct Capture {
    pub(super) content: Content,
    /// O SYNC escreveu este conteúdo, vindo de outro computador.
    pub(super) received: bool,
}

pub(super) trait Board: Send + Sync {
    /// Número que muda a cada cópia. Consultá-lo não lê o conteúdo.
    fn change(&self) -> i64;
    /// Quem copiou por último, na melhor informação que o sistema dá.
    fn source(&self) -> Option<Application>;
    fn access(&self) -> Access;
    fn read(&self) -> Result<Capture, Refusal>;
    /// Escreve e devolve o número da mudança. `received` marca o que veio de outro computador.
    fn write(&self, content: &Content, received: bool) -> Result<i64, Refusal>;
    /// Toca o sino a cada cópia. `false` quando o sistema não avisa e é preciso conferir.
    fn listen(&self, _: &'static Bell) -> bool {
        false
    }
    /// Aplicativos com janela aberta agora, para a pessoa escolher o que bloquear.
    fn running(&self) -> Vec<Application> {
        Vec::new()
    }
}

/// Acorda quem observa a área de transferência.
#[derive(Default)]
pub(super) struct Bell {
    rung: Mutex<bool>,
    signal: Condvar,
}

impl Bell {
    pub(super) fn ring(&self) {
        if let Ok(mut rung) = self.rung.lock() {
            *rung = true;
            self.signal.notify_all();
        }
    }

    /// Dorme até alguém tocar, ou até o prazo.
    pub(super) fn wait(&self, limit: Option<Duration>) {
        let Ok(rung) = self.rung.lock() else {
            return;
        };
        let mut rung = match limit {
            Some(limit) => match self.signal.wait_timeout_while(rung, limit, |rung| !*rung) {
                Ok((rung, _)) => rung,
                Err(_) => return,
            },
            None => match self.signal.wait_while(rung, |rung| !*rung) {
                Ok(rung) => rung,
                Err(_) => return,
            },
        };
        *rung = false;
    }
}

/// Sistemas sem suporte. Nada é lido nem escrito.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) struct System;
#[cfg(not(any(windows, target_os = "macos")))]
impl System {
    pub(super) fn new() -> Self {
        Self
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
impl Board for System {
    fn change(&self) -> i64 {
        0
    }
    fn source(&self) -> Option<Application> {
        None
    }
    fn access(&self) -> Access {
        Access::Denied
    }
    fn read(&self) -> Result<Capture, Refusal> {
        Err(Refusal::Unsupported)
    }
    fn write(&self, _: &Content, _: bool) -> Result<i64, Refusal> {
        Err(Refusal::Unsupported)
    }
}
