//! Horas e conquistas pela API oficial da Steam, com a chave da própria pessoa. A chave vai só
//! no cabeçalho, para um endereço fixo, e fica no cofre do sistema. Nada é consultado sem um
//! clique.

use std::{io, path::PathBuf, time::Duration};

use serde::Deserialize;
use zeroize::Zeroizing;

use super::{ledger, now_ms, Answer, Games, Problem};
use crate::core::secrets::{Slot, Stored};

const HOST: &str = "https://api.steampowered.com";
const LARGEST_ANSWER: usize = 16 * 1024 * 1024;
/// Jogos com conquistas consultadas por clique. O resto fica para o próximo.
const ACHIEVEMENTS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Key,
    Account,
    /// A Steam não reconheceu a chave.
    Refused,
    /// A conta não mostra os detalhes dos jogos.
    Private,
    Busy,
    Offline,
    Unexpected,
    Vault,
    /// A chave continua no cofre.
    Forget,
    NotConnected,
}

impl Refusal {
    pub(super) fn explain(self) -> &'static str {
        match self {
            Self::Key => "A chave da Steam tem 32 letras e números. Copie de novo da página da Steam.",
            Self::Account => "Informe o SteamID de 17 números ou o endereço do seu perfil na Steam.",
            Self::Refused => "A Steam não aceitou esta chave. Confira se ela continua válida na página da Steam.",
            Self::Private => "A Steam não mostrou os jogos desta conta. Confira o perfil informado e deixe \"Detalhes dos jogos\" visível nas configurações de privacidade da Steam.",
            Self::Busy => "A Steam pediu para esperar. Tente de novo mais tarde.",
            Self::Offline => "Não foi possível falar com a Steam. Confira a internet e tente de novo.",
            Self::Unexpected => "A Steam respondeu de um jeito inesperado. O que já estava guardado continua igual.",
            Self::Vault => "O cofre de senhas do sistema não respondeu. A chave não foi guardada nem usada.",
            Self::Forget => "O cofre de senhas do sistema não respondeu e a chave ainda está nele. Tente desconectar de novo.",
            Self::NotConnected => "Conecte a Steam antes de atualizar.",
        }
    }
}

impl From<Refusal> for Problem {
    fn from(refusal: Refusal) -> Self {
        Self::Steam(refusal)
    }
}

/// Onde a chave fica.
pub(super) trait Vault: Send + Sync {
    fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>>;
    fn save(&self, key: &[u8]) -> io::Result<()>;
    fn remove(&self) -> io::Result<()>;
}

pub(super) struct SystemVault(pub(super) PathBuf);

impl SystemVault {
    fn slot(&self) -> Slot<'_> {
        Slot {
            directory: &self.0,
            file: "steam-key.dpapi",
            binding: "SYNC Games Steam v1",
            service: "com.sync.desktop.games.steam.v1",
            account: "SYNC",
        }
    }
}

impl Vault for SystemVault {
    fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(match self.slot().load()? {
            Some(Stored::Value(key)) => Some(key),
            Some(Stored::Unreadable) | None => None,
        })
    }
    fn save(&self, key: &[u8]) -> io::Result<()> {
        self.slot().replace(key)
    }
    fn remove(&self) -> io::Result<()> {
        self.slot().remove()
    }
}

/// Uma consulta à Steam: o código e o corpo. Separada para os testes não usarem a rede.
pub(super) trait Api: Send + Sync {
    fn get(&self, path: &str, query: &[(&str, &str)], key: &str)
        -> Result<(u16, Vec<u8>), Refusal>;
}

pub(super) struct Web(reqwest::Client);

impl Web {
    pub(super) fn new() -> Result<Self, Refusal> {
        reqwest::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(Self)
            .map_err(|_| Refusal::Offline)
    }
}

impl Api for Web {
    fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
        key: &str,
    ) -> Result<(u16, Vec<u8>), Refusal> {
        let mut secret = reqwest::header::HeaderValue::from_str(key).map_err(|_| Refusal::Key)?;
        secret.set_sensitive(true);
        let request = self
            .0
            .get(format!("{HOST}{path}"))
            .query(query)
            .header("x-webapi-key", secret);
        // Os erros da rede trazem o endereço com a conta. Só o tipo sai daqui.
        tauri::async_runtime::block_on(async {
            let mut answer = request.send().await.map_err(|_| Refusal::Offline)?;
            let status = answer.status().as_u16();
            let mut body = Vec::new();
            while let Some(part) = answer.chunk().await.map_err(|_| Refusal::Offline)? {
                if body.len() + part.len() > LARGEST_ANSWER {
                    return Err(Refusal::Unexpected);
                }
                body.extend_from_slice(&part);
            }
            Ok((status, body))
        })
    }
}

fn json<T: for<'a> Deserialize<'a>>((status, body): (u16, Vec<u8>)) -> Result<T, Refusal> {
    match status {
        200 => serde_json::from_slice(&body).map_err(|_| Refusal::Unexpected),
        401 | 403 => Err(Refusal::Refused),
        429 => Err(Refusal::Busy),
        500..=599 => Err(Refusal::Offline),
        _ => Err(Refusal::Unexpected),
    }
}

