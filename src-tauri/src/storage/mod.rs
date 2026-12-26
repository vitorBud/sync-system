//! Armazenamento: o que ocupa espaço nas pastas que a pessoa autorizou. A análise só lê, e só
//! começa quando ela pede. A limpeza manda para a Lixeira o que ela escolheu e confirmou, depois
//! de conferir de novo. Nem as automações nem o Assistente têm como limpar.

mod clean;
pub(crate) mod commands;
pub(crate) mod disk;
mod found;
pub(crate) mod place;
pub(crate) mod report;
mod scan;
mod store;
mod sweep;
#[cfg(test)]
mod tests;
mod trash;
mod twins;
mod work;

use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{App, Emitter, Manager};
use uuid::Uuid;

use crate::core::{actions::audit::Audit, diagnostics};
use clean::{Cleaning, Refused};
use disk::Space;
use found::{cleanable, group, Group, Item, Mark, Reason, Sizes, Skip, Spot};
use place::{Home, Refusal, Root};
use store::{Point, Tally};
use trash::Bin;
use work::{Cancelled, Progress, Work};

const PLAN_VALID: Duration = Duration::from_secs(120);
/// Itens numa mesma limpeza.
const CHOICE: usize = 500;
const SETS: usize = 500;
const OTHERS: usize = 2_000;

type Changed = Box<dyn Fn() + Send + Sync>;

struct Plan {
    token: String,
    made: Instant,
    ids: Vec<i64>,
}

