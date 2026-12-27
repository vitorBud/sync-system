//! A tela que está à mostra agora, seja a da pessoa, a de login ou a de um aviso do Windows. Só
//! um processo do sistema consegue abrir as duas últimas.

use std::{
    ffi::c_void,
    io,
    mem::{self, size_of},
    ptr, slice, thread,
    time::{Duration, Instant},
};

use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct3D11::{ID3D11DeviceContext, ID3D11Texture2D, D3D11_RESOURCE_MISC_GDI_COMPATIBLE},
        Dxgi::{
            Common::{
                DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY,
                DXGI_MODE_ROTATION_UNSPECIFIED,
            },
            IDXGIOutput1, IDXGIOutputDuplication, IDXGISurface1, DXGI_ERROR_WAIT_TIMEOUT,
            DXGI_OUTDUPL_FRAME_INFO,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
        SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        CAPTUREBLT, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
    },
    UI::WindowsAndMessaging::{
        DrawIconEx, GetCursorInfo, GetIconInfo, LoadCursorW, CURSORINFO, CURSOR_SHOWING,
        CURSOR_SUPPRESSED, DI_NORMAL, ICONINFO, IDC_ARROW,
    },
};

use super::{
    capture::{device, missing, texture, Film, Press, Source},
    failed, port,
};
use crate::remote::desk::{fit, Shot};

/// Sem a placa de vídeo, copiar a tela pesa no processador.
const SLOW: Duration = Duration::from_millis(40);

/// Primeiro pela placa de vídeo. Se ela não deixar, copia pelo GDI, mais devagar.
pub(super) fn film(shot: Shot) -> io::Result<Film> {
    let port = port(shot.display)?;
    let area = port.about.DesktopCoordinates;
    let area = RECT {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };
    let whole = (
        (area.right - area.left).unsigned_abs(),
        (area.bottom - area.top).unsigned_abs(),
    );
    if whole.0 == 0 || whole.1 == 0 {
        return Err(missing());
    }
    let size = fit(whole, shot.height);
    let duplicate = || {
        let (device, context) = device(&port.adapter.cast().map_err(failed)?)?;
        let output: IDXGIOutput1 = port.output.cast().map_err(failed)?;
        let link = unsafe { output.DuplicateOutput(&device) }.map_err(failed)?;
        // Uma tela girada chega deitada. O GDI já a entrega de pé.
        let turned = unsafe { link.GetDesc() }.Rotation;
        if ![DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED].contains(&turned) {
            return Err(missing());
        }
        let misc = D3D11_RESOURCE_MISC_GDI_COMPATIBLE;
        Ok(Duplicate {
            press: Press::new(&device, &context, whole, size, shot.fps, misc)?,
            clean: texture(
                &device,
                whole,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                false,
                Default::default(),
            )?,
            context,
            link,
            area,
            seen: false,
            fresh: false,
            lost: None,
        })
    };
    // Logo depois de uma troca de tela, o Windows ainda recusa por um instante.
    let mut result = duplicate();
    for _ in 0..3 {
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
        result = duplicate();
    }
    let source: Box<dyn Source> = match result {
        Ok(duplicate) => Box::new(duplicate),
        Err(_) => Box::new(Blit::new(area, size)?),
    };
    Film::with(source, size, shot)
}

