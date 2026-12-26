//! Qual versão vale. A ordem vem de contadores de cada computador, nunca do relógio: uma versão
//! substitui a outra só quando foi feita a partir dela. Fora disso é um conflito.

use std::{cmp::Ordering, collections::BTreeMap};

use serde::{Deserialize, Serialize};

/// Quantos computadores podem ter alterado o mesmo arquivo.
const WRITERS: usize = 32;

/// Até onde cada computador contribuiu para uma versão.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct Version(BTreeMap<String, u64>);

impl Version {
    pub(super) fn valid(&self) -> bool {
        (1..=WRITERS).contains(&self.0.len())
            && self.0.iter().all(|(writer, count)| {
                valid_replica(writer) && (1..=i64::MAX as u64).contains(count)
            })
    }

    pub(super) fn of(&self, replica: &str) -> u64 {
        self.0.get(replica).copied().unwrap_or(0)
    }

    pub(super) fn with(mut self, replica: &str, count: u64) -> Self {
        self.0.insert(replica.to_owned(), count);
        self
    }

    pub(super) fn join(&self, other: &Self) -> Self {
        let mut all = self.0.clone();
        for (writer, count) in &other.0 {
            let mine = all.entry(writer.clone()).or_default();
            *mine = (*mine).max(*count);
        }
        Self(all)
    }

    /// `None` quando nenhuma das duas foi feita a partir da outra.
    fn order(&self, other: &Self) -> Option<Ordering> {
        let covers = |a: &Self, b: &Self| b.0.iter().all(|(writer, count)| a.of(writer) >= *count);
        match (covers(self, other), covers(other, self)) {
            (true, true) => Some(Ordering::Equal),
            (true, false) => Some(Ordering::Greater),
            (false, true) => Some(Ordering::Less),
            (false, false) => None,
        }
    }
}

pub(super) fn valid_replica(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// O que se sabe de um arquivo em um computador.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Known {
    pub(super) path: String,
    /// `None` depois de uma exclusão.
    pub(super) hash: Option<String>,
    pub(super) size: u64,
    pub(super) version: Version,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Step {
    /// O que há aqui já vale.
    Nothing,
    /// Mesmo conteúdo. Só junta as versões.
    Join,
    /// Mesmo conteúdo, com outro nome em maiúsculas ou acentos.
    Recase,
    Take,
    Delete,
    Conflict,
}

/// Compara o que há aqui com o que o outro computador tem. `written` é o último número que este
/// computador usou.
pub(super) fn step(local: Option<&Known>, remote: &Known, me: &str, written: u64) -> Step {
    let Some(local) = local else {
        return match remote.hash {
            // Uma versão feita aqui, de que este computador não se lembra.
            Some(_) => Step::Take,
            None => Step::Join,
        };
    };
    let order = local.version.order(&remote.version);
    if local.hash == remote.hash {
        let renamed = local.path != remote.path && local.hash.is_some();
        return match order {
            Some(Ordering::Less) if renamed => Step::Recase,
            // Os dois mudaram ao mesmo tempo. A mesma regra dos dois lados chega ao mesmo nome.
            None if renamed && remote.path < local.path => Step::Recase,
            Some(Ordering::Equal | Ordering::Greater) => Step::Nothing,
            _ => Step::Join,
        };
    }
    match order {
        Some(Ordering::Greater) => Step::Nothing,
        // O outro lado conhece versões daqui que este banco não tem. Ele foi restaurado ou é
        // antigo, então a ordem não é confiável.
        Some(Ordering::Less) if remote.version.of(me) <= written => match remote.hash {
            Some(_) => Step::Take,
            None => Step::Delete,
        },
        _ => Step::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn known(path: &str, hash: Option<&str>, counts: &[(&str, u64)]) -> Known {
        Known {
            path: path.into(),
            hash: hash.map(Into::into),
            size: 1,
            version: Version(counts.iter().map(|(w, c)| ((*w).into(), *c)).collect()),
        }
    }

    #[test]
    fn a_version_replaces_only_the_one_it_came_from() {
        let first = known("a", Some("1"), &[(A, 1)]);
        let second = known("a", Some("2"), &[(A, 2)]);
        let other = known("a", Some("3"), &[(A, 1), (B, 1)]);
        assert_eq!(step(None, &first, B, 0), Step::Take);
        assert_eq!(step(Some(&first), &second, B, 0), Step::Take);
        assert_eq!(step(Some(&second), &first, A, 2), Step::Nothing);
        assert_eq!(step(Some(&second), &other, A, 2), Step::Conflict);
        assert_eq!(step(Some(&other), &second, B, 1), Step::Conflict);
        assert_eq!(
            step(Some(&first), &known("a", None, &[(A, 1), (B, 1)]), A, 1),
            Step::Delete
        );
        assert_eq!(
            step(Some(&second), &known("a", None, &[(A, 1), (B, 1)]), A, 2),
            Step::Conflict
        );
        assert_eq!(step(None, &known("a", None, &[(A, 1)]), B, 0), Step::Join);
    }

    #[test]
    fn going_back_to_old_content_is_still_a_new_version() {
        let back = known("a", Some("1"), &[(A, 3)]);
        let taken = known("a", Some("2"), &[(A, 2)]);
        assert_eq!(step(Some(&back), &taken, A, 3), Step::Nothing);
        assert_eq!(step(Some(&taken), &back, B, 0), Step::Take);
    }

    #[test]
    fn equal_content_never_conflicts_and_names_converge() {
        let mine = known("Nota.txt", Some("1"), &[(A, 1)]);
        let theirs = known("nota.txt", Some("1"), &[(B, 1)]);
        assert_eq!(step(Some(&mine), &theirs, A, 1), Step::Join);
        assert_eq!(step(Some(&theirs), &mine, B, 1), Step::Recase);
        let renamed = known("nota.txt", Some("1"), &[(A, 2)]);
        assert_eq!(step(Some(&mine), &renamed, B, 0), Step::Recase);
        assert_eq!(step(Some(&renamed), &mine, A, 2), Step::Nothing);
        let gone = known("Nota.txt", None, &[(B, 1)]);
        assert_eq!(
            step(Some(&known("nota.txt", None, &[(A, 1)])), &gone, A, 1),
            Step::Join
        );
    }

    #[test]
    fn a_restored_database_does_not_let_an_old_version_win() {
        // Aqui o contador voltou para 1, mas o outro lado já viu a versão 5 deste computador.
        let mine = known("a", Some("novo"), &[(A, 1)]);
        let theirs = known("a", Some("velho"), &[(A, 5)]);
        assert_eq!(step(Some(&mine), &theirs, A, 1), Step::Conflict);
    }

    #[test]
    fn joining_covers_both_sides() {
        let (a, b) = (
            known("a", None, &[(A, 2), (B, 1)]).version,
            known("a", None, &[(B, 4)]).version,
        );
        let both = a.join(&b);
        assert_eq!((both.of(A), both.of(B)), (2, 4));
        assert_eq!(a.order(&b), None);
        assert_eq!(both.order(&a), Some(Ordering::Greater));
        assert!(both.valid() && !Version::default().valid());
        assert!(!Version::default().with("x", 1).valid());
        assert!(!Version::default().with(A, u64::MAX).valid());
    }
}
