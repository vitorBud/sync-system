//! Tudo aqui acontece em pastas temporárias, com uma pasta no lugar da Lixeira.

use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
};

use rusqlite::params;
use tempfile::TempDir;

use super::*;
use crate::core::actions::audit::Audit;

const MB: usize = 1 << 20;
const DAY: u64 = 86_400;

/// Guarda o que recebeu e nunca apaga.
struct Shelf(PathBuf, AtomicU32);
impl Bin for Shelf {
    fn send(&self, path: &Path) -> io::Result<()> {
        let number = self.1.fetch_add(1, Ordering::Relaxed);
        fs::rename(path, self.0.join(number.to_string()))
    }
}

struct Refuses;
impl Bin for Refuses {
    fn send(&self, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Diz que mandou, mas o arquivo continua lá.
struct Lies;
impl Bin for Lies {
    fn send(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
}

struct Lab {
    folder: TempDir,
    home: PathBuf,
    storage: Storage,
    audit: Audit,
}

impl Lab {
    fn with(bin: impl FnOnce(PathBuf) -> Box<dyn Bin>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path().canonicalize().unwrap();
        for name in ["home/Downloads", "shelf", "data", "log"] {
            fs::create_dir_all(top.join(name)).unwrap();
        }
        let home = top.join("home");
        let place = Home {
            path: home.clone(),
            downloads: Some(home.join("Downloads")),
            own: Some(home.join("SYNC")),
        };
        let bin = bin(top.join("shelf"));
        Self {
            storage: Storage::open(top.join("data"), Some(place), bin, Box::new(|| {})),
            audit: Audit::open(Some(&top.join("log"))),
            home,
            folder,
        }
    }

    fn new() -> Self {
        let lab = Self::with(|shelf| Box::new(Shelf(shelf, AtomicU32::new(0))));
        lab.storage.add(&lab.home).unwrap();
        lab
    }

    /// Cria um arquivo com conteúdo próprio, para dois só serem iguais de propósito.
    fn file(&self, place: &str, seed: u8, size: usize) -> PathBuf {
        let path = self.home.join(place);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![seed; size]).unwrap();
        path
    }

    fn analyze_after(&self, days: u64) {
        self.storage
            .analyze(
                &self.storage.roots().unwrap(),
                self.storage.home().unwrap(),
                now() + Duration::from_secs(days * DAY),
                &Work::default(),
            )
            .unwrap();
    }

    fn all(&self) -> Vec<Entry> {
        [Group::Candidate, Group::Review, Group::Keep]
            .into_iter()
            .flat_map(|group| self.storage.items(group, 0).unwrap())
            .collect()
    }

    fn entry(&self, name: &str) -> Entry {
        self.all()
            .into_iter()
            .find(|entry| entry.name == name)
            .unwrap_or_else(|| panic!("{name} não está na lista"))
    }

    fn clean(&self, ids: &[i64]) -> Vec<Verdict> {
        let preview = self.storage.preview(ids).unwrap();
        self.storage
            .clean(&preview.token.unwrap(), &self.audit)
            .unwrap()
    }

    fn shelved(&self) -> usize {
        fs::read_dir(self.folder.path().join("shelf"))
            .unwrap()
            .count()
    }

    /// Põe no banco um item que a análise nunca criaria.
    fn forge(&self, relative: &str, reasons: &[Reason], mark: Mark) -> i64 {
        let root = self.storage.roots().unwrap()[0].id.clone();
        let db = self.storage.db().unwrap();
        db.execute(
            "INSERT INTO items(folder,relative,grp,reasons,used,frees,modified_at,mark)
             VALUES(?1,?2,'candidate',?3,1,1,0,?4)",
            params![
                root,
                relative,
                serde_json::to_string(reasons).unwrap(),
                serde_json::to_string(&mark).unwrap()
            ],
        )
        .unwrap();
        db.last_insert_rowid()
    }
}

fn print(path: &Path) -> Mark {
    Mark::File(disk::facts(path, &fs::symlink_metadata(path).unwrap()).print)
}

fn sum(path: &Path) -> Mark {
    Mark::Folder(scan::bulk(path, &mut |_| Ok(()), &mut |_| {}).unwrap())
}

#[test]
fn an_old_installer_goes_to_the_trash_after_preview_and_confirmation() {
    let lab = Lab::new();
    let path = lab.file("Downloads/programa.dmg", 1, 2 * MB);
    lab.file("Downloads/recibo.pdf", 2, 100);
    lab.analyze_after(40);
    let entry = lab.entry("programa.dmg");
    assert_eq!(entry.group, Group::Candidate);
    assert!(matches!(entry.reasons[0], Reason::Installer { days } if days >= 39));
    assert_eq!(entry.place, "Pasta pessoal › Downloads");
    assert_eq!(lab.all().len(), 1);

    let preview = lab.storage.preview(&[entry.id]).unwrap();
    assert_eq!((preview.items.len(), preview.refused.len()), (1, 0));
    assert!(path.exists(), "a prévia não move nada");
    let token = preview.token.unwrap();
    let verdicts = lab.storage.clean(&token, &lab.audit).unwrap();
    assert_eq!(verdicts[0].refused, None);
    assert!(!path.exists());
    assert_eq!(lab.shelved(), 1);
    assert!(lab.all().is_empty());
    let log = lab.audit.recent(5).unwrap();
    assert_eq!(
        (log[0].title.as_str(), log[0].result.as_str()),
        ("Mandar itens para a Lixeira", "completed")
    );
    // A mesma confirmação não vale de novo.
    assert_eq!(
        lab.storage.clean(&token, &lab.audit).unwrap_err(),
        Problem::PlanExpired
    );
}

#[test]
fn a_file_changed_after_the_analysis_stays() {
    let lab = Lab::new();
    let path = lab.file("Downloads/a.dmg", 1, MB);
    let other = lab.file("Downloads/b.dmg", 2, MB + 1);
    lab.analyze_after(40);
    let (a, b) = (lab.entry("a.dmg").id, lab.entry("b.dmg").id);

    // Antes da prévia.
    fs::write(&path, b"trabalho novo").unwrap();
    let preview = lab.storage.preview(&[a, b]).unwrap();
    assert_eq!(preview.refused[0].refused, Some(Refused::Changed));
    assert_eq!(preview.items.len(), 1);

    // Entre a prévia e a confirmação, com o mesmo tamanho.
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&other, vec![9; MB + 1]).unwrap();
    let verdicts = lab
        .storage
        .clean(&preview.token.unwrap(), &lab.audit)
        .unwrap();
    assert_eq!(verdicts[0].refused, Some(Refused::Changed));
    assert!(path.exists() && other.exists());
    assert_eq!(lab.shelved(), 0);
    assert_eq!(lab.audit.recent(1).unwrap()[0].result, "refused");
}

#[test]
fn a_file_replaced_by_another_or_removed_is_not_touched() {
    let lab = Lab::new();
    let path = lab.file("Downloads/a.dmg", 1, MB);
    lab.file("Downloads/b.dmg", 2, MB);
    lab.analyze_after(40);
    let (a, b) = (lab.entry("a.dmg").id, lab.entry("b.dmg").id);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    fs::remove_file(lab.home.join("Downloads/b.dmg")).unwrap();
    let preview = lab.storage.preview(&[a, b]).unwrap();
    assert!(preview.token.is_none());
    assert_eq!(preview.refused[0].refused, Some(Refused::Protected));
    assert_eq!(preview.refused[1].refused, Some(Refused::Gone));
}

#[test]
fn protected_paths_are_refused_even_if_the_list_says_otherwise() {
    let lab = Lab::new();
    let old = [Reason::Installer { days: 100 }];
    let outside = lab.folder.path().join("fora.dmg");
    fs::write(&outside, b"x").unwrap();
    let mut ids = vec![lab.forge("../fora.dmg", &old, print(&outside))];
    for place in [
        ".ssh/id_ed25519",
        "Documentos/chave.pem",
        "Documentos/cofre.kdbx",
        "Library/Preferences/a.plist",
        "AppData/Local/a.dat",
        "Aplicativo.app/Contents/a.dmg",
        "Fotos.photoslibrary/a.dmg",
        "SYNC/storage.sqlite3",
        "steamapps/common/Jogo/a.dmg",
        "projeto/src/a.dmg",
    ] {
        let path = lab.file(place, 1, 10);
        ids.push(lab.forge(place, &old, print(&path)));
    }
    lab.file("projeto/package.json", 1, 2);
    // Pastas comuns, com ou sem um motivo que serviria para outra pasta.
    lab.file("Documentos/importante/a.txt", 1, 10);
    lab.file("node_modules/a.js", 1, 10);
    let cache = [Reason::Cache { tool: "npm".into() }];
    let built = [Reason::Generated {
        tool: "npm".into(),
        idle_days: 400,
    }];
    for (place, reasons) in [
        ("Documentos/importante", &cache),
        ("Documentos/importante", &built),
        ("Documentos", &built),
        ("node_modules", &built), // Sem o package.json ao lado, não há prova.
        ("Downloads", &cache),
    ] {
        ids.push(lab.forge(place, reasons, sum(&lab.home.join(place))));
    }
    ids.push(lab.forge("", &cache, sum(&lab.home)));
    let game = lab.file("solto.bin", 1, 10);
    ids.push(lab.forge("solto.bin", &[Reason::Game], print(&game)));

    let preview = lab.storage.preview(&ids).unwrap();
    assert!(preview.token.is_none(), "{:?}", preview.items);
    assert_eq!(preview.refused.len(), ids.len());
    for verdict in &preview.refused {
        assert_eq!(verdict.refused, Some(Refused::Protected), "{verdict:?}");
    }
}

#[cfg(unix)]
#[test]
fn links_are_neither_followed_nor_cleaned() {
    use std::os::unix::fs::symlink;
    let lab = Lab::new();
    let outside = lab.folder.path().join("fora");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("a.dmg"), vec![1; MB]).unwrap();
    symlink(&outside, lab.home.join("Downloads/atalho")).unwrap();
    symlink(outside.join("a.dmg"), lab.home.join("Downloads/b.dmg")).unwrap();
    lab.analyze_after(100);
    assert!(lab.all().is_empty());
    let overview = lab.storage.overview().unwrap();
    assert_eq!(overview.analysis.unwrap().skipped[&Skip::Linked], 2);

