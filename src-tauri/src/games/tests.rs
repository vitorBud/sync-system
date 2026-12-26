//! A Biblioteca inteira com pastas, banco e Steam de mentira. Nenhum teste lê os jogos deste
//! computador, usa a rede ou abre um programa.

use std::{collections::HashSet, sync::Arc};

use super::{
    account::{Api, Refusal},
    library::{Evidence, View},
    readers::{Game, Launch},
    wire::{Library, Shared},
    *,
};

pub(super) fn games() -> (tempfile::TempDir, Games) {
    let (folder, games, _) = with_vault();
    (folder, games)
}

fn with_vault() -> (tempfile::TempDir, Games, Arc<account::tests::Memory>) {
    let folder = tempfile::tempdir().unwrap();
    let vault = Arc::new(account::tests::Memory::default());
    let games = Games::open(
        folder.path().join("games.json"),
        folder.path().join("data"),
        Box::new(vault.clone()),
        Box::new(|| {}),
    );
    (folder, games, vault)
}

fn copy(id: &str, name: &str, source: GameSource) -> Game {
    Game {
        id: id.into(),
        name: name.into(),
        source,
        launch: Launch::Uri("steam://rungameid/1".into()),
        place: None,
        process: None,
        size_bytes: None,
        last_played_utc_ms: None,
        steam_app: None,
        cover: None,
        local_cover: None,
    }
}

/// Põe uma lista no lugar da leitura do computador.
fn shelve(games: &Games, list: Vec<Game>) {
    *games.0.catalog.write().unwrap() = Some(Arc::new(Catalog {
        games: list,
        shelves: Vec::new(),
        read_at: Instant::now(),
        read_at_utc_ms: now_ms(),
    }));
}

fn view(games: &Games) -> View {
    games.view(false, None).unwrap()
}

fn shared(name: &str, source: GameSource, steam_app: Option<u32>) -> Shared {
    Shared {
        name: name.into(),
        source,
        size_bytes: Some(500),
        steam_app,
    }
}

const PEER: &str = "aaaa";

#[test]
fn the_same_game_appears_once_with_every_place_it_is_installed() {
    let (_folder, games) = games();
    let steam = Game {
        size_bytes: Some(1_000),
        steam_app: Some(10),
        ..copy("steam:10", "Example Game™", GameSource::Steam)
    };
    let list = || {
        vec![
            steam.clone(),
            copy("epic:x", "EXAMPLE  GAME", GameSource::Epic),
            copy("gog:1", "Outro: Jogo", GameSource::Gog),
        ]
    };
    shelve(&games, list());
    let library = Library {
        games: vec![
            shared("Example Game", GameSource::Xbox, None),
            shared("Só Lá", GameSource::Steam, Some(20)),
        ],
        partial: false,
    };
    games.received(PEER, Some(&library)).unwrap();

    let all = view(&games);
    let names: Vec<_> = all.titles.iter().map(|title| &*title.name).collect();
    assert_eq!(names, ["Example Game™", "Outro: Jogo", "Só Lá"]);
    let first = &all.titles[0];
    assert_eq!((first.copies.len(), first.elsewhere.len()), (2, 1));
    assert_eq!(first.elsewhere[0].fingerprint, PEER);
    // Só o que tem tamanho conhecido entra na soma, e o resto é contado à parte.
    assert_eq!(first.size_bytes, Some(1_000));
    assert_eq!((all.totals.here, all.totals.unsized_copies), (2, 2));
    assert!(all.titles[2].copies.is_empty());

    // A pessoa diz que a cópia da Epic é outro jogo, e depois volta atrás.
    games.set_apart("epic:x", true).unwrap();
    let split = view(&games);
    assert_eq!(split.titles.len(), 4);
    let alone = split
        .titles
        .iter()
        .find(|title| title.key == "epic:x")
        .unwrap();
    assert!(alone.copies[0].apart && alone.elsewhere.is_empty());
    games.set_apart("epic:x", false).unwrap();
    assert_eq!(view(&games).titles.len(), 3);

    // Um computador que deixou de permitir, ou de ser pareado, não deixa a lista aqui.
    games.view(false, Some(&["outro".into()])).unwrap();
    assert_eq!(view(&games).titles.len(), 2);
    games.received(PEER, Some(&library)).unwrap();
    games.received(PEER, None).unwrap();
    assert!(view(&games).computers.is_empty());
}

