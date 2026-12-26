//! Dois ou três computadores em pastas temporárias, com quedas provocadas. A regra de todos os
//! testes: nenhum conteúdo que a pessoa escreveu pode desaparecer dos dois lados.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use super::{
    rules::{Skip, OWN},
    store,
    sync::{Pick, Plan, State},
    wire::{Answer, Ask, Halt},
    Line, Net, Peer, Problem, Source, Workspace,
};
use crate::storage::place::Home;

/// Uma rede de mentira. `cut` corta a conexão depois de tantos bytes de arquivo.
struct Cable {
    me: String,
    others: Mutex<Vec<(String, Workspace)>>,
    cut: Arc<AtomicI64>,
    /// Chamado logo antes de um arquivo ser entregue.
    during: Arc<Mutex<Option<Box<dyn FnMut() + Send>>>>,
}

struct Thread {
    me: String,
    host: Workspace,
    cut: Arc<AtomicI64>,
    during: Arc<Mutex<Option<Box<dyn FnMut() + Send>>>>,
}

impl Net for Cable {
    fn peers(&self) -> Option<Vec<Peer>> {
        let others = self.others.lock().unwrap();
        Some(
            others
                .iter()
                .map(|(name, _)| Peer {
                    fingerprint: name.clone(),
                    name: name.clone(),
                    responding: true,
                    supported: Some(true),
                    allowed: true,
                })
                .collect(),
        )
    }
    fn permit(&self, _: &str, _: bool) -> io::Result<()> {
        Ok(())
    }
    fn open(&self, peer: &str) -> io::Result<Box<dyn Line>> {
        let others = self.others.lock().unwrap();
        let (_, host) = others
            .iter()
            .find(|(name, _)| name == peer)
            .ok_or(io::ErrorKind::NotConnected)?;
        Ok(Box::new(Thread {
            me: self.me.clone(),
            host: host.clone(),
            cut: self.cut.clone(),
            during: self.during.clone(),
        }))
    }
}

impl Line for Thread {
    fn ask(&mut self, ask: &Ask) -> io::Result<Answer> {
        if let Ask::Look { space } = ask {
            let _ = self.host.read(space, None);
        }
        // Tudo passa pelo formato de verdade.
        let ask: Ask = serde_json::from_str(&serde_json::to_string(ask).unwrap()).unwrap();
        let answer = self
            .host
            .answer(&self.me, &ask)
            .ok_or(io::ErrorKind::ConnectionReset)?;
        Ok(serde_json::from_str(&serde_json::to_string(&answer).unwrap()).unwrap())
    }

    fn fetch(
        &mut self,
        ask: Ask,
        size: u64,
        partial: &mut File,
        _: &AtomicBool,
    ) -> io::Result<bool> {
        let Ask::File {
            space, key, hash, ..
        } = ask
        else {
            unreachable!()
        };
        if let Some(run) = &mut *self.during.lock().unwrap() {
            run();
        }
        let source = self
            .host
            .source(&self.me, (&space, &key, &hash))
            .map_err(|_| io::ErrorKind::ConnectionReset)?;
        let Some(Source { mut file, .. }) = source else {
            return Ok(false);
        };
        let mut content = Vec::new();
        file.read_to_end(&mut content)?;
        partial.set_len(0)?;
        let left = self.cut.load(Ordering::Relaxed);
        if left >= 0 && (left as usize) < content.len() {
            partial.write_all(&content[..left as usize])?;
            self.cut.store(-1, Ordering::Relaxed);
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        if left >= 0 {
            self.cut.fetch_sub(content.len() as i64, Ordering::Relaxed);
        }
        partial.write_all(&content)?;
        assert_eq!(content.len() as u64, size);
        Ok(true)
    }
}

struct Computer {
    name: &'static str,
    folder: tempfile::TempDir,
    root: PathBuf,
    workspace: Workspace,
    cut: Arc<AtomicI64>,
    during: Arc<Mutex<Option<Box<dyn FnMut() + Send>>>>,
    net: Arc<Cable>,
}

fn computer(name: &'static str) -> Computer {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap();
    let root = home.join("Projeto");
    fs::create_dir(&root).unwrap();
    let (cut, during) = (Arc::new(AtomicI64::new(-1)), Arc::new(Mutex::new(None)));
    let workspace = Workspace::open(
        home.join("dados-do-sync"),
        Some(Home {
            path: home,
            downloads: None,
            own: None,
        }),
        Duration::ZERO,
        Box::new(|| {}),
    );
    let net = Arc::new(Cable {
        me: name.into(),
        others: Mutex::default(),
        cut: cut.clone(),
        during: during.clone(),
    });
    workspace.connect_with(net.clone());
    Computer {
        name,
        folder,
        root,
        workspace,
        cut,
        during,
        net,
    }
}

impl Computer {
    fn write(&self, path: &str, content: &str) {
        let place = self.root.join(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, content).unwrap();
    }
    fn delete(&self, path: &str) {
        fs::remove_file(self.root.join(path)).unwrap();
    }
    fn text(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }
    /// Tudo o que a pessoa vê na pasta.
    fn tree(&self) -> BTreeMap<String, String> {
        tree(&self.root)
    }
    fn round(&self, id: &str, from: &Computer) -> State {
        let state = self.workspace.round(id, from.name).unwrap();
        let db = self.workspace.db().unwrap();
        store::set_state(&db, id, from.name, &state, 1).unwrap();
        state
    }
    fn kept(&self, id: &str) -> Vec<store::Kept> {
        store::kept(&self.workspace.db().unwrap(), id, 100).unwrap()
    }
    fn conflicts(&self, id: &str) -> Vec<store::Clash> {
        store::conflicts(&self.workspace.db().unwrap(), id).unwrap()
    }
    /// Se este conteúdo existe em algum lugar recuperável, na pasta ou guardado.
    fn holds(&self, content: &str) -> bool {
        everything(&self.root).values().any(|text| text == content)
    }
}

fn walk(root: &Path, own: bool, found: &mut BTreeMap<String, String>, base: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if !own && path.file_name().unwrap() == OWN {
            continue;
        }
        if path.is_dir() {
            walk(&path, own, found, base);
        } else if let Ok(text) = fs::read_to_string(&path) {
            let relative = path.strip_prefix(base).unwrap().to_string_lossy();
            found.insert(relative.replace('\\', "/"), text);
        }
    }
}
fn tree(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    walk(root, false, &mut found, root);
    found
}
fn everything(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    walk(root, true, &mut found, root);
    found
}