    // Uma pasta do caminho virou um link depois da análise.
    let path = lab.file("Downloads/pasta/a.dmg", 1, MB);
    lab.analyze_after(100);
    let id = lab.entry("a.dmg").id;
    let folder = path.parent().unwrap();
    fs::rename(folder, lab.home.join("Downloads/outra")).unwrap();
    symlink(lab.home.join("Downloads/outra"), folder).unwrap();
    let preview = lab.storage.preview(&[id]).unwrap();
    assert_eq!(preview.refused[0].refused, Some(Refused::Protected));
}

#[test]
fn equal_files_are_found_by_content_and_one_always_stays() {
    let lab = Lab::new();
    lab.file("Documentos/aula.mov", 7, 3 * MB);
    let spare = lab.file("Downloads/aula (1).mov", 7, 3 * MB);
    lab.file("Videos/aula.mov", 7, 3 * MB);
    // Mesmo tamanho e mesmas pontas, com um byte diferente longe das amostras.
    let mut almost = vec![7; 3 * MB];
    almost[MB] = 8;
    fs::write(lab.home.join("Videos/quase.mov"), almost).unwrap();
    lab.analyze_after(1);
    let twins: Vec<_> = lab
        .all()
        .into_iter()
        .filter(|entry| entry.twin.is_some())
        .collect();
    assert_eq!(twins.len(), 3);
    assert!(twins.iter().all(|entry| entry.name != "quase.mov"));
    let candidates = lab.storage.items(Group::Candidate, 0).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "aula (1).mov");

    let ids: Vec<_> = twins.iter().map(|entry| entry.id).collect();
    let preview = lab.storage.preview(&ids).unwrap();
    assert!(preview.token.is_none());
    assert!(preview
        .refused
        .iter()
        .all(|verdict| verdict.refused == Some(Refused::LastCopy)));

    // Duas podem ir, porque a terceira fica.
    let verdicts = lab.clean(&ids[..2]);
    assert!(verdicts.iter().all(|verdict| verdict.refused.is_none()));
    assert_eq!(lab.shelved(), 2);
    // A que sobrou deixa de ser uma cópia.
    assert!(lab.all().iter().all(|entry| entry.twin.is_none()));
    drop(spare);
}

