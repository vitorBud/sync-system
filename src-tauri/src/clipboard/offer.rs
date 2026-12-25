//! O combinado entre dois computadores para passar um item. A oferta vai antes do conteúdo, e o
//! destino pode recusar sem receber nada.

use serde::{Deserialize, Serialize};

use super::content::Kind;

/// Maior validade que um destino aceita. Um item atrasado não substitui o que a pessoa copiou
/// depois.
pub(crate) const MAX_VALID_MS: u32 = 120_000;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Offer {
    pub(crate) item: String,
    pub(crate) content: Kind,
    pub(crate) size: u32,
    pub(crate) digest: String,
    pub(crate) automatic: bool,
    /// Quanto tempo ainda vale a partir do recebimento, sem depender do relógio de ninguém.
    pub(crate) valid_ms: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Answer {
    /// O destino aceita receber os bytes.
    Ready,
    /// O destino escreveu o conteúdo na área de transferência dele.
    Applied,
    /// O destino já tem este conteúdo.
    Duplicate,
    NotAllowed,
    /// O compartilhamento está desligado ou pausado no destino.
    Paused,
    TooLarge,
    Expired,
    /// Muitos itens seguidos, ou outro ainda chegando.
    Busy,
    /// O destino não aceitou o conteúdo.
    Refused,
}

/// O que este computador permite para um par. As duas direções são separadas.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Permission {
    pub(crate) send: bool,
    pub(crate) receive: bool,
}

/// Quem recebe os itens. O Connect já conferiu identidade, permissão e tamanho.
pub(crate) trait Inbox: Send + Sync {
    fn offered(&self, from: &str, offer: &Offer) -> Answer;
    /// `allowed` confere de novo a permissão, no último momento antes de escrever.
    fn arrived(
        &self,
        from: &str,
        offer: &Offer,
        bytes: Vec<u8>,
        allowed: &dyn Fn() -> bool,
    ) -> Answer;
    /// O pareamento terminou neste computador.
    fn unpaired(&self, fingerprint: &str);
}