fn cable(a: &Computer, b: &Computer) {
    let add = |to: &Computer, other: &Computer| {
        let mut others = to.net.others.lock().unwrap();
        others.push((other.name.into(), other.workspace.clone()));
    };
    add(a, b);
    add(b, a);
}

/// Divide o mesmo workspace nos dois sentidos e confirma as duas prévias.
fn pair(a: &Computer, b: &Computer) -> String {
    cable(a, b);
    let id = a.workspace.add(&a.root, None).unwrap();
    b.workspace.add(&b.root, Some((&id, "Projeto"))).unwrap();
    a.workspace.share(&id, b.name, true, true).unwrap();
    b.workspace.share(&id, a.name, true, true).unwrap();
    for (here, there) in [(b, a), (a, b)] {
        assert!(matches!(here.round(&id, there), State::Preview { .. }));
        here.workspace.begin(&id, there.name).unwrap();
        here.round(&id, there);
    }
    id
}

fn sync(id: &str, a: &Computer, b: &Computer) {
    for _ in 0..2 {
        b.round(id, a);
        a.round(id, b);
    }
}

fn done(state: State) -> u32 {
    match state {
        State::Done { received, left: 0 } => received,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_first_run_shows_what_it_would_do_and_changes_nothing() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("src/um.txt", "um");
    a.write("igual.txt", "igual");
    a.write("diferente.txt", "de a");
    b.write("igual.txt", "igual");
    b.write("diferente.txt", "de b");
    b.write("só-b.txt", "só b");
    cable(&a, &b);
    let id = a.workspace.add(&a.root, None).unwrap();
    b.workspace.add(&b.root, Some((&id, "Projeto"))).unwrap();
    // Sem permissão do outro lado, nem a lista aparece.
    b.workspace.share(&id, "a", false, true).unwrap();
    assert_eq!(b.round(&id, &a), State::Denied);
    a.workspace.share(&id, "b", true, false).unwrap();
    let before = b.tree();
    let plan = Plan {
        receive: 1,
        receive_bytes: 2,
        conflicts: 1,
        same: 1,
        only_here: 1,
        ..Plan::default()
    };
    assert_eq!(b.round(&id, &a), State::Preview { plan });
    assert_eq!(b.tree(), before);

    b.workspace.begin(&id, "a").unwrap();
    assert_eq!(done(b.round(&id, &a)), 2);
    assert_eq!(b.text("src/um.txt").unwrap(), "um");
    assert_eq!(b.text("diferente.txt").unwrap(), "de b");
    assert_eq!(b.conflicts(&id).len(), 1);
    // Um sentido só: `a` não recebe nada, porque não pediu.
    assert_eq!(a.workspace.round(&id, "b"), Err(Problem::NotFound));
    assert_eq!(a.text("só-b.txt"), None);
}

#[test]
fn changes_go_both_ways_and_the_replaced_version_can_come_back() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("nota.txt", "primeira");
    let id = pair(&a, &b);
    assert_eq!(b.text("nota.txt").unwrap(), "primeira");

    b.write("nota.txt", "segunda");
    b.write("nova/pasta/ação.txt", "olá");
    sync(&id, &a, &b);
    assert_eq!(a.text("nota.txt").unwrap(), "segunda");
    assert_eq!(a.tree(), b.tree());
    let kept = a.kept(&id);
    assert_eq!((kept.len(), &*kept[0].reason), (1, "replaced"));

    // Voltar com o lugar ocupado não substitui nada.
    let path = a.workspace.restore(&kept[0].id).unwrap();
    assert_eq!(path, "nota (outra versão).txt");
    assert_eq!(a.text(&path).unwrap(), "primeira");
    assert!(a.kept(&id).is_empty());
    sync(&id, &a, &b);
    assert_eq!(a.tree(), b.tree());

    // Nada novo não troca nada.
    assert_eq!(done(a.round(&id, &b)) + done(b.round(&id, &a)), 0);
}