#[test]
fn a_copy_stays_when_the_other_one_changed_or_left() {
    for removed in [true, false] {
        let lab = Lab::new();
        let kept = lab.file("Documentos/a.mov", 7, 2 * MB);
        let spare = lab.file("Downloads/a.mov", 7, 2 * MB);
        lab.analyze_after(1);
        let id = lab.storage.items(Group::Candidate, 0).unwrap()[0].id;
        if removed {
            fs::remove_file(&kept).unwrap();
        } else {
            fs::write(&kept, vec![8; 2 * MB]).unwrap();
        }
        let verdicts = lab.clean(&[id]);
        assert_eq!(verdicts[0].refused, Some(Refused::LastCopy));
        assert!(spare.exists());
    }
}

#[test]
fn two_names_for_one_file_are_not_copies_and_count_once() {
    let lab = Lab::new();
    let path = lab.file("Documentos/a.mov", 7, 2 * MB);
    fs::hard_link(&path, lab.home.join("Downloads/a.mov")).unwrap();
    lab.analyze_after(1);
    assert!(lab.all().iter().all(|entry| entry.twin.is_none()));
    #[cfg(unix)]
    {
        let analysis = lab.storage.overview().unwrap().analysis.unwrap();
        assert!(analysis.sizes[&found::Category::Videos] < 3 * MB as u64);
    }
}