#[test]
fn only_what_was_observed_becomes_measured_time() {
    let (_folder, games) = games();
    let list = vec![
        copy("steam:10", "Jogo", GameSource::Steam),
        copy("epic:x", "JOGO", GameSource::Epic),
    ];
    shelve(&games, list.clone());
    let both: Vec<_> = list.iter().collect();
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut session = tracker::Session::default();
    let mut see = |playing: &[&Game], at| session.observe(&games, playing, at).unwrap();

    assert!(!see(&[], after(0)));
    // A primeira observação só abre a sessão: o tempo anterior não é conhecido.
    assert!(see(&both[..1], after(30)));
    assert!(view(&games).titles[0].measured.is_none());
    assert!(!see(&both[..1], after(60)));
    // Duas cópias abertas ao mesmo tempo contam uma vez.
    assert!(see(&both, after(90)));
    see(&both, after(120));
    // Um computador suspenso por horas não esteve jogando.
    see(&both[..1], after(50_000));
    assert!(see(&[], after(50_030)));

    let all = view(&games);
    let measured = all.titles[0].measured.unwrap();
    assert_eq!(measured.seconds, 30 + 30 + 30 + 60);
    assert_eq!(all.totals.measured_seconds, measured.seconds);
    assert_eq!(all.totals.measured_week_seconds, measured.seconds);
    let activity = all.titles[0].last_activity.unwrap();
    assert_eq!(activity.from, Evidence::Measured);
    // O medido nunca aparece como informado pela Steam.
    assert!(all.titles[0].steam.is_none() && all.totals.steam_minutes.is_none());

    games.clear_measured().unwrap();
    assert!(view(&games).titles[0].measured.is_none());
}

#[test]
fn clearing_in_the_middle_of_a_game_starts_again_from_zero() {
    let (_folder, games) = games();
    let game = copy("steam:10", "Jogo", GameSource::Steam);
    shelve(&games, vec![game.clone()]);
    let start = Instant::now();
    let mut session = tracker::Session::default();
    for seconds in [0, 30] {
        session
            .observe(&games, &[&game], start + Duration::from_secs(seconds))
            .unwrap();
    }
    games.clear_measured().unwrap();
    for seconds in [60, 90] {
        session
            .observe(&games, &[&game], start + Duration::from_secs(seconds))
            .unwrap();
    }
    assert_eq!(view(&games).titles[0].measured.unwrap().seconds, 30);
}

#[test]
fn a_game_is_running_only_when_a_program_inside_its_folder_is() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("Jogo");
    std::fs::create_dir(&place).unwrap();
    let game = Game {
        place: Some(place.clone()),
        ..copy("steam:10", "Jogo", GameSource::Steam)
    };
    let shortcut = copy("manual:1", "Atalho", GameSource::Manual);
    let list = [game, shortcut];
    let real = place.canonicalize().unwrap();
    let running = |paths: &[PathBuf]| {
        tracker::playing(&list, &paths.iter().cloned().collect::<HashSet<_>>()).len()
    };
    assert_eq!(running(&[real.join("bin").join("jogo.exe")]), 1);
    assert_eq!(running(&[real.join("UnityCrashHandler64.exe")]), 0);
    assert_eq!(running(&[folder.path().join("Jogo 2").join("jogo.exe")]), 0);
}

#[test]
fn measuring_starts_off_and_keeps_its_first_date() {
    let (_folder, games) = games();
    assert_eq!(view(&games).measuring_since_utc_ms, None);
    games.set_measuring(true).unwrap();
    let since = view(&games).measuring_since_utc_ms;
    assert!(since.is_some());
    games.set_measuring(true).unwrap();
    assert_eq!(view(&games).measuring_since_utc_ms, since);
    games.set_measuring(false).unwrap();
    assert_eq!(view(&games).measuring_since_utc_ms, None);
}

#[test]
fn favorites_from_older_versions_and_collections_follow_the_game() {
    let (folder, games) = games();
    std::fs::write(
        folder.path().join("games.json"),
        r#"{"version":1,"scanFolders":[],"customGames":[],"favorites":["epic:x"],"hidden":[]}"#,
    )
    .unwrap();
    let list = vec![
        copy("steam:10", "Jogo", GameSource::Steam),
        copy("epic:x", "Jogo", GameSource::Epic),
    ];
    shelve(&games, list);
    assert!(view(&games).titles[0].favorite);
    let key = view(&games).titles[0].key.clone();
    games.favorite(&key, false).unwrap();
    assert!(!view(&games).titles[0].favorite);
    games.favorite(&key, true).unwrap();
    assert!(view(&games).titles[0].favorite);

    let id = games
        .save_collection(None, " Para o fim de semana ")
        .unwrap();
    assert_eq!(
        games.save_collection(None, "PARA O FIM DE SEMANA"),
        Err(Problem::Taken)
    );
    assert_eq!(games.save_collection(None, " "), Err(Problem::Name));
    assert_eq!(
        games.save_collection(Some("x"), "Outra"),
        Err(Problem::NotFound)
    );
    games.collect(&id, &key, true).unwrap();
    assert_eq!(games.collect("x", &key, true), Err(Problem::NotFound));
    assert_eq!(view(&games).titles[0].collections, [id.clone()]);
    games.save_collection(Some(&id), "Outra").unwrap();
    games.remove_collection(&id).unwrap();
    assert!(view(&games).titles[0].collections.is_empty());
}

