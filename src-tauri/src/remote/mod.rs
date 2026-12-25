//! Acesso remoto próprio: ver e controlar a tela de um computador pareado. O Connect cuida de
//! identidade e permissão. Aqui ficam a sessão, a captura e o que acontece em cada lado.

pub(crate) mod desk;
#[cfg(test)]
pub(crate) mod fake;
pub(crate) mod host;
mod keys;
#[cfg(target_os = "macos")]
mod mac;
mod pace;
pub(crate) mod viewer;
#[cfg(target_os = "windows")]
mod win;
pub(crate) mod wire;