#[test]
fn dependencies_of_an_idle_project_can_go_but_never_the_project() {
    let lab = Lab::new();
    lab.file("codigo/site/package.json", 1, 6 * MB);
    lab.file("codigo/site/node_modules/a/index.js", 2, 60 * MB);
    lab.analyze_after(200);
    let built = lab.entry("node_modules");
    assert_eq!(built.group, Group::Candidate);
    let project = lab.entry("site");
    assert!(!project.cleanable);
    let refused = lab.storage.preview(&[project.id]).unwrap().refused;
    assert_eq!(refused[0].refused, Some(Refused::Protected));

    // Um arquivo novo dentro da pasta basta para ela ficar.
    let new = lab.file("codigo/site/node_modules/a/novo.js", 3, 5);
    let refused = lab.storage.preview(&[built.id]).unwrap().refused;
    assert_eq!(refused[0].refused, Some(Refused::Changed));
    fs::remove_file(new).unwrap();
    lab.analyze_after(200);
    let built = lab.entry("node_modules");
    assert_eq!(lab.clean(&[built.id])[0].refused, None);
    assert!(lab.home.join("codigo/site/package.json").exists());

    // Num projeto em uso, a mesma pasta vai para revisão.
    let lab = Lab::new();
    lab.file("site/package.json", 1, 10);
    lab.file("site/node_modules/a/index.js", 2, 60 * MB);
    lab.analyze_after(1);
    assert_eq!(lab.entry("node_modules").group, Group::Review);
}

#[test]
fn a_folder_inside_a_project_is_still_part_of_it() {
    let lab = Lab::with(|shelf| Box::new(Shelf(shelf, AtomicU32::new(0))));
    lab.file("codigo/site/package.json", 1, 10);
    lab.file("codigo/site/dados/a.bin", 7, 2 * MB);
    let path = lab.file("codigo/site/dados/b.bin", 7, 2 * MB);
    lab.storage
        .add(&lab.home.join("codigo/site/dados"))
        .unwrap();
    lab.analyze_after(200);
    assert!(lab.all().is_empty(), "{:?}", lab.all());
    let id = lab.forge("b.bin", &[Reason::Large], print(&path));
    let refused = lab.storage.preview(&[id]).unwrap().refused;
    assert_eq!(refused[0].refused, Some(Refused::Protected));
}

#[test]
fn secret_and_program_folders_are_not_opened() {
    let lab = Lab::new();
    lab.file(".ssh/grande.bin", 1, 2 * MB);
    lab.file("Fotos.photoslibrary/a.jpg", 1, 2 * MB);
    lab.file("Documentos/chave.pem", 1, 2 * MB);
    lab.file("Documentos/outra.pem", 1, 2 * MB);
    #[cfg(target_os = "macos")]
    lab.file("Library/Messages/chat.db", 1, 2 * MB);
    lab.analyze_after(400);
    assert!(lab.all().is_empty());
    let root = lab.storage.roots().unwrap()[0].id.clone();
    let map = serde_json::to_string(&lab.storage.map(&root).unwrap()).unwrap();
    for name in ["ssh", "photoslibrary", "Messages", "pem"] {
        assert!(!map.contains(name), "{name}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_known_cache_is_a_candidate_and_the_rest_of_library_stays_closed() {
    let lab = Lab::new();
    lab.file("Library/Caches/Homebrew/a.bin", 1, 25 * MB);
    lab.file("Library/Caches/outro.programa/a.bin", 2, 25 * MB);
    lab.file("Library/Caches/com.apple.algo/a.bin", 3, 25 * MB);
    lab.file("Library/Application Support/x/a.bin", 4, 25 * MB);
    lab.analyze_after(1);
    let all = lab.all();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].name, "Homebrew");
    let analysis = lab.storage.overview().unwrap().analysis.unwrap();
    assert!(analysis.sizes[&found::Category::Caches] >= 50 * MB as u64);
    assert!(analysis.sizes[&found::Category::Caches] < 60 * MB as u64);
    assert_eq!(lab.clean(&[all[0].id])[0].refused, None);
}

