//! Preferências da área de transferência. Tudo que lê, guarda ou envia começa desligado.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::system::Application;
use crate::core::settings::replace_file;

/// "Até eu retomar", num número que a interface representa sem perda.
pub(super) const FOREVER: i64 = 253_402_300_799_000;
const MAX_BLOCKED: usize = 100;

/// Letra do atalho global. As teclas que a acompanham dependem do sistema.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Shortcut {
    C,
    E,
    S,
}

impl Shortcut {
    pub(super) const ALL: [Self; 3] = [Self::C, Self::E, Self::S];

    /// Combinações que os sistemas e os aplicativos comuns não usam.
    pub(super) fn keys(self) -> String {
        let with = if cfg!(target_os = "macos") {
            "Control+Alt+Super"
        } else {
            "Control+Shift+Alt"
        };
        format!("{with}+Key{self:?}")
    }
}

/// O que a pessoa escolhe na tela.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Choices {
    /// Permite enviar à mão e receber.
    pub(super) enabled: bool,
    /// Envia cada cópia nova sem perguntar.
    pub(super) automatic: bool,
    pub(super) images: bool,
    pub(super) history: bool,
    pub(super) keep_hours: u16,
    pub(super) shortcut: Option<Shortcut>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            enabled: false,
            automatic: false,
            images: true,
            history: false,
            keep_hours: 24,
            shortcut: None,
        }
    }
}

impl Choices {
    /// O envio automático não vale sozinho.
    pub(super) fn checked(mut self) -> Result<Self, String> {
        if ![1, 24, 168].contains(&self.keep_hours) {
            return Err("Escolha por quanto tempo guardar o histórico.".into());
        }
        self.automatic &= self.enabled;
        Ok(self)
    }

    /// Desligado, o SYNC devolve a combinação para os outros programas.
    pub(super) fn active_shortcut(&self) -> Option<Shortcut> {
        self.shortcut.filter(|_| self.enabled)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) choices: Choices,
    #[serde(default)]
    pub(super) blocked: Vec<Application>,
    #[serde(default)]
    pub(super) paused_until_utc_ms: Option<i64>,
}

/// Gerenciadores de senha conhecidos. Valem sempre, além da marca que eles põem no conteúdo.
const PASSWORD_MANAGERS: &[&str] = &[
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.apple.Passwords",
    "com.apple.keychainaccess",
    "com.bitwarden.desktop",
    "com.dashlane.dashlanephonefinal",
    "com.lastpass.LastPass",
    "me.proton.pass.electron",
    "org.keepassxc.keepassxc",
    "1Password.exe",
    "Bitwarden.exe",
    "Dashlane.exe",
    "KeePass.exe",
    "KeePassXC.exe",
    "ProtonPass.exe",
];

impl Settings {
    pub(super) fn paused(&self, now: i64) -> bool {
        self.paused_until_utc_ms.is_some_and(|until| until > now)
    }

    pub(super) fn blocks(&self, app: &Application) -> bool {
        let same = |id: &str| id.eq_ignore_ascii_case(&app.id);
        PASSWORD_MANAGERS.iter().any(|id| same(id))
            || self.blocked.iter().any(|item| same(&item.id))
    }

    pub(super) fn block(&mut self, app: Application) -> Result<(), String> {
        let sound =
            |value: &str| (1..=200).contains(&value.len()) && !value.chars().any(char::is_control);
        if !sound(&app.id) || !sound(&app.name) {
            return Err("Este aplicativo não pode ser identificado.".into());
        }
        if self.blocked.len() >= MAX_BLOCKED {
            return Err(
                "O limite é de 100 aplicativos bloqueados. Remova um para continuar.".into(),
            );
        }
        if !self.blocked.iter().any(|item| item.id == app.id) {
            self.blocked.push(app);
            self.blocked
                .sort_by_key(|item| (item.name.to_lowercase(), item.id.clone()));
        }
        Ok(())
    }
}

pub(super) struct Store(pub(super) PathBuf);

impl Store {
    pub(super) fn load(&self) -> Result<Settings, String> {
        match fs::read(&self.0) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
                "As preferências da área de transferência são de outra versão do SYNC. O arquivo foi preservado e tudo está desligado.".into()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(_) => Err("Não foi possível ler as preferências da área de transferência. Tudo está desligado até reabrir o SYNC.".into()),
        }
    }

    pub(super) fn save(&self, settings: &Settings) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(settings).map_err(|_| "Preferências inválidas.")?;
        replace_file(&self.0, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_starts_off_and_a_foreign_file_is_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store(directory.path().join("clipboard.json"));
        let settings = store.load().unwrap();
        let choices = &settings.choices;
        assert!(!choices.enabled && !choices.automatic && !choices.history);
        assert_eq!(choices.shortcut, None);
        fs::write(&store.0, "{\"futuro\":1}").unwrap();
        assert!(store.load().is_err());
        assert_eq!(fs::read_to_string(&store.0).unwrap(), "{\"futuro\":1}");
    }

    #[test]
    fn the_automatic_mode_needs_sharing_and_password_managers_are_always_blocked() {
        let alone = Choices {
            automatic: true,
            ..Choices::default()
        };
        assert!(!alone.checked().unwrap().automatic);
        let mut keys = Choices {
            shortcut: Some(Shortcut::C),
            ..Choices::default()
        };
        assert_eq!(keys.active_shortcut(), None);
        keys.enabled = true;
        assert_eq!(keys.active_shortcut(), Some(Shortcut::C));
        let mut settings = Settings::default();
        let app = |id: &str| Application {
            id: id.into(),
            name: id.into(),
        };
        assert!(settings.blocks(&app("keepassxc.EXE")));
        assert!(!settings.blocks(&app("Notes.exe")));
        settings.block(app("Notes.exe")).unwrap();
        settings.block(app("Notes.exe")).unwrap();
        assert!(settings.blocks(&app("notes.exe")) && settings.blocked.len() == 1);
    }
}
