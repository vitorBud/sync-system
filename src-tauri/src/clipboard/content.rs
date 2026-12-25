//! O que pode passar entre computadores: texto simples, um link ou uma imagem PNG. Formatação,
//! arquivos e metadados de imagem ficam de fora. Nada aqui implementa `Debug`, para o conteúdo
//! nunca chegar a um log por engano.

use std::io::Cursor;

use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_TEXT: usize = 256 * 1024;
pub(crate) const MAX_IMAGE: usize = 8 * 1024 * 1024;
/// Uma tela 8K cabe. Acima disso, um arquivo pequeno poderia ocupar memória demais ao abrir.
const MAX_PIXELS: u64 = 36_000_000;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Text,
    Link,
    Image,
}

impl Kind {
    pub(crate) fn limit(self) -> usize {
        match self {
            Self::Text | Self::Link => MAX_TEXT,
            Self::Image => MAX_IMAGE,
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Link => "link",
            Self::Image => "image",
        }
    }

    pub(super) fn from_key(key: &str) -> Option<Self> {
        [Self::Text, Self::Link, Self::Image]
            .into_iter()
            .find(|kind| kind.key() == key)
    }
}

/// Por que um conteúdo não saiu ou não entrou.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Refusal {
    Empty,
    /// O aplicativo de origem pediu que o conteúdo não fosse guardado nem compartilhado.
    Hidden,
    /// Chegou de outro computador pelo SYNC.
    Received,
    BlockedApplication,
    Secret,
    TooLarge,
    /// Arquivos, formatos desconhecidos ou uma imagem inválida.
    Unsupported,
    /// O sistema precisa da permissão da pessoa para o SYNC ler.
    NeedsPermission,
    /// Outro aplicativo estava usando a área de transferência.
    Busy,
}

#[derive(Clone)]
pub(crate) struct Content {
    kind: Kind,
    bytes: Vec<u8>,
}

impl Content {
    pub(crate) fn text(value: &str) -> Result<Self, Refusal> {
        // Windows e macOS terminam linhas de formas diferentes. A forma única evita que o mesmo
        // texto pareça novo depois de dar a volta.
        let value = value.replace("\r\n", "\n");
        if value.trim().is_empty() {
            return Err(Refusal::Empty);
        }
        if value.len() > MAX_TEXT {
            return Err(Refusal::TooLarge);
        }
        if value.contains('\0') {
            return Err(Refusal::Unsupported);
        }
        let link = value.trim();
        let (kind, value) = if is_link(link) {
            (Kind::Link, link.to_owned())
        } else {
            (Kind::Text, value)
        };
        Ok(Self {
            kind,
            bytes: value.into_bytes(),
        })
    }

    pub(crate) fn image(png: &[u8]) -> Result<Self, Refusal> {
        let bytes = without_metadata(png)?;
        if bytes.len() > MAX_IMAGE {
            return Err(Refusal::TooLarge);
        }
        Ok(Self {
            kind: Kind::Image,
            bytes,
        })
    }

    /// Conteúdo que veio de fora deste processo. Tudo é conferido de novo, sem confiar na origem.
    pub(crate) fn checked(kind: Kind, bytes: Vec<u8>) -> Result<Self, Refusal> {
        let content = match kind {
            Kind::Image => {
                let content = Self::image(&bytes)?;
                decodes(&content.bytes)?;
                content
            }
            Kind::Text | Kind::Link => {
                Self::text(std::str::from_utf8(&bytes).map_err(|_| Refusal::Unsupported)?)?
            }
        };
        if content.kind != kind || content.bytes != bytes {
            return Err(Refusal::Unsupported);
        }
        Ok(content)
    }

