use std::{
    fs::{self, Metadata},
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{filesystem, Git};

/// Cerca de 250 mil arquivos rastreados.
const LIST_LIMIT: u64 = 64 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(6);
const INTENT_TO_ADD: u32 = 1 << 29;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Worktree {
    pub(in crate::memory) staged: u32,
    pub(in crate::memory) unstaged: u32,
    pub(in crate::memory) untracked: u32,
    pub(in crate::memory) removed: u32,
    pub(in crate::memory) renamed: u32,
    pub(in crate::memory) conflicted: u32,
    /// Mesmo tamanho e outra data: o SYNC não lê o conteúdo, então não afirma que mudou.
    #[serde(default)]
    pub(in crate::memory) uncertain: u32,
    pub(in crate::memory) incomplete: bool,
    pub(in crate::memory) ahead: Option<u32>,
    pub(in crate::memory) behind: Option<u32>,
}

impl Worktree {
    /// Há algo a registrar, resolver ou enviar.
    pub(in crate::memory) fn pending(&self) -> bool {
        self.staged + self.unstaged + self.untracked + self.conflicted > 0
            || self.ahead.is_some_and(|ahead| ahead > 0)
    }
}

fn staged(bytes: &[u8]) -> Option<Worktree> {
    let mut result = Worktree::default();
    if !bytes.is_empty() && !bytes.ends_with(&[0]) {
        return None;
    }
    let mut parts = bytes.split(|&byte| byte == 0);
    while let Some(status) = parts.next().filter(|part| !part.is_empty()) {
        if parts.next()?.is_empty() {
            return None;
        }
        if matches!(status.first(), Some(b'R' | b'C')) && parts.next()?.is_empty() {
            return None;
        }
        match status.first()? {
            b'U' => {
                result.conflicted += 1;
                continue;
            }
            b'D' => result.removed += 1,
            b'R' => result.renamed += 1,
            _ => {}
        }
        result.staged += 1;
    }
    Some(result)
}

enum Folder {
    Present,
    Missing,
    Refused,
}

/// Confere só metadados, sem seguir links nem sair do disco do projeto. A lista do Git vem em
/// ordem, então a última pasta conferida costuma servir para o próximo arquivo.
struct Walk<'a> {
    root: &'a Path,
    disk: Metadata,
    last: Option<(PathBuf, Folder)>,
}

impl<'a> Walk<'a> {
    fn new(root: &'a Path) -> Option<Self> {
        let disk = fs::symlink_metadata(root).ok()?;
        (disk.is_dir() && !filesystem::is_link(&disk)).then_some(Self {
            root,
            disk,
            last: None,
        })
    }

    fn folder(&mut self, relative: &Path) -> &Folder {
        if !matches!(&self.last, Some((known, _)) if known == relative) {
            let state = self.check(relative);
            self.last = Some((relative.to_owned(), state));
        }
        self.last
            .as_ref()
            .map_or(&Folder::Refused, |(_, state)| state)
    }

