//! Resultados das consultas, no mesmo formato para a tela, as automações e o Assistente. Cada item
//! diz de qual computador veio e quando foi observado. Caminhos e endereços ficam de fora.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{effects::to_value, Action, Cancel, Failure, Outcome, Period};
use crate::{
    connect::{shared::Category, Connect},
    memory::{models::MemoryError, service::MemoryService},
    remote_computers::RemoteSettings,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Topic {
    Files,
    Downloads,
    Projects,
    Applications,
    Games,
    Activity,
}

/// Dono de uma cópia recebida pelo Connect.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Owner {
    pub(crate) fingerprint: String,
    /// Cadastro local ligado a esta chave.
    pub(crate) registered: Option<String>,
    pub(crate) name: String,
}

impl Owner {
    /// O nome veio do outro computador, sem revisão aqui.
    pub(crate) fn announced(&self) -> bool {
        self.registered.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Found {
    pub(crate) topic: Topic,
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) detail: Option<String>,
    /// Nome da pasta, sem o caminho.
    pub(crate) place: Option<String>,
    pub(crate) project: Option<String>,
    /// Vazio quando o item é deste computador.
    pub(crate) owner: Option<Owner>,
    pub(crate) observed_at_utc_ms: i64,
    /// Quando a cópia de outro computador chegou aqui.
    pub(crate) copied_at_utc_ms: Option<i64>,
    /// Vazio quando não foi conferido.
    pub(crate) available: Option<bool>,
    pub(crate) revision: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Changes {
    pub(crate) staged: u32,
    pub(crate) unstaged: u32,
    pub(crate) untracked: u32,
    pub(crate) conflicted: u32,
    pub(crate) uncertain: u32,
    pub(crate) ahead: Option<u32>,
    pub(crate) behind: Option<u32>,
    pub(crate) incomplete: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectReport {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) owner: Option<Owner>,
    /// O SYNC só lê o Git com autorização própria do projeto.
    pub(crate) git: bool,
    pub(crate) branch: Option<String>,
    pub(crate) changes: Option<Changes>,
    pub(crate) commits: Vec<String>,
    pub(crate) last_activity_at_utc_ms: Option<i64>,
    pub(crate) checked_at_utc_ms: Option<i64>,
    pub(crate) copied_at_utc_ms: Option<i64>,
    /// Lido agora, e não numa consulta anterior.
    pub(crate) live: bool,
    pub(crate) detail: Option<String>,
}

/// Tempo estimado pelas evidências do projeto. Não mede leitura nem pausas.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectTime {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) from_utc_ms: i64,
    pub(crate) to_utc_ms: i64,
    pub(crate) estimated_ms: i64,
    pub(crate) records: u32,
    pub(crate) first_at_utc_ms: Option<i64>,
    pub(crate) last_at_utc_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Reach {
    ThisComputer,
    /// O SYNC de lá respondeu há pouco.
    Responding,
    /// Falta de resposta. Não quer dizer que está desligado.
    NotResponding,
    /// Cadastrado sem Connect: o SYNC não tem como saber.
    Unknown,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Computer {
    /// Cadastro local, com o nome escolhido pela pessoa.
    pub(crate) registered: Option<String>,
    pub(crate) fingerprint: Option<String>,
    pub(crate) name: String,
    pub(crate) reach: Reach,
    pub(crate) last_seen_at_utc_ms: Option<i64>,
    pub(crate) copied_at_utc_ms: Option<i64>,
    pub(crate) remote_access: bool,
    /// É o destino do Wake-on-LAN salvo aqui.
    pub(crate) wake_here: bool,
}

/// De onde as consultas leem. Os testes usam os serviços reais sobre pastas temporárias.
pub(crate) struct Sources<'a> {
    pub(crate) memory: &'a MemoryService,
    pub(crate) connect: Option<Connect>,
    pub(crate) registered: RemoteSettings,
    pub(crate) wake_target: Option<String>,
}

const LIMIT: usize = 12;

fn memory_failure(error: MemoryError) -> Failure {
    match error {
        MemoryError::MemoryDisabled => {
            "A Memória está desligada neste computador. Ative-a na tela Memória para consultar arquivos, projetos e atividades.".into()
        }
        MemoryError::Initializing => {
            "A Memória ainda está abrindo. Tente de novo em alguns segundos.".into()
        }
        MemoryError::InvalidProject => {
            "O projeto não está mais autorizado neste computador.".into()
        }
        other => Failure::coded(&other).saying("A Memória não conseguiu responder agora."),
    }
}

impl Sources<'_> {
    pub(crate) fn perform(&self, action: &Action, cancel: &Cancel) -> Result<Outcome, Failure> {
        let (message, data) = match action {
            Action::ListDevices {} => ("Computadores consultados.", to_value(self.computers()?)?),
            Action::GetDeviceStatus { device } => (
                "Computador consultado.",
                to_value(self.computer(device.as_deref())?)?,
            ),
            Action::SearchMemory {
                term,
                topic,
                period,
            } => (
                "Memória consultada.",
                to_value(self.search(term, *topic, *period)?)?,
            ),
            Action::GetRecentContext { device } => (
                "Contexto consultado.",
                to_value(self.recent(device.as_deref())?)?,
            ),
            Action::GetProjectStatus { project, device } => (
                "Projeto consultado.",
                to_value(self.project(project, device.as_deref())?)?,
            ),
            Action::GetProjectTime { project, period } => (
                "Tempo do projeto consultado.",
                to_value(self.project_time(project, *period)?)?,
            ),
            Action::ListUncommittedProjects {} => {
                let (projects, unchecked) = self.uncommitted(cancel)?;
                (
                    "Projetos conferidos.",
                    json!({ "projects": to_value(projects)?, "unchecked": unchecked }),
                )
            }
            _ => return Err("Esta ação não é uma consulta.".into()),
        };
        Ok(Outcome::completed(message, data))
    }

    fn computers(&self) -> Result<Vec<Computer>, Failure> {
        let mut peers: HashMap<_, _> = match &self.connect {
            Some(connect) => connect
                .peer_summaries()
                .map_err(|_| "O SYNC Connect não respondeu.")?
                .into_iter()
                .map(|peer| (peer.fingerprint.clone(), peer))
                .collect(),
            None => HashMap::new(),
        };
        let mut computers = vec![Computer {
            registered: None,
            fingerprint: None,
            name: "Este computador".into(),
            reach: Reach::ThisComputer,
            last_seen_at_utc_ms: None,
            copied_at_utc_ms: None,
            remote_access: false,
            wake_here: false,
        }];
        let reach = |responding: bool| {
            if responding {
                Reach::Responding
            } else {
                Reach::NotResponding
            }
        };
        for (id, name, fingerprint, remote_access) in self.registered.entries() {
            let peer = fingerprint.and_then(|key| peers.remove(key));
            computers.push(Computer {
                registered: Some(id.to_owned()),
                fingerprint: peer.as_ref().map(|peer| peer.fingerprint.clone()),
                name: name.to_owned(),
                reach: peer
                    .as_ref()
                    .map_or(Reach::Unknown, |peer| reach(peer.responding)),
                last_seen_at_utc_ms: peer.as_ref().and_then(|peer| peer.last_seen_at_utc_ms),
                copied_at_utc_ms: peer.as_ref().and_then(|peer| peer.copied_at_utc_ms),
                remote_access,
                wake_here: self.wake_target.as_deref() == Some(id),
            });
        }
        let mut others: Vec<_> = peers.into_values().collect();
        others.sort_by(|a, b| (&a.name, &a.fingerprint).cmp(&(&b.name, &b.fingerprint)));
        computers.extend(others.into_iter().map(|peer| Computer {
            registered: None,
            fingerprint: Some(peer.fingerprint),
            name: peer.name,
            reach: reach(peer.responding),
            last_seen_at_utc_ms: peer.last_seen_at_utc_ms,
            copied_at_utc_ms: peer.copied_at_utc_ms,
            remote_access: false,
            wake_here: false,
        }));
        Ok(computers)
    }

    /// Sem `device`, é este computador.
    fn computer(&self, device: Option<&str>) -> Result<Computer, Failure> {
        self.computers()?
            .into_iter()
            .find(|computer| match device {
                Some(device) => {
                    computer.registered.as_deref() == Some(device)
                        || computer.fingerprint.as_deref() == Some(device)
                }
                None => computer.reach == Reach::ThisComputer,
            })
            .ok_or_else(|| "Este computador não está mais cadastrado.".into())
    }

    /// Nome escolhido no cadastro. O nome anunciado pelo outro computador fica em segundo plano.
    fn named(&self, mut found: Vec<Found>) -> Vec<Found> {
        for owner in found.iter_mut().filter_map(|item| item.owner.as_mut()) {
            if let Some((id, name, _, _)) = self
                .registered
                .entries()
                .find(|(_, _, key, _)| *key == Some(owner.fingerprint.as_str()))
            {
                owner.name = name.to_owned();
                owner.registered = Some(id.to_owned());
            }
        }
        found
    }

    fn copies(
        &self,
        device: Option<&str>,
        categories: &[Category],
        term: &str,
    ) -> Result<Vec<Found>, Failure> {
        let Some(connect) = &self.connect else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for category in categories {
            found.extend(
                connect
                    .copies(device, *category, term)
                    .map_err(|_| "Não foi possível ler as cópias recebidas.")?,
            );
        }
        Ok(self.named(found))
    }

    fn search(
        &self,
        term: &str,
        topic: Option<Topic>,
        period: Option<Period>,
    ) -> Result<Vec<Found>, Failure> {
        let range = |period: Period| (period.from_utc_ms, period.to_utc_ms);
        let local = |topic: Topic| -> Result<Vec<Found>, MemoryError> {
            let recorded = |category| {
                let period = period.unwrap_or_else(|| Period::last_days(30));
                self.memory
                    .answer_history(term, category, range(period), LIMIT)
            };
            match topic {
                Topic::Downloads => recorded(Some("download")),
                Topic::Activity => recorded(None),
                Topic::Files if period.is_some() => {
                    let mut files = recorded(Some("file"))?;
                    files.extend(recorded(Some("download"))?);
                    Ok(files)
                }
                Topic::Applications if period.is_some() => recorded(Some("app")),
                Topic::Projects => self.memory.answer_projects(term),
                Topic::Files | Topic::Applications | Topic::Games => {
                    self.memory.answer_index(term, topic, LIMIT)
                }
            }
        };
        let topics = match topic {
            Some(topic) => vec![topic],
            None => vec![
                Topic::Files,
                Topic::Projects,
                Topic::Applications,
                Topic::Games,
            ],
        };
        let (mut found, mut problem) = (Vec::new(), None);
        for topic in &topics {
            match local(*topic) {
                Ok(items) => found.extend(items),
                Err(error) => problem = Some(error),
            }
        }
        let categories: Vec<_> = topics
            .iter()
            .filter_map(|topic| match topic {
                Topic::Files => Some(Category::Files),
                Topic::Projects => Some(Category::Projects),
                Topic::Applications => Some(Category::Applications),
                Topic::Games => Some(Category::Games),
                Topic::Activity => Some(Category::Continuity),
                // As cópias não dizem quais arquivos vieram de um download.
                Topic::Downloads => None,
            })
            .collect();
        let mut copies = self.copies(None, &categories, term)?;
        let mut kept = HashMap::new();
        copies.retain(|item| {
            let inside = period.is_none_or(|period| {
                (period.from_utc_ms..period.to_utc_ms).contains(&item.observed_at_utc_ms)
            });
            let count: &mut usize = kept.entry(item.topic).or_default();
            *count += usize::from(inside);
            inside && *count <= LIMIT
        });
        // Com cópias de outros computadores, uma Memória desligada aqui não esconde o resto.
        match problem {
            Some(error) if found.is_empty() && copies.is_empty() => Err(memory_failure(error)),
            _ => {
                found.extend(copies);
                Ok(found)
            }
        }
    }

    fn recent(&self, device: Option<&str>) -> Result<Vec<Found>, Failure> {
        let mut found = match device {
            None => self.memory.answer_recent().map_err(memory_failure)?,
            Some(device) => {
                let key = self
                    .computer(Some(device))?
                    .fingerprint
                    .ok_or("Este computador não compartilha dados pelo SYNC Connect.")?;
                self.copies(
                    Some(&key),
                    &[Category::Continuity, Category::Activities, Category::Files],
                    "",
                )?
            }
        };
        found.sort_by_key(|item| std::cmp::Reverse(item.observed_at_utc_ms));
        found.truncate(LIMIT);
        Ok(found)
    }

    fn project(&self, project: &str, device: Option<&str>) -> Result<ProjectReport, Failure> {
        let Some(device) = device else {
            return self.memory.answer_project(project).map_err(memory_failure);
        };
        let copies = self.copies(
            Some(device),
            &[Category::Projects, Category::Git, Category::Continuity],
            "",
        )?;
        let mut parts = copies.into_iter().filter(|item| item.id == project);
        let first = parts
            .next()
            .ok_or("Este projeto não aparece mais nas cópias recebidas.")?;
        let details: Vec<_> = parts.filter_map(|item| item.detail).collect();
        Ok(ProjectReport {
            id: first.id,
            name: first.title,
            owner: first.owner,
            git: false,
            branch: None,
            changes: None,
            commits: Vec::new(),
            last_activity_at_utc_ms: Some(first.observed_at_utc_ms),
            checked_at_utc_ms: None,
            copied_at_utc_ms: first.copied_at_utc_ms,
            live: false,
            detail: (!details.is_empty()).then(|| details.join(" · ")),
        })
    }

    fn project_time(&self, project: &str, period: Period) -> Result<ProjectTime, Failure> {
        self.memory
            .answer_project_time(project, (period.from_utc_ms, period.to_utc_ms))
            .map_err(memory_failure)
    }

    fn uncommitted(&self, cancel: &Cancel) -> Result<(Vec<ProjectReport>, usize), Failure> {
        self.memory
            .answer_uncommitted(|| cancel.is_cancelled())
            .map_err(memory_failure)
    }
}