    pub(crate) fn kind(&self) -> Kind {
        self.kind
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn as_text(&self) -> Option<&str> {
        (self.kind != Kind::Image)
            .then(|| std::str::from_utf8(&self.bytes).ok())
            .flatten()
    }

    pub(crate) fn digest(&self) -> String {
        digest(self.kind, &self.bytes)
    }
}

pub(crate) fn digest(kind: Kind, bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut context = Context::new(&SHA256);
    context.update(kind.key().as_bytes());
    context.update(&[0]);
    context.update(bytes);
    context
        .finish()
        .as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn is_link(value: &str) -> bool {
    let lower = value.get(..8).unwrap_or(value).to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return false;
    };
    value.len() > rest
        && value.len() <= 8 * 1024
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Mantém só o que desenha a imagem. Um PNG também pode levar autor, programa, data e local.
fn without_metadata(png: &[u8]) -> Result<Vec<u8>, Refusal> {
    const KEPT: [&[u8; 4]; 9] = [
        b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"sRGB", b"gAMA", b"cHRM", b"pHYs",
    ];
    let mut rest = png
        .strip_prefix(PNG_SIGNATURE)
        .ok_or(Refusal::Unsupported)?;
    let mut clean = Vec::with_capacity(png.len().min(MAX_IMAGE + 1));
    clean.extend_from_slice(PNG_SIGNATURE);
    let mut first = true;
    loop {
        let header = rest.get(..8).ok_or(Refusal::Unsupported)?;
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let name = &header[4..8];
        let chunk = length
            .checked_add(12)
            .and_then(|size| rest.get(..size))
            .ok_or(Refusal::Unsupported)?;
        if first {
            if name != b"IHDR" || length != 13 {
                return Err(Refusal::Unsupported);
            }
            let side = |at: usize| {
                u64::from(u32::from_be_bytes([
                    chunk[at],
                    chunk[at + 1],
                    chunk[at + 2],
                    chunk[at + 3],
                ]))
            };
            let (width, height) = (side(8), side(12));
            if width == 0 || height == 0 {
                return Err(Refusal::Unsupported);
            }
            if width.saturating_mul(height) > MAX_PIXELS {
                return Err(Refusal::TooLarge);
            }
            first = false;
        }
        if KEPT.iter().any(|kept| *kept == name) {
            clean.extend_from_slice(chunk);
            if clean.len() > MAX_IMAGE {
                return Err(Refusal::TooLarge);
            }
        } else if name[0].is_ascii_uppercase() {
            // Uma parte essencial que esta versão não conhece.
            return Err(Refusal::Unsupported);
        }
        rest = &rest[chunk.len()..];
        if name == b"IEND" {
            return Ok(clean);
        }
    }
}

/// Abre a imagem inteira, linha por linha, sem guardar o resultado.
fn decodes(png: &[u8]) -> Result<(), Refusal> {
    let mut reader = png::Decoder::new(Cursor::new(png))
        .read_info()
        .map_err(|_| Refusal::Unsupported)?;
    while reader
        .next_row()
        .map_err(|_| Refusal::Unsupported)?
        .is_some()
    {}
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut crc = !0u32;
        for byte in name.iter().chain(data) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
            }
        }
        [
            &(data.len() as u32).to_be_bytes()[..],
            name,
            data,
            &(!crc).to_be_bytes(),
        ]
        .concat()
    }

    /// PNG válido, sem compressão, de `width` por `height`.
    pub(in crate::clipboard) fn picture(width: u32, height: u32, seed: u8) -> Vec<u8> {
        let pixels = (0..width * height * 3)
            .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
            .collect::<Vec<_>>();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::NoCompression);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
        bytes
    }

    /// PNG válido com exatamente `size` bytes, completado com blocos que o formato permite.
    pub(in crate::clipboard) fn picture_of(size: usize) -> Vec<u8> {
        let width = 1_600;
        let height = ((size - 40_000) / (width * 3 + 1)) as u32;
        let mut image = picture(width as u32, height, 7);
        let mut missing = size.checked_sub(image.len()).unwrap();
        let mut before = Vec::new();
        if missing % 3 != 0 {
            before.extend(chunk(b"sRGB", &[0]));
            missing -= 13;
        }
        if missing % 3 != 0 {
            before.extend(chunk(b"gAMA", &45_455u32.to_be_bytes()));
            missing -= 16;
        }
        let colors = (1..=4).find(|n| (missing - 12 - 3 * n) % 12 == 0).unwrap();
        before.extend(chunk(b"PLTE", &vec![9; 3 * colors]));
        missing -= 12 + 3 * colors;
        // IHDR ocupa 25 bytes depois da assinatura, e IEND os últimos 12.
        image.splice(33..33, before);
        let end = image.len() - 12;
        image.splice(end..end, chunk(b"IDAT", &[]).repeat(missing / 12));
        assert_eq!(image.len(), size);
        image
    }

    #[test]
    fn text_has_one_form_and_links_are_recognized() {
        let windows = Content::text("a\r\nb").ok().unwrap();
        let mac = Content::text("a\nb").ok().unwrap();
        assert_eq!(windows.digest(), mac.digest());
        assert_eq!(windows.kind(), Kind::Text);
        let link = Content::text(" https://exemplo.com/a?b=1 \n").ok().unwrap();
        assert_eq!(link.kind(), Kind::Link);
        assert_eq!(link.as_text(), Some("https://exemplo.com/a?b=1"));
        assert_eq!(
            Content::text("veja https://exemplo.com")
                .ok()
                .unwrap()
                .kind(),
            Kind::Text
        );
        assert_eq!(Content::text(" \n").err(), Some(Refusal::Empty));
        assert!(Content::text(&"é".repeat(MAX_TEXT / 2)).is_ok());
        assert_eq!(
            Content::text(&"a".repeat(MAX_TEXT + 1)).err(),
            Some(Refusal::TooLarge)
        );
    }

    #[test]
    fn an_image_loses_its_metadata_and_is_measured_at_the_limit() {
        let plain = picture(8, 8, 1);
        let mut annotated = plain.clone();
        annotated.splice(33..33, chunk(b"tEXt", b"Author\0Fulano"));
        annotated.splice(33..33, chunk(b"eXIf", b"MM\0*local"));
        let clean = Content::image(&annotated).ok().unwrap();
        assert!(clean.bytes() == plain);
        assert!(Content::checked(Kind::Image, plain.clone()).is_ok());
        // Uma origem que não limpou a imagem é recusada.
        assert_eq!(
            Content::checked(Kind::Image, annotated).err(),
            Some(Refusal::Unsupported)
        );

        assert!(Content::checked(Kind::Image, picture_of(MAX_IMAGE)).is_ok());
        assert_eq!(
            Content::image(&picture_of(MAX_IMAGE + 1)).err(),
            Some(Refusal::TooLarge)
        );
    }

    #[test]
    fn a_broken_or_huge_image_is_refused_before_it_is_opened() {
        let mut huge = picture(8, 8, 1);
        huge.splice(16..24, [0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
        assert_eq!(Content::image(&huge).err(), Some(Refusal::TooLarge));
        let image = picture(8, 8, 1);
        assert_eq!(
            Content::image(&image[..image.len() - 5]).err(),
            Some(Refusal::Unsupported)
        );
        let mut damaged = image.clone();
        damaged[60] ^= 0xff;
        assert_eq!(
            Content::checked(Kind::Image, damaged).err(),
            Some(Refusal::Unsupported)
        );
        assert_eq!(
            Content::checked(Kind::Text, vec![0xff, 0xfe]).err(),
            Some(Refusal::Unsupported)
        );
        assert_eq!(
            Content::checked(Kind::Link, b"texto comum".to_vec()).err(),
            Some(Refusal::Unsupported)
        );
    }
}
