//! Idioma escolhido pela pessoa. O português fica no código. Em inglês, os textos que o próprio Rust
//! mostra (avisos, bandeja e janelas de escolha) saem do mesmo catálogo que a interface usa para as
//! mensagens dos comandos.

use super::settings::replace_file;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Language {
    Pt,
    En,
}

const FILE: &str = "language.json";
static ENGLISH: AtomicBool = AtomicBool::new(false);

fn catalog() -> &'static HashMap<String, String> {
    static CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../../src/i18n/native.en.json")).unwrap_or_default()
    })
}

fn english(text: &str) -> Option<&'static str> {
    catalog().get(text).map(String::as_str)
}

/// O texto no idioma escolhido. Sem tradução, ou em português, volta como veio.
pub(crate) fn tr(text: &str) -> Cow<'_, str> {
    if ENGLISH.load(Ordering::Relaxed) {
        if let Some(found) = english(text) {
            return Cow::Borrowed(found);
        }
    }
    Cow::Borrowed(text)
}

fn apply(language: Language) {
    ENGLISH.store(language == Language::En, Ordering::Relaxed);
}

/// Sem arquivo, ou com um que não dá para ler, vale o português.
pub(crate) fn setup(app: &tauri::App) {
    let saved = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|folder| fs::read(folder.join(FILE)).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    apply(saved.unwrap_or(Language::Pt));
}

#[tauri::command]
pub(crate) fn interface_language() -> Language {
    if ENGLISH.load(Ordering::Relaxed) {
        Language::En
    } else {
        Language::Pt
    }
}

#[tauri::command]
pub(crate) fn choose_language(app: AppHandle, language: Language) -> Result<(), String> {
    let folder = app
        .path()
        .app_config_dir()
        .map_err(|_| "Pasta de configuração inválida.")?;
    let bytes = serde_json::to_vec(&language).map_err(|_| "Configuração inválida.")?;
    replace_file(&folder.join(FILE), &bytes)?;
    apply(language);
    crate::desktop::rename_tray(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portuguese_is_the_default_and_english_covers_the_system_texts() {
        assert_eq!(tr("Sair"), "Sair");
        assert_eq!(english("Sair"), Some("Quit"));
        assert_eq!(
            english("Um arquivo foi recebido."),
            Some("A file was received.")
        );
        assert_eq!(english("texto da pessoa"), None);
    }

    #[test]
    fn the_saved_choice_is_a_known_word() {
        assert_eq!(serde_json::to_string(&Language::En).unwrap(), "\"en\"");
        assert!(serde_json::from_str::<Language>("\"xx\"").is_err());
    }
}
