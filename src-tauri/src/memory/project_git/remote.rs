//! Buscar e enviar, só quando a pessoa confirma. Usa o login que o Git dela já tem. Nunca força,
//! nunca junta alterações e não executa ganchos nem comandos escritos dentro do projeto.

use std::{path::Path, process::Command, time::Duration};

use super::{
    capture, display_path, git_directory, git_executable, without_git_variables, Git, OUTPUT_LIMIT,
};

const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    Unavailable,
    /// Sem branch, ou a branch não tem um par no servidor.
    NoUpstream,
    /// Endereço que não é HTTPS nem SSH.
    Address,
    /// O projeto define comandos próprios para falar com o servidor.
    Customized,
    /// Existe uma verificação antes do envio, que só o Git normal executa.
    Hook,
    Failed,
}

/// Para onde a branch atual vai. Só o servidor aparece na tela.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Route {
    remote: String,
    target: String,
    pub(crate) branch: String,
    pub(crate) host: String,
}

fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 255
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'/'))
        && !text.contains("..")
}

/// O servidor de um endereço HTTPS ou SSH. Qualquer outro transporte pode executar um programa.
fn host(address: &str) -> Option<String> {
    if address.chars().any(|c| c.is_control() || c.is_whitespace()) || address.starts_with('-') {
        return None;
    }
    let rest = if let Some(rest) = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("ssh://"))
    {
        rest.split('/').next()?
    } else if address.contains("://") || address.contains("::") {
        return None;
    } else {
        // A forma curta do SSH: `git@servidor:caminho`.
        let (server, path) = address.split_once(':')?;
        if server.len() < 2 || server.contains(['/', '\\']) || path.is_empty() {
            return None;
        }
        server
    };
    let server = rest.rsplit('@').next()?;
    (!server.is_empty()
        && !server.starts_with('-')
        && server
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b':' | b'[' | b']')))
    .then(|| server.to_owned())
}

/// Uma configuração escrita no projeto que troca o programa, o endereço ou o conteúdo.
fn custom(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let last = name.rsplit('.').next().unwrap_or_default();
    name.starts_with("include")
        || name.starts_with("credential.")
        || name.starts_with("protocol.")
        || name.starts_with("gpg.")
        || name.starts_with("url.")
        || name.starts_with("http.")
        || matches!(
            name.as_str(),
            "core.sshcommand"
                | "core.gitproxy"
                | "core.askpass"
                | "core.hookspath"
                | "core.worktree"
                | "core.alternaterefscommand"
        )
        || name.starts_with("remote.")
            && matches!(
                last,
                "uploadpack" | "receivepack" | "vcs" | "proxy" | "pushurl" | "mirror" | "promisor"
            )
}

fn reader(root: &Path, home: &Path) -> Option<Git> {
    Some(Git {
        program: git_executable()?,
        directory: git_directory(root, home)?,
        root: root.to_owned(),
        excludes: Default::default(),
    })
}

fn line(git: &Git, args: &[&str]) -> Result<Option<String>, Refusal> {
    let data = git.read(args).map_err(|_| Refusal::Unavailable)?;
    Ok(data.and_then(|data| {
        let text = String::from_utf8(data).ok()?;
        let mut lines = text.lines();
        // Dois valores para a mesma opção não são um caso para adivinhar.
        lines
            .next()
            .filter(|_| lines.next().is_none())
            .map(str::to_owned)
    }))
}

pub(crate) fn route(root: &Path, home: &Path) -> Result<Route, Refusal> {
    let git = reader(root, home).ok_or(Refusal::Unavailable)?;
    let names = git
        .read(&["config", "--local", "--name-only", "--list"])
        .map_err(|_| Refusal::Unavailable)?
        .unwrap_or_default();
    if String::from_utf8_lossy(&names).lines().any(custom) {
        return Err(Refusal::Customized);
    }
    let branch = line(&git, &["symbolic-ref", "--quiet", "--short", "HEAD"])?
        .filter(|name| word(name))
        .ok_or(Refusal::NoUpstream)?;
    let option = |name: String| line(&git, &["config", "--local", "--get-all", &name]);
    let remote = option(format!("branch.{branch}.remote"))?
        .filter(|name| word(name))
        .ok_or(Refusal::NoUpstream)?;
    let target = option(format!("branch.{branch}.merge"))?
        .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned))
        .filter(|name| word(name))
        .ok_or(Refusal::NoUpstream)?;
    let address = option(format!("remote.{remote}.url"))?.ok_or(Refusal::Address)?;
    Ok(Route {
        host: host(&address).ok_or(Refusal::Address)?,
        remote,
        target,
        branch,
    })
}

/// Fala com o servidor usando o login da pessoa, sem perguntar nada em segundo plano.
fn exchange(git: &Git, args: &[&str]) -> Result<(), Refusal> {
    let mut command = Command::new(&git.program);
    without_git_variables(&mut command);
    let nowhere = if cfg!(windows) {
        "core.hooksPath=NUL"
    } else {
        "core.hooksPath=/dev/null"
    };
    for (option, path) in [("--git-dir=", &git.directory), ("--work-tree=", &git.root)] {
        command.arg(format!("{option}{}", display_path(path)));
    }
    command
        .args(["--no-pager", "--no-replace-objects"])
        .args(["-c", nowhere])
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "gc.auto=0", "-c", "maintenance.auto=false"])
        .args(args)
        .env("GIT_ALLOW_PROTOCOL", "https:ssh")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .current_dir(&git.root);
    capture(command, OUTPUT_LIMIT, PATIENCE, |_| false)
        .map(|_| ())
        .map_err(|_| Refusal::Failed)
}

