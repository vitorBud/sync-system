//! A senha para entrar sem ninguém aceitar. Fica no computador que será visto, só como um
//! resumo com sal que custa caro para testar. Quem entra a digita a cada sessão, e ela viaja só
//! dentro da conexão já autenticada com o par.

use std::{fmt, io};

use argon2::{Algorithm, Argon2, Params, Version};
use icu_normalizer::ComposingNormalizerBorrowed;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::wire::Answer;

const SALT: usize = 16;
const HASH: usize = 32;
/// Primeiro byte do que fica guardado. Outros custos no futuro usam outro número.
const FORMAT: u8 = 1;
/// 64 MiB e três passadas, uma das opções recomendadas na RFC 9106.
const COST: (u32, u32, u32) = (64 * 1024, 3, 1);
const SHORTEST: usize = 10;
const LONGEST: usize = 128;
const DIFFERENT: usize = 5;
/// O começo de quase toda lista de senhas mais usadas.
const COMMON: [&str; 6] = ["12345", "54321", "qwert", "asdfg", "senha", "passw"];

/// Erros seguidos antes da primeira pausa.
const FREE: u32 = 5;
const PAUSE: i64 = 15 * 60 * 1000;
const LONG_PAUSE: i64 = 60 * 60 * 1000;

/// Uma senha digitada. Nunca aparece em registro ou mensagem de erro, e a memória dela é limpa.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct Secret(Zeroizing<String>);

impl fmt::Debug for Secret {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Secret(…)")
    }
}

impl Secret {
    #[cfg(test)]
    pub(crate) fn new(text: &str) -> Self {
        Self(Zeroizing::new(text.to_owned()))
    }

    /// O macOS e o Windows podem escrever a mesma letra com acento de formas diferentes.
    fn text(&self) -> Zeroizing<String> {
        Zeroizing::new(
            ComposingNormalizerBorrowed::new_nfc()
                .normalize(&self.0)
                .into_owned(),
        )
    }

    fn strong(&self) -> bool {
        let text = self.text();
        let lower = Zeroizing::new(text.to_lowercase());
        let mut letters: Vec<char> = text.chars().collect();
        let long = (SHORTEST..=LONGEST).contains(&letters.len());
        letters.sort_unstable();
        letters.dedup();
        long && letters.len() >= DIFFERENT
            && !text.chars().any(char::is_control)
            && !COMMON.iter().any(|common| lower.contains(common))
    }

    fn hash(&self, salt: &[u8]) -> io::Result<Zeroizing<[u8; HASH]>> {
        let (memory, passes, lanes) = COST;
        let params =
            Params::new(memory, passes, lanes, Some(HASH)).map_err(|_| io::ErrorKind::Other)?;
        let mut out = Zeroizing::new([0; HASH]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(self.text().as_bytes(), salt, out.as_mut_slice())
            .map_err(|_| io::ErrorKind::Other)?;
        Ok(out)
    }

    /// O que pode ser guardado. `InvalidData` quando a senha é fraca demais.
    pub(crate) fn seal(&self) -> io::Result<Vec<u8>> {
        if !self.strong() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut salt = [0; SALT];
        SystemRandom::new()
            .fill(&mut salt)
            .map_err(|_| io::ErrorKind::Other)?;
        let mut sealed = vec![FORMAT];
        sealed.extend(salt);
        sealed.extend(self.hash(&salt)?.as_slice());
        Ok(sealed)
    }

    /// Um erro quer dizer que não deu para conferir, e não que a senha está errada.
    pub(crate) fn opens(&self, sealed: &[u8]) -> io::Result<bool> {
        if !self::sealed(sealed) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if self.0.chars().count() > LONGEST * 4 {
            return Ok(false);
        }
        let (salt, expected) = sealed[1..].split_at(SALT);
        let found = self.hash(salt)?;
        // Compara tudo, sem parar no primeiro byte diferente.
        let different = found
            .iter()
            .zip(expected)
            .fold(0, |different, (a, b)| different | (a ^ b));
        Ok(different == 0)
    }
}

/// Tem a forma do que `Secret::seal` devolve?
pub(crate) fn sealed(data: &[u8]) -> bool {
    data.len() == 1 + SALT + HASH && data[0] == FORMAT
}

/// Até quando nenhuma senha é testada depois de `failures` erros seguidos.
pub(crate) fn pause_after(failures: u32, now: i64) -> Option<i64> {
    match failures {
        0..FREE => None,
        FREE => Some(now + PAUSE),
        _ => Some(now + LONG_PAUSE),
    }
}

/// Quanto falta da pausa. Um relógio atrasado depois não a transforma em dias.
pub(crate) fn waiting(until: Option<i64>, now: i64) -> Option<i64> {
    until
        .map(|until| (until - now).min(LONG_PAUSE))
        .filter(|left| *left > 0)
}

/// O que dizer a quem errou.
pub(crate) fn refusal(failures: u32, left_ms: Option<i64>) -> Answer {
    match left_ms {
        Some(left) => Answer::PasswordPaused {
            minutes: (left.max(0) as u64).div_ceil(60_000) as u32,
        },
        None => Answer::WrongPassword {
            left: FREE.saturating_sub(failures),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_password_opens_and_nothing_reveals_it() {
        let secret = Secret::new("Café-na-varanda 7");
        let (one, other) = (secret.seal().unwrap(), secret.seal().unwrap());
        assert_ne!(one, other);
        assert!(secret.opens(&one).unwrap() && secret.opens(&other).unwrap());
        // A mesma senha digitada com o acento separado, como o macOS pode fazer.
        assert!(Secret::new("Cafe\u{301}-na-varanda 7").opens(&one).unwrap());
        for wrong in ["", "café-na-varanda 7", "Café-na-varanda 7 "] {
            assert!(!Secret::new(wrong).opens(&one).unwrap(), "{wrong}");
        }
        assert!(!format!("{secret:?}").contains("varanda"));
        assert!(!String::from_utf8_lossy(&one).contains("varanda"));
        // Um registro danificado é uma falha, e não uma senha errada.
        assert!(secret.opens(&one[..20]).is_err());
        assert!(secret.opens(&[]).is_err());
    }

    #[test]
    fn weak_passwords_are_refused() {
        for weak in [
            "",
            "curta7!",
            "aaaaaaaaaaaa",
            "abababababab",
            "1234567890",
            "minhasenha9",
            "PassWord-2027",
            "com\nquebra-de-linha",
        ] {
            let problem = Secret::new(weak).seal().unwrap_err();
            assert_eq!(problem.kind(), io::ErrorKind::InvalidData, "{weak}");
        }
        assert!(Secret::new(&"ab-cd".repeat(26)).seal().is_err());
    }

    #[test]
    fn repeated_mistakes_make_the_next_try_wait() {
        assert_eq!(pause_after(4, 0), None);
        assert_eq!(pause_after(5, 10), Some(10 + PAUSE));
        assert_eq!(pause_after(6, 10), Some(10 + LONG_PAUSE));
        assert_eq!(waiting(Some(100), 40), Some(60));
        assert_eq!(waiting(Some(100), 100), None);
        assert_eq!(waiting(Some(i64::MAX), 0), Some(LONG_PAUSE));
        assert_eq!(refusal(2, None), Answer::WrongPassword { left: 3 });
        assert_eq!(
            refusal(5, Some(60_001)),
            Answer::PasswordPaused { minutes: 2 }
        );
    }
}