#[test]
fn simultaneous_edits_keep_both_versions_until_the_person_chooses() {
    for pick in [Pick::Mine, Pick::Theirs, Pick::Both] {
        let (a, b) = (computer("a"), computer("b"));
        a.write("texto.txt", "base");
        let id = pair(&a, &b);
        a.write("texto.txt", "de a");
        b.write("texto.txt", "de b");
        sync(&id, &a, &b);
        // Cada lado continua com a própria versão e guarda a do outro.
        assert_eq!(a.text("texto.txt").unwrap(), "de a");
        assert_eq!(b.text("texto.txt").unwrap(), "de b");
        assert_eq!((a.conflicts(&id).len(), b.conflicts(&id).len()), (1, 1));
        assert!(a.holds("de b") && b.holds("de a"));

        a.workspace
            .resolve(&a.conflicts(&id)[0].id.clone(), pick)
            .unwrap();
        sync(&id, &a, &b);
        assert!(a.conflicts(&id).is_empty() && b.conflicts(&id).is_empty());
        assert_eq!(a.tree(), b.tree());
        let expected = if pick == Pick::Theirs { "de b" } else { "de a" };
        assert_eq!(a.text("texto.txt").unwrap(), expected);
        if pick == Pick::Both {
            assert_eq!(b.text("texto (outra versão).txt").unwrap(), "de b");
        }
        // A versão não escolhida continua recuperável.
        assert!(["de a", "de b"]
            .iter()
            .all(|text| a.holds(text) || b.holds(text)));
    }
}

#[test]
fn opposite_choices_become_a_conflict_again() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "base");
    let id = pair(&a, &b);
    a.write("x.txt", "de a");
    b.write("x.txt", "de b");
    sync(&id, &a, &b);
    for computer in [&a, &b] {
        let conflict = computer.conflicts(&id)[0].id.clone();
        computer.workspace.resolve(&conflict, Pick::Mine).unwrap();
    }
    sync(&id, &a, &b);
    assert_eq!((a.conflicts(&id).len(), b.conflicts(&id).len()), (1, 1));
    assert_eq!(a.text("x.txt").unwrap(), "de a");
    assert_eq!(b.text("x.txt").unwrap(), "de b");
}

#[test]
fn an_edit_wins_over_a_deletion_only_when_the_person_says_so() {
    for pick in [Pick::Mine, Pick::Theirs] {
        let (a, b) = (computer("a"), computer("b"));
        a.write("x.txt", "base");
        let id = pair(&a, &b);
        a.delete("x.txt");
        b.write("x.txt", "editado");
        sync(&id, &a, &b);
        assert_eq!(b.text("x.txt").unwrap(), "editado");
        assert_eq!(a.text("x.txt"), None);
        assert_eq!((a.conflicts(&id).len(), b.conflicts(&id).len()), (1, 1));
        b.workspace
            .resolve(&b.conflicts(&id)[0].id.clone(), pick)
            .unwrap();
        sync(&id, &a, &b);
        let expected = (pick == Pick::Mine).then_some("editado");
        for computer in [&a, &b] {
            assert_eq!(computer.text("x.txt").as_deref(), expected);
            assert!(computer.conflicts(&id).is_empty());
        }
        assert!(b.holds("editado"));
    }
}