#[test]
fn cancelling_keeps_the_previous_result_and_pausing_waits() {
    let lab = Lab::new();
    lab.file("Downloads/a.dmg", 1, MB);
    lab.analyze_after(40);
    lab.file("Downloads/b.dmg", 2, MB);
    let roots = lab.storage.roots().unwrap();
    let work = Work::default();
    work.cancel();
    let home = lab.storage.home().unwrap();
    assert_eq!(
        lab.storage.analyze(&roots, home, now(), &work),
        Err(Cancelled)
    );
    assert_eq!(lab.all().len(), 1);

    let work = Work::default();
    work.pause(true);
    thread::scope(|scope| {
        let running = scope.spawn(|| lab.storage.analyze(&roots, home, now(), &work));
        thread::sleep(Duration::from_millis(80));
        assert!(!running.is_finished());
        work.pause(false);
        assert_eq!(running.join().unwrap(), Ok(()));
    });
}

#[test]
fn one_task_at_a_time() {
    let lab = Lab::new();
    lab.file("Downloads/a.dmg", 1, MB);
    lab.analyze_after(40);
    let id = lab.entry("a.dmg").id;
    let token = lab.storage.preview(&[id]).unwrap().token.unwrap();
    let (turn, _) = lab.storage.take_turn(Task::Analysis).unwrap();
    assert_eq!(lab.storage.start().unwrap_err(), Problem::Busy);
    assert_eq!(lab.storage.preview(&[id]).unwrap_err(), Problem::Busy);
    assert_eq!(
        lab.storage.clean(&token, &lab.audit).unwrap_err(),
        Problem::Busy
    );
    drop(turn);
    assert!(lab.storage.idle().is_ok());
    assert!(lab.home.join("Downloads/a.dmg").exists());
}

#[test]
fn nothing_is_deleted_when_the_trash_refuses_or_the_log_is_closed() {
    let bins: [fn(PathBuf) -> Box<dyn Bin>; 2] = [|_| Box::new(Refuses), |_| Box::new(Lies)];
    for bin in bins {
        let lab = Lab::with(bin);
        lab.storage.add(&lab.home).unwrap();
        let path = lab.file("Downloads/a.dmg", 1, MB);
        lab.analyze_after(40);
        let id = lab.entry("a.dmg").id;
        assert_eq!(lab.clean(&[id])[0].refused, Some(Refused::TrashRefused));
        assert!(path.exists());
        assert_eq!(lab.all().len(), 1);
    }
    let lab = Lab::new();
    let path = lab.file("Downloads/a.dmg", 1, MB);
    lab.analyze_after(40);
    let id = lab.entry("a.dmg").id;
    let token = lab.storage.preview(&[id]).unwrap().token.unwrap();
    assert_eq!(
        lab.storage.clean(&token, &Audit::open(None)).unwrap_err(),
        Problem::AuditUnavailable
    );
    assert!(path.exists());
}

#[test]
fn only_common_folders_can_be_authorized_and_a_parent_replaces_its_children() {
    let lab = Lab::with(|shelf| Box::new(Shelf(shelf, AtomicU32::new(0))));
    for name in [
        "Documentos/a",
        ".ssh",
        "Library/Caches",
        "Fotos.photoslibrary",
    ] {
        fs::create_dir_all(lab.home.join(name)).unwrap();
    }
    for name in [".ssh", "Library/Caches", "Fotos.photoslibrary"] {
        assert_eq!(
            lab.storage.add(&lab.home.join(name)),
            Err(Problem::Folder(Refusal::Protected))
        );
    }
    assert!(lab.storage.add(&lab.folder.path().join("shelf")).is_err());
    assert!(lab.storage.add(Path::new("/")).is_err());
    assert_eq!(lab.storage.start().unwrap_err(), Problem::NoFolders);

    lab.storage.add(&lab.home.join("Documentos/a")).unwrap();
    lab.storage.add(&lab.home.join("Downloads")).unwrap();
    lab.storage.add(&lab.home.join("Documentos")).unwrap();
    assert_eq!(lab.storage.roots().unwrap().len(), 2);
    assert_eq!(
        lab.storage.add(&lab.home.join("Documentos/a")),
        Err(Problem::Folder(Refusal::AlreadyIncluded))
    );
}