/// Desenha o ponteiro onde ele está. `scale` leva da tela para a imagem.
unsafe fn pointer(into: HDC, area: &RECT, scale: (f64, f64)) {
    let mut cursor = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        flags: 0,
        hCursor: ptr::null_mut(),
        ptScreenPos: POINT { x: 0, y: 0 },
    };
    if GetCursorInfo(&mut cursor) == 0 {
        return;
    }
    // Sem um toque no mouse daqui, o Windows não mostra o ponteiro. Quem controla de longe precisa
    // saber onde ele está.
    if cursor.flags & CURSOR_SUPPRESSED != 0 && cursor.hCursor.is_null() {
        cursor.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
    }
    if cursor.flags & (CURSOR_SHOWING | CURSOR_SUPPRESSED) == 0 || cursor.hCursor.is_null() {
        return;
    }
    let mut about: ICONINFO = mem::zeroed();
    if GetIconInfo(cursor.hCursor, &mut about) == 0 {
        return;
    }
    for bitmap in [about.hbmMask, about.hbmColor] {
        if !bitmap.is_null() {
            DeleteObject(bitmap as HGDIOBJ);
        }
    }
    let place = |at: i32, start: i32, scale: f64, hot: u32| {
        (f64::from(at - start) * scale).round() as i32 - hot as i32
    };
    DrawIconEx(
        into,
        place(cursor.ptScreenPos.x, area.left, scale.0, about.xHotspot),
        place(cursor.ptScreenPos.y, area.top, scale.1, about.yHotspot),
        cursor.hCursor,
        0,
        0,
        0,
        ptr::null_mut(),
        DI_NORMAL,
    );
}

/// Desktop Duplication: a imagem sai da placa de vídeo, sem o ponteiro.
struct Duplicate {
    press: Press,
    context: ID3D11DeviceContext,
    link: IDXGIOutputDuplication,
    /// A tela sem o ponteiro, para redesenhar quando só ele se move.
    clean: ID3D11Texture2D,
    area: RECT,
    seen: bool,
    fresh: bool,
    lost: Option<io::Error>,
}

impl Source for Duplicate {
    fn wait(&mut self, wait: Duration) {
        if self.lost.is_some() {
            return;
        }
        let mut about = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut found = None;
        let wait = wait.as_millis().max(1) as u32;
        let result = unsafe { self.link.AcquireNextFrame(wait, &mut about, &mut found) };
        match result {
            Ok(()) => {}
            Err(problem) if problem.code() == DXGI_ERROR_WAIT_TIMEOUT => return,
            // Trocou de tela protegida, de resolução ou de modo. Quem filma recomeça.
            Err(problem) => {
                self.lost = Some(failed(problem));
                return;
            }
        }
        if about.LastPresentTime != 0 || !self.seen {
            if let Some(shown) = found.and_then(|item| item.cast::<ID3D11Texture2D>().ok()) {
                unsafe { self.context.CopyResource(&self.clean, &shown) };
                (self.seen, self.fresh) = (true, true);
            }
        }
        self.fresh |= about.LastMouseUpdateTime != 0;
        let _ = unsafe { self.link.ReleaseFrame() };
    }

    fn take(&mut self, image: &mut Vec<u8>) -> io::Result<bool> {
        if let Some(problem) = self.lost.take() {
            return Err(problem);
        }
        if !self.seen || !mem::take(&mut self.fresh) {
            return Ok(false);
        }
        unsafe {
            self.context.CopyResource(&self.press.from, &self.clean);
            // Sem o ponteiro, a imagem ainda serve.
            if let Ok(surface) = self.press.from.cast::<IDXGISurface1>() {
                if let Ok(paper) = surface.GetDC(false) {
                    pointer(paper.0, &self.area, (1.0, 1.0));
                    let _ = surface.ReleaseDC(None);
                }
            }
        }
        self.press.print(image)?;
        Ok(true)
    }
}

/// Cópia pelo GDI, que funciona até sem placa de vídeo.
struct Blit {
    area: RECT,
    size: (u32, u32),
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    last: Vec<u8>,
    due: Instant,
}

impl Blit {
    fn new(area: RECT, size: (u32, u32)) -> io::Result<Self> {
        unsafe {
            let mut about: BITMAPINFO = mem::zeroed();
            about.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0 as i32,
                // Negativa: a primeira linha é a de cima.
                biHeight: -(size.1 as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..mem::zeroed()
            };
            let mut blit = Self {
                area,
                size,
                screen: GetDC(ptr::null_mut()),
                memory: ptr::null_mut(),
                bitmap: ptr::null_mut(),
                before: ptr::null_mut(),
                bits: ptr::null_mut(),
                last: Vec::new(),
                due: Instant::now(),
            };
            if blit.screen.is_null() {
                return Err(missing());
            }
            blit.memory = CreateCompatibleDC(blit.screen);
            let mut bits: *mut c_void = ptr::null_mut();
            blit.bitmap = CreateDIBSection(
                blit.screen,
                &about,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            );
            if blit.memory.is_null() || blit.bitmap.is_null() || bits.is_null() {
                return Err(missing());
            }
            blit.bits = bits.cast();
            blit.before = SelectObject(blit.memory, blit.bitmap as HGDIOBJ);
            SetStretchBltMode(blit.memory, HALFTONE);
            Ok(blit)
        }
    }
}

