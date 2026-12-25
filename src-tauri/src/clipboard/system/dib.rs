//! Conversão entre PNG e o bitmap que os aplicativos do Windows trocam. O bitmap vem de outro
//! programa, então todo tamanho é conferido antes de ler.

use std::io::Cursor;

use crate::clipboard::content::Refusal;

const HEADER: usize = 40;
const MAX_PIXELS: usize = 36_000_000;

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Bitmaps de 24 e 32 bits, que cobrem capturas e navegadores.
pub(super) fn to_png(dib: &[u8]) -> Result<Vec<u8>, Refusal> {
    let field = |at| number(dib, at).ok_or(Refusal::Unsupported);
    let header = field(0)? as usize;
    let width = field(4)? as i32;
    let height = field(8)? as i32;
    let depth = field(12)? >> 16;
    let compression = field(16)?;
    if header < HEADER || width <= 0 || height == 0 || height == i32::MIN {
        return Err(Refusal::Unsupported);
    }
    let (columns, rows) = (width as usize, height.unsigned_abs() as usize);
    if columns.saturating_mul(rows) > MAX_PIXELS {
        return Err(Refusal::TooLarge);
    }
    // BI_RGB, ou BI_BITFIELDS com as máscaras na ordem comum: azul, verde, vermelho.
    let masks = match (compression, depth) {
        (0, 24 | 32) => 0,
        (3, 32) => {
            if (field(40)?, field(44)?, field(48)?) != (0x00ff_0000, 0x0000_ff00, 0x0000_00ff) {
                return Err(Refusal::Unsupported);
            }
            // No cabeçalho simples, as máscaras vêm depois dele.
            if header == HEADER {
                12
            } else {
                0
            }
        }
        _ => return Err(Refusal::Unsupported),
    };
    let palette = field(32)? as usize;
    if palette > 256 {
        return Err(Refusal::Unsupported);
    }
    let bytes = depth as usize / 8;
    let stride = (columns * bytes).next_multiple_of(4);
    let start = header
        .checked_add(masks + palette * 4)
        .ok_or(Refusal::Unsupported)?;
    let pixels = dib
        .get(start..)
        .and_then(|rest| rest.get(..stride * rows))
        .ok_or(Refusal::Unsupported)?;
    let mut rgb = Vec::with_capacity(columns * rows * 3);
    for row in 0..rows {
        // Com altura positiva, a primeira linha guardada é a de baixo.
        let line = if height > 0 { rows - 1 - row } else { row };
        for pixel in pixels[line * stride..][..columns * bytes].chunks_exact(bytes) {
            rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, columns as u32, rows as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|_| Refusal::Unsupported)?;
    Ok(png)
}

/// Bitmap de 24 bits, com o fundo transparente em branco.
pub(super) fn from_png(png: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|_| Refusal::Unsupported)?;
    let (columns, rows) = {
        let info = reader.info();
        (info.width as usize, info.height as usize)
    };
    if columns.saturating_mul(rows) > MAX_PIXELS {
        return Err(Refusal::TooLarge);
    }
    let gray = reader.output_color_type().0 == png::ColorType::GrayscaleAlpha;
    let samples = if gray { 2 } else { 4 };
    let stride = (columns * 3).next_multiple_of(4);
    let mut dib = vec![0; HEADER + stride * rows];
    dib[0..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
    dib[4..8].copy_from_slice(&(columns as u32).to_le_bytes());
    dib[8..12].copy_from_slice(&(rows as u32).to_le_bytes());
    dib[12..16].copy_from_slice(&[1, 0, 24, 0]);
    dib[20..24].copy_from_slice(&((stride * rows) as u32).to_le_bytes());
    let mut pixels = vec![0; reader.output_buffer_size().ok_or(Refusal::TooLarge)?];
    reader
        .next_frame(&mut pixels)
        .map_err(|_| Refusal::Unsupported)?;
    for (row, line) in pixels
        .chunks_exact(columns * samples)
        .take(rows)
        .enumerate()
    {
        let target = &mut dib[HEADER + (rows - 1 - row) * stride..][..columns * 3];
        for (from, to) in line.chunks_exact(samples).zip(target.chunks_exact_mut(3)) {
            let (red, green, blue, alpha) = if gray {
                (from[0], from[0], from[0], from[1])
            } else {
                (from[0], from[1], from[2], from[3])
            };
            for (value, slot) in [blue, green, red].into_iter().zip(to) {
                let alpha = u32::from(alpha);
                *slot = ((u32::from(value) * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
        }
    }
    Ok(dib)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::content::{tests::picture, Content, Kind};

    fn pixels(png: &[u8]) -> Vec<u8> {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    }

    #[test]
    fn a_picture_survives_the_windows_format() {
        let original = picture(7, 5, 11);
        let converted = to_png(&from_png(&original).unwrap()).unwrap();
        assert_eq!(pixels(&original), pixels(&converted));
        let clean = Content::image(&converted).ok().unwrap();
        assert!(Content::checked(Kind::Image, clean.bytes().to_vec()).is_ok());
    }

    #[test]
    fn damaged_or_huge_bitmaps_are_refused() {
        let dib = from_png(&picture(7, 5, 11)).unwrap();
        for length in [0, 3, 39, HEADER, dib.len() - 1] {
            assert_eq!(to_png(&dib[..length]).err(), Some(Refusal::Unsupported));
        }
        let mut huge = dib.clone();
        huge[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
        assert_eq!(to_png(&huge).err(), Some(Refusal::TooLarge));
        let mut offset = dib;
        offset[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(to_png(&offset).err(), Some(Refusal::Unsupported));
    }
}