    fn check(&self, relative: &Path) -> Folder {
        let mut path = self.root.to_owned();
        for part in relative.components() {
            let Component::Normal(part) = part else {
                return Folder::Refused;
            };
            path.push(part);
            match fs::symlink_metadata(&path) {
                // Para o Git, um arquivo atrás de um link ou de outro arquivo deixou de existir.
                Ok(found) if filesystem::is_link(&found) || !found.is_dir() => {
                    return Folder::Missing
                }
                Ok(found) if !filesystem::disk_matches(&self.disk, &found) => {
                    return Folder::Refused
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => return Folder::Missing,
                Err(_) => return Folder::Refused,
            }
        }
        Folder::Present
    }

    /// `Ok(None)` quando o arquivo não existe mais, `Err` quando não dá para saber.
    fn file(&mut self, relative: &Path) -> Result<Option<Metadata>, ()> {
        if !matches!(
            relative.components().next_back(),
            Some(Component::Normal(_))
        ) {
            return Err(());
        }
        match self.folder(relative.parent().unwrap_or(Path::new(""))) {
            Folder::Missing => return Ok(None),
            Folder::Refused => return Err(()),
            Folder::Present => {}
        }
        match fs::symlink_metadata(self.root.join(relative)) {
            Ok(found) if found.is_dir() => Ok(None),
            Ok(found) => Ok(Some(found)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(()),
        }
    }
}

#[derive(PartialEq)]
enum Change {
    Same,
    Changed,
    /// Mesmo tamanho com outra data. Só lendo o conteúdo daria para saber.
    Unknown,
}

fn compare(meta: &Metadata, mode: &str, executable: bool, lines: &[&str]) -> Option<Change> {
    let (seconds, nanos) = lines[1].strip_prefix("mtime: ")?.split_once(':')?;
    let seconds = seconds.parse::<u64>().ok()?;
    let nanos = nanos.parse::<u32>().ok()?;
    let (size, flags) = lines[4].strip_prefix("size: ")?.split_once('\t')?;
    let size = size.parse::<u32>().ok()?;
    let flags = u32::from_str_radix(flags.strip_prefix("flags: ")?, 16).ok()?;
    let link = mode == "120000";
    if filesystem::is_link(meta) != link && (cfg!(unix) || !link) {
        return Some(Change::Changed);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if executable && !link && (meta.permissions().mode() & 0o100 != 0) != (mode == "100755") {
            return Some(Change::Changed);
        }
    }
    #[cfg(not(unix))]
    let _ = executable;
    if flags & INTENT_TO_ADD != 0 {
        return Some(Change::Changed);
    }
    // O índice ainda não tem os atributos deste arquivo.
    if (size, seconds, nanos) == (0, 0, 0) {
        return Some(Change::Unknown);
    }
    if meta.len() as u32 != size {
        return Some(Change::Changed);
    }
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(
        if modified.as_secs() == seconds && (nanos == 0 || modified.subsec_nanos() == nanos) {
            Change::Same
        } else {
            Change::Unknown
        },
    )
}

fn tracked(root: &Path, executable: bool, mut bytes: &[u8], result: &mut Worktree) -> Option<()> {
    let started = Instant::now();
    let mut walk = Walk::new(root)?;
    while !bytes.is_empty() {
        if started.elapsed() > PATIENCE {
            return None;
        }
        let path_end = bytes.iter().position(|&byte| byte == 0)?;
        let header = std::str::from_utf8(&bytes[..path_end]).ok()?;
        let (fields, name) = header.split_once('\t')?;
        let mut fields = fields.split_whitespace();
        let tag = fields.next()?;
        let mode = fields.next()?;
        let stage = fields.nth(1)?;
        bytes = &bytes[path_end + 1..];
        let mut lines = [""; 5];
        for line in &mut lines {
            let end = bytes.iter().position(|&byte| byte == b'\n')?;
            *line = std::str::from_utf8(&bytes[..end]).ok()?.trim();
            bytes = &bytes[end + 1..];
        }
        // Conflitos já foram contados. Minúsculas e "S" marcam o que o Git foi instruído a ignorar.
        if stage != "0" || tag == "S" || tag.bytes().all(|byte| byte.is_ascii_lowercase()) {
            continue;
        }
        let name = Path::new(name);
        if mode == "160000" {
            // O estado de dentro de um submódulo ativo não é consultado.
            result.incomplete |= fs::symlink_metadata(root.join(name).join(".git")).is_ok();
            continue;
        }
        match walk.file(name) {
            Ok(Some(meta)) => match compare(&meta, mode, executable, &lines)? {
                Change::Same => {}
                Change::Changed => result.unstaged += 1,
                Change::Unknown => result.uncertain += 1,
            },
            Ok(None) => {
                result.removed += 1;
                result.unstaged += 1;
            }
            Err(()) => result.incomplete = true,
        }
    }
    result.incomplete |= result.uncertain > 0;
    Some(())
}

/// Renomeações como no `git status`. Se a comparação demorar, valem só as idênticas.
fn index_changes(git: &Git) -> Option<Vec<u8>> {
    ["-M", "-M100%"].into_iter().find_map(|renames| {
        large(
            git,
            &[
                "diff",
                "--cached",
                "--name-status",
                "-z",
                "--ignore-submodules=dirty",
                "--no-ext-diff",
                "--no-textconv",
                renames,
                "--",
            ],
        )
    })
}

fn large(git: &Git, args: &[&str]) -> Option<Vec<u8>> {
    git.run(args, true, LIST_LIMIT, PATIENCE).ok().flatten()
}

pub(super) fn inspect(git: &Git, branch: bool) -> Option<Worktree> {
    let staged_data = index_changes(git)?;
    let mut result = staged(&staged_data)?;
    let executable = !matches!(
        git.read(&["config", "--type=bool", "--get", "core.fileMode"]),
        Ok(Some(value)) if value.starts_with(b"false")
    );
    if let Some(data) = large(git, &["ls-files", "-v", "--stage", "--debug", "-z"]) {
        result.incomplete |= tracked(&git.root, executable, &data, &mut result).is_none();
    } else {
        result.incomplete = true;
    }
    if let Some(untracked) = large(git, &["ls-files", "--others", "--exclude-standard", "-z"]) {
        result.untracked = untracked.iter().filter(|&&byte| byte == 0).count() as u32;
    } else {
        result.incomplete = true;
    }
    if branch {
        if let Some(data) = git
            .read(&[
                "rev-list",
                "--left-right",
                "--count",
                "HEAD...@{upstream}",
                "--",
            ])
            .ok()
            .flatten()
        {
            if let Ok(text) = std::str::from_utf8(&data) {
                let mut parts = text.split_whitespace();
                result.ahead = parts.next().and_then(|v| v.parse().ok());
                result.behind = parts.next().and_then(|v| v.parse().ok());
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests;