#[test]
fn a_registered_game_must_exist_and_folders_are_kept_once() {
    let (folder, games) = games();
    let missing = folder.path().join("nada.exe");
    assert_eq!(games.add_game("Jogo", &missing, ""), Err(Problem::NoFile));
    let text = folder.path().join("nota.txt");
    std::fs::write(&text, "").unwrap();
    assert_eq!(games.add_game("Jogo", &text, ""), Err(Problem::Kind));
    assert_eq!(games.add_game("a\u{202e}", &text, ""), Err(Problem::Name));

    assert_eq!(games.add_folder(&missing), Err(Problem::Folder));
    games.add_folder(folder.path()).unwrap();
    games.add_folder(folder.path()).unwrap();
    let folders = games.0.store.load().unwrap().scan_folders;
    assert_eq!(folders.len(), 1);
    games.remove_folder(&folders[0]).unwrap();
    assert!(games.0.store.load().unwrap().scan_folders.is_empty());
}

#[test]
fn a_size_measured_here_says_so() {
    let (folder, games) = games();
    let place = folder.path().join("Jogo");
    std::fs::create_dir(&place).unwrap();
    std::fs::write(place.join("dados"), vec![7u8; 1 << 20]).unwrap();
    shelve(
        &games,
        vec![
            Game {
                place: Some(place),
                ..copy("gog:1", "Medido", GameSource::Gog)
            },
            copy("manual:1", "Atalho", GameSource::Manual),
        ],
    );
    assert_eq!(games.measure_size("manual:1"), Err(Problem::Unmeasurable));
    let bytes = games.measure_size("gog:1").unwrap();
    assert!(bytes >= 1 << 20);
    let all = view(&games);
    let measured = all
        .titles
        .iter()
        .find(|title| title.name == "Medido")
        .unwrap();
    assert_eq!(measured.size_bytes, Some(bytes));
    assert!(measured.copies[0].size_measured_at_utc_ms.is_some());
    assert_eq!(games.shared().unwrap().games[0].size_bytes, Some(bytes));
}

const KEY: &str = "0123456789abcdef0123456789ABCDEF";
const ACCOUNT: &str = "76561197960265729";

/// Responde como a documentação da Steam descreve, e confere o que foi perguntado.
struct FakeSteam {
    owned: (u16, &'static str),
}

impl Api for FakeSteam {
    fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
        key: &str,
    ) -> Result<(u16, Vec<u8>), Refusal> {
        assert_eq!(key, KEY);
        assert!(query
            .iter()
            .all(|(name, value)| *name != "key" && !value.contains(KEY)));
        let value = |name| {
            query
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, v)| *v)
        };
        let (status, body) = match path {
            "/ISteamUser/ResolveVanityURL/v1/" => match value("vanityurl") {
                Some("exemplo") => (
                    200,
                    r#"{"response":{"steamid":"76561197960265729","success":1}}"#,
                ),
                _ => (200, r#"{"response":{"success":42,"message":"No match"}}"#),
            },
            "/IPlayerService/GetOwnedGames/v1/" => {
                assert_eq!(value("steamid"), Some(ACCOUNT));
                self.owned
            }
            "/ISteamUserStats/GetPlayerAchievements/v1/" => match value("appid") {
                Some("10") => (
                    200,
                    r#"{"playerstats":{"steamID":"76561197960265729","gameName":"Jogo","achievements":[{"apiname":"A","achieved":1,"unlocktime":1},{"apiname":"B","achieved":0,"unlocktime":0}],"success":true}}"#,
                ),
                Some("20") => (
                    400,
                    r#"{"playerstats":{"error":"Requested app has no stats","success":false}}"#,
                ),
                _ => (500, "erro"),
            },
            _ => panic!("consulta inesperada"),
        };
        Ok((status, body.into()))
    }
}

const OWNED: (u16, &str) = (
    200,
    r#"{"response":{"game_count":4,"games":[
        {"appid":10,"playtime_forever":125,"playtime_windows_forever":125,"rtime_last_played":1700000000},
        {"appid":20,"playtime_forever":5,"rtime_last_played":1600000000},
        {"appid":30,"playtime_forever":0,"rtime_last_played":0},
        {"appid":40,"playtime_forever":60}]}}"#,
);