#[test]
fn removing_a_folder_forgets_it_and_blocks_a_pending_cleaning() {
    let lab = Lab::new();
    let path = lab.file("Downloads/a.dmg", 1, MB);
    lab.analyze_after(40);
    let id = lab.entry("a.dmg").id;
    let token = lab.storage.preview(&[id]).unwrap().token.unwrap();
    let root = lab.storage.roots().unwrap()[0].id.clone();
    lab.storage.remove(&root).unwrap();
    let verdicts = lab.storage.clean(&token, &lab.audit).unwrap();
    assert_eq!(verdicts[0].refused, Some(Refused::Gone));
    assert!(path.exists() && lab.all().is_empty());
    assert_eq!(lab.storage.map(&root), Err(Problem::NotFound));
    assert_eq!(lab.storage.remove(&root), Err(Problem::NotFound));
}

#[test]
fn a_folder_that_cannot_be_read_now_keeps_its_last_result() {
    let lab = Lab::with(|shelf| Box::new(Shelf(shelf, AtomicU32::new(0))));
    lab.file("Um/filme.mov", 7, 2 * MB);
    lab.file("Um/copia.mov", 7, 2 * MB);
    lab.file("Dois/filme.mov", 8, 2 * MB);
    lab.file("Dois/copia.mov", 8, 2 * MB);
    lab.storage.add(&lab.home.join("Um")).unwrap();
    lab.storage.add(&lab.home.join("Dois")).unwrap();
    lab.analyze_after(1);
    assert_eq!(lab.all().len(), 4);
    fs::rename(lab.home.join("Um"), lab.home.join("Fora")).unwrap();
    lab.analyze_after(2);
    let all = lab.all();
    assert_eq!(all.len(), 4);
    // Os números das cópias não se misturam entre uma análise e outra.
    let sets: std::collections::BTreeSet<_> = all.iter().map(|entry| entry.twin).collect();
    assert_eq!(sets.len(), 2);
    let gone = all.iter().find(|entry| entry.place == "Um").unwrap();
    let refused = lab.storage.preview(&[gone.id]).unwrap().refused;
    assert_eq!(refused[0].refused, Some(Refused::FolderUnavailable));
}

#[test]
fn totals_growth_and_the_map_agree() {
    let lab = Lab::new();
    lab.file("Videos/2024/a.mov", 1, 4 * MB);
    lab.file("Documentos/b.pdf", 2, 2 * MB);
    lab.analyze_after(1);
    lab.file("Documentos/c.pdf", 3, 2 * MB);
    lab.analyze_after(2);
    let overview = lab.storage.overview().unwrap();
    let growth = &overview.folders[0].growth;
    assert_eq!(growth.len(), 2);
    assert!(growth[1].bytes >= growth[0].bytes + 2 * MB as u64);
    let analysis = overview.analysis.unwrap();
    assert_eq!(analysis.files, 3);
    let map = lab.storage.map(&overview.folders[0].id).unwrap();
    assert_eq!(map[0].bytes, analysis.sizes.values().sum::<u64>());
    let year = map.iter().find(|spot| spot.name == "2024").unwrap();
    assert_eq!(map[year.parent.unwrap() as usize].name, "Videos");
    lab.storage.forget().unwrap();
    let overview = lab.storage.overview().unwrap();
    assert!(overview.analysis.is_none() && overview.folders[0].growth.is_empty());
}

#[test]
fn the_estimate_leaves_out_the_copy_that_stays() {
    let lab = Lab::new();
    for name in ["a", "b", "c"] {
        lab.file(&format!("Documentos/{name}.mov"), 7, 2 * MB);
    }
    lab.analyze_after(1);
    let groups = lab.storage.overview().unwrap().analysis.unwrap().groups;
    let review = groups[&Group::Review];
    assert_eq!(review.items, 3);
    assert!(review.frees <= 4 * MB as u64 + 65_536, "{review:?}");
    assert!(review.used >= 6 * MB as u64);
}