/// Uma conta individual: 17 números a partir de 76561197960265728.
fn steam_id(text: &str) -> Option<String> {
    let id: u64 = text.parse().ok()?;
    (text.len() == 17 && (76_561_197_960_265_728..76_561_202_255_233_024).contains(&id))
        .then(|| text.to_owned())
}

#[derive(Debug, PartialEq)]
enum Profile {
    Id(String),
    /// O nome escolhido para o endereço, que só a Steam sabe traduzir.
    Name(String),
}

fn profile(text: &str) -> Option<Profile> {
    let text = text.trim().trim_end_matches('/');
    if let Some(id) = steam_id(text) {
        return Some(Profile::Id(id));
    }
    let path = text.strip_prefix("https://").unwrap_or(text);
    let path = path.strip_prefix("www.").unwrap_or(path);
    let (kind, name) = path.strip_prefix("steamcommunity.com/")?.split_once('/')?;
    match kind {
        "profiles" => steam_id(name).map(Profile::Id),
        "id" => ((2..=32).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
        .then(|| Profile::Name(name.to_owned())),
        _ => None,
    }
}

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Deserialize)]
struct Wrapped<T> {
    response: T,
}

#[derive(Deserialize)]
struct Resolved {
    success: i64,
    steamid: Option<String>,
}

#[derive(Deserialize)]
struct Owned {
    /// Ausente quando os detalhes dos jogos são privados.
    games: Option<Vec<OwnedGame>>,
}

#[derive(Deserialize)]
struct OwnedGame {
    appid: u32,
    #[serde(default)]
    playtime_forever: u64,
    #[serde(default)]
    rtime_last_played: i64,
}

#[derive(Deserialize)]
struct Achievements {
    playerstats: PlayerStats,
}

#[derive(Deserialize)]
struct PlayerStats {
    #[serde(default)]
    success: bool,
    error: Option<String>,
    #[serde(default)]
    achievements: Vec<Achievement>,
}

#[derive(Deserialize)]
struct Achievement {
    achieved: u8,
}

fn resolve(api: &dyn Api, key: &str, account: &str) -> Result<String, Refusal> {
    let name = match profile(account).ok_or(Refusal::Account)? {
        Profile::Id(id) => return Ok(id),
        Profile::Name(name) => name,
    };
    let answer = api.get(
        "/ISteamUser/ResolveVanityURL/v1/",
        &[("vanityurl", &name)],
        key,
    )?;
    let found: Wrapped<Resolved> = json(answer)?;
    found
        .response
        .steamid
        .filter(|_| found.response.success == 1)
        .and_then(|id| steam_id(&id))
        .ok_or(Refusal::Account)
}

/// Número, minutos e última vez de cada jogo da conta.
fn owned(api: &dyn Api, key: &str, account: &str) -> Result<Vec<(u32, u64, Option<i64>)>, Refusal> {
    let answer = api.get(
        "/IPlayerService/GetOwnedGames/v1/",
        &[
            ("steamid", account),
            ("include_appinfo", "false"),
            ("include_played_free_games", "true"),
            ("format", "json"),
        ],
        key,
    )?;
    let list: Wrapped<Owned> = json(answer)?;
    let games = list.response.games.ok_or(Refusal::Private)?;
    Ok(games
        .into_iter()
        // Um número impossível não vira horas de jogo.
        .filter(|game| game.playtime_forever <= 60 * 24 * 366 * 30)
        .map(|game| {
            let last = Some(game.rtime_last_played)
                .filter(|at| *at > 0)
                .and_then(|at| at.checked_mul(1000))
                .filter(|at| *at <= now_ms() + 86_400_000);
            (game.appid, game.playtime_forever, last)
        })
        .collect())
}

/// Desbloqueadas e total. Zero e zero quando o jogo não tem conquistas.
fn achievements(api: &dyn Api, key: &str, account: &str, app: u32) -> Result<(u32, u32), Refusal> {
    let answer = api.get(
        "/ISteamUserStats/GetPlayerAchievements/v1/",
        &[("steamid", account), ("appid", &app.to_string())],
        key,
    )?;
    // A Steam usa 400 e 403 também para jogos sem conquistas e perfis privados, com a
    // explicação no corpo.
    if let (400 | 403, Ok(told)) = (answer.0, serde_json::from_slice::<Achievements>(&answer.1)) {
        let reason = told.playerstats.error.unwrap_or_default().to_lowercase();
        return if reason.contains("no stats") {
            Ok((0, 0))
        } else if reason.contains("not public") {
            Err(Refusal::Private)
        } else {
            Err(Refusal::Unexpected)
        };
    }
    let told: Achievements = json(answer)?;
    if !told.playerstats.success {
        return Err(Refusal::Unexpected);
    }
    let all = &told.playerstats.achievements;
    let done = all.iter().filter(|one| one.achieved == 1).count();
    Ok((done as u32, all.len() as u32))
}

