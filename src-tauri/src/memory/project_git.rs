use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use super::collectors::filesystem;

pub(crate) mod remote;
mod worktree;
pub(crate) use worktree::Worktree;

const OUTPUT_LIMIT: u64 = 512 * 1024;
const TIMEOUT: Duration = Duration::from_millis(1800);
const HISTORY_LIMIT: usize = 50;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GitCommit {
    pub(super) hash: String,
    pub(super) committed_at_utc_ms: i64,
    pub(super) subject: Option<String>,
}

/// O estado de um repositório em números, para comparar dois computadores.
pub(crate) struct Glance {
    pub(crate) branch: Option<String>,
    /// Do mais novo ao mais antigo, com o título quando ele não parece ter uma credencial.
    pub(crate) commits: Vec<(String, Option<String>)>,
    pub(crate) pending: Option<u32>,
    pub(crate) unsent: Option<u32>,
    pub(crate) behind: Option<u32>,
}

/// `None` quando a pasta não é a raiz de um repositório ou o Git não respondeu.
pub(crate) fn glance(root: &Path, home: &Path) -> Option<Glance> {
    if detect(root, home) != "repository" {
        return None;
    }
    let snapshot = snapshot(root, home, true, true);
    if !matches!(snapshot.state, "ready" | "detached" | "unborn") {
        return None;
    }
    let work = snapshot.worktree;
    let count = |work: &Worktree| {
        work.staged + work.unstaged + work.untracked + work.removed + work.renamed + work.conflicted
    };
    Some(Glance {
        branch: snapshot.branch,
        commits: snapshot
            .commits
            .into_iter()
            .map(|commit| (commit.hash, commit.subject))
            .collect(),
        pending: work.as_ref().filter(|work| !work.incomplete).map(count),
        unsent: work.as_ref().and_then(|work| work.ahead),
        behind: work.as_ref().and_then(|work| work.behind),
    })
}

pub(super) struct Snapshot {
    pub(super) state: &'static str,
    pub(super) branch: Option<String>,
    pub(super) commits: Vec<GitCommit>,
    pub(super) staged_files: Option<usize>,
    pub(super) worktree: Option<Worktree>,
}

fn checked_path(home: &Path, path: &Path) -> Option<PathBuf> {
    let canonical_home = home.canonicalize().ok()?;
    let relative = filesystem::relative_under(path, home)
        .or_else(|| filesystem::relative_under(path, &canonical_home))?;
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    filesystem::inspect(&canonical_home, &relative).ok()??;
    Some(canonical_home.join(relative))
}

fn small_file(path: &Path) -> Option<String> {
    let mut text = String::new();
    let size = File::open(path)
        .ok()?
        .take(4097)
        .read_to_string(&mut text)
        .ok()?;
    (size <= 4096).then_some(text)
}

fn path_from(base: &Path, text: &str) -> Option<PathBuf> {
    let path = Path::new(text);
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        if component == Component::ParentDir {
            if !normalized.pop() {
                return None;
            }
        } else {
            normalized.push(component);
        }
    }
    Some(normalized)
}

fn exists(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

fn checked_repository(home: &Path, common: &Path, worktree: &Path) -> Option<()> {
    // Do not follow repositories configured to read a second object store.
    for alternate in ["objects/info/alternates", "objects/info/http-alternates"] {
        if exists(&common.join(alternate)) {
            return None;
        }
    }
    for (base, names) in [
        (
            common,
            &[
                "config",
                "objects",
                "objects/info",
                "refs",
                "packed-refs",
                "info",
                "info/exclude",
            ][..],
        ),
        (worktree, &["HEAD", "index", "config.worktree"][..]),
    ] {
        for name in names {
            let path = base.join(name);
            if exists(&path) {
                checked_path(home, &path)?;
            }
        }
    }
    Some(())
}

pub(super) fn detect(root: &Path, home: &Path) -> &'static str {
    if fs::symlink_metadata(root.join(".git")).is_ok() {
        return "repository";
    }
    if root
        .ancestors()
        .skip(1)
        .take_while(|path| filesystem::relative_under(path, home).is_some())
        .any(|path| fs::symlink_metadata(path.join(".git")).is_ok())
    {
        "parentRepository"
    } else {
        "folder"
    }
}