impl Source for Blit {
    fn wait(&mut self, wait: Duration) {
        thread::sleep(self.due.saturating_duration_since(Instant::now()).min(wait));
    }

    fn take(&mut self, image: &mut Vec<u8>) -> io::Result<bool> {
        if Instant::now() < self.due {
            return Ok(false);
        }
        self.due = Instant::now() + SLOW;
        let (width, height) = (self.size.0 as i32, self.size.1 as i32);
        let area = &self.area;
        let (wide, tall) = (area.right - area.left, area.bottom - area.top);
        let shown = unsafe {
            if StretchBlt(
                self.memory,
                0,
                0,
                width,
                height,
                self.screen,
                area.left,
                area.top,
                wide,
                tall,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            {
                return Err(missing());
            }
            let scale = (
                f64::from(width) / f64::from(wide),
                f64::from(height) / f64::from(tall),
            );
            pointer(self.memory, area, scale);
            GdiFlush();
            slice::from_raw_parts(self.bits, self.size.0 as usize * self.size.1 as usize * 4)
        };
        if self.last == shown {
            return Ok(false);
        }
        self.last.clear();
        self.last.extend_from_slice(shown);
        nv12(&self.last, self.size.0 as usize, image);
        Ok(true)
    }
}

impl Drop for Blit {
    fn drop(&mut self) {
        unsafe {
            if !self.before.is_null() {
                SelectObject(self.memory, self.before);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap as HGDIOBJ);
            }
            if !self.memory.is_null() {
                DeleteDC(self.memory);
            }
            if !self.screen.is_null() {
                ReleaseDC(ptr::null_mut(), self.screen);
            }
        }
    }
}

/// De BGRA para NV12, em BT.709 com faixa de vídeo, como a placa faz.
fn nv12(image: &[u8], width: usize, into: &mut Vec<u8>) {
    let height = image.len() / 4 / width;
    let mix = |pixel: &[u8], [r, g, b]: [i32; 3], base: i32| {
        let sum = r * i32::from(pixel[2]) + g * i32::from(pixel[1]) + b * i32::from(pixel[0]);
        (base + ((sum + (1 << 15)) >> 16)) as u8
    };
    into.clear();
    into.reserve(width * height * 3 / 2);
    into.extend(
        image
            .chunks_exact(4)
            .map(|pixel| mix(pixel, [11_966, 40_254, 4_064], 16)),
    );
    // Uma cor para cada quadrado de quatro pontos, tirada do primeiro.
    for line in image.chunks_exact(width * 4).step_by(2).take(height / 2) {
        for pixel in line.chunks_exact(8) {
            into.push(mix(pixel, [-6_596, -22_188, 28_784], 128));
            into.push(mix(pixel, [28_784, -26_144, -2_640], 128));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slow_path_makes_the_same_colors() {
        let mut image = Vec::new();
        let paint = |pixel: [u8; 4], image: &mut Vec<u8>| {
            nv12(&pixel.repeat(8), 4, image);
            assert_eq!(image.len(), 12);
            (image[0], image[8], image[9])
        };
        // Preto, branco, vermelho e azul, em azul-verde-vermelho.
        assert_eq!(paint([0, 0, 0, 255], &mut image), (16, 128, 128));
        assert_eq!(paint([255, 255, 255, 255], &mut image), (235, 128, 128));
        assert_eq!(paint([0, 0, 255, 255], &mut image), (63, 102, 240));
        assert_eq!(paint([255, 0, 0, 255], &mut image), (32, 240, 118));
    }
}