#[test]
fn another_computer_sees_totals_without_any_name() {
    let lab = Lab::new();
    lab.file("Segredo/plano-secreto.mov", 7, 2 * MB);
    lab.file("Downloads/plano-secreto.mov", 7, 2 * MB);
    lab.analyze_after(1);
    let report = lab.storage.report().unwrap();
    let sent = serde_json::to_string(&report).unwrap();
    for word in ["ecreto", "Segredo", "Downloads", "home", "/"] {
        assert!(!sent.contains(word), "{word}: {sent}");
    }
    assert_eq!(report.groups[&Group::Candidate].items, 1);
    let received: report::Report = serde_json::from_str(&sent).unwrap();
    assert_eq!(received, report);
    let time = now().as_millis() as i64 + 2 * 86_400_000;
    assert!(received.plausible(time));
    let mut wrong = received.clone();
    wrong.disks[0].free = wrong.disks[0].total + 1;
    assert!(!wrong.plausible(time));
    assert!(!received.plausible(1));
}

/// Usa a Lixeira de verdade, então só roda nas máquinas descartáveis do CI.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn the_system_trash_takes_a_file_and_a_folder() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let top = folder.path().canonicalize().unwrap();
    let file = top.join("sync-teste-da-lixeira.txt");
    let inner = top.join("sync-teste-da-lixeira");
    fs::write(&file, b"teste").unwrap();
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("a.txt"), b"teste").unwrap();
    for path in [&file, &inner] {
        trash::System.send(path).unwrap();
        assert!(!path.exists());
    }
    assert!(trash::System.send(&file).is_err());
}

/// Um cache e uma pasta de sobras que existem no sistema em que o teste roda.
#[cfg(target_os = "macos")]
const LITTERED: (&str, &str, u64) = ("Library/Caches/pip", "Library/Logs", 40);
#[cfg(not(target_os = "macos"))]
const LITTERED: (&str, &str, u64) = ("AppData/Local/pip/cache", "AppData/Local/Temp", 10);

/// O que a procura achou na pasta pessoal: nome, seguro e id.
fn swept(lab: &Lab) -> Vec<(String, bool, i64)> {
    let drives = lab.storage.drives().unwrap();
    let own = drives.into_iter().find(|drive| drive.id == "system");
    let items = own.unwrap().result.unwrap().items;
    let line = |item: sweep::SweptItem| (item.entry.name, item.safe, item.entry.id);
    items.into_iter().map(line).collect()
}

/// Um disco sem nenhuma pasta autorizada antes.
fn untouched() -> Lab {
    Lab::with(|shelf| Box::new(Shelf(shelf, AtomicU32::new(0))))
}

#[test]
fn a_disk_search_separates_what_is_safe_from_what_needs_a_look() {
    let (cache, litter, days) = LITTERED;
    let lab = untouched();
    lab.file(&format!("{cache}/pacote"), 1, 21 * MB);
    lab.file(&format!("{litter}/velho.log"), 2, 2 * MB);
    lab.file("Downloads/programa.dmg", 3, 3 * MB);
    // Grande, antigo ou parecido com sobra, mas da pessoa.
    lab.file("Documentos/temp/velho.log", 4, 2 * MB);
    lab.file("Documentos/filme.mov", 5, 2 * MB);
    lab.storage.sweep_home_after(days);

    let found = swept(&lab);
    let of = |safe| {
        let names = found.iter().filter(|item| item.1 == safe);
        let mut names: Vec<_> = names.map(|item| item.0.as_str()).collect();
        names.sort_unstable();
        names
    };
    let folder = cache.rsplit('/').next().unwrap();
    assert_eq!(of(true), [folder, "velho.log"]);
    let expected: &[&str] = if days >= 30 { &["programa.dmg"] } else { &[] };
    assert_eq!(of(false), expected);
    // Nada foi movido, e nada entrou na análise guardada.
    assert_eq!(lab.shelved(), 0);
    assert!(lab.all().is_empty());

    let ids: Vec<_> = found
        .iter()
        .filter(|item| item.1)
        .map(|item| item.2)
        .collect();
    let verdicts = lab.clean(&ids);
    assert!(verdicts.iter().all(|verdict| verdict.refused.is_none()));
    assert_eq!(lab.shelved(), 2);
    assert!(swept(&lab).iter().all(|item| !item.1));
    assert!(lab.home.join(litter).is_dir(), "a pasta de sobras fica");
    assert!(lab.home.join("Documentos/temp/velho.log").exists());
}