fn git_directory(root: &Path, home: &Path) -> Option<PathBuf> {
    let marker = checked_path(home, &root.join(".git"))?;
    if marker.is_dir() {
        if exists(&marker.join("commondir")) {
            return None;
        }
        checked_repository(home, &marker, &marker)?;
        return Some(marker);
    }
    // Linked worktrees store a pointer to .git/worktrees/<name>. Only that layout is accepted.
    let pointer = small_file(&marker)?;
    let pointer = pointer.trim().strip_prefix("gitdir: ")?;
    let dir = checked_path(home, &path_from(root, pointer)?)?;
    // A conventional submodule points to the matching project's entry in the parent's metadata.
    for parent in root
        .ancestors()
        .skip(1)
        .take_while(|path| filesystem::relative_under(path, home).is_some())
    {
        let Some(relative) = filesystem::relative_under(root, parent) else {
            continue;
        };
        if filesystem::path_key(&parent.join(".git/modules").join(relative))
            == filesystem::path_key(&dir)
        {
            if exists(&dir.join("commondir")) {
                return None;
            }
            checked_repository(home, &dir, &dir)?;
            return Some(dir);
        }
    }
    let worktrees = dir.parent()?;
    let common = worktrees.parent()?;
    if worktrees.file_name()?.to_str()? != "worktrees" || common.file_name()?.to_str()? != ".git" {
        return None;
    }
    let common_marker = checked_path(home, &dir.join("commondir"))?;
    let backlink = checked_path(home, &dir.join("gitdir"))?;
    if small_file(&common_marker)?.trim() != "../.."
        || filesystem::path_key(&checked_path(
            home,
            &path_from(&dir, small_file(&backlink)?.trim())?,
        )?) != filesystem::path_key(&marker)
    {
        return None;
    }
    checked_repository(home, common, &dir)?;
    Some(dir)
}

pub(crate) fn display_path(path: &Path) -> &str {
    let text = path.to_str().unwrap_or_default();
    #[cfg(windows)]
    let text = text.trim_start_matches(r"\\?\");
    text
}

pub(crate) fn git_executable() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let bases = [
            "ProgramW6432",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
        ];
        for base in bases.into_iter().filter_map(std::env::var_os) {
            let base = PathBuf::from(base);
            for path in [
                "Git/cmd/git.exe",
                "Git/bin/git.exe",
                "Programs/Git/cmd/git.exe",
            ] {
                let executable = base.join(path);
                if executable.is_absolute() && executable.is_file() {
                    return Some(executable);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    for path in [
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
        "/usr/bin/git",
    ] {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

struct Git {
    program: PathBuf,
    root: PathBuf,
    directory: PathBuf,
    excludes: PathBuf,
}

impl Git {
    fn read(&self, args: &[&str]) -> io::Result<Option<Vec<u8>>> {
        self.run(args, true, OUTPUT_LIMIT, TIMEOUT)
    }

    fn run(
        &self,
        args: &[&str],
        explicit: bool,
        limit: u64,
        timeout: Duration,
    ) -> io::Result<Option<Vec<u8>>> {
        let mut git_dir = OsString::from("--git-dir=");
        git_dir.push(display_path(&self.directory));
        let mut worktree = OsString::from("--work-tree=");
        worktree.push(display_path(&self.root));
        let mut command = Command::new(&self.program);
        without_git_variables(&mut command);
        let null_device = if cfg!(windows) { "NUL" } else { "/dev/null" };
        command.args(["--no-pager", "--no-optional-locks", "--no-replace-objects"]);
        if explicit {
            command.arg(git_dir).arg(worktree);
        }
        command
            .args([
                "-c",
                "core.fsmonitor=false",
                "-c",
                "log.showSignature=false",
                "-c",
                "core.untrackedCache=false",
            ])
            .arg("-c")
            .arg(format!(
                "core.excludesFile={}",
                display_path(&self.excludes)
            ))
            .args(args)
            .env("GIT_CONFIG_GLOBAL", null_device)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .current_dir(&self.root);
        capture(command, limit, timeout, |code| {
            code == 1
                && matches!(
                    args.first(),
                    Some(&("symbolic-ref" | "rev-parse" | "config"))
                )
        })
    }
}

fn without_git_variables(command: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(key);
        }
    }
}

/// Saída limitada em tamanho e tempo. `None` quando `empty` aceita o código de saída.
fn capture(
    mut command: Command,
    limit: u64,
    timeout: Duration,
    empty: impl Fn(i32) -> bool,
) -> io::Result<Option<Vec<u8>>> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let started = Instant::now();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Git output"))?;
    let (send, receive) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = send.send(result);
    });
    let received = receive.recv_timeout(timeout);
    let result = if matches!(&received, Ok(Ok(data)) if data.len() as u64 <= limit) {
        loop {
            match child.try_wait()? {
                Some(status) => break Ok(status),
                None if started.elapsed() < timeout => thread::sleep(Duration::from_millis(4)),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(io::Error::new(io::ErrorKind::TimedOut, "Git timeout"));
                }
            }
        }
    } else {
        let _ = child.kill();
        child.wait()
    };
    let _ = reader.join();
    let bytes = received.map_err(io::Error::other)??;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("Git output limit"));
    }
    let status = result?;
    match status.code() {
        Some(0) => Ok(Some(bytes)),
        Some(code) if empty(code) => Ok(None),
        _ => Err(io::Error::other("Git command failed")),
    }
}

