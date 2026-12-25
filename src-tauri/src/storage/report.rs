//! O que outro computador da pessoa pode ver: só totais. Nenhum nome de arquivo, pasta ou disco.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    disk::Space,
    found::{Group, Sizes},
    store::Tally,
    Overview, Problem, Storage,
};

const DISKS: usize = 32;
const LARGEST: u64 = 1 << 60;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Report {
    /// Vazio quando ainda não houve análise. O espaço dos discos é o de agora.
    pub(crate) analyzed_at_utc_ms: Option<i64>,
    pub(crate) disks: Vec<Space>,
    pub(crate) sizes: Sizes,
    pub(crate) groups: BTreeMap<Group, Tally>,
}

impl Report {
    /// Números que um computador de verdade poderia ter. O que chega de fora passa por aqui.
    pub(crate) fn plausible(&self, now_utc_ms: i64) -> bool {
        self.disks.len() <= DISKS
            && self
                .disks
                .iter()
                .all(|disk| disk.free <= disk.total && disk.total <= LARGEST)
            && self.sizes.values().all(|bytes| *bytes <= LARGEST)
            && self
                .groups
                .values()
                .all(|tally| tally.used <= LARGEST && tally.frees <= tally.used)
            && self
                .analyzed_at_utc_ms
                // Os relógios podem ter até um dia de diferença.
                .is_none_or(|at| at > 0 && at <= now_utc_ms.saturating_add(86_400_000))
    }
}

impl From<Overview> for Report {
    fn from(overview: Overview) -> Self {
        let mut report = Self {
            disks: overview.disks,
            ..Self::default()
        };
        report.disks.truncate(DISKS);
        if let Some(analysis) = overview.analysis {
            report.analyzed_at_utc_ms = Some(analysis.at_utc_ms);
            report.sizes = analysis.sizes;
            report.groups = analysis.groups;
        }
        report
    }
}

impl Storage {
    pub(crate) fn report(&self) -> Result<Report, Problem> {
        self.overview().map(Into::into)
    }
}
