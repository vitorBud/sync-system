//! Conta do ChatGPT, pelo login oficial da OpenAI para outros aplicativos:
//! https://developers.openai.com/siwc/token-sharing-open-source/sign-in
//!
//! A pessoa entra no navegador dela e autoriza o SYNC. A senha nunca passa por aqui, e nada é
//! lido de outro aplicativo. Os tokens ficam no cofre do sistema e nunca chegam à tela.

use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::Url;
use ring::{digest, rand::SecureRandom, signature};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::{Zeroize, Zeroizing};

use super::{
    model::Problem,
    now_ms,
    provider::{http, read_json, unless_cancelled},
    store::{Registration, Store},
};
use crate::core::{
    actions::Cancel,
    secrets::{Slot, Stored},
};

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
/// Só serve para o primeiro registro. A OpenAI devolve o identificador definitivo.
const NEW_CLIENT: &str = "dynamic_agent_client";
const APP_NAME: &str = "SYNC System";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const CALLBACK: &str = "/auth/callback";
const SIGN_IN_TIME: Duration = Duration::from_secs(5 * 60);
/// Renova antes do fim, para não vencer no meio de uma resposta.
const RENEW_BEFORE_MS: i64 = 5 * 60 * 1000;
const CLOCK_SLACK_S: i64 = 60;

/// Por que a entrada não terminou.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Refusal {
    Cancelled,
    Expired,
    Declined,
    OtherAccount,
    NoPlan,
    Invalid,
    Network,
    Browser,
    Storage,
}

impl Refusal {
    pub(super) fn explain(self) -> &'static str {
        match self {
            Self::Cancelled => "Você cancelou a entrada. Nada mudou.",
            Self::Expired => "O prazo de 5 minutos para entrar terminou. Tente de novo.",
            Self::Declined => "A autorização foi recusada no ChatGPT. Nada mudou.",
            Self::OtherAccount => "Você entrou com uma conta diferente da anterior. Para trocar, use \"Entrar com outra conta\".",
            Self::NoPlan => "A entrada funcionou, mas sem a permissão para usar o seu plano. Tente de novo e aceite o uso do plano do ChatGPT.",
            Self::Invalid => "A resposta da OpenAI não passou na conferência de segurança. Tente de novo.",
            Self::Network => "A OpenAI não respondeu. Confira a internet e tente de novo.",
            Self::Browser => "O navegador não abriu. Defina um navegador padrão no sistema e tente de novo.",
            Self::Storage => "O cofre de senhas do sistema não guardou a conexão. Desbloqueie a sessão e tente de novo.",
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Tokens {
    access: String,
    refresh: String,
    expires_at_utc_ms: i64,
}

impl Drop for Tokens {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
    }
}

/// O cofre do sistema. Trocado nos testes, que não podem tocar no Keychain da pessoa.
pub(super) trait Vault: Send + Sync {
    fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>>;
    fn save(&self, value: &[u8]) -> io::Result<()>;
    fn clear(&self) -> io::Result<()>;
}

struct SystemVault(PathBuf);

impl SystemVault {
    fn slot(&self) -> Slot<'_> {
        Slot {
            directory: &self.0,
            file: "assistant-chatgpt.dpapi",
            binding: "SYNC Assistant ChatGPT v1",
            service: "com.sync.desktop.assistant.chatgpt.v1",
            account: "SYNC",
        }
    }
}

impl Vault for SystemVault {
    fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(match self.slot().load()? {
            Some(Stored::Value(value)) => Some(value),
            Some(Stored::Unreadable) | None => None,
        })
    }

    fn save(&self, value: &[u8]) -> io::Result<()> {
        self.slot().replace(value)
    }

    fn clear(&self) -> io::Result<()> {
        self.slot().remove()
    }
}

struct Endpoints {
    authorize: String,
    token: String,
    revoke: String,
    keys: String,
}

pub(super) struct Account {
    store: Arc<Store>,
    vault: Box<dyn Vault>,
    client: reqwest::Client,
    endpoints: Endpoints,
    /// Lidos do cofre no primeiro uso. A trava também evita duas renovações ao mesmo tempo, que
    /// invalidariam uma à outra.
    tokens: Mutex<Option<Tokens>>,
}

struct Granted {
    tokens: Tokens,
    id_token: Zeroizing<String>,
    scope: String,
}

#[derive(Debug, PartialEq)]
struct Identity {
    subject: String,
    email: Option<String>,
}