/// Atualiza só o que se sabe da branch no servidor. A pasta e a branch local não mudam.
pub(crate) fn fetch(root: &Path, home: &Path, expected: &Route) -> Result<(), Refusal> {
    let git = confirmed(root, home, expected)?;
    let Route { remote, target, .. } = expected;
    let refs = format!("+refs/heads/{target}:refs/remotes/{remote}/{target}");
    exchange(
        &git,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            remote,
            &refs,
        ],
    )
}

/// Envia os commits da branch atual. O servidor recusa quando isso apagaria algo de lá.
pub(crate) fn push(root: &Path, home: &Path, expected: &Route) -> Result<(), Refusal> {
    let git = confirmed(root, home, expected)?;
    if hooked(&git)? {
        return Err(Refusal::Hook);
    }
    let Route {
        remote,
        target,
        branch,
        ..
    } = expected;
    let refs = format!("refs/heads/{branch}:refs/heads/{target}");
    exchange(
        &git,
        &[
            "push",
            "--quiet",
            "--no-follow-tags",
            "--recurse-submodules=no",
            remote,
            &refs,
        ],
    )
}

/// O destino ainda é o que a pessoa viu ao confirmar?
fn confirmed(root: &Path, home: &Path, expected: &Route) -> Result<Git, Refusal> {
    if route(root, home)? != *expected {
        return Err(Refusal::NoUpstream);
    }
    reader(root, home).ok_or(Refusal::Unavailable)
}

/// O envio normal rodaria uma verificação, como a do Git LFS? Pulá-la deixaria o envio pela
/// metade, então quem envia é o Git da pessoa.
fn hooked(git: &Git) -> Result<bool, Refusal> {
    if git.directory.join("hooks/pre-push").exists() {
        return Ok(true);
    }
    let mut command = Command::new(&git.program);
    without_git_variables(&mut command);
    command
        .args(["config", "--get", "core.hooksPath"])
        .current_dir(&git.root);
    capture(command, OUTPUT_LIMIT, super::TIMEOUT, |code| code == 1)
        .map(|value| value.is_some())
        .map_err(|_| Refusal::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_ssh_addresses_are_used_and_the_login_is_not_shown() {
        for (address, server) in [
            ("https://github.com/a/b.git", "github.com"),
            (
                "https://pessoa:segredo@git.exemplo.com/a",
                "git.exemplo.com",
            ),
            ("git@github.com:a/b.git", "github.com"),
            ("ssh://git@git.exemplo.com:2222/a", "git.exemplo.com:2222"),
        ] {
            assert_eq!(host(address).as_deref(), Some(server));
        }
        for address in [
            "ext::sh -c calc",
            "ext::calc",
            "file:///tmp/x",
            "/tmp/x",
            "../x",
            "C:\\x",
            "http://a/b",
            "git://a/b",
            "--upload-pack=calc",
            "-oProxyCommand=calc:x",
            "ssh://-oProxyCommand=calc/x",
        ] {
            assert_eq!(host(address), None, "{address}");
        }
    }

    #[test]
    fn a_project_cannot_choose_the_program_that_runs() {
        for name in [
            "core.sshCommand",
            "core.hooksPath",
            "credential.helper",
            "credential.https://x.helper",
            "remote.origin.uploadpack",
            "remote.origin.pushurl",
            "url.ext::sh.insteadof",
            "include.path",
            "includeIf.gitdir:~/x.path",
            "protocol.ext.allow",
        ] {
            assert!(custom(name), "{name}");
        }
        for name in [
            "core.filemode",
            "remote.origin.url",
            "remote.origin.fetch",
            "branch.main.merge",
            "user.email",
        ] {
            assert!(!custom(name), "{name}");
        }
        assert!(word("feat/nova") && !word("-x") && !word("a..b") && !word("a b"));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_route_comes_from_the_branch_and_refuses_customized_projects() {
        let Some(program) = git_executable() else {
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let root = home.join("projeto");
        std::fs::create_dir(&root).unwrap();
        let git = |args: &[&str]| {
            let mut command = Command::new(&program);
            without_git_variables(&mut command);
            let done = command
                .args(["-c", "user.name=a", "-c", "user.email=a@b.c"])
                .args(args)
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" },
                )
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(done.status.success(), "{args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["commit", "-q", "--allow-empty", "-m", "um"]);
        assert_eq!(route(&root, &home), Err(Refusal::NoUpstream));
        git(&["remote", "add", "origin", "https://exemplo.com/a.git"]);
        git(&["config", "branch.main.remote", "origin"]);
        git(&["config", "branch.main.merge", "refs/heads/main"]);
        let found = route(&root, &home).unwrap();
        assert_eq!((&*found.host, &*found.branch), ("exemplo.com", "main"));

        // O destino mudou depois da confirmação.
        git(&["config", "remote.origin.url", "https://outro.com/a.git"]);
        assert_eq!(fetch(&root, &home, &found), Err(Refusal::NoUpstream));
        let found = route(&root, &home).unwrap();
        std::fs::write(root.join(".git/hooks/pre-push"), "exit 0").unwrap();
        assert_eq!(push(&root, &home, &found), Err(Refusal::Hook));
        git(&["config", "remote.origin.url", "/tmp/repo"]);
        assert_eq!(route(&root, &home), Err(Refusal::Address));
        git(&["config", "core.sshCommand", "calc"]);
        assert_eq!(route(&root, &home), Err(Refusal::Customized));
    }
}