#[test]
fn recent_leftovers_and_whatever_changed_stay() {
    let (_, litter, days) = LITTERED;
    let lab = untouched();
    let path = lab.file(&format!("{litter}/sessao/dados.bin"), 1, 2 * MB);
    lab.file(&format!("{litter}/chave.pem"), 2, 2 * MB);
    lab.storage.sweep_home_after(2);
    assert!(swept(&lab).is_empty(), "ainda está em uso");

    lab.storage.sweep_home_after(days);
    let found = swept(&lab);
    assert_eq!(found.len(), 1, "a chave não aparece: {found:?}");
    let preview = lab.storage.preview(&[found[0].2]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    fs::write(path.with_file_name("novo.bin"), b"em uso").unwrap();
    let token = preview.token.unwrap();
    let verdicts = lab.storage.clean(&token, &lab.audit).unwrap();
    assert_eq!(verdicts[0].refused, Some(Refused::Changed));
    assert!(path.exists());
}

#[test]
fn a_leftover_is_only_recognized_in_its_exact_folder() {
    let (_, litter, _) = LITTERED;
    let lab = Lab::new();
    let old = [Reason::Temporary { days: 90 }, Reason::Log { days: 90 }];
    let mut ids = Vec::new();
    for place in [
        "Documentos/relatorio.log".to_owned(),
        format!("{litter}/pasta/dentro.log"),
        format!("{litter}/id_rsa"),
    ] {
        let path = lab.file(&place, 1, MB);
        ids.push(lab.forge(&place, &old, print(&path)));
    }
    ids.push(lab.forge(litter, &old, sum(&lab.home.join(litter))));
    let preview = lab.storage.preview(&ids).unwrap();
    assert!(preview.token.is_none());
    assert_eq!(preview.refused.len(), 4);
    let protected = |verdict: &Verdict| verdict.refused == Some(Refused::Protected);
    assert!(preview.refused.iter().all(protected));
}

#[test]
fn steam_shaders_are_offered_but_the_game_and_the_backups_are_not() {
    let lab = untouched();
    lab.file("Jogos/steamapps/shadercache/10/a.bin", 1, 21 * MB);
    lab.file("Jogos/steamapps/common/Jogo/dados.bin", 2, 21 * MB);
    lab.file("FileHistory/steamapps/shadercache/a.bin", 3, 21 * MB);
    lab.storage.sweep_home_after(40);
    let found = swept(&lab);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0.as_str(), found[0].1), ("shadercache", true));
    assert_eq!(lab.clean(&[found[0].2])[0].refused, None);
    assert!(lab.home.join("Jogos/steamapps/common/Jogo").exists());
}

#[test]
fn an_unknown_disk_is_refused_and_forgetting_clears_the_search() {
    let (cache, _, days) = LITTERED;
    let lab = untouched();
    let strange = ["pendrive".to_owned()];
    assert_eq!(lab.storage.sweep(&strange).unwrap_err(), Problem::NoDisk);
    lab.file(&format!("{cache}/pacote"), 1, 21 * MB);
    lab.storage.sweep_home_after(days);
    let id = swept(&lab)[0].2;
    let token = lab.storage.preview(&[id]).unwrap().token.unwrap();
    lab.storage.forget().unwrap();
    let verdicts = lab.storage.clean(&token, &lab.audit).unwrap();
    assert_eq!(verdicts[0].refused, Some(Refused::Gone));
    let drives = lab.storage.drives().unwrap();
    assert!(drives.iter().all(|drive| drive.result.is_none()));
    assert!(lab.home.join(cache).exists());
}

/// Uma imagem aberta, um pendrive ou uma cópia do sistema não são discos para limpar.
#[test]
fn only_the_system_disk_and_fixed_disks_are_listed() {
    let lab = untouched();
    let drives = lab.storage.drives().unwrap();
    assert_eq!(
        drives.iter().filter(|drive| drive.id == "system").count(),
        1
    );
    let ids: std::collections::HashSet<_> = drives.iter().map(|drive| &drive.id).collect();
    assert_eq!(ids.len(), drives.len());
    #[cfg(target_os = "macos")]
    assert!(drives.iter().all(|drive| {
        let name = serde_json::to_value(drive).unwrap()["label"].clone();
        name != "Recovery" && name != "Macintosh HD"
    }));
}