fn random() -> Result<String, Refusal> {
    let mut bytes = [0; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Refusal::Invalid)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

impl Account {
    pub(super) fn new(store: Arc<Store>, directory: PathBuf) -> Result<Self, Problem> {
        Ok(Self {
            store,
            vault: Box::new(SystemVault(directory)),
            client: http()?,
            endpoints: Endpoints {
                authorize: format!("{ISSUER}/api/accounts/authorize"),
                token: format!("{ISSUER}/api/accounts/oauth/token"),
                revoke: format!("{ISSUER}/api/accounts/oauth/revoke"),
                keys: format!("{ISSUER}/.well-known/jwks.json"),
            },
            tokens: Mutex::default(),
        })
    }

    fn tokens(&self) -> MutexGuard<'_, Option<Tokens>> {
        self.tokens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn read(&self) -> io::Result<Option<Tokens>> {
        let value = self.vault.load()?;
        Ok(value.and_then(|value| serde_json::from_slice(&value).ok()))
    }

    fn write(&self, tokens: &Tokens) -> io::Result<()> {
        self.vault
            .save(&Zeroizing::new(serde_json::to_vec(tokens)?))
    }

    /// Abre o navegador e espera a volta. `other` registra outra conta no lugar da atual.
    pub(super) fn sign_in(
        &self,
        other: bool,
        open: &dyn Fn(&str) -> bool,
        cancel: &Cancel,
    ) -> Result<(), Refusal> {
        let registration = self.store.registration().map_err(|_| Refusal::Storage)?;
        let known = registration.client_id.clone().filter(|_| !other);
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| Refusal::Network)?;
        let port = listener.local_addr().map_err(|_| Refusal::Network)?.port();
        let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
        let (state, nonce, verifier) = (random()?, random()?, Zeroizing::new(random()?));

        let url = self.address(
            &registration.host_id,
            known.as_deref(),
            &redirect,
            &state,
            &nonce,
            &verifier,
        )?;
        if !open(url.as_str()) {
            return Err(Refusal::Browser);
        }
        let back = wait(&listener, port, &state, cancel)?;
        let client_id = match (known, back.client_id) {
            (Some(known), Some(returned)) if known != returned => return Err(Refusal::Invalid),
            (Some(known), _) => known,
            (None, Some(new)) if valid_client(&new) => new,
            (None, _) => return Err(Refusal::Invalid),
        };

        let form = [
            ("grant_type", "authorization_code"),
            ("client_id", client_id.as_str()),
            ("code", back.code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("resource", RESOURCE),
        ];
        let granted = self
            .exchange(&form, None, cancel)
            .map_err(|problem| match problem {
                Problem::Cancelled => Refusal::Cancelled,
                Problem::Network | Problem::Overloaded => Refusal::Network,
                _ => Refusal::Invalid,
            })?;
        let accepted = self.accept(&granted, &client_id, &nonce, &registration, other, cancel);
        if accepted.is_err() {
            // O que não vai ser usado não deve continuar valendo lá.
            self.revoke(&client_id, &granted.tokens.refresh);
        }
        accepted
    }

    fn accept(
        &self,
        granted: &Granted,
        client_id: &str,
        nonce: &str,
        before: &Registration,
        other: bool,
        cancel: &Cancel,
    ) -> Result<(), Refusal> {
        let keys = tauri::async_runtime::block_on(async {
            let response = unless_cancelled(self.client.get(&self.endpoints.keys).send(), cancel)
                .await
                .map_err(|_| Refusal::Cancelled)?
                .map_err(|_| Refusal::Network)?;
            if !response.status().is_success() {
                return Err(Refusal::Network);
            }
            read_json(response, cancel)
                .await
                .map_err(|_| Refusal::Network)
        })?;
        let identity = verify(&granted.id_token, &keys, client_id, nonce, now_ms() / 1000)
            .ok_or(Refusal::Invalid)?;
        let same = before.subject.as_ref() == Some(&identity.subject);
        if !other && before.subject.is_some() && !same {
            return Err(Refusal::OtherAccount);
        }
        let allowed = granted
            .scope
            .split_whitespace()
            .any(|scope| scope == PLAN_SCOPE);
        let registration = Registration {
            host_id: before.host_id.clone(),
            client_id: Some(client_id.into()),
            subject: Some(identity.subject),
            email: identity.email,
            signed_in: allowed,
        };

        let mut current = self.tokens();
        let old = match current.take() {
            Some(tokens) => Some(tokens),
            None => self.read().ok().flatten(),
        };
        if allowed {
            if self.write(&granted.tokens).is_err() {
                *current = old;
                return Err(Refusal::Storage);
            }
            *current = Some(granted.tokens.clone());
        }
        self.store
            .set_registration(&registration)
            .map_err(|_| Refusal::Storage)?;
        drop(current);
        // Outra conta pode ser de outra pessoa ou do trabalho: a autorização é pedida de novo.
        if !same {
            let _ = self
                .store
                .set_consent(super::model::ProviderId::Chatgpt, None, now_ms());
        }
        if let (Some(old), Some(client)) = (old, &before.client_id) {
            if client != client_id {
                self.revoke(client, &old.refresh);
            }
        }
        if allowed {
            Ok(())
        } else {
            let _ = self.vault.clear();
            Err(Refusal::NoPlan)
        }
    }

    fn address(
        &self,
        host: &str,
        client: Option<&str>,
        redirect: &str,
        state: &str,
        nonce: &str,
        verifier: &str,
    ) -> Result<Url, Refusal> {
        let challenge =
            URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()));
        let mut url = Url::parse(&self.endpoints.authorize).map_err(|_| Refusal::Invalid)?;
        url.query_pairs_mut()
            .append_pair("client_id", client.unwrap_or(NEW_CLIENT))
            .append_pair("ext_agent_host_id", host)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect)
            .append_pair("scope", SCOPES)
            .append_pair("resource", RESOURCE)
            .append_pair("state", state)
            .append_pair("nonce", nonce)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge);
        // As dicas de conta são opcionais e ficam de fora: o endereço passa pela linha de comando
        // que abre o navegador, visível a outros programas. Custa um clique a mais na volta.
        if client.is_none() {
            url.query_pairs_mut()
                .append_pair("agent_name_hint", APP_NAME);
        }
        Ok(url)
    }

    /// `before` é o token que esta troca substitui, quando for uma renovação.
    fn exchange(
        &self,
        form: &[(&str, &str)],
        before: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Granted, Problem> {
        tauri::async_runtime::block_on(async {
            let request = self.client.post(&self.endpoints.token).form(form).send();
            let response = unless_cancelled(request, cancel)
                .await?
                .map_err(|_| Problem::Network)?;
            let status = response.status().as_u16();
            // Depois de aceita, a troca não pode ser abandonada: o token anterior já não vale.
            let mut value = read_json(response, &Cancel::default()).await;
            if status != 200 {
                let error = value.unwrap_or(Value::Null);
                return Err(refresh_problem(status, &error));
            }
            let value = value.as_mut().map_err(|problem| *problem)?;
            let mut take = |key: &str| match value[key].take() {
                Value::String(text) if !text.is_empty() => Some(text),
                _ => None,
            };
            let access = take("access_token").ok_or(Problem::Failed)?;
            let refresh = take("refresh_token")
                .or_else(|| before.map(str::to_owned))
                .ok_or(Problem::Failed)?;
            let id_token = Zeroizing::new(take("id_token").unwrap_or_default());
            let scope = take("scope").unwrap_or_default();
            let seconds = value["expires_in"]
                .as_i64()
                .unwrap_or(3600)
                .clamp(0, 86_400);
            Ok(Granted {
                tokens: Tokens {
                    access,
                    refresh,
                    expires_at_utc_ms: now_ms() + seconds * 1000,
                },
                id_token,
                scope,
            })
        })
    }

    /// Token para uma chamada. `renew` força a troca, quando o atual foi recusado.
    pub(super) fn access(
        &self,
        renew: bool,
        cancel: &Cancel,
    ) -> Result<Zeroizing<String>, Problem> {
        let mut current = self.tokens();
        let registration = self.store.registration().map_err(|_| Problem::Failed)?;
        let (true, Some(client_id)) = (registration.signed_in, registration.client_id) else {
            return Err(Problem::SignedOut);
        };
        if current.is_none() {
            // Um cofre trancado agora não quer dizer que a conexão acabou.
            *current = self.read().map_err(|_| Problem::VaultLocked)?;
        }
        let Some(tokens) = &*current else {
            return Err(Problem::SignedOut);
        };
        let left = tokens.expires_at_utc_ms - now_ms();
        if !renew && left > RENEW_BEFORE_MS {
            return Ok(Zeroizing::new(tokens.access.clone()));
        }
        let form = [
            ("grant_type", "refresh_token"),
            ("client_id", client_id.as_str()),
            ("refresh_token", tokens.refresh.as_str()),
            ("resource", RESOURCE),
        ];
        match self.exchange(&form, Some(&tokens.refresh), cancel) {
            Ok(granted) => {
                // Se o cofre falhar, a cópia em memória ainda serve até o SYNC fechar.
                let _ = self.write(&granted.tokens);
                let access = Zeroizing::new(granted.tokens.access.clone());
                *current = Some(granted.tokens);
                Ok(access)
            }
            Err(Problem::SignedOut) => {
                *current = None;
                let _ = self.vault.clear();
                let _ = self.store.set_signed_in(false);
                Err(Problem::SignedOut)
            }
            Err(Problem::Network | Problem::Overloaded) if !renew && left > 0 => {
                Ok(Zeroizing::new(tokens.access.clone()))
            }
            Err(problem) => Err(problem),
        }
    }

    /// Apaga a conexão daqui e a encerra na OpenAI. Devolve se a OpenAI confirmou.
    pub(super) fn sign_out(&self) -> io::Result<bool> {
        let mut current = self.tokens();
        let tokens = match current.take() {
            Some(tokens) => Some(tokens),
            None => self.read()?,
        };
        let registration = self.store.registration()?;
        self.store.set_signed_in(false)?;
        self.vault.clear()?;
        drop(current);
        Ok(match (tokens, registration.client_id) {
            (Some(tokens), Some(client)) => self.revoke(&client, &tokens.refresh),
            _ => true,
        })
    }

    fn revoke(&self, client: &str, refresh: &str) -> bool {
        let form = [
            ("token", refresh),
            ("token_type_hint", "refresh_token"),
            ("client_id", client),
        ];
        for wait in [0, 500, 1500] {
            thread::sleep(Duration::from_millis(wait));
            let sent = tauri::async_runtime::block_on(async {
                self.client
                    .post(&self.endpoints.revoke)
                    .timeout(Duration::from_secs(8))
                    .form(&form)
                    .send()
                    .await
            });
            match sent {
                Ok(response) if response.status().is_success() => return true,
                Ok(response) if !response.status().is_server_error() => return false,
                _ => {}
            }
        }
        false
    }
}