#[test]
fn a_drop_in_the_middle_leaves_whole_files_and_the_next_round_finishes() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("antigo.txt", "versão antiga");
    let id = pair(&a, &b);
    a.write("antigo.txt", "versão nova");
    for number in 0..8 {
        a.write(
            &format!("pasta/{number}.txt"),
            &format!("conteúdo {number}"),
        );
    }
    let mut rounds = 0;
    loop {
        rounds += 1;
        b.cut.store(17, Ordering::Relaxed);
        let result = b.workspace.round(&id, "a");
        // Em nenhum momento existe um arquivo pela metade.
        for (path, text) in b.tree() {
            let whole = a.text(&path);
            assert!(whole.as_ref() == Some(&text) || text == "versão antiga");
        }
        b.cut.store(-1, Ordering::Relaxed);
        if result.is_ok() || rounds > 30 {
            break;
        }
    }
    b.round(&id, &a);
    assert!(rounds > 3);
    assert_eq!(a.tree(), b.tree());
    assert!(b.holds("versão antiga"));
}

/// Simula o computador desligando em cada ponto da troca de um arquivo.
#[test]
fn a_crash_at_any_point_of_a_swap_is_finished_or_undone() {
    for stage in 0..4 {
        let (a, b) = (computer("a"), computer("b"));
        a.write("x.txt", "antiga");
        let id = pair(&a, &b);
        a.write("x.txt", "nova!");
        a.workspace.read(&id, None).unwrap();
        let space = b.workspace.space(&id).unwrap();
        let ground = b.workspace.ground(&space).unwrap();
        let entry = |c: &Computer| {
            store::file(&c.workspace.db().unwrap(), &id, "x.txt")
                .unwrap()
                .unwrap()
        };
        let swap = store::Swap {
            key: "x.txt".into(),
            file: entry(&a).known,
            partial: Some(".sync-partial-teste".into()),
            kept: Some(("guardado".into(), "x.txt".into(), 6)),
            peer: Some("a".into()),
        };
        let mut partial = ground.partial(".sync-partial-teste").unwrap();
        partial.write_all("nova!".as_bytes()).unwrap();
        drop(partial);
        store::begin(&b.workspace.db().unwrap(), &id, &swap).unwrap();
        if stage >= 1 {
            ground.keep("x.txt", "guardado").unwrap();
        }
        if stage == 2 {
            ground.place(".sync-partial-teste", "x.txt").unwrap();
        }
        if stage == 3 {
            // A pessoa criou outro arquivo no lugar antes de o SYNC voltar.
            b.write("x.txt", "da pessoa");
        }
        drop(ground);

        b.workspace.read(&id, None).unwrap();
        assert!(b.holds("antiga"), "{stage}");
        let expected = ["antiga", "nova!", "nova!", "da pessoa"][stage];
        assert_eq!(b.text("x.txt").unwrap(), expected, "{stage}");
        sync(&id, &a, &b);
        if stage == 3 {
            assert_eq!(b.text("x.txt").unwrap(), "da pessoa");
            assert_eq!(b.conflicts(&id).len(), 1);
        } else {
            assert_eq!(b.text("x.txt").unwrap(), "nova!");
            assert_eq!(a.tree(), b.tree());
        }
        assert!(store::unfinished(&b.workspace.db().unwrap(), &id)
            .unwrap()
            .is_empty());
    }
}

#[test]
fn a_file_edited_while_the_new_version_arrives_is_not_replaced() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "base");
    let id = pair(&a, &b);
    a.write("x.txt", "de a");
    let place = b.root.join("x.txt");
    *b.during.lock().unwrap() = Some(Box::new(move || {
        fs::write(&place, "editado agora").unwrap();
    }));
    assert_eq!(
        b.round(&id, &a),
        State::Done {
            received: 0,
            left: 1
        }
    );
    *b.during.lock().unwrap() = None;
    assert_eq!(b.text("x.txt").unwrap(), "editado agora");
    b.round(&id, &a);
    assert_eq!(b.conflicts(&id).len(), 1);
    assert!(b.holds("editado agora") && b.holds("de a"));
}

#[test]
fn a_rename_of_only_the_case_reaches_the_other_side_without_a_copy() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("Docs/Leia.txt", "texto");
    a.write("Docs/outro.txt", "outro");
    let id = pair(&a, &b);
    fs::rename(a.root.join("Docs/Leia.txt"), a.root.join("Docs/LEIA.txt")).unwrap();
    fs::rename(a.root.join("Docs"), a.root.join("docs")).unwrap();
    sync(&id, &a, &b);
    let names: Vec<_> = b.tree().into_keys().collect();
    assert_eq!(names, ["docs/LEIA.txt", "docs/outro.txt"]);
    assert_eq!(a.tree(), b.tree());
    assert!(b.kept(&id).is_empty() && b.conflicts(&id).is_empty());

    // Renomear dos dois lados chega ao mesmo nome.
    fs::rename(a.root.join("docs/outro.txt"), a.root.join("docs/OUTRO.txt")).unwrap();
    fs::rename(b.root.join("docs/outro.txt"), b.root.join("docs/Outro.txt")).unwrap();
    sync(&id, &a, &b);
    sync(&id, &a, &b);
    assert_eq!(a.tree(), b.tree());
    assert!(a.conflicts(&id).is_empty() && a.kept(&id).is_empty());
}