#[test]
fn steam_hours_and_achievements_come_only_from_the_official_answer() {
    let (_folder, games, vault) = with_vault();
    let app = |id: u32, name: &str| Game {
        steam_app: Some(id),
        ..copy(&format!("steam:{id}"), name, GameSource::Steam)
    };
    let list = || {
        vec![
            app(10, "Dez"),
            app(20, "Vinte"),
            app(30, "Nunca"),
            app(50, "Fora"),
        ]
    };
    shelve(&games, list());
    let steam = FakeSteam { owned: OWNED };
    assert_eq!(
        games.refresh_steam(&steam),
        Err(Refusal::NotConnected.into())
    );
    assert_eq!(
        games.connect_steam(&steam, "curta", ACCOUNT),
        Err(Refusal::Key.into())
    );
    assert_eq!(
        games.connect_steam(&steam, KEY, "steamcommunity.com/id/ninguem"),
        Err(Refusal::Account.into())
    );
    // Recusas não guardam nada.
    for (answer, refusal) in [
        ((401, "<html>Unauthorized</html>"), Refusal::Refused),
        ((200, r#"{"response":{}}"#), Refusal::Private),
        ((429, ""), Refusal::Busy),
        ((200, "texto"), Refusal::Unexpected),
    ] {
        let refused = games.connect_steam(&FakeSteam { owned: answer }, KEY, ACCOUNT);
        assert_eq!(refused, Err(refusal.into()));
        assert!(account::Vault::load(&vault).unwrap().is_none());
        assert!(view(&games).steam.is_none());
    }

    games
        .connect_steam(&steam, KEY, "https://steamcommunity.com/id/exemplo/")
        .unwrap();
    assert!(account::Vault::load(&vault).unwrap().is_some());
    assert_eq!(games.refresh_steam(&steam), Ok(0));
    let all = view(&games);
    let told = |name: &str| {
        let title = all.titles.iter().find(|title| title.name == name).unwrap();
        title
            .steam
            .map(|own| (own.minutes, own.achieved, own.achievements))
    };
    assert_eq!(told("Dez"), Some((125, Some(1), Some(2))));
    // Sem conquistas é diferente de não consultado, e fora da conta não tem número nenhum.
    assert_eq!(told("Vinte"), Some((5, Some(0), Some(0))));
    assert_eq!(told("Nunca"), Some((0, None, None)));
    assert_eq!(told("Fora"), None);
    assert_eq!(
        (all.totals.steam_minutes, all.totals.steam_games),
        (Some(190), 4)
    );
    assert_eq!(
        all.titles[0].last_activity.unwrap(),
        library::Activity {
            at_utc_ms: 1_700_000_000_000,
            from: Evidence::Steam
        }
    );
    // A chave não aparece no que vai para a tela.
    let text = serde_json::to_string(&all).unwrap();
    assert!(!text.to_lowercase().contains(&KEY.to_lowercase()));

    // Uma falha depois não apaga o que já se sabia.
    let down = FakeSteam { owned: (503, "") };
    assert_eq!(games.refresh_steam(&down), Err(Refusal::Offline.into()));
    assert_eq!(view(&games).totals.steam_games, 4);

    // Com a chave ainda no cofre, a conta continua à vista para tentar de novo.
    vault.1.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(games.disconnect_steam(), Err(Refusal::Forget.into()));
    assert!(view(&games).steam.is_some());
    vault.1.store(false, std::sync::atomic::Ordering::Relaxed);
    games.disconnect_steam().unwrap();
    assert!(account::Vault::load(&vault).unwrap().is_none());
    let all = view(&games);
    assert!(all.steam.is_none() && all.totals.steam_minutes.is_none());
    assert!(all.titles.iter().all(|title| title.steam.is_none()));
}

#[test]
fn without_the_records_the_library_still_opens() {
    let folder = tempfile::tempdir().unwrap();
    // Um arquivo no lugar da pasta impede o banco de abrir.
    std::fs::write(folder.path().join("data"), "").unwrap();
    let games = Games::open(
        folder.path().join("games.json"),
        folder.path().join("data"),
        Box::new(Arc::new(account::tests::Memory::default())),
        Box::new(|| {}),
    );
    shelve(&games, vec![copy("steam:10", "Jogo", GameSource::Steam)]);
    let all = view(&games);
    assert!(all.records_unavailable);
    assert_eq!(all.titles.len(), 1);
    assert_eq!(games.set_measuring(true), Err(Problem::Storage));
}