impl Games {
    /// Confere a chave e a conta com a Steam antes de guardar qualquer coisa.
    pub(super) fn connect_steam(&self, api: &dyn Api, key: &str, account: &str) -> Answer<()> {
        let key = key.trim();
        if !valid_key(key) {
            return Err(Refusal::Key.into());
        }
        let account = resolve(api, key, account)?;
        let games = owned(api, key, &account)?;
        self.0
            .vault
            .save(key.as_bytes())
            .map_err(|_| Refusal::Vault)?;
        let saved = self
            .db()
            .and_then(|mut db| Ok(ledger::save_steam(&mut db, &account, &games, now_ms())?));
        if saved.is_err() {
            // Uma chave que ninguém vê na tela não pode ficar para trás.
            let _ = self.0.vault.remove();
        }
        saved
    }

    /// Atualiza as horas e as conquistas dos jogos instalados. Devolve quantos jogos ainda
    /// faltam para as conquistas.
    pub(super) fn refresh_steam(&self, api: &dyn Api) -> Answer<usize> {
        let account = ledger::preferences(&*self.db()?)?
            .steam_account
            .ok_or(Refusal::NotConnected)?;
        let key = self
            .0
            .vault
            .load()
            .map_err(|_| Refusal::Vault)?
            .ok_or(Refusal::NotConnected)?;
        let key = std::str::from_utf8(&key).map_err(|_| Refusal::NotConnected)?;
        let games = owned(api, key, &account)?;
        ledger::save_steam(&mut *self.db()?, &account, &games, now_ms())?;

        // Só jogos que a Biblioteca mostra, já jogados e com novidade desde a última consulta.
        let mut wanted: Vec<_> = {
            let catalog = self.recent()?;
            let db = self.db()?;
            let known = ledger::steam_games(&db)?;
            let peers = ledger::peers(&db)?;
            let apps: std::collections::BTreeSet<_> = catalog
                .games
                .iter()
                .filter_map(|game| game.steam_app)
                .chain(
                    peers
                        .iter()
                        .flat_map(|peer| peer.games.iter().filter_map(|g| g.steam_app)),
                )
                .collect();
            apps.into_iter()
                .filter_map(|app| Some((app, *known.get(&app)?)))
                .filter(|(_, game)| {
                    game.minutes > 0
                        && game.achievements_at.is_none_or(|at| {
                            game.last_played_utc_ms.is_some_and(|played| played >= at)
                        })
                })
                .collect()
        };
        wanted.sort_by_key(|(_, game)| std::cmp::Reverse(game.last_played_utc_ms));
        let left = wanted.len().saturating_sub(ACHIEVEMENTS);
        for (app, _) in wanted.into_iter().take(ACHIEVEMENTS) {
            match achievements(api, key, &account, app) {
                Ok((achieved, total)) => {
                    let db = self.db()?;
                    // A pessoa pode ter desconectado enquanto a Steam respondia.
                    if ledger::preferences(&db)?.steam_account.as_deref() != Some(&*account) {
                        return Err(Refusal::NotConnected.into());
                    }
                    ledger::save_achievements(&db, app, achieved, total, now_ms())?;
                }
                // Um jogo com resposta estranha não impede os outros.
                Err(Refusal::Unexpected) => {}
                Err(refusal) => return Err(refusal.into()),
            }
        }
        Ok(left)
    }

    /// Apaga a chave e depois tudo o que veio da Steam. Se o cofre falhar, a conta continua na
    /// tela para a pessoa tentar de novo.
    pub(super) fn disconnect_steam(&self) -> Answer<()> {
        self.0.vault.remove().map_err(|_| Refusal::Forget)?;
        Ok(ledger::forget_steam(&mut *self.db()?)?)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// O segundo campo faz o cofre recusar uma remoção.
    #[derive(Default)]
    pub(crate) struct Memory(
        Mutex<Option<Vec<u8>>>,
        pub(crate) std::sync::atomic::AtomicBool,
    );

    impl Vault for std::sync::Arc<Memory> {
        fn load(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
            Ok(self.0.lock().unwrap().clone().map(Zeroizing::new))
        }
        fn save(&self, key: &[u8]) -> io::Result<()> {
            *self.0.lock().unwrap() = Some(key.to_vec());
            Ok(())
        }
        fn remove(&self) -> io::Result<()> {
            if self.1.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    #[test]
    fn a_profile_address_never_becomes_part_of_another_address() {
        let id = "76561197960265729";
        assert_eq!(profile(&format!(" {id} ")), Some(Profile::Id(id.into())));
        assert_eq!(
            profile(&format!("https://steamcommunity.com/profiles/{id}/")),
            Some(Profile::Id(id.into()))
        );
        assert_eq!(
            profile("steamcommunity.com/id/exemplo"),
            Some(Profile::Name("exemplo".into()))
        );
        for text in [
            "",
            "12345678901234567",
            "exemplo",
            "https://steamcommunity.com.example.com/id/x1",
            "https://steamcommunity.com/id/a?key=1",
            "https://steamcommunity.com/id/a/games",
            "https://steamcommunity.com/groups/abc",
        ] {
            assert_eq!(profile(text), None, "{text}");
        }
    }
}