#[test]
fn a_name_with_separated_accents_is_the_same_file() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("relatório.txt", "um");
    let id = pair(&a, &b);
    if cfg!(target_os = "macos") {
        b.delete("relatório.txt");
        b.write("relato\u{301}rio.txt", "dois");
        sync(&id, &a, &b);
        assert_eq!(a.text("relatório.txt").unwrap(), "dois");
        assert_eq!(a.tree().len(), 1);
    }
}

#[test]
fn deletions_go_to_the_recoverable_area_and_empty_folders_leave() {
    let (a, b) = (computer("a"), computer("b"));
    for name in ["um/dois/x.txt", "um/y.txt", "z.txt", "w.txt"] {
        a.write(name, name);
    }
    let id = pair(&a, &b);
    a.delete("um/dois/x.txt");
    sync(&id, &a, &b);
    assert_eq!(b.text("um/dois/x.txt"), None);
    assert!(!b.root.join("um/dois").exists() && b.root.join("um/y.txt").exists());
    let kept = b.kept(&id);
    assert_eq!((kept.len(), &*kept[0].reason), (1, "deleted"));
    assert_eq!(b.workspace.restore(&kept[0].id).unwrap(), "um/dois/x.txt");
    sync(&id, &a, &b);
    assert_eq!(a.text("um/dois/x.txt").unwrap(), "um/dois/x.txt");

    // O prazo apaga só o que está guardado.
    a.delete("z.txt");
    sync(&id, &a, &b);
    assert!(b.holds("z.txt"));
    b.workspace.purge(super::now() + 1).unwrap();
    assert!(!b.holds("z.txt") && b.kept(&id).is_empty());
    assert_eq!(b.tree(), a.tree());
}

fn many(computer: &Computer) {
    for number in 0..20 {
        computer.write(&format!("pasta/{number}.txt"), &format!("arquivo {number}"));
    }
}

#[test]
fn many_files_missing_here_stop_before_anything_is_told() {
    for delete in [true, false] {
        let (a, b) = (computer("a"), computer("b"));
        many(&a);
        a.write("fica.txt", "fica");
        let id = pair(&a, &b);
        fs::remove_dir_all(a.root.join("pasta")).unwrap();
        let halted = |there| State::Halted {
            there,
            reason: Halt::Decision,
        };
        assert_eq!(b.round(&id, &a), halted(true));
        assert_eq!(a.round(&id, &b), halted(false));
        assert_eq!(b.tree().len(), 21);
        assert_eq!(a.workspace.space(&id).unwrap().missing, 20);

        a.workspace.settle_missing(&id, delete).unwrap();
        if delete {
            // Do outro lado, a mesma quantidade também espera uma decisão.
            let State::Deletions { count, total, set } = b.round(&id, &a) else {
                panic!("sem pausa");
            };
            assert_eq!((count, total, b.tree().len()), (20, 21, 21));
            assert!(b
                .workspace
                .settle_deletions(&id, "a", "outro conjunto", true)
                .is_err());
            b.workspace.settle_deletions(&id, "a", &set, true).unwrap();
            done(b.round(&id, &a));
            assert_eq!(b.tree().len(), 1);
            assert_eq!(b.kept(&id).len(), 20);
            assert!((0..20).all(|number| b.holds(&format!("arquivo {number}"))));
        } else {
            sync(&id, &a, &b);
            assert_eq!(a.tree(), b.tree());
            assert_eq!(a.tree().len(), 21);
        }
    }
}

#[test]
fn refusing_many_deletions_sends_the_files_back() {
    let (a, b) = (computer("a"), computer("b"));
    many(&a);
    let id = pair(&a, &b);
    fs::remove_dir_all(a.root.join("pasta")).unwrap();
    a.workspace.read(&id, None).unwrap();
    a.workspace.settle_missing(&id, true).unwrap();
    let State::Deletions { set, .. } = b.round(&id, &a) else {
        panic!("sem pausa");
    };
    b.workspace.settle_deletions(&id, "a", &set, false).unwrap();
    sync(&id, &a, &b);
    assert_eq!(a.tree().len(), 20);
    assert_eq!(a.tree(), b.tree());
}

