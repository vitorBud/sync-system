//! O que o SYNC precisa de um modelo, igual para todos os provedores.

mod anthropic;
#[cfg(test)]
mod fixture;
mod ollama;
mod openai;

use std::{future::Future, pin::pin, time::Duration};

use serde::Serialize;
use serde_json::Value;
use zeroize::Zeroizing;

use super::model::{Body, Call, Problem, ProviderId, Usage};
use crate::core::actions::Cancel;

const MAX_OUTPUT: u32 = 16_000;
/// Uma resposta muito maior que isto não é de um modelo.
const MAX_STREAM: usize = 16 * 1024 * 1024;

pub(super) struct Request<'a> {
    pub(super) model: &'a str,
    pub(super) system: &'a str,
    pub(super) tools: &'a Value,
    pub(super) messages: &'a [Body],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Done,
    Tools,
    Length,
    Refused,
}

#[derive(Debug)]
pub(super) struct Reply {
    pub(super) text: String,
    pub(super) calls: Vec<Call>,
    pub(super) native: Option<Value>,
    pub(super) stop: Stop,
    pub(super) usage: Usage,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Model {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Vazio quando o provedor não informa.
    pub(crate) tools: Option<bool>,
}

/// Quem chama fica bloqueado até o fim. O texto chega aos poucos por `on_text`.
pub(super) trait Provider: Send + Sync {
    fn respond(
        &self,
        request: &Request<'_>,
        on_text: &mut dyn FnMut(&str),
        cancel: &Cancel,
    ) -> Result<Reply, Problem>;

    fn models(&self, cancel: &Cancel) -> Result<Vec<Model>, Problem>;
}

pub(super) fn default_model(provider: ProviderId) -> Option<&'static str> {
    match provider {
        // Depende do que está instalado.
        ProviderId::Ollama => None,
        ProviderId::Anthropic => Some("claude-opus-5-6"),
        ProviderId::Openai => Some("gpt-6.3-astra"),
    }
}

pub(super) fn open(
    provider: ProviderId,
    key: Option<Zeroizing<String>>,
) -> Result<Box<dyn Provider>, Problem> {
    let key = || key.ok_or(Problem::KeyMissing);
    Ok(match provider {
        ProviderId::Ollama => Box::new(ollama::Ollama::new()?),
        ProviderId::Anthropic => Box::new(anthropic::Anthropic::new(&key()?)?),
        ProviderId::Openai => Box::new(openai::Openai::new(key()?)?),
    })
}

/// Roda até o fim, conferindo o cancelamento enquanto espera.
async fn unless_cancelled<F: Future>(future: F, cancel: &Cancel) -> Result<F::Output, Problem> {
    let mut future = pin!(future);
    loop {
        if cancel.is_cancelled() {
            return Err(Problem::Cancelled);
        }
        if let Ok(output) = tokio::time::timeout(Duration::from_millis(150), future.as_mut()).await
        {
            return Ok(output);
        }
    }
}

fn http(local: bool) -> Result<reqwest::Client, Problem> {
    let builder = reqwest::Client::builder()
        .user_agent("sync-system")
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        // O primeiro texto de um modelo local pode demorar enquanto ele é carregado.
        .read_timeout(Duration::from_secs(300));
    if local {
        builder.no_proxy()
    } else {
        builder.https_only(true)
    }
    .build()
    .map_err(|_| Problem::Failed)
}

/// Junta os pedaços da rede em linhas inteiras.
struct Lines {
    response: reqwest::Response,
    buffer: Vec<u8>,
    total: usize,
}

impl Lines {
    fn new(response: reqwest::Response) -> Self {
        Self {
            response,
            buffer: Vec::new(),
            total: 0,
        }
    }

    async fn next(&mut self, cancel: &Cancel) -> Result<Option<String>, Problem> {
        loop {
            if let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                return String::from_utf8(line)
                    .map(|line| Some(line.trim_end().to_owned()))
                    .map_err(|_| Problem::Failed);
            }
            match unless_cancelled(self.response.chunk(), cancel).await? {
                Ok(Some(chunk)) => {
                    self.total += chunk.len();
                    if self.total > MAX_STREAM {
                        return Err(Problem::Failed);
                    }
                    self.buffer.extend_from_slice(&chunk);
                }
                Ok(None) if self.buffer.is_empty() => return Ok(None),
                Ok(None) => self.buffer.push(b'\n'),
                Err(_) => return Err(Problem::Network),
            }
        }
    }
}

/// Lê uma resposta curta, com limite.
async fn read_json(mut response: reqwest::Response, cancel: &Cancel) -> Result<Value, Problem> {
    let mut bytes = Vec::new();
    while let Some(chunk) = unless_cancelled(response.chunk(), cancel)
        .await?
        .map_err(|_| Problem::Network)?
    {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_STREAM {
            return Err(Problem::Failed);
        }
    }
    serde_json::from_slice(&bytes).map_err(|_| Problem::Failed)
}
