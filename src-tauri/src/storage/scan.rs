//! A leitura de uma pasta autorizada. Só nomes, tamanhos e datas. Links, outros discos e o que
//! existe só na nuvem ficam de fora, e pastas de segredos nem são abertas.

use std::{
    collections::HashSet,
    fs::{self, DirEntry, Metadata},
    io,
    path::{Path, PathBuf},
};

use super::{
    disk::{self, Facts, Print},
    found::{cleanable, group, Bulk, Category, Group, Item, Mark, Reason, Skip, Spot, Summary},
    place::{self, Home, Known, Litter, Package, Root},
    work::{Cancelled, Work},
};
use crate::memory::collectors::filesystem::{disk_matches, is_link, path_key, system_folder};

const DEEPEST: usize = 96;
/// Níveis do mapa. O que está abaixo soma na pasta de cima.
const MAP_LEVELS: usize = 6;
const MAP_SPOTS: usize = 1_200;
const MB: u64 = 1 << 20;
const LARGE: u64 = 200 * MB;
const CACHE: u64 = 20 * MB;
/// Abaixo disto, uma sobra só encheria a lista.
const LEFTOVER: u64 = MB;
const GENERATED: u64 = 50 * MB;
const APPLICATION: u64 = 1024 * MB;
const OLD_DOWNLOAD: u64 = 5 * MB;
/// Abaixo disto, comparar conteúdo custa mais do que o espaço que devolveria.
pub(super) const TWIN: u64 = MB;
const OLD_DAYS: u32 = 90;
const LEFT_DAYS: u32 = 30;
const IDLE_PROJECT: u32 = 180;
const DAY_NS: i64 = 86_400_000_000_000;

/// Um arquivo que pode ter outro igual.
pub(super) struct Same {
    pub(super) relative: String,
    pub(super) print: Print,
    pub(super) used: u64,
    pub(super) download: bool,
    pub(super) synced: bool,
}

pub(super) struct Outcome {
    pub(super) summary: Summary,
    pub(super) items: Vec<Item>,
    pub(super) same: Vec<Same>,
    pub(super) map: Vec<Spot>,
}

struct Project {
    path: PathBuf,
    used: u64,
    newest: i64,
    /// Itens gerados que esperam a data do projeto.
    generated: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Zone {
    downloads: bool,
    synced: bool,
    project: Option<usize>,
    /// Pasta fechada em que só interessam os caminhos conhecidos.
    passage: bool,
}

struct Scan<'a> {
    root: &'a Root,
    top: Metadata,
    home: &'a Home,
    known: Known,
    work: &'a Work,
    now: i64,
    seen: HashSet<(u64, u64)>,
    projects: Vec<Project>,
    out: Outcome,
}

type Listed = Vec<(String, PathBuf, Metadata)>;

/// Nome, caminho e metadados do que há numa pasta. Uma entrada ilegível não esconde as outras, mas
/// a lista volta marcada como incompleta.
fn list(path: &Path) -> io::Result<(Listed, bool)> {
    let read = |entry: io::Result<DirEntry>| {
        let entry = entry.ok()?;
        let name = entry.file_name().to_str()?.to_owned();
        Some((name, entry.path(), entry.metadata().ok()?))
    };
    let (mut entries, mut complete) = (Vec::new(), true);
    for entry in fs::read_dir(path)? {
        match read(entry) {
            Some(entry) => entries.push(entry),
            None => complete = false,
        }
    }
    Ok((entries, complete))
}

fn days(now: i64, then: i64) -> u32 {
    ((now - then) / DAY_NS).clamp(0, 36_500) as u32
}

/// Serviços que mantêm a pasta igual em outros aparelhos.
fn synced_folder(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("onedrive")
        || name.starts_with("dropbox")
        || matches!(
            name.as_str(),
            "google drive" | "meu drive" | "my drive" | "icloud drive" | "iclouddrive" | "mega"
        )
}

fn installer(name: &str) -> bool {
    let name = name.to_lowercase();
    [".dmg", ".pkg", ".mpkg", ".msi", ".msix"]
        .iter()
        .any(|end| name.ends_with(end))
        // Um `.exe` solto também pode ser um programa que a pessoa usa.
        || name.ends_with(".exe") && (name.contains("setup") || name.contains("install"))
}

fn partial(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        ".crdownload",
        ".part",
        ".partial",
        ".download",
        ".opdownload",
    ]
    .iter()
    .any(|end| name.ends_with(end))
}