#[test]
fn a_missing_folder_is_never_read_as_deletions() {
    let (a, b) = (computer("a"), computer("b"));
    many(&a);
    let id = pair(&a, &b);
    fs::rename(&a.root, a.folder.path().join("Outro nome")).unwrap();
    let unavailable = |there| State::Halted {
        there,
        reason: Halt::Unavailable,
    };
    assert_eq!(a.round(&id, &b), unavailable(false));
    assert_eq!(b.round(&id, &a), unavailable(true));
    assert_eq!(b.tree().len(), 20);
}

#[test]
fn secrets_git_and_editor_settings_never_leave_and_are_reported() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("src/main.rs", "fn main() {}");
    a.write(".env", "SENHA=abc");
    a.write("config/prod.env", "SENHA=abc");
    a.write(".ssh/id_ed25519", "chave");
    a.write(".git/config", "[core]");
    a.write(".vscode/tasks.json", "{}");
    a.write("node_modules/x/index.js", "x");
    a.write(
        "chave.txt",
        &["-----BEGIN ", "PRIVATE KEY-----\nabc"].concat(),
    );
    let token = ["ghp", "_a1B2c3D4e5a1B2c3D4e5a1B2c3D4e5a1B2"].concat();
    a.write("exemplo.ts", &format!("const t = \"{token}\""));
    let id = pair(&a, &b);
    assert_eq!(b.tree().into_keys().collect::<Vec<_>>(), ["src/main.rs"]);
    let skipped = a.workspace.space(&id).unwrap().skipped;
    let count = |reason| skipped.get(&reason).copied().unwrap_or(0);
    assert_eq!(count(Skip::Secret), 4);
    assert_eq!((count(Skip::Git), count(Skip::Editor)), (1, 1));
    assert_eq!((count(Skip::Generated), count(Skip::Suspect)), (1, 1));

    // Só o que pode ser um engano pode ser liberado, e um por um.
    assert!(a.workspace.allow(&id, ".env", true).is_err());
    assert!(a.workspace.allow(&id, "chave.txt", true).is_err());
    a.workspace.allow(&id, "exemplo.ts", true).unwrap();
    sync(&id, &a, &b);
    assert!(b.text("exemplo.ts").is_some());
    assert_eq!(b.tree().len(), 2);

    // Bloquear de novo para os próximos envios. A cópia que já saiu fica.
    a.workspace.allow(&id, "exemplo.ts", false).unwrap();
    assert!(a.workspace.allow(&id, "exemplo.ts", false).is_err());
    a.write("exemplo.ts", &format!("const t = \"{token}\" // outro"));
    let before = b.text("exemplo.ts");
    sync(&id, &a, &b);
    assert_eq!(b.text("exemplo.ts"), before);
}

#[test]
fn a_file_that_gains_a_credential_stops_leaving() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("config.ts", "export const url = '';");
    a.write("fica.txt", "fica");
    let id = pair(&a, &b);
    let token = ["ghp", "_a1B2c3D4e5a1B2c3D4e5a1B2c3D4e5a1B2"].concat();
    a.write("config.ts", &format!("export const t = '{token}';"));
    sync(&id, &a, &b);
    assert_eq!(b.text("config.ts").unwrap(), "export const url = '';");
    assert!(a.text("config.ts").unwrap().contains(&token));
}

#[test]
fn different_branches_and_git_operations_wait() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "base");
    for computer in [&a, &b] {
        computer.write(".git/HEAD", "ref: refs/heads/main\n");
    }
    let id = pair(&a, &b);
    a.write(".git/HEAD", "ref: refs/heads/outra\n");
    a.write("x.txt", "da outra branch");
    assert_eq!(
        b.round(&id, &a),
        State::Branches {
            here: "main".into(),
            there: "outra".into()
        }
    );
    assert_eq!(b.text("x.txt").unwrap(), "base");
    a.write(".git/index.lock", "");
    let busy = |there| State::Halted {
        there,
        reason: Halt::GitBusy,
    };
    assert_eq!(a.round(&id, &b), busy(false));
    assert_eq!(b.round(&id, &a), busy(true));
    fs::remove_file(a.root.join(".git/index.lock")).unwrap();
    b.write(".git/HEAD", "ref: refs/heads/outra\n");
    sync(&id, &a, &b);
    assert_eq!(b.text("x.txt").unwrap(), "da outra branch");
}

#[test]
fn folders_left_out_are_not_deletions_and_can_come_back() {
    let (a, b) = (computer("a"), computer("b"));
    many(&a);
    a.write("fica.txt", "fica");
    let id = pair(&a, &b);
    b.workspace.exclude(&id, "pasta", true).unwrap();
    a.write("pasta/0.txt", "mudou");
    sync(&id, &a, &b);
    assert_eq!(b.text("pasta/0.txt").unwrap(), "arquivo 0");
    assert_eq!((a.tree().len(), b.tree().len()), (21, 21));
    // Voltar não escolhe um lado sozinho.
    b.write("pasta/1.txt", "mudou em b");
    b.workspace.exclude(&id, "pasta", false).unwrap();
    sync(&id, &a, &b);
    assert_eq!(b.conflicts(&id).len(), 2);
    assert_eq!(b.text("pasta/1.txt").unwrap(), "mudou em b");
    assert!(b.workspace.exclude(&id, "../fora", true).is_err());
}

