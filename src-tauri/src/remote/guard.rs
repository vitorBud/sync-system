//! O que o SYNC da pessoa e o serviço do sistema trocam. O serviço só existe no Windows e só
//! quando alguém o liga: ele alcança a tela de login e os avisos do sistema, que um programa comum
//! não vê.
//!
//! O serviço não confia no SYNC da pessoa. Ele tem a própria lista de quem pode entrar, confere
//! a chave do par e a senha por conta própria, e só aumenta a lista a pedido de um administrador.
//! Sem isso, qualquer programa da conta poderia usá-lo para responder "Sim" a um aviso do Windows.

pub(crate) mod attendant;
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) mod station;

use std::{io, time::Duration};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{host::Active, wire::Permission};
use crate::connect::RemoteRecord;

/// Muda quando os dois lados deixam de se entender.
pub(crate) const PROTOCOL: u32 = 1;

/// Bytes nos dois sentidos com outro processo deste computador.
pub(crate) trait Duct: Send + Sync {
    fn read(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize>;
    fn write(&mut self, data: &[u8], wait: Duration) -> io::Result<usize>;
    /// O mesmo canal, para outra thread.
    fn twin(&self) -> Box<dyn Duct>;
    /// Encerra todos os gêmeos.
    fn close(&self);
}

/// O serviço, visto pelo SYNC da pessoa.
pub(crate) trait Guard: Send + Sync {
    /// Um canal para o serviço conversar direto com este par. `None` quando ele não o atende, ou
    /// quando o cadastro dele lá permite menos do que `permission`.
    fn tunnel(
        &self,
        fingerprint: &str,
        permission: Permission,
    ) -> io::Result<Option<Box<dyn Duct>>>;
}

/// Como chegar a um par. Não concede nada: quem prova a identidade é a chave do pareamento.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Route {
    pub(crate) address: String,
    pub(crate) private_endpoint: Option<String>,
    /// Identificador e servidor, quando os dois lados aceitaram a internet.
    pub(crate) internet: Option<(String, String)>,
}

/// O que este computador usa para ser encontrado antes de alguém entrar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Here {
    pub(crate) name: String,
    pub(crate) server: Option<String>,
    pub(crate) private_listener: Option<String>,
}

/// Um par que ainda pode entrar com senha, segundo o SYNC da pessoa.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Still {
    pub(crate) fingerprint: String,
    pub(crate) since: i64,
    pub(crate) permission: Permission,
    pub(crate) route: Route,
}

/// Só tira ou mantém permissões. Quem não está na lista, ou trocou de senha, sai do serviço.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Standings {
    pub(crate) here: Here,
    pub(crate) peers: Vec<Still>,
}

/// Dá a um par a entrada com senha pelo serviço. Só vale quando vem de um administrador.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Enrollment {
    pub(crate) installation: String,
    pub(crate) key: Zeroizing<Vec<u8>>,
    pub(crate) internet_key: Option<Zeroizing<Vec<u8>>>,
    pub(crate) here: Here,
    pub(crate) peer_installation: String,
    pub(crate) peer_name: String,
    pub(crate) peer: Still,
    pub(crate) until: Option<i64>,
    pub(crate) sealed: Vec<u8>,
}

/// Um par que o serviço atende.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Enrolled {
    pub(crate) fingerprint: String,
    pub(crate) since: i64,
    pub(crate) permission: Permission,
    pub(crate) failures: u32,
    pub(crate) paused_until_utc_ms: Option<i64>,
}

/// O que o serviço conta ao SYNC da pessoa. Nada aqui é segredo.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Report {
    pub(crate) protocol: u32,
    pub(crate) version: String,
    pub(crate) peers: Vec<Enrolled>,
    /// Uma sessão espera o aviso aparecer na tela, ou já está aberta.
    pub(crate) active: Option<Active>,
    pub(crate) sessions: Vec<RemoteRecord>,
}

/// O primeiro quadro de cada canal com o serviço.
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Call {
    /// `showing` diz que o aviso de sessão já está na tela da pessoa.
    Report {
        standings: Standings,
        showing: bool,
    },
    Tunnel {
        fingerprint: String,
    },
    /// Alguém neste computador encerrou a sessão.
    Stop,
    /// Retirar vale de qualquer programa da pessoa. Dar exige um administrador.
    Forget {
        fingerprint: String,
    },
    /// Só de um administrador.
    Enroll {
        enrollment: Box<Enrollment>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Return {
    Report {
        report: Report,
    },
    /// Para `Tunnel`: daqui em diante o canal leva a conversa cifrada com o par.
    Ready,
    Done,
    Refused,
}

/// Um pedido completo cabe com folga: são no máximo 32 pares.
const LARGEST: usize = 256 * 1024;

fn exact(duct: &mut dyn Duct, data: &mut [u8], wait: Duration) -> io::Result<()> {
    let mut read = 0;
    while read < data.len() {
        match duct.read(&mut data[read..], wait)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            size => read += size,
        }
    }
    Ok(())
}

pub(crate) fn write_all(duct: &mut dyn Duct, mut data: &[u8], wait: Duration) -> io::Result<()> {
    while !data.is_empty() {
        match duct.write(data, wait)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            size => data = &data[size..],
        }
    }
    Ok(())
}

/// Um quadro: o tamanho e os dados. A memória é limpa, porque um cadastro leva a chave daqui.
pub(crate) fn receive_bytes(
    duct: &mut dyn Duct,
    limit: usize,
    wait: Duration,
) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut size = [0; 4];
    exact(duct, &mut size, wait)?;
    let size = u32::from_le_bytes(size) as usize;
    if size > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = Zeroizing::new(vec![0; size]);
    exact(duct, &mut data, wait)?;
    Ok(data)
}

pub(crate) fn send_bytes(duct: &mut dyn Duct, data: &[u8], wait: Duration) -> io::Result<()> {
    let mut frame = Zeroizing::new(Vec::with_capacity(data.len() + 4));
    frame.extend((data.len() as u32).to_le_bytes());
    frame.extend(data);
    write_all(duct, &frame, wait)
}

pub(crate) fn send<T: Serialize>(duct: &mut dyn Duct, value: &T, wait: Duration) -> io::Result<()> {
    send_bytes(duct, &Zeroizing::new(serde_json::to_vec(value)?), wait)
}

pub(crate) fn receive<T: serde::de::DeserializeOwned>(
    duct: &mut dyn Duct,
    wait: Duration,
) -> io::Result<T> {
    Ok(serde_json::from_slice(&receive_bytes(
        duct, LARGEST, wait,
    )?)?)
}
