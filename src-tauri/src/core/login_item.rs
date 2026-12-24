//! Início com o sistema (D12). O estado vem do próprio sistema, e não de um arquivo do SYNC:
//! no Windows, o valor em `HKCU\...\Run`; no macOS, um LaunchAgent do usuário.
//! Quem inicia pelo sistema recebe `--login`, e a janela abre minimizada.

use serde::Serialize;

/// Argumento que o sistema passa ao abrir o SYNC no login.
pub const LOGIN_ARG: &str = "--login";

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginItemStatus {
    /// O sistema permite registrar este executável. Em desenvolvimento no macOS, fora de um
    /// pacote `.app`, não permite.
    pub supported: bool,
    pub enabled: bool,
}

/// Verdadeiro quando o sistema abriu o SYNC no login.
pub fn launched_at_login() -> bool {
    std::env::args().any(|arg| arg == LOGIN_ARG)
}

#[tauri::command]
pub fn login_item_status() -> LoginItemStatus {
    platform::status()
}

#[tauri::command]
pub fn set_login_item(enabled: bool) -> Result<LoginItemStatus, String> {
    platform::set(enabled)?;
    Ok(platform::status())
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{LoginItemStatus, LOGIN_ARG};
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "SyncSystem";
    const NO_WINDOW: u32 = 0x0800_0000;

    pub fn status() -> LoginItemStatus {
        let enabled = Command::new("reg")
            .args(["query", KEY, "/v", VALUE])
            .creation_flags(NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success());
        LoginItemStatus {
            supported: true,
            enabled,
        }
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|_| "Não foi possível localizar o executável do app.".to_owned())?;
            let command = format!("\"{}\" {LOGIN_ARG}", exe.display());
            let out = Command::new("reg")
                .args([
                    "add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
                ])
                .creation_flags(NO_WINDOW)
                .output()
                .map_err(|_| "Falha ao configurar o início com o Windows.".to_owned())?;
            if !out.status.success() {
                return Err("O Windows recusou registrar o início automático.".into());
            }
        } else if status().enabled {
            let out = Command::new("reg")
                .args(["delete", KEY, "/v", VALUE, "/f"])
                .creation_flags(NO_WINDOW)
                .output()
                .map_err(|_| "Falha ao remover o início com o Windows.".to_owned())?;
            if !out.status.success() {
                return Err("O Windows recusou remover o início automático.".into());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{app_bundle, launch_agent_plist, LoginItemStatus};
    use std::path::PathBuf;

    const LABEL: &str = "com.sync.desktop.login";

    fn agent_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library/LaunchAgents")
                .join(format!("{LABEL}.plist")),
        )
    }

    fn bundle() -> Option<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|exe| app_bundle(&exe))
    }

    pub fn status() -> LoginItemStatus {
        LoginItemStatus {
            supported: bundle().is_some() && agent_path().is_some(),
            enabled: agent_path().is_some_and(|path| path.is_file()),
        }
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let path = agent_path().ok_or("Pasta do usuário indisponível.")?;
        if enabled {
            let bundle =
                bundle().ok_or("Instale o Sync System em Aplicativos para iniciar com o macOS.")?;
            let plist = launch_agent_plist(LABEL, &bundle.to_string_lossy());
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|_| "Não foi possível criar a pasta LaunchAgents.".to_owned())?;
            }
            std::fs::write(&path, plist)
                .map_err(|_| "Não foi possível registrar o início com o macOS.".to_owned())?;
        } else if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|_| "Não foi possível remover o início com o macOS.".to_owned())?;
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::LoginItemStatus;

    pub fn status() -> LoginItemStatus {
        LoginItemStatus {
            supported: false,
            enabled: false,
        }
    }

    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("Início com o sistema indisponível nesta plataforma.".into())
    }
}

/// Pacote `.app` que contém o executável, se houver.
#[cfg(any(target_os = "macos", test))]
fn app_bundle(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    exe.ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .map(std::path::Path::to_path_buf)
}

/// LaunchAgent que abre o pacote pelo `open`, como um clique no Finder, com `--login`.
#[cfg(any(target_os = "macos", test))]
fn launch_agent_plist(label: &str, bundle: &str) -> String {
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/bin/open</string>
    <string>-a</string>
    <string>{bundle}</string>
    <string>--args</string>
    <string>{arg}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
        label = escape(label),
        bundle = escape(bundle),
        arg = LOGIN_ARG,
    )
}

#[cfg(test)]
mod tests {
    use super::{app_bundle, launch_agent_plist};
    use std::path::{Path, PathBuf};

    #[test]
    fn finds_the_app_bundle_that_contains_the_executable() {
        let exe = Path::new("/Applications/Sync System.app/Contents/MacOS/sync-system");
        assert_eq!(
            app_bundle(exe),
            Some(PathBuf::from("/Applications/Sync System.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/Users/dev/sync/target/debug/sync-system")),
            None
        );
    }

    #[test]
    fn launch_agent_opens_the_bundle_with_the_login_argument_and_escapes_the_path() {
        let plist = launch_agent_plist("com.sync.desktop.login", "/Applications/A & B <x>.app");
        assert!(plist.contains("<string>/Applications/A &amp; B &lt;x&gt;.app</string>"));
        assert!(plist.contains("<string>/usr/bin/open</string>"));
        assert!(plist.contains("<string>--login</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"));
    }
}