#[test]
fn a_pause_and_a_removed_share_stop_the_other_side() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "base");
    let id = pair(&a, &b);
    let pause = |on| {
        a.workspace
            .change(&id, |space| {
                space.paused = on;
                Ok(())
            })
            .unwrap();
    };
    pause(true);
    a.write("x.txt", "nova");
    assert_eq!(
        b.round(&id, &a),
        State::Halted {
            there: true,
            reason: Halt::Paused
        }
    );
    pause(false);
    a.workspace.unshare(&id, "b").unwrap();
    assert_eq!(b.round(&id, &a), State::Denied);
    assert_eq!(b.text("x.txt").unwrap(), "base");
    let Some(Answer::Offers { spaces }) = a.workspace.answer("b", &Ask::Offers) else {
        panic!("sem resposta");
    };
    assert!(spaces.is_empty());
    let file = store::file(&a.workspace.db().unwrap(), &id, "x.txt").unwrap();
    let hash = file.unwrap().known.hash.unwrap();
    let source = a.workspace.source("b", (&id, "x.txt", &hash)).unwrap();
    assert!(source.is_none());
}

#[test]
fn three_computers_agree_and_do_not_invent_conflicts() {
    let (a, b, c) = (computer("a"), computer("b"), computer("c"));
    a.write("x.txt", "base");
    a.write("y.txt", "y");
    a.write("z.txt", "z");
    let id = pair(&a, &b);
    cable(&a, &c);
    cable(&b, &c);
    c.workspace.add(&c.root, Some((&id, "Projeto"))).unwrap();
    for (one, two) in [(&a, &c), (&b, &c)] {
        for (here, there) in [(one, two), (two, one)] {
            here.workspace.share(&id, there.name, true, true).unwrap();
        }
        for (here, there) in [(two, one), (one, two)] {
            here.round(&id, there);
            here.workspace.begin(&id, there.name).unwrap();
            here.round(&id, there);
        }
    }
    let everyone = || {
        for _ in 0..2 {
            sync(&id, &a, &b);
            sync(&id, &b, &c);
            sync(&id, &a, &c);
        }
    };
    c.write("x.txt", "de c");
    a.delete("y.txt");
    everyone();
    for computer in [&a, &b, &c] {
        assert_eq!(computer.text("x.txt").unwrap(), "de c");
        assert_eq!(computer.text("y.txt"), None);
        assert!(computer.conflicts(&id).is_empty());
    }
    // A versão antiga de um computador que ficou parado não volta.
    b.write("x.txt", "de b");
    sync(&id, &a, &b);
    sync(&id, &a, &c);
    assert_eq!(c.text("x.txt").unwrap(), "de b");
    everyone();
    assert!(a.tree() == b.tree() && b.tree() == c.tree());
}

#[test]
fn clocks_do_not_decide_which_version_wins() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "base");
    let id = pair(&a, &b);
    let dated = |computer: &Computer, text: &str, seconds: u64| {
        computer.write("x.txt", text);
        let time = std::time::UNIX_EPOCH + Duration::from_secs(seconds);
        let file = File::options()
            .write(true)
            .open(computer.root.join("x.txt"));
        file.unwrap().set_modified(time).unwrap();
    };
    // `a` está anos adiantado, mas a versão de `b` foi feita depois dela.
    dated(&a, "de a", 4_000_000_000);
    sync(&id, &a, &b);
    dated(&b, "de b", 1_000_000_000);
    sync(&id, &a, &b);
    assert_eq!(a.text("x.txt").unwrap(), "de b");
    assert!(a.conflicts(&id).is_empty() && b.conflicts(&id).is_empty());
}

#[test]
fn a_reinstalled_computer_does_not_overwrite_with_old_files() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("x.txt", "um");
    let id = pair(&a, &b);
    for text in ["dois", "três"] {
        a.write("x.txt", text);
        sync(&id, &a, &b);
    }
    // O banco de `a` se perde, e a pasta volta com um conteúdo antigo.
    a.workspace.remove(&id).unwrap();
    a.write("x.txt", "um");
    a.workspace.add(&a.root, Some((&id, "Projeto"))).unwrap();
    a.workspace.share(&id, "b", true, true).unwrap();
    a.round(&id, &b);
    a.workspace.begin(&id, "b").unwrap();
    sync(&id, &a, &b);
    assert_eq!(b.text("x.txt").unwrap(), "três");
    assert_eq!((a.conflicts(&id).len(), b.conflicts(&id).len()), (1, 1));
}

