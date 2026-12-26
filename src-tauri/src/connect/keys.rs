use std::{io, path::Path};
use zeroize::Zeroizing;

use crate::core::secrets::{Slot, Stored};

/// A chave existe, mas não abre, ou sumiu com computadores ainda pareados. Só uma pessoa decide
/// criar outra, porque isso exige parear de novo.
#[derive(Debug)]
pub(super) struct Lost;

impl std::fmt::Display for Lost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the Connect identity is not available")
    }
}
impl std::error::Error for Lost {}

pub(super) fn is_lost(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|cause| cause.is::<Lost>())
}

fn lost() -> io::Error {
    io::Error::other(Lost)
}

/// Nome do arquivo, vínculo e item do Keychain são os mesmos desde a 0.2: mudá-los perderia a
/// identidade e os pareamentos.
fn with_slot<T>(directory: &Path, installation: &str, use_slot: impl FnOnce(Slot<'_>) -> T) -> T {
    use_slot(Slot {
        directory,
        file: "connect-key.dpapi",
        binding: &format!("SYNC Connect identity v1:{installation}"),
        service: "com.sync.desktop.connect.identity.v1",
        account: installation,
    })
}

fn stored(directory: &Path, installation: &str) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    match with_slot(directory, installation, |slot| slot.load())? {
        Some(Stored::Value(key)) => Ok(Some(key)),
        Some(Stored::Unreadable) => Err(lost()),
        None => Ok(None),
    }
}

/// Abre a chave deste computador. `create` só é verdadeiro quando não há pareamento a perder.
pub(super) fn load(
    directory: &Path,
    installation: &str,
    create: bool,
) -> io::Result<Zeroizing<Vec<u8>>> {
    if let Some(key) = stored(directory, installation)? {
        return Ok(key);
    }
    if !create {
        return Err(lost());
    }
    let document =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| io::Error::other("secure random unavailable"))?;
    with_slot(directory, installation, |slot| {
        slot.create(document.as_ref())
    })?;
    stored(directory, installation)?.ok_or_else(|| io::Error::other("identity did not persist"))
}

fn with_internet_slot<T>(
    directory: &Path,
    installation: &str,
    use_slot: impl FnOnce(Slot<'_>) -> T,
) -> T {
    use_slot(Slot {
        directory,
        file: "connect-internet.dpapi",
        binding: &format!("SYNC internet transport v1:{installation}"),
        service: "com.sync.desktop.connect.internet.v1",
        account: installation,
    })
}

/// Chave do transporte pela internet. Não é a do pareamento e não dá acesso a nada: se ela se
/// perder, outra é criada, e os pares recebem o identificador novo na próxima conexão local.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn internet(directory: &Path, installation: &str) -> io::Result<[u8; 32]> {
    let stored = with_internet_slot(directory, installation, |slot| slot.load())?;
    if let Some(Stored::Value(value)) = &stored {
        if let Ok(key) = value.as_slice().try_into() {
            return Ok(key);
        }
    }
    let mut key = Zeroizing::new([0; 32]);
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), key.as_mut_slice())
        .map_err(|_| io::Error::other("secure random unavailable"))?;
    with_internet_slot(directory, installation, |slot| {
        if stored.is_some() {
            slot.replace(key.as_slice())
        } else {
            slot.create(key.as_slice())
        }
    })?;
    Ok(*key)
}

/// Guarda no serviço do sistema as chaves que o SYNC da pessoa já usa.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn keep(
    directory: &Path,
    installation: &str,
    key: &[u8],
    internet: Option<&[u8]>,
) -> io::Result<()> {
    with_slot(directory, installation, |slot| slot.replace(key))?;
    match internet {
        Some(key) => with_internet_slot(directory, installation, |slot| slot.replace(key)),
        None => Ok(()),
    }
}

/// Retira uma chave que não abre mais, para outra poder ser criada. No macOS a chave só é dada
/// como perdida quando não está mais no Keychain, então não há o que retirar.
pub(super) fn discard(directory: &Path) -> io::Result<()> {
    if cfg!(windows) {
        with_slot(directory, "", |slot| slot.remove())
    } else {
        Ok(())
    }
}