/// Lista de exclusões que a pessoa usa em todos os repositórios. As outras opções globais
/// continuam de fora, porque algumas podem executar programas.
fn global_excludes(program: &Path, home: &Path) -> PathBuf {
    let mut command = Command::new(program);
    without_git_variables(&mut command);
    command
        .args(["config", "--global", "--includes", "--type=path"])
        .args(["--get", "core.excludesFile"])
        .env("HOME", display_path(home))
        .current_dir(home);
    let chosen = capture(command, 4096, TIMEOUT, |code| code == 1)
        .ok()
        .flatten()
        .and_then(|data| String::from_utf8(data).ok())
        .map(|text| PathBuf::from(text.trim_end_matches(['\r', '\n'])));
    let default = || home.join(".config").join("git").join("ignore");
    Some(chosen.unwrap_or_else(default))
        .filter(|path| path.is_absolute() && path.is_file())
        .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "NUL" } else { "/dev/null" }))
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() && *c != '\u{202e}')
        .take(limit)
        .collect()
}

fn subject(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let markers = [
        "password",
        "passwd",
        "senha",
        "secret",
        "segredo",
        "token",
        "credenc",
        "bearer",
        "authorization",
        "private key",
        "chave privada",
        "api_key",
        "api-key",
        "apikey",
        "access_key",
        "github_pat_",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "xoxb-",
        "xoxp-",
        "akia",
        "sk_live_",
        "-----begin",
    ];
    let authenticated_url = text.split_whitespace().any(|word| {
        word.split_once("://").is_some_and(|(_, rest)| {
            rest.split(['/', '?', '#'])
                .next()
                .is_some_and(|authority| authority.contains('@'))
        })
    });
    if authenticated_url || markers.iter().any(|marker| lower.contains(marker)) {
        return None;
    }
    let text = clean(text, 160);
    (!text.is_empty()).then_some(text)
}

fn parse_log(data: &[u8], messages: bool) -> Vec<GitCommit> {
    data.split(|byte| *byte == 0)
        .collect::<Vec<_>>()
        .chunks_exact(if messages { 3 } else { 2 })
        .filter_map(|fields| {
            let hash = std::str::from_utf8(fields[0]).ok()?;
            if !matches!(hash.len(), 40 | 64) || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return None;
            }
            let seconds: i64 = std::str::from_utf8(fields[1]).ok()?.parse().ok()?;
            let committed_at_utc_ms = seconds.checked_mul(1000)?;
            let subject = if messages {
                subject(&String::from_utf8_lossy(fields[2]))
            } else {
                None
            };
            Some(GitCommit {
                hash: hash.into(),
                committed_at_utc_ms,
                subject,
            })
        })
        .take(HISTORY_LIMIT)
        .collect()
}