#[cfg(unix)]
#[test]
fn links_are_not_followed_in_either_direction() {
    use std::os::unix::fs::symlink;
    let (a, b) = (computer("a"), computer("b"));
    let outside = a.folder.path().join("fora");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("segredo.txt"), "de fora").unwrap();
    a.write("x.txt", "x");
    symlink(&outside, a.root.join("atalho")).unwrap();
    symlink(outside.join("segredo.txt"), a.root.join("arquivo.txt")).unwrap();
    let id = pair(&a, &b);
    assert_eq!(b.tree().len(), 1);
    let skipped = a.workspace.space(&id).unwrap().skipped;
    assert_eq!(skipped.get(&Skip::Link), Some(&2));

    // Um atalho no destino não leva a gravação para fora da pasta.
    let place = b.folder.path().join("fora");
    fs::create_dir(&place).unwrap();
    symlink(&place, b.root.join("nova")).unwrap();
    a.write("nova/y.txt", "y");
    b.round(&id, &a);
    assert_eq!(fs::read_dir(&place).unwrap().count(), 0);
}

#[test]
fn names_that_differ_only_in_case_on_one_disk_are_left_out() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("nota.txt", "minúscula");
    a.write("Nota.txt", "maiúscula");
    if a.tree().len() < 2 {
        return; // Este disco já trata os dois como o mesmo arquivo.
    }
    let id = pair(&a, &b);
    assert!(b.tree().is_empty());
    let skipped = a.workspace.space(&id).unwrap().skipped;
    assert_eq!(skipped.get(&Skip::Clash), Some(&2));
}

#[test]
fn long_paths_and_large_files_follow_the_limits() {
    let (a, b) = (computer("a"), computer("b"));
    let deep = format!("{}/fim.txt", vec!["pasta-comprida-de-teste"; 14].join("/"));
    a.write(&deep, "fundo");
    a.write("grande.bin", &"x".repeat(4_096));
    let id = pair(&a, &b);
    assert_eq!(b.text(&deep).unwrap(), "fundo");
    a.workspace
        .change(&id, |space| {
            space.largest = 1_024;
            Ok(())
        })
        .unwrap();
    a.write("grande.bin", &"y".repeat(4_096));
    sync(&id, &a, &b);
    // Fora do limite, o arquivo fica como está dos dois lados e não conta como excluído.
    assert_eq!(b.text("grande.bin").unwrap(), "x".repeat(4_096));
    assert_eq!(a.text("grande.bin").unwrap(), "y".repeat(4_096));
}

#[test]
fn only_ordinary_folders_become_a_workspace() {
    let a = computer("a");
    let home = a.folder.path().canonicalize().unwrap();
    assert!(a.workspace.add(&home, None).is_err());
    let hidden = home.join(".ssh");
    fs::create_dir(&hidden).unwrap();
    assert!(a.workspace.add(&hidden, None).is_err());
    let id = a.workspace.add(&a.root, None).unwrap();
    let inside = a.root.join("dentro");
    fs::create_dir(&inside).unwrap();
    assert_eq!(a.workspace.add(&inside, None), Err(Problem::Overlap));
    assert_eq!(a.workspace.add(&a.root, None), Err(Problem::Overlap));
    // Um computador que não está pareado não entra.
    assert!(a.workspace.share(&id, "estranho", true, true).is_err());
}

#[test]
fn the_context_shows_where_the_person_stopped() {
    let (a, b) = (computer("a"), computer("b"));
    a.write("src/novo.rs", "novo");
    a.write(".env", "X=1");
    let id = pair(&a, &b);
    a.workspace
        .change(&id, |space| {
            space.note = Some("Falta revisar".into());
            Ok(())
        })
        .unwrap();
    let peers = b.net.peers().unwrap();
    b.workspace.greet(&peers).unwrap();
    let offers = store::offers(&b.workspace.db().unwrap()).unwrap();
    let context = &offers[0].1.context;
    assert_eq!(context.recent, ["src/novo.rs"]);
    assert_eq!(context.note.as_deref(), Some("Falta revisar"));
    assert!(context.at_utc_ms > 0);
    // Desfazer o pareamento apaga a cópia e a permissão.
    b.workspace.greet(&[]).unwrap();
    assert!(store::offers(&b.workspace.db().unwrap())
        .unwrap()
        .is_empty());
    assert!(store::links(&b.workspace.db().unwrap(), &id)
        .unwrap()
        .is_empty());
}