/// Soma uma pasta inteira. É a mesma conta da análise e da conferência antes da limpeza.
pub(super) fn bulk(
    path: &Path,
    step: &mut dyn FnMut(u64) -> Result<(), Cancelled>,
    used: &mut dyn FnMut(&Facts),
) -> Result<Bulk, Cancelled> {
    fn add(
        path: &Path,
        top: &Metadata,
        depth: usize,
        sum: &mut Bulk,
        step: &mut dyn FnMut(u64) -> Result<(), Cancelled>,
        used: &mut dyn FnMut(&Facts),
    ) -> Result<(), Cancelled> {
        let Ok((entries, complete)) = list(path) else {
            sum.odd = true;
            return Ok(());
        };
        sum.odd |= !complete;
        for (_, path, metadata) in entries {
            if is_link(&metadata) {
                sum.files += 1;
                continue;
            }
            // A listagem do Windows pode trazer data e tamanho atrasados. Aqui a comparação
            // decide uma limpeza, então cada item é consultado diretamente.
            #[cfg(windows)]
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) if !is_link(&metadata) => metadata,
                _ => {
                    sum.odd = true;
                    continue;
                }
            };
            let facts = disk::facts(&path, &metadata);
            if facts.cloud || !disk_matches(top, &metadata) || depth > DEEPEST {
                sum.odd = true;
                continue;
            }
            sum.newest = sum.newest.max(facts.print.modified);
            if metadata.is_dir() {
                step(0)?;
                add(&path, top, depth + 1, sum, step, used)?;
            } else if metadata.is_file() {
                sum.files += 1;
                sum.size += facts.print.size;
                step(facts.used)?;
                used(&facts);
            }
        }
        Ok(())
    }
    let mut sum = Bulk::default();
    match fs::symlink_metadata(path) {
        Ok(top) if top.is_dir() && !is_link(&top) => add(path, &top, 0, &mut sum, step, used)?,
        _ => sum.odd = true,
    }
    Ok(sum)
}

pub(super) fn run(
    root: &Root,
    home: &Home,
    now_ns: i64,
    work: &Work,
) -> Result<io::Result<Outcome>, Cancelled> {
    let person = match home.path.canonicalize() {
        Ok(path) => path,
        Err(problem) => return Ok(Err(problem)),
    };
    let top = match fs::symlink_metadata(&root.path).and_then(|top| {
        fs::read_dir(&root.path)?;
        Ok(top)
    }) {
        Ok(top) => top,
        Err(problem) => return Ok(Err(problem)),
    };
    let mut scan = Scan {
        root,
        top,
        home,
        known: Known::new(&person),
        work,
        now: now_ns,
        seen: HashSet::new(),
        projects: Vec::new(),
        out: Outcome {
            summary: Summary::default(),
            items: Vec::new(),
            same: Vec::new(),
            map: vec![Spot {
                parent: None,
                name: String::new(),
                bytes: 0,
            }],
        },
    };
    let within = place::within_project(root, &person, home);
    if within {
        scan.projects.push(Project {
            path: root.path.clone(),
            used: 0,
            newest: 0,
            generated: Vec::new(),
        });
    }
    let zone = Zone {
        downloads: false,
        synced: root
            .path
            .iter()
            .any(|part| synced_folder(&part.to_string_lossy())),
        project: within.then_some(0),
        passage: false,
    };
    scan.folder(&root.path, zone, 0, 0)?;
    scan.finish();
    Ok(Ok(scan.out))
}

