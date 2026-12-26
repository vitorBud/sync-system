//! O que a análise encontra, com a evidência de cada item. O grupo sai da evidência, e nunca de um
//! palpite: sem prova de que algo pode ser refeito, ele vai para revisão.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::disk::Print;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Category {
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Installers,
    Applications,
    Projects,
    Games,
    Caches,
    Other,
}

impl Category {
    pub(super) fn of(name: &str) -> Self {
        let end = name
            .rsplit_once('.')
            .map(|(_, end)| end.to_lowercase())
            .unwrap_or_default();
        match end.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "tif" | "tiff" | "bmp"
            | "svg" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" | "ai" => Self::Images,
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mts" | "mpg"
            | "mpeg" => Self::Videos,
            "mp3" | "m4a" | "wav" | "flac" | "aac" | "ogg" | "opus" | "aiff" | "wma" => Self::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "md" | "rtf" | "csv" | "epub" | "pages" | "numbers" | "key" => {
                Self::Documents
            }
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" => Self::Archives,
            "dmg" | "pkg" | "mpkg" | "msi" | "msix" | "exe" | "iso" | "appimage" | "deb"
            | "rpm" => Self::Installers,
            _ => Self::Other,
        }
    }
}

pub(crate) type Sizes = BTreeMap<Category, u64>;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Group {
    /// Pode ser refeito ou tem outra cópia igual.
    Candidate,
    /// Só a pessoa sabe.
    Review,
    /// O SYNC não remove.
    Keep,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Reason {
    Large,
    OldDownload {
        days: u32,
    },
    /// Um instalador que ficou em Downloads.
    Installer {
        days: u32,
    },
    /// Um download que nunca terminou.
    Partial {
        days: u32,
    },
    Cache {
        tool: String,
    },
    /// Solto há dias na pasta de temporários do sistema.
    Temporary {
        days: u32,
    },
    /// Registro ou relatório de erro antigo.
    Log {
        days: u32,
    },
    Generated {
        tool: String,
        idle_days: u32,
    },
    IdleProject {
        days: u32,
    },
    /// Conteúdo idêntico, conferido por inteiro.
    Twin {
        copies: u32,
        /// Esta está em Downloads e há outra fora de lá.
        spare: bool,
    },
    Game,
    Application,
    InProject,
    /// Um serviço de nuvem acompanha a pasta: remover aqui remove dos outros aparelhos.
    Synced,
    /// Divide o espaço com outro arquivo.
    SharedBlocks,
}

/// Um projeto parado por menos do que isto ainda pode estar em uso.
pub(super) const IDLE_BUILD: u32 = 90;

pub(super) fn group(reasons: &[Reason]) -> Group {
    let any = |test: fn(&Reason) -> bool| reasons.iter().any(test);
    if any(|reason| {
        matches!(
            reason,
            Reason::Game | Reason::Application | Reason::InProject
        )
    }) {
        return Group::Keep;
    }
    let proven = any(|reason| match reason {
        Reason::Installer { .. }
        | Reason::Partial { .. }
        | Reason::Cache { .. }
        | Reason::Temporary { .. }
        | Reason::Log { .. } => true,
        Reason::Generated { idle_days, .. } => *idle_days >= IDLE_BUILD,
        Reason::Twin { spare, .. } => *spare,
        _ => false,
    });
    if proven && !any(|reason| matches!(reason, Reason::Synced)) {
        Group::Candidate
    } else {
        Group::Review
    }
}

/// Pode sair sem nenhum passo depois: um programa cria de novo ou o prazo de uso já passou.
pub(super) fn safe(reasons: &[Reason]) -> bool {
    group(reasons) == Group::Candidate
        && reasons.iter().any(|reason| match reason {
            // Estes baixam programas inteiros, que só voltam quando a pessoa os instala.
            Reason::Cache { tool } => !matches!(tool.as_str(), "Playwright" | "Cypress"),
            Reason::Temporary { .. } | Reason::Log { .. } => true,
            _ => false,
        })
}

/// O SYNC oferece mandar para a Lixeira?
pub(super) fn cleanable(reasons: &[Reason]) -> bool {
    group(reasons) != Group::Keep
        && !reasons
            .iter()
            .any(|reason| matches!(reason, Reason::IdleProject { .. }))
}

/// Uma pasta inteira, como era na análise.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(super) struct Bulk {
    pub(super) files: u64,
    pub(super) size: u64,
    pub(super) newest: i64,
    /// Tem algo que não pode ser movido junto com segurança: outro disco ou um arquivo na nuvem.
    pub(super) odd: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Mark {
    File(Print),
    Folder(Bulk),
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) id: i64,
    /// Pasta autorizada.
    pub(super) root: String,
    pub(super) relative: String,
    pub(super) reasons: Vec<Reason>,
    /// Espaço ocupado.
    pub(super) used: u64,
    /// Quanto o disco ganha, no máximo, depois de esvaziar a Lixeira.
    pub(super) frees: u64,
    pub(super) modified_at_utc_ms: i64,
    pub(super) mark: Mark,
    /// Arquivos com o mesmo número têm o mesmo conteúdo.
    pub(super) twin: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Skip {
    Protected,
    Linked,
    Cloud,
    Permission,
    OtherDisk,
    Depth,
}

/// Uma pasta no mapa. A primeira é a autorizada.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Spot {
    pub(super) parent: Option<u32>,
    pub(super) name: String,
    pub(super) bytes: u64,
}

/// O resultado de uma pasta autorizada.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Summary {
    pub(super) files: u64,
    pub(super) sizes: Sizes,
    pub(super) skipped: BTreeMap<Skip, u32>,
    pub(super) cloud_files: u64,
    pub(super) cloud_bytes: u64,
}

impl Summary {
    pub(super) fn total(&self) -> u64 {
        self.sizes.values().sum()
    }
}
