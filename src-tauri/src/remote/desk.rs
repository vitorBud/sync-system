//! O que uma sessão precisa do sistema: ver a tela, ouvir, mexer no mouse e no teclado e avisar
//! quem está na frente do computador. Os testes usam um computador simulado.

use std::{io, sync::Arc};

use super::wire::{Display, Gesture};

/// O que o sistema já liberou para o SYNC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Native {
    pub(crate) supported: bool,
    pub(crate) screen: bool,
    pub(crate) input: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shot {
    pub(crate) display: u32,
    /// Altura máxima. Zero usa a original.
    pub(crate) height: u16,
    pub(crate) fps: u8,
    pub(crate) kbps: u32,
    pub(crate) audio: bool,
}

/// Para onde vão os quadros. Chamado pelas threads de captura.
pub(crate) trait Sink: Send + Sync {
    /// Ainda cabe um quadro? Codificar um que não será enviado só gasta energia e atrasa.
    fn room(&self) -> bool;
    fn video(&self, key: bool, at_us: u64, data: &[u8]);
    fn audio(&self, at_us: u64, data: &[u8]);
    /// A captura parou sozinha: a tela saiu ou o sistema retirou a permissão.
    fn lost(&self);
}

/// Uma captura em andamento. Termina ao ser descartada.
pub(crate) trait Capture: Send {
    fn set_rate(&self, kbps: u32);
    /// Começa de novo com um quadro completo.
    fn refresh(&self);
}

/// O mouse e o teclado. Ao ser descartado, solta tudo o que ficou pressionado.
pub(crate) trait Hands: Send {
    fn apply(&mut self, gesture: &Gesture) -> io::Result<()>;
    /// Coordenadas passam a valer para esta tela.
    fn aim(&mut self, display: u32) -> io::Result<()>;
}

pub(crate) trait Desk: Send + Sync {
    fn native(&self) -> Native;
    fn displays(&self) -> io::Result<Vec<Display>>;
    fn capture(&self, shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Box<dyn Capture>>;
    fn hands(&self, display: u32) -> io::Result<Box<dyn Hands>>;
}

/// O aviso sempre visível e o atalho que encerra. Sem ele, a sessão não começa.
pub(crate) trait Alarm: Send + Sync {
    /// O que for devolvido mantém o aviso na tela até ser descartado.
    fn raise(&self, stop: Arc<dyn Fn() + Send + Sync>) -> io::Result<Box<dyn Send>>;
    /// Chama a atenção para um pedido que espera resposta.
    fn asking(&self);
}
