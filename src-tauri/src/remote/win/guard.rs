//! O serviço do Windows que alcança a tela de login e os avisos do sistema. São quatro papéis do
//! mesmo programa: o SYNC da pessoa, o serviço, quem filma a tela protegida e quem instala.

mod booth;
mod desktop;
mod pipe;
mod service;
mod setup;
mod stage;

use std::{io, os::windows::ffi::OsStrExt, path::PathBuf};

use crate::remote::guard::Duct;
pub(crate) use setup::install;
#[cfg(test)]
pub(crate) use setup::{remove, trial};

const NAME: &str = "SyncSystemGuard";
const PIPE: &str = r"\\.\pipe\SyncSystemGuard";
/// Só administradores escrevem aqui: o serviço nunca roda um arquivo que a conta comum altera.
const FOLDER: &str = "Sync System Guard";
const PROGRAM: &str = "sync-guard.exe";

const SERVICE: &str = "--guard-service";
const STAGE: &str = "--guard-stage";
const SETUP: &str = "--guard-setup";
const REMOVE: &str = "--guard-remove";

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn folder() -> io::Result<PathBuf> {
    setup::program_files().map(|path| path.join(FOLDER))
}

/// Abre um canal com o serviço. Falha quando ele não está instalado.
pub(crate) fn knock() -> io::Result<Box<dyn Duct>> {
    Ok(Box::new(pipe::Pipe::dial(PIPE, true)?))
}

pub(crate) fn installed() -> bool {
    folder().is_ok_and(|folder| folder.join(PROGRAM).is_file())
}

/// A área que está à mostra, vista por quem roda o teste.
#[cfg(test)]
pub(crate) fn front() -> Option<String> {
    desktop::current()
}

#[cfg(test)]
pub(crate) fn log() -> String {
    folder()
        .and_then(|folder| std::fs::read_to_string(folder.join("data").join("guard.log")))
        .unwrap_or_default()
}

/// Faz o papel pedido na linha de comando. Falso quando este é o SYNC da pessoa.
pub(crate) fn play_part() -> bool {
    let mut words = std::env::args().skip(1);
    let result = match (words.next().as_deref(), words.next()) {
        (Some(SERVICE), None) => service::run(),
        (Some(STAGE), Some(name)) => stage::run(&name),
        (Some(SETUP), Some(name)) => setup::run(&name),
        (Some(REMOVE), None) => setup::remove(),
        (Some(word), _) if word.starts_with("--guard") => Err(io::ErrorKind::InvalidInput.into()),
        _ => return false,
    };
    if result.is_err() {
        std::process::exit(1);
    }
    true
}