fn refresh_problem(status: u16, body: &Value) -> Problem {
    let code = body["error"]
        .as_str()
        .or_else(|| body["error"]["code"].as_str())
        .or_else(|| body["code"].as_str());
    match (status, code) {
        (
            _,
            Some(
                "invalid_grant"
                | "invalid_refresh_token"
                | "token_expired"
                | "refresh_token_expired"
                | "refresh_token_invalidated"
                | "refresh_token_reused",
            ),
        ) => Problem::SignedOut,
        (429, _) => Problem::RateLimited,
        (500.., _) => Problem::Overloaded,
        // Uma falha sem código conhecido não prova que a conexão acabou.
        _ => Problem::Failed,
    }
}

fn valid_client(id: &str) -> bool {
    id != NEW_CLIENT
        && (4..=200).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.:".contains(&byte))
}

/// Confere assinatura, emissor, destinatário, prazo e o valor único desta entrada.
fn verify(token: &str, keys: &Value, client: &str, nonce: &str, now_s: i64) -> Option<Identity> {
    let mut parts = token.split('.');
    let (head, payload, mark) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let decode = |text: &str| URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok();
    let read = |text: &str| serde_json::from_slice::<Value>(&decode(text)?).ok();
    let header = read(head)?;
    if header["alg"] != "RS256" {
        return None;
    }
    let kid = header["kid"].as_str()?;
    let key = keys["keys"]
        .as_array()?
        .iter()
        .find(|key| key["kid"] == kid && key["kty"] == "RSA")?;
    let key = signature::RsaPublicKeyComponents {
        n: decode(key["n"].as_str()?)?,
        e: decode(key["e"].as_str()?)?,
    };
    let signed = &token[..head.len() + 1 + payload.len()];
    key.verify(
        &signature::RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &decode(mark)?,
    )
    .ok()?;

    let claims = read(payload)?;
    let audience = match &claims["aud"] {
        Value::String(only) => only == client,
        Value::Array(many) => {
            many.iter().any(|one| one == client) && (many.len() == 1 || claims["azp"] == client)
        }
        _ => false,
    };
    let valid = audience
        && claims["iss"] == ISSUER
        && claims["nonce"] == nonce
        && claims["exp"].as_i64()? + CLOCK_SLACK_S > now_s;
    let subject = claims["sub"].as_str().filter(|text| !text.is_empty())?;
    valid.then(|| Identity {
        subject: subject.into(),
        email: claims["email"]
            .as_str()
            .filter(|email| email.len() <= 254 && !email.chars().any(char::is_control))
            .map(str::to_owned),
    })
}

