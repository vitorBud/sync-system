//! A lista de programas instalados que o Windows mantém. GOG, Ubisoft, EA e Battle.net
//! registram os jogos nela.

use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub(super) struct Program {
    pub(super) key: String,
    pub(super) name: Option<String>,
    pub(super) folder: Option<PathBuf>,
    pub(super) uninstall: Option<String>,
    pub(super) size_bytes: Option<u64>,
}

#[cfg(windows)]
pub(super) fn installed() -> Vec<Program> {
    use crate::core::registry::{Key, UNINSTALL, UNINSTALL_PATH};
    UNINSTALL
        .into_iter()
        .filter_map(|(view, _)| Key::open(view, UNINSTALL_PATH))
        .flat_map(|group| {
            group
                .children(4_000)
                .map(|(key, item)| Program {
                    key,
                    name: item.text("DisplayName"),
                    folder: item
                        .text("InstallLocation")
                        .map(|path| PathBuf::from(path.trim_matches('"').replace('/', "\\"))),
                    uninstall: item.text("UninstallString"),
                    // O Windows guarda em kilobytes.
                    size_bytes: item
                        .number("EstimatedSize")
                        .filter(|size| *size > 0)
                        .map(|size| u64::from(size) * 1024),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(not(windows))]
pub(super) fn installed() -> Vec<Program> {
    Vec::new()
}
