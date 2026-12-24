//! Compara a leitura do SYNC com o `git status` do mesmo repositório.

use std::process::Command;

use super::{super::snapshot, *};

struct Repo {
    home: tempfile::TempDir,
    root: PathBuf,
    program: PathBuf,
}

impl Repo {
    fn new() -> Option<Self> {
        let program = super::super::git_executable()?;
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("repo");
        fs::create_dir(&root).unwrap();
        fs::write(
            home.path().join(".gitconfig"),
            "[user]\nname=Fixture\nemail=fixture@example.invalid\n[core]\nexcludesFile=~/ignorar\n",
        )
        .unwrap();
        fs::write(home.path().join("ignorar"), "*.global\n").unwrap();
        let repo = Self {
            home,
            root,
            program,
        };
        repo.git(&["init", "-q", "--initial-branch=main"]);
        Some(repo)
    }

    fn try_git(&self, args: &[&str]) -> (bool, Vec<u8>) {
        let output = Command::new(&self.program)
            .args(args)
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env_remove("XDG_CONFIG_HOME")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        (output.status.success(), output.stdout)
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let (success, output) = self.try_git(args);
        assert!(success, "git {args:?}");
        output
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "fixture"]);
    }

    fn sync(&self) -> Worktree {
        snapshot(&self.root, self.home.path(), false, true)
            .worktree
            .unwrap()
    }

    /// O que `git status` diz, sem gravar o índice.
    fn status(&self) -> Worktree {
        let data = self.git(&[
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
            "-z",
        ]);
        let mut result = Worktree::default();
        let mut fields = data.split(|&byte| byte == 0);
        while let Some(line) = fields.next() {
            let line = String::from_utf8_lossy(line);
            if let Some(counts) = line.strip_prefix("# branch.ab ") {
                let (ahead, behind) = counts.split_once(' ').unwrap();
                result.ahead = ahead.trim_start_matches('+').parse().ok();
                result.behind = behind.trim_start_matches('-').parse().ok();
            }
            match line.as_bytes().first() {
                Some(b'?') => result.untracked += 1,
                Some(b'u') => result.conflicted += 1,
                Some(kind @ (b'1' | b'2')) => {
                    let (index, tree) = (line.as_bytes()[2], line.as_bytes()[3]);
                    result.staged += u32::from(index != b'.');
                    result.unstaged += u32::from(tree != b'.');
                    result.renamed += u32::from(index == b'R');
                    result.removed += u32::from(index == b'D') + u32::from(tree == b'D');
                    if *kind == b'2' {
                        fields.next();
                    }
                }
                _ => {}
            }
        }
        result
    }

    fn matches(&self, case: &str) -> Worktree {
        let (sync, status) = (self.sync(), self.status());
        assert_eq!(sync, status, "{case}");
        sync
    }
}

const LONG: &str = "uma linha de texto que se repete\noutra linha de texto\nmais uma linha\n";

#[test]
fn agrees_with_git_status() {
    let Some(repo) = Repo::new() else {
        return;
    };
    repo.matches("sem commits");
    repo.write("novo.txt", "novo");
    repo.matches("arquivo novo antes do primeiro commit");
    for name in [
        "preparado.txt",
        "alterado.txt",
        "os dois.txt",
        "some.txt",
        "ignorado pelo índice.txt",
        "pasta/um.txt",
        "pasta/dois.txt",
        "vira pasta.txt",
    ] {
        repo.write(name, name);
    }
    repo.write("título antigo.txt", &LONG.repeat(4));
    repo.write("sai do índice.txt", "sai");
    repo.write(".gitignore", "*.log\n");
    repo.commit();
    assert_eq!(repo.matches("limpo"), Worktree::default());

    fs::rename(
        repo.root.join("título antigo.txt"),
        repo.root.join("título novo.txt"),
    )
    .unwrap();
    repo.write("título novo.txt", &(LONG.repeat(4) + "editado"));
    repo.write("preparado.txt", "preparado e maior");
    repo.write("os dois.txt", "primeira versão");
    repo.git(&["rm", "-q", "--cached", "sai do índice.txt"]);
    repo.git(&["add", "título antigo.txt", "título novo.txt"]);
    repo.git(&["add", "preparado.txt", "os dois.txt"]);
    let staged = repo.matches("preparados e renomeado com edição");
    assert_eq!((staged.staged, staged.renamed), (4, 1));

    repo.write("os dois.txt", "segunda versão, maior");
    repo.write("alterado.txt", "alterado e maior");
    repo.git(&[
        "update-index",
        "--assume-unchanged",
        "ignorado pelo índice.txt",
    ]);
    repo.write("ignorado pelo índice.txt", "mudou sem o Git olhar");
    fs::remove_file(repo.root.join("some.txt")).unwrap();
    fs::remove_dir_all(repo.root.join("pasta")).unwrap();
    fs::remove_file(repo.root.join("vira pasta.txt")).unwrap();
    repo.write("vira pasta.txt/dentro.txt", "x");
    let unstaged = repo.matches("não preparados e removidos");
    assert_eq!((unstaged.unstaged, unstaged.removed), (6, 5));

    repo.write("a/b/novo.txt", "x");
    repo.write("a/b/com espaço.txt", "x");
    repo.write("a/saida.log", "x");
    repo.write("a/cache.global", "x");
    let untracked = repo.matches("não rastreados e ignorados");
    assert_eq!(untracked.untracked, 4);
    repo.write("vazio depois.txt", "conteúdo");
    repo.git(&["add", "-N", "vazio depois.txt"]);
    repo.matches("intenção de adicionar");
}