#[derive(Debug)]
struct Back {
    code: Zeroizing<String>,
    client_id: Option<String>,
}

/// Espera a volta do navegador. Só este computador alcança o endereço, e um pedido sem o valor
/// secreto desta entrada é ignorado.
fn wait(listener: &TcpListener, port: u16, state: &str, cancel: &Cancel) -> Result<Back, Refusal> {
    listener
        .set_nonblocking(true)
        .map_err(|_| Refusal::Network)?;
    let end = Instant::now() + SIGN_IN_TIME;
    while Instant::now() < end {
        if cancel.is_cancelled() {
            return Err(Refusal::Cancelled);
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                if let Some(result) = receive(&mut stream, port, state) {
                    return result;
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
    Err(Refusal::Expired)
}

fn receive(stream: &mut TcpStream, port: u16, state: &str) -> Option<Result<Back, Refusal>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .ok()?;
    let mut head = Zeroizing::new(Vec::new());
    let mut chunk = Zeroizing::new([0_u8; 2048]);
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        let size = stream.read(&mut chunk[..]).ok().filter(|size| *size > 0)?;
        head.extend_from_slice(&chunk[..size]);
        if head.len() > 32 * 1024 {
            return None;
        }
    }
    let result = understand(std::str::from_utf8(&head).ok()?, port, state);
    let (status, text) = match &result {
        None => ("404 Not Found", "Nada por aqui."),
        Some(Ok(_)) => (
            "200 OK",
            "Autorização recebida. Volte ao SYNC para ver se a conexão terminou. Esta página pode ser fechada.",
        ),
        Some(Err(_)) => (
            "200 OK",
            "A entrada não terminou. Volte ao SYNC para tentar de novo. Esta página pode ser fechada.",
        ),
    };
    let page = format!(
        "<!doctype html><html lang=\"pt-BR\"><meta charset=\"utf-8\"><title>SYNC System</title>\
         <body style=\"font:16px system-ui;margin:15vh auto;max-width:32rem;padding:0 1rem\"><p>{text}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    result
}

/// Vazio quando o pedido não é a volta desta entrada.
fn understand(head: &str, port: u16, state: &str) -> Option<Result<Back, Refusal>> {
    let mut lines = head.split("\r\n");
    let target = lines.next()?.strip_prefix("GET ")?.split(' ').next()?;
    let host = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    })?;
    let origin = format!("127.0.0.1:{port}");
    if host != origin || !target.starts_with('/') {
        return None;
    }
    let url = Url::parse(&format!("http://{origin}{target}")).ok()?;
    let value = |name: &str| {
        let mut found = url.query_pairs().filter(|(key, _)| key == name);
        let first = found.next()?.1.into_owned();
        found.next().is_none().then_some(first)
    };
    if url.path() != CALLBACK || value("state")? != state {
        return None;
    }
    if value("iss").is_some_and(|issuer| issuer != ISSUER) {
        return Some(Err(Refusal::Invalid));
    }
    if let Some(error) = value("error") {
        return Some(Err(if error == "access_denied" {
            Refusal::Declined
        } else {
            Refusal::Invalid
        }));
    }
    Some(match value("code") {
        Some(code) => Ok(Back {
            code: Zeroizing::new(code),
            client_id: value("client_id"),
        }),
        None => Err(Refusal::Invalid),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{
        model::{Category, ProviderId},
        provider::{
            fixture::{serve_with, Exchange, Seen},
            plain_http,
        },
    };
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    use ring::rsa::KeyPair;
    use serde_json::json;

    /// Gerada só para estes testes. Não protege nada.
    const TEST_KEY: &str =
        "MIIEuwIBADANBgkqhkiG9w0BAQEFAASCBKUwggShAgEAAoIBAQDt0JTLizyDrxbetJUQFaT1nMBOXMSLnzbd\
         8tgvV9yMzNMBcb5GI/5n8+//gwh6LB1fNvBOpvd3wIXx+qk3PnBYgrMmjZGeHMB2IjLfUucjc1d3oJVghxHe\
         skvzSOYuaR6F6wNtDLkObbFIOwIeKxkqxQLrq4GtD7bjejfGhbZPQssBTnV5DbrH0JUXlqZ/Iq3zLXceowYT\
         eCDVPH7IdaSwuTcvhkMIeCLh/fGnvgeb9d9X4jc50elNQucCRTiR4FhBpmpkAP1/dzejUi4op8j3ISm3ord3\
         eq81OhBxH8/8VFv/2V/j/AYvJwBXW7AKiz9Xs8OXCVL8oa+3ejARPpDrAgMBAAECgf8CmihsZZ0BG20PowE5\
         j4i47pfXQSb4mdcSEd9jSiYrKd51abjM9MxfESTmqjp9HhbhH8iJpx+VjI6r82ZwjgyQm900zZbc5p3xLXX3\
         iWFX7Q+RkHtXkJpKB7dfCMwkzE4d8gfiF3A2VNZtb+38Wx2qxR8zSsHMWvkK4jOnuE3YeznO1vt1Mde29gJk\
         P7zG8LQosUUz78t/XcUdMPJuz+iAcRO8Xgj2d5USfdKY1REyD07TGdVrN9vMw0JR5oCtFpsva6pCFvI8YyPf\
         lQoehghwboCgaUhDLvxDpFYS8C+jNxOrE+oVZGTEcKn9SRe+TF8Jgh4pxZvHCNgY/9egHAECgYEA/nZyd1z+\
         5dT31KgLVCzlfJphG5nmoG1jgtRJ5BhlY8F9n+5ifvP1ZEjEl0Layzdoko8kOp6cTaaxq5B5B7wElYNnoO9h\
         jIDf5ZP06ZmT06VSBW1jwackDJel0jXB4k9DSk5ijYKsF68pyaCmUT2hZWSGKfQh7deO+wNPdfZj3A8CgYEA\
         70Bi6YzL3fXDxLq9QZP/MySZ4WsradVrm4uGlWFI3jPaWIQtbdR3QPv83UnfJgpHJVkOkc2F/erEXOKEj+hR\
         wZnDi4jojuLU0yard7nttrMb11A0PtsucK1GweUNIbO9dVd6Lv/Y/iBY6tcUmxJ0gTIwgPTKGwtoH/y+TLFI\
         UWUCgYA38z9T84SwcFVV0uU6yuxiq2cytHI7UBITUC43Ew4oEwFWSwopM+b+9+kSAUcua654mzSyFvHzOPXT\
         7V5PTw4K+eutPTVLuYKBbjjprDUO0kjonJbUm7WXdzikseFBq3/2NKoCx3qjcoZTqRkov85fBu1hCCb1rvHn\
         S2ELZPOsDQKBgQC/C37wV8mDF/iXYzY042TpBdUKt3UXMaCXuDZjmieBp443GHTeOsZvUch9O7vAuHxPSmnj\
         62WPeKQMN6T69Nwz6ADJry1ky6R+Z2aMWB+FwEf/CsBtYMAYoYTa13hA7THgPVYHqa0wX8wg2lZN7dKyR82L\
         a+zm45jl0gBzZS0GMQKBgCoPNBrkBC8c+7hZDQ4yuA047H6wg+kzWeuQ2Bw/AiSeS1qQyIRfBW3B2BtVtDcn\
         imZ0rDrLZaHk2QK8l+DltvgLSmRZq5CqLSWg3AvzPihOEMNhyCBgyxIXTBq2ypfF6Zyz9CgT+csE9NplC1zd\
         1T01b30FMpKgBSRV5Akwr9kQ";

    fn key() -> KeyPair {
        KeyPair::from_pkcs8(&STANDARD.decode(TEST_KEY).unwrap()).unwrap()
    }

    fn keys() -> Value {
        let public: signature::RsaPublicKeyComponents<Vec<u8>> = key().public().into();
        let part = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
        json!({ "keys": [{ "kid": "k1", "kty": "RSA",
            "n": part(&public.n),
            "e": part(&public.e) }] })
    }

    fn sign(header: Value, claims: &Value) -> String {
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let text = format!("{}.{}", part(&header), part(claims));
        let key = key();
        let mut mark = vec![0; key.public().modulus_len()];
        key.sign(
            &signature::RSA_PKCS1_SHA256,
            &ring::rand::SystemRandom::new(),
            text.as_bytes(),
            &mut mark,
        )
        .unwrap();
        format!("{text}.{}", URL_SAFE_NO_PAD.encode(mark))
    }

    fn header() -> Value {
        json!({ "alg": "RS256", "kid": "k1" })
    }

    fn claims(subject: &str, nonce: &str) -> Value {
        json!({ "iss": ISSUER, "aud": "oaiapp_1", "sub": subject, "nonce": nonce,
            "exp": now_ms() / 1000 + 600, "email": "pessoa@example.com" })
    }

    #[derive(Clone, Default)]
    struct Memory(Arc<Mutex<Option<Vec<u8>>>>);

    impl Vault for Memory {
        fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
            Ok(self.0.lock().unwrap().clone().map(Zeroizing::new))
        }
        fn save(&self, value: &[u8]) -> io::Result<()> {
            *self.0.lock().unwrap() = Some(value.into());
            Ok(())
        }
        fn clear(&self) -> io::Result<()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    /// Um lugar da OpenAI, que entrega a identidade pedida pela última entrada.
    struct Bench {
        account: Account,
        vault: Memory,
        store: Arc<Store>,
        nonce: Arc<Mutex<String>>,
        subject: Arc<Mutex<(&'static str, &'static str)>>,
        /// Estado HTTP e erro da próxima renovação, quando não for sucesso.
        refusal: Arc<Mutex<Option<(u16, &'static str)>>>,
        seen: std::sync::mpsc::Receiver<Seen>,
        _directory: tempfile::TempDir,
    }

    impl Bench {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let store = Arc::new(Store::open(directory.path()).unwrap());
            let nonce = Arc::new(Mutex::new(String::new()));
            let subject = Arc::new(Mutex::new(("p1", SCOPES)));
            let refusal = Arc::new(Mutex::new(None));
            let (asked, who, refuse) = (nonce.clone(), subject.clone(), refusal.clone());
            let mut count = 0;
            let (address, seen) = serve_with(move |request| {
                if request.head.starts_with("GET /keys") {
                    return Some(Exchange::new(200, &keys().to_string()));
                }
                if request.head.starts_with("POST /revoke") {
                    return Some(Exchange::new(200, ""));
                }
                let renewing = request.body.contains("grant_type=refresh_token");
                if let Some((status, code)) = refuse.lock().unwrap().take_if(|_| renewing) {
                    return Some(Exchange::new(status, &json!({ "error": code }).to_string()));
                }
                count += 1;
                let (subject, scope) = *who.lock().unwrap();
                let body = json!({
                    "access_token": format!("acesso-{count}"),
                    "refresh_token": format!("renova-{count}"),
                    "id_token": sign(header(), &claims(subject, &asked.lock().unwrap())),
                    "scope": scope, "expires_in": 3600,
                });
                Some(Exchange::new(200, &body.to_string()))
            });
            let vault = Memory::default();
            let account = Account {
                store: store.clone(),
                vault: Box::new(vault.clone()),
                client: plain_http(),
                endpoints: Endpoints {
                    authorize: format!("{address}/authorize"),
                    token: format!("{address}/token"),
                    revoke: format!("{address}/revoke"),
                    keys: format!("{address}/keys"),
                },
                tokens: Mutex::default(),
            };
            Self {
                account,
                vault,
                store,
                nonce,
                subject,
                refusal,
                seen,
                _directory: directory,
            }
        }

        /// Faz o papel do navegador. `extra` entra no endereço de volta.
        fn enter(&self, other: bool, extra: &'static str) -> (Result<(), Refusal>, Url) {
            let opened = Mutex::new(None);
            let result = self.account.sign_in(
                other,
                &|address| {
                    let url = Url::parse(address).unwrap();
                    let value = |name: &str| {
                        let mut pairs = url.query_pairs();
                        pairs.find(|(key, _)| key == name).unwrap().1.into_owned()
                    };
                    *self.nonce.lock().unwrap() = value("nonce");
                    let (back, state) = (value("redirect_uri"), value("state"));
                    thread::spawn(move || {
                        let port = Url::parse(&back).unwrap().port().unwrap();
                        let get = |path: &str| {
                            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                            write!(
                                stream,
                                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
                            )
                            .unwrap();
                            let mut page = String::new();
                            let _ = stream.read_to_string(&mut page);
                            page
                        };
                        // Uma página qualquer não consegue encerrar nem completar a entrada.
                        assert!(get("/favicon.ico").contains("404"));
                        assert!(get("/auth/callback?code=x&state=errado").contains("404"));
                        let page = get(&format!("/auth/callback?state={state}{extra}"));
                        assert!(!page.contains("codigo-secreto"));
                    });
                    *opened.lock().unwrap() = Some(url);
                    true
                },
                &Cancel::default(),
            );
            (result, opened.into_inner().unwrap().unwrap())
        }

        fn requests(&self) -> Vec<String> {
            self.seen.try_iter().map(|seen| seen.body).collect()
        }

        fn access(&self, renew: bool) -> Result<String, Problem> {
            self.account
                .access(renew, &Cancel::default())
                .map(|token| token.to_string())
        }
    }

    const NEW: &str = "&code=codigo-secreto&client_id=oaiapp_1";
    const AGAIN: &str = "&code=codigo-secreto";

    #[test]
    fn entering_registers_once_and_the_next_time_uses_the_same_registration() {
        let bench = Bench::new();
        assert_eq!(bench.access(false), Err(Problem::SignedOut));
        let (result, url) = bench.enter(false, NEW);
        assert_eq!(result, Ok(()));
        let address = url.as_str();
        assert!(address.contains("client_id=dynamic_agent_client"));
        assert!(address.contains("agent_name_hint=SYNC") && address.contains("urn%3Auuid%3A"));
        assert!(address.contains("chatgpt.tokens.use.direct"));
        let sent = &bench.requests()[0];
        assert!(sent.contains("client_id=oaiapp_1") && sent.contains("code=codigo-secreto"));
        assert!(sent.contains("code_verifier=") && !address.contains("code_verifier"));
        assert_eq!(bench.access(false).unwrap(), "acesso-1");
        let saved = bench.store.registration().unwrap();
        assert!(saved.signed_in);
        assert_eq!(saved.email.as_deref(), Some("pessoa@example.com"));

        let allowed = [Category::Files];
        let consent = || bench.store.provider(ProviderId::Chatgpt).unwrap().consent;
        bench
            .store
            .set_consent(ProviderId::Chatgpt, Some(&allowed), 1)
            .unwrap();
        let (result, url) = bench.enter(false, AGAIN);
        assert_eq!(result, Ok(()));
        assert!(url.as_str().contains("client_id=oaiapp_1"));
        assert!(!url.as_str().contains("agent_name_hint"));
        assert_eq!(bench.store.registration().unwrap().host_id, saved.host_id);
        assert_eq!(consent(), Some(allowed.to_vec()));

        // Uma conta diferente só entra quando a pessoa pede a troca, e começa sem autorização.
        bench.subject.lock().unwrap().0 = "p2";
        assert_eq!(bench.enter(false, AGAIN).0, Err(Refusal::OtherAccount));
        assert_eq!(bench.access(false).unwrap(), "acesso-2");
        assert_eq!(bench.enter(true, NEW).0, Ok(()));
        assert_eq!(consent(), None);
        assert_eq!(bench.access(false).unwrap(), "acesso-4");
    }

    #[test]
    fn an_entry_that_is_refused_or_incomplete_leaves_nothing_behind() {
        let bench = Bench::new();
        for (extra, expected) in [
            ("&error=access_denied", Refusal::Declined),
            ("&error=server_error", Refusal::Invalid),
            // Sem o registro definitivo, ou com outro emissor, não vale.
            (AGAIN, Refusal::Invalid),
            ("&code=x&client_id=dynamic_agent_client", Refusal::Invalid),
            (
                "&code=x&client_id=oaiapp_1&iss=https://outro.example",
                Refusal::Invalid,
            ),
            // Assinado para outro aplicativo.
            ("&code=x&client_id=oaiapp_2", Refusal::Invalid),
        ] {
            assert_eq!(bench.enter(false, extra).0, Err(expected), "{extra}");
        }
        bench.subject.lock().unwrap().1 = "openid email";
        bench.requests();
        assert_eq!(bench.enter(false, NEW).0, Err(Refusal::NoPlan));
        // O token que não será usado é encerrado lá.
        assert!(bench
            .requests()
            .iter()
            .any(|body| body.starts_with("token=renova-")));
        assert!(bench.vault.load().unwrap().is_none());
        assert_eq!(bench.access(false), Err(Problem::SignedOut));

        let cancel = Cancel::default();
        cancel.cancel();
        let result = bench.account.sign_in(false, &|_| true, &cancel);
        assert_eq!(result, Err(Refusal::Cancelled));
        let result = bench.account.sign_in(false, &|_| false, &Cancel::default());
        assert_eq!(result, Err(Refusal::Browser));
    }

    #[test]
    fn only_a_confirmed_end_erases_the_connection() {
        let bench = Bench::new();
        bench.enter(false, NEW).0.unwrap();
        assert_eq!(bench.access(true).unwrap(), "acesso-2");
        // Outra abertura do SYNC lê o par mais novo.
        *bench.account.tokens() = None;
        assert_eq!(bench.access(false).unwrap(), "acesso-2");

        let refuse = |status, code| *bench.refusal.lock().unwrap() = Some((status, code));
        refuse(503, "x");
        assert_eq!(bench.access(true), Err(Problem::Overloaded));
        refuse(400, "invalid_client");
        assert_eq!(bench.access(true), Err(Problem::Failed));
        assert_eq!(bench.access(false).unwrap(), "acesso-2");
        // Perto do fim, uma falha passageira ainda usa o token que vale.
        bench.account.tokens().as_mut().unwrap().expires_at_utc_ms = now_ms() + 60_000;
        refuse(503, "x");
        assert_eq!(bench.access(false).unwrap(), "acesso-2");
        refuse(400, "invalid_grant");
        assert_eq!(bench.access(false), Err(Problem::SignedOut));
        assert!(bench.vault.load().unwrap().is_none());
        let left = bench.store.registration().unwrap();
        assert!(!left.signed_in && left.client_id.is_some());

        bench.enter(false, AGAIN).0.unwrap();
        bench.requests();
        assert!(bench.account.sign_out().unwrap());
        assert!(bench.requests()[0].starts_with("token=renova-3"));
        assert!(bench.vault.load().unwrap().is_none());
        assert_eq!(bench.access(false), Err(Problem::SignedOut));
    }

    #[test]
    fn an_identity_needs_a_valid_signature_audience_term_and_nonce() {
        let now = now_ms() / 1000;
        let check = |token: &str| verify(token, &keys(), "oaiapp_1", "n", now);
        let good = claims("p1", "n");
        assert_eq!(check(&sign(header(), &good)).unwrap().subject, "p1");
        for (name, value) in [
            ("iss", json!("https://outro.example")),
            ("aud", json!("oaiapp_2")),
            ("aud", json!(["oaiapp_1", "oaiapp_2"])),
            ("exp", json!(now - 3600)),
            ("exp", Value::Null),
            ("nonce", json!("outro")),
            ("sub", json!("")),
        ] {
            let mut bad = good.clone();
            bad[name] = value;
            assert_eq!(check(&sign(header(), &bad)), None, "{name}");
        }
        for bad in [
            json!({ "alg": "none", "kid": "k1" }),
            json!({ "alg": "HS256", "kid": "k1" }),
            json!({ "alg": "RS256", "kid": "outra" }),
        ] {
            assert_eq!(check(&sign(bad, &good)), None);
        }
        let token = sign(header(), &good);
        let (text, _) = token.rsplit_once('.').unwrap();
        assert_eq!(check(&format!("{text}.AAAA")), None);
        let other = sign(header(), &claims("p2", "n"));
        let (_, mark) = other.rsplit_once('.').unwrap();
        assert_eq!(check(&format!("{text}.{mark}")), None);
    }
}