impl Scan<'_> {
    fn skip(&mut self, why: Skip) {
        *self.out.summary.skipped.entry(why).or_default() += 1;
    }

    fn relative(&self, path: &Path) -> Option<String> {
        Some(
            path.strip_prefix(&self.root.path)
                .ok()?
                .to_str()?
                .to_owned(),
        )
    }

    fn weigh(&mut self, category: Category, spot: u32, facts: &Facts) -> u64 {
        // Vários nomes para o mesmo arquivo ocupam o espaço uma vez.
        if facts.links > 1 && !self.seen.insert((facts.print.device, facts.print.inode)) {
            return 0;
        }
        self.out.summary.files += 1;
        *self.out.summary.sizes.entry(category).or_default() += facts.used;
        self.out.map[spot as usize].bytes += facts.used;
        facts.used
    }

    fn spot(&mut self, parent: u32, depth: usize, name: &str) -> u32 {
        if depth >= MAP_LEVELS {
            return parent;
        }
        self.out.map.push(Spot {
            parent: Some(parent),
            name: name.to_owned(),
            bytes: 0,
        });
        (self.out.map.len() - 1) as u32
    }

    fn whole(
        &mut self,
        path: &Path,
        category: Category,
        spot: u32,
    ) -> Result<(Bulk, u64), Cancelled> {
        let (work, mut used) = (self.work, 0);
        let sum = bulk(
            path,
            &mut |bytes| {
                if bytes > 0 {
                    work.read(bytes);
                }
                work.step()
            },
            &mut |facts| used += self.weigh(category, spot, facts),
        )?;
        Ok((sum, used))
    }

    fn keep(&mut self, path: &Path, reasons: Vec<Reason>, used: u64, modified: i64, mark: Mark) {
        let Some(relative) = self.relative(path) else {
            return;
        };
        self.out.items.push(Item {
            id: 0,
            root: self.root.id.clone(),
            relative,
            reasons,
            used,
            frees: used,
            modified_at_utc_ms: modified / 1_000_000,
            mark,
            twin: None,
        });
    }

    fn folder(
        &mut self,
        path: &Path,
        mut zone: Zone,
        spot: u32,
        depth: usize,
    ) -> Result<(), Cancelled> {
        self.work.step()?;
        let Ok((entries, complete)) = list(path) else {
            self.skip(Skip::Permission);
            return Ok(());
        };
        if !complete {
            self.skip(Skip::Permission);
        }
        let downloads = self
            .home
            .downloads
            .as_deref()
            .is_some_and(|folder| path_key(folder) == path_key(path));
        zone.downloads |= downloads;
        let person = path_key(path) == path_key(&self.home.path);
        if zone.project.is_none()
            && !(zone.passage || downloads || person)
            && entries.iter().any(|(name, _, _)| place::manifest(name))
        {
            self.projects.push(Project {
                path: path.to_owned(),
                used: 0,
                newest: 0,
                generated: Vec::new(),
            });
            zone.project = Some(self.projects.len() - 1);
        }
        for (name, path, metadata) in entries {
            self.work.step()?;
            if is_link(&metadata) {
                self.skip(Skip::Linked);
            } else if !disk_matches(&self.top, &metadata) {
                self.skip(Skip::OtherDisk);
            } else if metadata.is_dir() {
                self.child(&name, &path, &metadata, zone, spot, depth)?;
            } else if metadata.is_file() {
                self.file(&name, &path, &metadata, zone, spot);
            }
        }
        Ok(())
    }

    fn child(
        &mut self,
        name: &str,
        path: &Path,
        metadata: &Metadata,
        mut zone: Zone,
        spot: u32,
        depth: usize,
    ) -> Result<(), Cancelled> {
        if disk::facts(path, metadata).cloud {
            self.skip(Skip::Cloud);
            return Ok(());
        }
        if depth >= DEEPEST {
            self.skip(Skip::Depth);
            return Ok(());
        }
        let spot = |scan: &mut Self| scan.spot(spot, depth, name);
        if let Some(kind) = self.known.litter(path) {
            let spot = spot(self);
            return self.litter(path, kind, spot);
        }
        if let Some(tool) = self.known.cache(path).or_else(|| place::shaders(path)) {
            let spot = spot(self);
            let (sum, used) = self.whole(path, Category::Caches, spot)?;
            if used >= CACHE && !sum.odd {
                let reasons = vec![Reason::Cache { tool: tool.into() }];
                self.keep(path, reasons, used, sum.newest, Mark::Folder(sum));
            }
            return Ok(());
        }
        if self.known.passage(path) {
            let spot = spot(self);
            zone.passage = true;
            return self.folder(path, zone, spot, depth + 1);
        }
        let lower = name.to_lowercase();
        if place::game(path) {
            let spot = spot(self);
            let (sum, used) = self.whole(path, Category::Games, spot)?;
            if used >= LARGE {
                self.keep(
                    path,
                    vec![Reason::Game],
                    used,
                    sum.newest,
                    Mark::Folder(sum),
                );
            }
            return Ok(());
        }
        // Dados de outros programas: abrir poderia fazer o sistema pedir permissão a cada um.
        if place::secret(name)
            || place::backup(name)
            || self.in_library(path, &["Caches", "Developer"])
            || lower == ".trash"
            || zone.passage && lower.starts_with("com.apple.")
            || place::package(name) == Some(Package::Library)
            || depth == 0 && self.top_of_disk() && system_folder(Path::new(name))
        {
            self.skip(Skip::Protected);
            return Ok(());
        }
        if let Some(kind) = place::package(name) {
            let category = match kind {
                Package::Application => Category::Applications,
                _ => Category::Other,
            };
            let spot = spot(self);
            let (sum, used) = self.whole(path, category, spot)?;
            if kind == Package::Application && used >= APPLICATION {
                self.keep(
                    path,
                    vec![Reason::Application],
                    used,
                    sum.newest,
                    Mark::Folder(sum),
                );
            }
            return Ok(());
        }
        if let (Some(tool), Some(project)) = (place::generated(path), zone.project) {
            let spot = spot(self);
            let (sum, used) = self.whole(path, Category::Projects, spot)?;
            if used >= GENERATED && !sum.odd {
                let reasons = vec![Reason::Generated {
                    tool: tool.into(),
                    idle_days: 0,
                }];
                self.projects[project].generated.push(self.out.items.len());
                self.keep(path, reasons, used, sum.newest, Mark::Folder(sum));
            }
            return Ok(());
        }
        if name.starts_with('.') || zone.passage || lower == "appdata" {
            let category = match zone {
                Zone {
                    project: Some(_), ..
                } => Category::Projects,
                Zone { passage: true, .. } if self.in_caches(path) => Category::Caches,
                _ => Category::Other,
            };
            let spot = spot(self);
            let (_, used) = self.whole(path, category, spot)?;
            if let Some(project) = zone.project {
                self.projects[project].used += used;
            }
            return Ok(());
        }
        zone.synced |= synced_folder(name);
        let spot = spot(self);
        self.folder(path, zone, spot, depth + 1)
    }

    /// Cada coisa solta numa pasta de sobras é um item, se ninguém mexe nela há tempo suficiente.
    fn litter(&mut self, path: &Path, kind: Litter, spot: u32) -> Result<(), Cancelled> {
        let Ok((entries, _)) = list(path) else {
            self.skip(Skip::Permission);
            return Ok(());
        };
        let category = match kind {
            Litter::Temporary => Category::Caches,
            Litter::Log => Category::Other,
        };
        for (name, path, metadata) in entries {
            self.work.step()?;
            let facts = disk::facts(&path, &metadata);
            if is_link(&metadata) || facts.cloud || !disk_matches(&self.top, &metadata) {
                continue;
            }
            // Um arquivo extraído hoje pode trazer uma data antiga. A criação dele não.
            let own = facts.print.modified.max(facts.print.created);
            let (used, newest, mark) = if metadata.is_dir() {
                let (sum, used) = self.whole(&path, category, spot)?;
                if sum.odd {
                    continue;
                }
                (used, sum.newest.max(own), Mark::Folder(sum))
            } else {
                let used = self.weigh(category, spot, &facts);
                self.work.read(used);
                (used, own, Mark::File(facts.print))
            };
            let age = days(self.now, newest);
            if used >= LEFTOVER && age >= kind.rest() && !facts.locked && !place::secret(&name) {
                self.keep(&path, vec![kind.reason(age)], used, newest, mark);
            }
        }
        Ok(())
    }

    fn in_caches(&self, path: &Path) -> bool {
        path.starts_with(self.home.path.join("Library").join("Caches"))
    }

    /// Dentro da pasta Library do macOS, fora destas exceções.
    fn in_library(&self, path: &Path, except: &[&str]) -> bool {
        path.strip_prefix(self.home.path.join("Library"))
            .is_ok_and(|inside| {
                inside
                    .iter()
                    .next()
                    .is_none_or(|part| !except.iter().any(|name| part == *name))
            })
    }

    /// A pasta autorizada é a raiz de outro disco.
    fn top_of_disk(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.root.path.parent() == Some(Path::new("/Volumes"));
        #[cfg(not(target_os = "macos"))]
        return self.root.path.parent().is_none();
    }

    fn file(&mut self, name: &str, path: &Path, metadata: &Metadata, zone: Zone, spot: u32) {
        let facts = disk::facts(path, metadata);
        if facts.cloud {
            self.out.summary.cloud_files += 1;
            self.out.summary.cloud_bytes += facts.print.size;
            return;
        }
        let category = match zone.project {
            Some(_) => Category::Projects,
            None => Category::of(name),
        };
        let used = self.weigh(category, spot, &facts);
        self.work.read(used);
        if let Some(project) = zone.project {
            let project = &mut self.projects[project];
            project.used += used;
            project.newest = project.newest.max(facts.print.modified);
        }
        if zone.passage || name.starts_with('.') || place::secret(name) || facts.locked {
            return;
        }
        // O servidor pode dar ao download a data original. A criação diz quando ele chegou.
        let age = days(self.now, facts.print.modified.max(facts.print.created));
        let mut reasons = Vec::new();
        if zone.project.is_some() {
            if used >= LARGE {
                reasons.extend([Reason::Large, Reason::InProject]);
            }
        } else {
            if zone.downloads {
                if partial(name) {
                    if age >= LEFT_DAYS {
                        reasons.push(Reason::Partial { days: age });
                    }
                } else if installer(name) {
                    if age >= LEFT_DAYS {
                        reasons.push(Reason::Installer { days: age });
                    }
                } else if age >= OLD_DAYS && used >= OLD_DOWNLOAD {
                    reasons.push(Reason::OldDownload { days: age });
                }
            }
            if used >= LARGE {
                reasons.push(Reason::Large);
            }
            // Outro nome do mesmo arquivo não é uma cópia.
            if facts.print.size >= TWIN && used > 0 && facts.links == 1 {
                if let Some(relative) = self.relative(path) {
                    self.out.same.push(Same {
                        relative,
                        print: facts.print,
                        used,
                        download: zone.downloads,
                        synced: zone.synced,
                    });
                }
            }
        }
        if reasons.is_empty() {
            return;
        }
        if zone.synced {
            reasons.push(Reason::Synced);
        }
        let mark = Mark::File(facts.print);
        self.keep(path, reasons, used, facts.print.modified, mark);
    }

    fn finish(&mut self) {
        for project in std::mem::take(&mut self.projects) {
            // Sem nenhum arquivo próprio, não dá para dizer há quanto tempo está parado.
            let idle = if project.newest == 0 {
                0
            } else {
                days(self.now, project.newest)
            };
            for index in &project.generated {
                if let Some(Reason::Generated { idle_days, .. }) =
                    self.out.items[*index].reasons.first_mut()
                {
                    *idle_days = idle;
                }
            }
            if idle >= IDLE_PROJECT && project.used >= OLD_DOWNLOAD {
                let reasons = vec![Reason::IdleProject { days: idle }];
                let mark = Mark::Folder(Bulk::default());
                self.keep(&project.path, reasons, project.used, project.newest, mark);
            }
        }
        // Uma pasta autorizada que é o próprio projeto não tem um caminho relativo a mostrar.
        self.out.items.retain(|item| !item.relative.is_empty());
        self.out.map = prune(std::mem::take(&mut self.out.map));
    }
}