pub(super) fn snapshot(
    root: &Path,
    home: &Path,
    messages: bool,
    include_worktree: bool,
) -> Snapshot {
    let unavailable = |state| Snapshot {
        state,
        branch: None,
        commits: Vec::new(),
        staged_files: None,
        worktree: None,
    };
    let Some(directory) = git_directory(root, home) else {
        return unavailable("metadataUnavailable");
    };
    let Some(program) = git_executable() else {
        return unavailable("gitUnavailable");
    };
    let excludes = if include_worktree {
        global_excludes(&program, home)
    } else {
        PathBuf::new()
    };
    let git = Git {
        program,
        excludes,
        root: root.to_owned(),
        directory,
    };
    // Let Git apply its normal ownership checks with implicit discovery, then match the
    // discovered directory against the scope already validated by the application.
    let discovered = git.run(
        &["rev-parse", "--absolute-git-dir"],
        false,
        OUTPUT_LIMIT,
        TIMEOUT,
    );
    if !matches!(discovered, Ok(Some(path)) if std::str::from_utf8(&path).ok()
        .is_some_and(|path| filesystem::path_key(Path::new(path.trim_end_matches(['\r','\n'])))
            == filesystem::path_key(&git.directory)))
    {
        return unavailable("gitAccessDenied");
    }
    let branch = match git.read(&["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Ok(value) => value.map(|data| clean(String::from_utf8_lossy(&data).trim(), 255)),
        Err(_) => return unavailable("gitExecutionFailed"),
    };
    let read_head = || {
        git.read(&["rev-parse", "--verify", "--quiet", "HEAD"])
            .map(|data| data.map(|data| clean(String::from_utf8_lossy(&data).trim(), 64)))
    };
    let head = match read_head() {
        Ok(head) => head,
        Err(_) => return unavailable("gitExecutionFailed"),
    };
    let format = if messages {
        "--format=tformat:%H%x00%ct%x00%s"
    } else {
        "--format=tformat:%H%x00%ct"
    };
    let commits = if head.is_none() && branch.is_some() {
        Vec::new()
    } else {
        match git.read(&[
            "log",
            "-z",
            "-n",
            "50",
            "--first-parent",
            "--no-show-signature",
            "--no-notes",
            "--no-decorate",
            "--no-patch",
            "--no-use-mailmap",
            format,
            "HEAD",
            "--",
        ]) {
            Ok(Some(data)) => parse_log(&data, messages),
            _ => return unavailable("gitExecutionFailed"),
        }
    };
    if head.as_deref() != commits.first().map(|commit| commit.hash.as_str()) {
        return unavailable("gitExecutionFailed");
    }
    let worktree = include_worktree
        .then(|| worktree::inspect(&git, branch.is_some() && head.is_some()))
        .flatten();
    let staged_files = if let Some(state) = &worktree {
        Some(state.staged as usize)
    } else {
        git.read(&[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--ignore-submodules=all",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--",
        ])
        .ok()
        .flatten()
        .map(|data| data.iter().filter(|byte| **byte == 0).count())
    };
    let current_branch = git.read(&["symbolic-ref", "--quiet", "--short", "HEAD"]);
    if git_directory(root, home).as_ref() != Some(&git.directory)
        || !matches!(current_branch, Ok(value) if value.as_deref().map(|data| clean(String::from_utf8_lossy(data).trim(), 255)) == branch)
        || !matches!(read_head(), Ok(current) if current == head)
    {
        return unavailable("gitReferenceInMotion");
    }
    let state = if commits.is_empty() {
        "unborn"
    } else if branch.is_none() {
        "detached"
    } else {
        "ready"
    };
    Snapshot {
        state,
        branch,
        commits,
        staged_files,
        worktree,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn subjects_with_likely_credentials_are_discarded() {
        assert!(subject("remove password=fixture").is_none());
        assert!(subject("change https://fixture:example@host.invalid/app").is_none());
        assert!(subject("switch ghp_fixture").is_none());
        assert_eq!(
            subject("Corrige a navegação").as_deref(),
            Some("Corrige a navegação")
        );
    }

    fn fixture_git(git: &Path, cwd: &Path, args: &[&str], input: &[u8]) -> String {
        let mut process = Command::new(git)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        process.stdin.take().unwrap().write_all(input).unwrap();
        let result = process.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap().trim().into()
    }

    #[test]
    fn reads_an_unborn_repository_a_commit_and_detached_worktree() {
        let Some(git) = git_executable() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        fs::create_dir(&root).unwrap();
        fixture_git(&git, &root, &["init", "--initial-branch=fixture"], b"");
        let initial = snapshot(&root, temp.path(), false, true);
        assert_eq!(initial.state, "unborn");
        assert_eq!(initial.branch.as_deref(), Some("fixture"));

        let tree = fixture_git(
            &git,
            &root,
            &["hash-object", "-w", "-t", "tree", "--stdin"],
            b"",
        );
        let commit = format!(
            "tree {tree}\nauthor Fixture <fixture@example.invalid> 1700000000 +0000\n\
             committer Fixture <fixture@example.invalid> 1700000000 +0000\n\nPrivate subject\n"
        );
        let hash = fixture_git(
            &git,
            &root,
            &["hash-object", "-w", "-t", "commit", "--stdin"],
            commit.as_bytes(),
        );
        fs::write(root.join(".git/refs/heads/fixture"), format!("{hash}\n")).unwrap();
        let current = snapshot(&root, temp.path(), false, true);
        assert_eq!(current.state, "ready");
        assert_eq!(current.commits[0].hash, hash);
        assert_eq!(current.commits[0].committed_at_utc_ms, 1_700_000_000_000);
        assert!(current.commits[0].subject.is_none());
        assert_eq!(
            snapshot(&root, temp.path(), true, false).commits[0]
                .subject
                .as_deref(),
            Some("Private subject")
        );

        let worktree = temp.path().join("linked");
        fs::create_dir(&worktree).unwrap();
        let metadata = root.join(".git/worktrees/linked");
        fs::create_dir_all(&metadata).unwrap();
        fs::write(
            worktree.join(".git"),
            "gitdir: ../repo/.git/worktrees/linked\n",
        )
        .unwrap();
        fs::write(metadata.join("commondir"), "../..\n").unwrap();
        fs::write(
            metadata.join("gitdir"),
            format!("{}\n", worktree.join(".git").display()),
        )
        .unwrap();
        fs::write(metadata.join("HEAD"), format!("{hash}\n")).unwrap();
        assert_eq!(
            snapshot(&worktree, temp.path(), false, false).state,
            "detached"
        );
        fs::write(metadata.join("commondir"), "../../../..\n").unwrap();
        assert_eq!(
            snapshot(&worktree, temp.path(), false, false).state,
            "metadataUnavailable"
        );
    }

    #[test]
    fn reports_worktree_changes_without_altering_the_index_or_files() {
        let Some(git) = git_executable() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        fs::create_dir(&root).unwrap();
        fixture_git(&git, &root, &["init", "--initial-branch=fixture"], b"");
        for name in ["renomear título.txt", "modified.txt", "removed.txt"] {
            fs::write(root.join(name), name.as_bytes()).unwrap();
        }
        fixture_git(&git, &root, &["add", "--", "."], b"");
        let tree = fixture_git(&git, &root, &["write-tree"], b"");
        let commit = format!("tree {tree}\nauthor Fixture <fixture@example.invalid> 1700000000 +0000\ncommitter Fixture <fixture@example.invalid> 1700000000 +0000\n\nFixture\n");
        let hash = fixture_git(
            &git,
            &root,
            &["hash-object", "-w", "-t", "commit", "--stdin"],
            commit.as_bytes(),
        );
        fs::write(root.join(".git/refs/heads/fixture"), format!("{hash}\n")).unwrap();
        let clean = snapshot(&root, temp.path(), false, true).worktree.unwrap();
        assert_eq!(clean, Worktree::default());
        fs::rename(
            root.join("renomear título.txt"),
            root.join("novo título.txt"),
        )
        .unwrap();
        fixture_git(&git, &root, &["add", "-A"], b"");
        fs::write(root.join("modified.txt"), b"modified after stage").unwrap();
        fs::remove_file(root.join("removed.txt")).unwrap();
        fs::write(root.join("untracked.txt"), b"fixture").unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        let result = snapshot(&root, temp.path(), false, true).worktree.unwrap();
        assert_eq!(
            (
                result.staged,
                result.renamed,
                result.unstaged,
                result.removed,
                result.untracked
            ),
            (1, 1, 2, 1, 1)
        );
        assert!(!result.incomplete);
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert!(root.join("untracked.txt").is_file());
    }
}