struct Inner {
    /// `None` quando o banco não abriu.
    db: Option<Mutex<Connection>>,
    directory: PathBuf,
    home: Option<Home>,
    /// Uma análise ou uma limpeza por vez.
    work: Mutex<Option<(Task, Arc<Work>)>>,
    plan: Mutex<Option<Plan>>,
    /// O que a procura por disco achou. Só na memória, até o SYNC fechar.
    sweep: Mutex<sweep::Found>,
    bin: Box<dyn Bin>,
    changed: Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Task {
    Analysis,
    /// Procura sobras num disco inteiro.
    Sweep,
    Cleaning,
}

#[derive(Clone)]
pub(crate) struct Storage(Arc<Inner>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    Unavailable,
    Folder(Refusal),
    NoFolders,
    Busy,
    /// A prévia venceu ou já foi usada.
    PlanExpired,
    TooMany,
    /// Nenhum dos discos escolhidos está conectado.
    NoDisk,
    AuditUnavailable,
    NotFound,
}

impl Problem {
    /// O que houve e o que fazer.
    pub(crate) fn explain(self) -> &'static str {
        match self {
            Self::Unavailable => "O armazenamento não respondeu. Feche e abra o SYNC para tentar de novo.",
            Self::Folder(Refusal::Unavailable) => "Não foi possível abrir essa pasta. Confira se ela ainda existe e se o disco está conectado.",
            Self::Folder(Refusal::Protected) => "Essa pasta é do sistema, de um programa ou guarda segredos. Escolha uma pasta comum.",
            Self::Folder(Refusal::Linked) => "Essa pasta é um atalho para outro lugar. Escolha a pasta original.",
            Self::Folder(Refusal::NotFixed) => "A análise só funciona em discos fixos. Pendrives e pastas de rede ficam de fora.",
            Self::Folder(Refusal::OutsideHome) => "No disco do sistema, a análise só entra na sua pasta pessoal. Escolha uma pasta dentro dela.",
            Self::Folder(Refusal::AlreadyIncluded) => "Essa pasta já faz parte de outra que você autorizou.",
            Self::NoFolders => "Autorize uma pasta antes de analisar.",
            Self::Busy => "Já existe uma análise ou limpeza em andamento. Espere terminar ou cancele.",
            Self::PlanExpired => "A confirmação venceu. Nada foi movido. Abra a prévia de novo.",
            Self::NoDisk => "Nenhum disco escolhido está disponível agora. Confira se ele continua conectado.",
            Self::TooMany => "Escolha de 1 a 500 itens por vez.",
            Self::AuditUnavailable => "O registro de ações não está disponível, então nada foi movido. Feche e abra o SYNC para tentar de novo.",
            Self::NotFound => "Esse item não está mais lá. Faça uma nova análise.",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Folder {
    id: String,
    label: String,
    path: String,
    /// A pasta da pessoa inteira.
    whole: bool,
    other_disk: bool,
    problem: Option<Refusal>,
    analyzed_at_utc_ms: Option<i64>,
    growth: Vec<Point>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Analysis {
    /// A mais antiga entre as pastas.
    at_utc_ms: i64,
    files: u64,
    sizes: Sizes,
    skipped: BTreeMap<Skip, u32>,
    cloud_files: u64,
    cloud_bytes: u64,
    groups: BTreeMap<Group, Tally>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Running {
    task: Task,
    progress: Progress,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    folders: Vec<Folder>,
    disks: Vec<Space>,
    running: Option<Running>,
    analysis: Option<Analysis>,
}

/// Um item na tela.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    id: i64,
    name: String,
    /// Pasta em que está, a partir da autorizada.
    place: String,
    folder: bool,
    group: Group,
    reasons: Vec<Reason>,
    used: u64,
    frees: u64,
    modified_at_utc_ms: i64,
    twin: Option<i64>,
    cleanable: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    /// Vazio quando nada passou na conferência.
    token: Option<String>,
    items: Vec<Entry>,
    frees: u64,
    refused: Vec<Verdict>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Verdict {
    id: i64,
    name: String,
    /// Vazio quando foi para a Lixeira.
    refused: Option<Refused>,
    frees: u64,
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|held| held.into_inner())
}

fn label(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .trim_start_matches(r"\\?\")
        .to_owned()
}

/// A pasta pessoal costuma ter o nome da pessoa, então ele não aparece.
fn title(root: &Root, home: &Home) -> String {
    if root.path == home.path {
        crate::core::language::tr("Pasta pessoal").into()
    } else {
        label(&root.path)
    }
}

fn entry(item: Item, roots: &[Root], home: &Home) -> Entry {
    let relative = Path::new(&item.relative);
    let top = roots
        .iter()
        .find(|root| root.id == item.root)
        .map(|root| title(root, home))
        .unwrap_or_default();
    let place = relative
        .parent()
        .into_iter()
        .flat_map(Path::iter)
        .map(|part| part.to_string_lossy().into_owned());
    Entry {
        id: item.id,
        name: label(relative),
        place: std::iter::once(top)
            .chain(place)
            .collect::<Vec<_>>()
            .join(" › "),
        folder: matches!(item.mark, Mark::Folder(_)),
        group: group(&item.reasons),
        cleanable: cleanable(&item.reasons),
        reasons: item.reasons,
        used: item.used,
        frees: item.frees,
        modified_at_utc_ms: item.modified_at_utc_ms,
        twin: item.twin,
    }
}

/// Devolve o lugar quando a tarefa termina, seja como for.
struct Turn(Storage);
impl Drop for Turn {
    fn drop(&mut self) {
        *held(&self.0 .0.work) = None;
        (self.0 .0.changed)();
    }
}

impl Storage {
    fn open(directory: PathBuf, home: Option<Home>, bin: Box<dyn Bin>, changed: Changed) -> Self {
        Self(Arc::new(Inner {
            db: store::open(&directory).ok().map(Mutex::new),
            directory,
            home,
            work: Mutex::default(),
            plan: Mutex::default(),
            sweep: Mutex::default(),
            bin,
            changed,
        }))
    }

    fn db(&self) -> Result<MutexGuard<'_, Connection>, Problem> {
        self.0.db.as_ref().map(held).ok_or(Problem::Unavailable)
    }

    fn home(&self) -> Result<&Home, Problem> {
        self.0.home.as_ref().ok_or(Problem::Unavailable)
    }

    fn roots(&self) -> Result<Vec<Root>, Problem> {
        store::roots(&*self.db()?).map_err(|_| Problem::Unavailable)
    }

    /// Os lugares de onde um item pode vir: pastas autorizadas e discos procurados.
    fn grounds(&self) -> Result<Vec<Root>, Problem> {
        let mut roots = self.roots()?;
        roots.extend(held(&self.0.sweep).roots());
        Ok(roots)
    }

    /// Um item da análise ou da procura, com as outras cópias iguais a ele.
    fn item(&self, id: i64) -> Result<Option<(Item, Vec<Item>)>, Problem> {
        if id < 0 {
            return Ok(held(&self.0.sweep).item(id).map(|item| (item, Vec::new())));
        }
        let db = self.db()?;
        let read = || {
            let item = store::find(&db, id)?;
            let copies = match item.as_ref().and_then(|item| item.twin) {
                Some(twin) => store::copies(&db, twin)?,
                None => Vec::new(),
            };
            Ok::<_, rusqlite::Error>(item.map(|item| (item, copies)))
        };
        read().map_err(|_| Problem::Unavailable)
    }

    fn drop_item(&self, id: i64) {
        if id < 0 {
            held(&self.0.sweep).drop_item(id);
        } else if let Ok(mut db) = self.db() {
            let _ = store::drop_item(&mut db, id);
        }
    }

    fn take_turn(&self, task: Task) -> Result<(Turn, Arc<Work>), Problem> {
        let mut current = held(&self.0.work);
        if current.is_some() {
            return Err(Problem::Busy);
        }
        let work = Arc::new(Work::default());
        *current = Some((task, work.clone()));
        Ok((Turn(self.clone()), work))
    }

    fn idle(&self) -> Result<(), Problem> {
        match *held(&self.0.work) {
            Some(_) => Err(Problem::Busy),
            None => Ok(()),
        }
    }

    pub(crate) fn overview(&self) -> Result<Overview, Problem> {
        let home = self.home()?;
        let roots = self.roots()?;
        let db = self.db()?;
        let sql = |_| Problem::Unavailable;
        let (mut folders, mut analysis) = (Vec::new(), None::<Analysis>);
        // Um disco com mais de uma pasta aparece uma vez.
        let mut disks = vec![(None, disk::space(&home.path, true))];
        for root in &roots {
            let problem = root.check(&home.path).err();
            if problem.is_none() && disks.iter().all(|(volume, _)| *volume != root.volume) {
                disks.push((root.volume.clone(), disk::space(&root.path, false)));
            }
            let last = store::last(&db, &root.id).map_err(sql)?;
            folders.push(Folder {
                id: root.id.clone(),
                label: title(root, home),
                path: root
                    .path
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_owned(),
                whole: root.path == home.path,
                other_disk: root.volume.is_some(),
                problem,
                analyzed_at_utc_ms: last.as_ref().map(|last| last.at_utc_ms),
                growth: store::growth(&db, &root.id, 60).map_err(sql)?,
            });
            let Some(last) = last else { continue };
            let total = analysis.get_or_insert_with(|| Analysis {
                at_utc_ms: last.at_utc_ms,
                files: 0,
                sizes: Sizes::new(),
                skipped: BTreeMap::new(),
                cloud_files: 0,
                cloud_bytes: 0,
                groups: BTreeMap::new(),
            });
            total.at_utc_ms = total.at_utc_ms.min(last.at_utc_ms);
            total.files += last.summary.files;
            total.cloud_files += last.summary.cloud_files;
            total.cloud_bytes += last.summary.cloud_bytes;
            for (category, bytes) in last.summary.sizes {
                *total.sizes.entry(category).or_default() += bytes;
            }
            for (skip, count) in last.summary.skipped {
                *total.skipped.entry(skip).or_default() += count;
            }
        }
        if let Some(analysis) = &mut analysis {
            analysis.groups = store::tallies(&db).map_err(sql)?;
        }
        Ok(Overview {
            folders,
            disks: disks.into_iter().filter_map(|(_, space)| space).collect(),
            running: held(&self.0.work).as_ref().map(|(task, work)| Running {
                task: *task,
                progress: work.progress(),
            }),
            analysis,
        })
    }

    pub(crate) fn add(&self, path: &Path) -> Result<(), Problem> {
        let home = self.home()?;
        self.idle()?;
        let (path, volume) = place::select(path, &home.path).map_err(Problem::Folder)?;
        let root = Root {
            id: Uuid::new_v4().to_string(),
            path,
            volume,
        };
        let added = store::add(&mut *self.db()?, &root, now().as_millis() as i64)
            .map_err(|_| Problem::Unavailable)?;
        (self.0.changed)();
        if added {
            Ok(())
        } else {
            Err(Problem::Folder(Refusal::AlreadyIncluded))
        }
    }

    /// Retira a permissão e apaga o que se sabia da pasta. Os arquivos não são tocados.
    pub(crate) fn remove(&self, id: &str) -> Result<(), Problem> {
        // Uma análise em andamento pode estar lendo esta pasta.
        self.cancel();
        let removed = store::remove(&mut *self.db()?, id).map_err(|_| Problem::Unavailable)?;
        let _ = store::SOURCE.purge(&self.0.directory);
        (self.0.changed)();
        removed.then_some(()).ok_or(Problem::NotFound)
    }

    pub(crate) fn forget(&self) -> Result<(), Problem> {
        self.idle()?;
        store::forget(&mut *self.db()?).map_err(|_| Problem::Unavailable)?;
        *held(&self.0.sweep) = sweep::Found::default();
        let _ = store::SOURCE.purge(&self.0.directory);
        (self.0.changed)();
        Ok(())
    }

    pub(crate) fn start(&self) -> Result<(), Problem> {
        let home = self.home()?.clone();
        let roots = self.roots()?;
        if roots.is_empty() {
            return Err(Problem::NoFolders);
        }
        let (turn, work) = self.take_turn(Task::Analysis)?;
        let storage = self.clone();
        thread::Builder::new()
            .name("sync-storage".into())
            .spawn(move || {
                let _turn = turn;
                disk::stay_in_background();
                let _ = storage.analyze(&roots, &home, now(), &work);
            })
            .map_err(|_| Problem::Unavailable)?;
        (self.0.changed)();
        Ok(())
    }

    pub(crate) fn pause(&self, on: bool) {
        if let Some((_, work)) = &*held(&self.0.work) {
            work.pause(on);
        }
        (self.0.changed)();
    }

    pub(crate) fn cancel(&self) {
        if let Some((_, work)) = &*held(&self.0.work) {
            work.cancel();
        }
    }

    fn analyze(
        &self,
        roots: &[Root],
        home: &Home,
        started: Duration,
        work: &Work,
    ) -> Result<(), Cancelled> {
        let (mut results, mut items, mut same) = (Vec::new(), Vec::new(), Vec::new());
        for root in roots {
            if root.check(&home.path).is_err() {
                continue;
            }
            let Ok(found) = scan::run(root, home, started.as_nanos() as i64, work)? else {
                continue;
            };
            results.push((root.id.clone(), found.summary, found.map));
            items.extend(found.items);
            same.extend(found.same.into_iter().map(|file| (root, file)));
        }
        items.sort_by_key(|item| std::cmp::Reverse(item.used));
        items.truncate(OTHERS);
        let files: Vec<_> = same
            .iter()
            .map(|(root, file)| (root.path.join(&file.relative), file.print))
            .collect();
        let places: HashMap<_, _> = items
            .iter()
            .enumerate()
            .map(|(index, item)| ((item.root.clone(), item.relative.clone()), index))
            .collect();
        for (number, set) in twins::find(&files, work)?
            .into_iter()
            .take(SETS)
            .enumerate()
        {
            let outside = set.iter().any(|index| !same[*index].1.download);
            for index in &set {
                let (root, file) = &same[*index];
                let mut reasons = vec![Reason::Twin {
                    copies: set.len() as u32,
                    spare: file.download && outside,
                }];
                let place = (root.id.clone(), file.relative.clone());
                if let Some(index) = places.get(&place) {
                    items[*index].reasons.append(&mut reasons);
                    items[*index].twin = Some(number as i64);
                    continue;
                }
                if file.synced {
                    reasons.push(Reason::Synced);
                }
                items.push(Item {
                    id: 0,
                    root: place.0,
                    relative: place.1,
                    reasons,
                    used: file.used,
                    frees: file.used,
                    modified_at_utc_ms: file.print.modified / 1_000_000,
                    mark: Mark::File(file.print),
                    twin: Some(number as i64),
                });
            }
        }
        let paths: HashMap<_, _> = roots
            .iter()
            .map(|root| (root.id.as_str(), root.path.as_path()))
            .collect();
        for item in &mut items {
            work.step()?;
            if let Some(root) = paths.get(item.root.as_str()) {
                scan::settle(root, item);
            }
        }
        work.step()?;
        if let Ok(mut db) = self.db() {
            let _ = store::save(&mut db, &results, items, started.as_millis() as i64);
        }
        Ok(())
    }

    pub(crate) fn items(&self, group: Group, offset: u32) -> Result<Vec<Entry>, Problem> {
        let home = self.home()?;
        let roots = self.roots()?;
        let items = store::page(&*self.db()?, group, offset).map_err(|_| Problem::Unavailable)?;
        Ok(items
            .into_iter()
            .map(|item| entry(item, &roots, home))
            .collect())
    }

    pub(crate) fn map(&self, folder: &str) -> Result<Vec<Spot>, Problem> {
        store::map(&*self.db()?, folder)
            .map_err(|_| Problem::Unavailable)?
            .ok_or(Problem::NotFound)
    }

    /// Onde o item está, para mostrar no gerenciador de arquivos.
    pub(crate) fn locate(&self, id: i64) -> Result<PathBuf, Problem> {
        let home = self.home()?;
        let roots = self.grounds()?;
        let (item, _) = self.item(id)?.ok_or(Problem::NotFound)?;
        let root = roots
            .iter()
            .find(|root| root.id == item.root && root.check(&home.path).is_ok())
            .ok_or(Problem::NotFound)?;
        let relative = Path::new(&item.relative);
        match crate::memory::collectors::filesystem::inspect(&root.path, relative) {
            Ok(Some(_)) => Ok(root.path.join(relative)),
            _ => Err(Problem::NotFound),
        }
    }

    /// Confere os itens escolhidos e guarda exatamente estes para a confirmação.
    pub(crate) fn preview(&self, ids: &[i64]) -> Result<Preview, Problem> {
        let home = self.home()?;
        if ids.is_empty() || ids.len() > CHOICE {
            return Err(Problem::TooMany);
        }
        self.idle()?;
        let roots = self.grounds()?;
        let (mut items, mut refused) = (Vec::new(), Vec::new());
        let mut seen = std::collections::HashSet::new();
        for id in ids.iter().filter(|id| seen.insert(**id)) {
            let Some((item, copies)) = self.item(*id)? else {
                refused.push(Verdict {
                    id: *id,
                    name: String::new(),
                    refused: Some(Refused::Gone),
                    frees: 0,
                });
                continue;
            };
            let problem = if !copies.is_empty() && copies.iter().all(|copy| ids.contains(&copy.id))
            {
                Some(Refused::LastCopy)
            } else {
                clean::verify(&item, &roots, home, &mut |_| Ok(())).err()
            };
            match problem {
                None => items.push(entry(item, &roots, home)),
                refused_by => refused.push(Verdict {
                    id: item.id,
                    name: label(Path::new(&item.relative)),
                    refused: refused_by,
                    frees: 0,
                }),
            }
        }
        let token = (!items.is_empty()).then(|| Uuid::new_v4().to_string());
        *held(&self.0.plan) = token.clone().map(|token| Plan {
            token,
            made: Instant::now(),
            ids: items.iter().map(|item| item.id).collect(),
        });
        Ok(Preview {
            token,
            frees: items.iter().map(|item| item.frees).sum(),
            items,
            refused,
        })
    }

    /// Limpa o que a prévia mostrou. A confirmação vale uma vez.
    pub(crate) fn clean(&self, token: &str, audit: &Audit) -> Result<Vec<Verdict>, Problem> {
        let home = self.home()?;
        let plan = held(&self.0.plan)
            .take()
            .filter(|plan| plan.token == token && plan.made.elapsed() < PLAN_VALID)
            .ok_or(Problem::PlanExpired)?;
        let roots = self.grounds()?;
        let (_turn, work) = self.take_turn(Task::Cleaning)?;
        let record = audit
            .begin("clean_storage", "interface", now().as_millis() as i64)
            .map_err(|_| Problem::AuditUnavailable)?;
        (self.0.changed)();
        let mut cleaning = Cleaning {
            roots: &roots,
            home,
            bin: self.0.bin.as_ref(),
            chosen: &plan.ids,
            known: HashMap::new(),
        };
        let mut verdicts = Vec::new();
        for id in &plan.ids {
            // O banco fica livre enquanto os arquivos são conferidos.
            let Ok(Some((item, copies))) = self.item(*id) else {
                verdicts.push(Verdict {
                    id: *id,
                    name: String::new(),
                    refused: Some(Refused::Gone),
                    frees: 0,
                });
                continue;
            };
            let result = cleaning.one(&item, &copies, &mut |_| work.step());
            if result.is_ok() {
                self.drop_item(item.id);
            }
            verdicts.push(Verdict {
                id: item.id,
                name: label(Path::new(&item.relative)),
                frees: if result.is_ok() { item.frees } else { 0 },
                refused: result.err(),
            });
        }
        self.weigh_trash();
        let moved = verdicts.iter().any(|verdict| verdict.refused.is_none());
        let stopped = verdicts
            .iter()
            .any(|verdict| verdict.refused == Some(Refused::Stopped));
        let _ = audit.finish(
            record,
            match (moved, stopped) {
                (true, _) => "completed",
                (_, true) => "cancelled",
                _ => "refused",
            },
        );
        Ok(verdicts)
    }
}

pub(crate) fn setup(app: &App) -> io::Result<()> {
    let handle = app.handle().clone();
    let paths = app.path();
    let data = paths.app_local_data_dir().map_err(io::Error::other)?;
    let home = paths
        .home_dir()
        .ok()
        .and_then(|path| path.canonicalize().ok())
        .map(|path| Home {
            path,
            downloads: paths
                .download_dir()
                .ok()
                .and_then(|path| path.canonicalize().ok()),
            own: data.canonicalize().ok(),
        });
    app.manage(Storage::open(
        data.join("storage"),
        home,
        Box::new(trash::System),
        Box::new(move || {
            let _ = handle.emit_to("main", "storage:changed", ());
        }),
    ));
    Ok(())
}

/// O relatório que o Connect entrega a quem a pessoa permitiu.
pub(crate) fn source(
    app: &tauri::AppHandle,
) -> Arc<dyn Fn() -> Option<report::Report> + Send + Sync> {
    let storage = app.state::<Storage>().inner().clone();
    Arc::new(move || storage.report().ok())
}

pub(crate) fn measure(app: &tauri::AppHandle) -> Option<diagnostics::Database> {
    let storage = app.state::<Storage>();
    let db = storage.db().ok()?;
    diagnostics::measure(
        &db,
        store::SOURCE.name,
        store::SOURCE.bytes(&storage.0.directory),
        &[
            ("folders", "SELECT count(*) FROM folders"),
            ("items", "SELECT count(*) FROM items"),
        ],
    )
    .ok()
}