/// Mantém no mapa o que é grande o bastante para ser visto. Cada pasta já inclui as de dentro.
fn prune(mut map: Vec<Spot>) -> Vec<Spot> {
    // Uma pasta sempre vem depois da que a contém.
    for index in (1..map.len()).rev() {
        if let Some(parent) = map[index].parent {
            map[parent as usize].bytes += map[index].bytes;
        }
    }
    let floor = (map[0].bytes / 500).max(1);
    let mut sizes: Vec<_> = map.iter().skip(1).map(|spot| spot.bytes).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let floor = floor.max(sizes.get(MAP_SPOTS).map_or(0, |size| size + 1));
    let mut moved = vec![None; map.len()];
    let mut kept = Vec::new();
    for (index, spot) in map.into_iter().enumerate() {
        let parent = spot.parent.and_then(|parent| moved[parent as usize]);
        if index == 0 || spot.bytes >= floor && parent.is_some() {
            moved[index] = Some(kept.len() as u32);
            kept.push(Spot { parent, ..spot });
        }
    }
    kept
}

/// Termina cada item: o que ele libera de verdade e se uma nuvem o acompanha.
pub(super) fn settle(root: &Path, item: &mut Item) {
    let path = root.join(&item.relative);
    if let Mark::File(_) = item.mark {
        if let Ok(metadata) = fs::symlink_metadata(&path) {
            item.frees = disk::frees(&path, &disk::facts(&path, &metadata)).min(item.used);
        }
        if item.used > 0 && item.frees < item.used / 2 {
            item.reasons.push(Reason::SharedBlocks);
        }
        if !item.reasons.contains(&Reason::Synced) && disk::synced(&path) {
            item.reasons.push(Reason::Synced);
        }
    }
    if !cleanable(&item.reasons) || group(&item.reasons) == Group::Keep {
        item.frees = 0;
    }
}