#[cfg(unix)]
#[test]
fn agrees_about_links_and_permissions() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let Some(repo) = Repo::new() else {
        return;
    };
    repo.write("programa.sh", "echo");
    repo.write("vira link.txt", "programa.sh");
    symlink("programa.sh", repo.root.join("link")).unwrap();
    symlink("não existe", repo.root.join("quebrado")).unwrap();
    repo.commit();
    assert_eq!(repo.matches("links intactos"), Worktree::default());
    let mode = |mode| {
        fs::set_permissions(
            repo.root.join("programa.sh"),
            fs::Permissions::from_mode(mode),
        )
        .unwrap()
    };
    mode(0o755);
    assert_eq!(repo.matches("execução").unstaged, 1);
    repo.git(&["config", "core.fileMode", "false"]);
    assert_eq!(repo.matches("execução ignorada").unstaged, 0);
    for (name, target) in [("link", "outro destino"), ("vira link.txt", "programa.sh")] {
        fs::remove_file(repo.root.join(name)).unwrap();
        symlink(target, repo.root.join(name)).unwrap();
    }
    assert_eq!(repo.matches("links trocados").unstaged, 2);
}

#[test]
fn agrees_about_conflicts_and_divergence() {
    let Some(repo) = Repo::new() else {
        return;
    };
    repo.write("a.txt", "base");
    repo.commit();
    assert_eq!(repo.matches("sem upstream").ahead, None);
    repo.git(&["branch", "outra"]);
    repo.git(&["branch", "-q", "--set-upstream-to=outra"]);
    let even = repo.matches("em dia");
    assert_eq!((even.ahead, even.behind), (Some(0), Some(0)));
    repo.write("a.txt", "nossa versão");
    repo.commit();
    repo.write("b.txt", "nosso segundo commit");
    repo.commit();
    repo.git(&["checkout", "-q", "outra"]);
    repo.write("a.txt", "a versão da outra branch");
    repo.commit();
    repo.git(&["checkout", "-q", "main"]);
    let apart = repo.matches("divergente");
    assert_eq!((apart.ahead, apart.behind), (Some(2), Some(1)));
    assert!(!repo.try_git(&["merge", "-q", "outra"]).0);
    let conflict = repo.matches("conflito");
    assert_eq!((conflict.conflicted, conflict.staged), (1, 0));
    repo.git(&["merge", "--abort"]);
    repo.git(&["checkout", "-q", "--detach"]);
    repo.matches("sem branch");
}

#[test]
fn says_when_it_cannot_tell() {
    let Some(repo) = Repo::new() else {
        return;
    };
    repo.write("a.txt", "mesmo tamanho");
    repo.commit();
    let file = fs::File::options()
        .write(true)
        .open(repo.root.join("a.txt"))
        .unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        .unwrap();
    let touched = repo.sync();
    assert_eq!((touched.unstaged, touched.uncertain), (0, 1));
    assert!(touched.incomplete && !touched.pending());

    let inner = repo.root.join("sub");
    fs::create_dir(&inner).unwrap();
    let within = |args: &[&str]| {
        let folder = inner.to_str().unwrap();
        repo.git(&[&["-C", folder], args].concat());
    };
    within(&["init", "-q"]);
    within(&["commit", "-q", "--allow-empty", "-m", "sub"]);
    repo.git(&["-c", "advice.addEmbeddedRepo=false", "add", "-A"]);
    repo.git(&["commit", "-q", "-m", "submódulo"]);
    let nested = repo.sync();
    assert!(nested.incomplete && nested.uncertain == 0);
}

#[test]
fn reads_a_large_repository_completely() {
    let Some(repo) = Repo::new() else {
        return;
    };
    for index in 0..12_000 {
        repo.write(&format!("pasta{}/arquivo{index}.txt", index % 120), "x");
    }
    repo.commit();
    for index in 0..300 {
        repo.write(&format!("pasta{}/arquivo{index}.txt", index % 120), "maior");
    }
    for index in 0..200 {
        repo.write(&format!("novos/{index}.txt"), "x");
    }
    let started = Instant::now();
    let result = repo.sync();
    eprintln!("12 mil arquivos em {:?}", started.elapsed());
    assert_eq!(result, repo.status());
    assert_eq!((result.unstaged, result.untracked), (300, 200));
    assert!(!result.incomplete);
}
