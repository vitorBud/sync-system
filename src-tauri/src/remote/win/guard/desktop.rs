//! As áreas de trabalho do Windows. A de login e a dos avisos são separadas da área da pessoa, e
//! cada thread enxerga uma de cada vez.

use std::{
    io, mem, ptr,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{GENERIC_ALL, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
        SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CENTER,
        DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, PAINTSTRUCT, TRANSPARENT,
    },
    System::{
        LibraryLoader::GetModuleHandleW,
        StationsAndDesktops::{
            CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, SetThreadDesktop, HDESK,
            UOI_NAME,
        },
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetSystemMetrics, IsWindowVisible, PeekMessageW, RegisterClassW, SetWindowPos,
        HWND_TOPMOST, MSG, PM_REMOVE, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    },
};

use super::wide;

/// A área que está recebendo o mouse e o teclado agora.
pub(super) struct Desktop(HDESK);
unsafe impl Send for Desktop {}

impl Desktop {
    pub(super) fn input() -> io::Result<Self> {
        let desktop = unsafe { OpenInputDesktop(0, 0, GENERIC_ALL) };
        if desktop.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(desktop))
    }

    pub(super) fn name(&self) -> String {
        let mut name = [0u16; 128];
        let mut size = 0;
        let read = unsafe {
            GetUserObjectInformationW(
                self.0.cast(),
                UOI_NAME,
                name.as_mut_ptr().cast(),
                mem::size_of_val(&name) as u32,
                &mut size,
            )
        };
        if read == 0 {
            return String::new();
        }
        let end = name
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(name.len());
        String::from_utf16_lossy(&name[..end])
    }

    /// A partir daqui, esta thread vê e mexe nesta área. Só vale antes de ela criar janelas.
    pub(super) fn enter(&self) -> io::Result<()> {
        if unsafe { SetThreadDesktop(self.0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // Falha enquanto uma thread ainda a usa. O fim do processo libera o resto.
        unsafe { CloseDesktop(self.0) };
    }
}

/// `None` durante uma troca, quando nenhuma área responde.
pub(super) fn current() -> Option<String> {
    Desktop::input().ok().map(|desktop| desktop.name())
}

/// Uma faixa que diz a quem está na frente do computador que a tela está sendo vista. Aparece
/// onde o aviso do SYNC da pessoa não chega. Um clique encerra a sessão.
pub(super) struct Banner {
    over: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

const TEXT: &str = "SYNC: tela vista por outro computador · Clique para encerrar / Click to stop";
const CLICKED: u32 = 0x8001;

unsafe extern "system" fn answer(window: HWND, kind: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match kind {
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = mem::zeroed();
            let paper = BeginPaint(window, &mut paint);
            let mut area: RECT = mem::zeroed();
            GetClientRect(window, &mut area);
            let brush = CreateSolidBrush(0x0026_1D1A);
            FillRect(paper, &area, brush);
            DeleteObject(brush);
            let font = CreateFontW(
                -(area.bottom * 2 / 5),
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let before = SelectObject(paper, font);
            SetBkMode(paper, TRANSPARENT as i32);
            SetTextColor(paper, 0x00FF_FFFF);
            let text = wide(TEXT);
            DrawTextW(
                paper,
                text.as_ptr(),
                text.len() as i32 - 1,
                &mut area,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SelectObject(paper, before);
            DeleteObject(font);
            EndPaint(window, &paint);
            0
        }
        WM_LBUTTONUP => {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, CLICKED, 0, 0);
            0
        }
        _ => DefWindowProcW(window, kind, w, l),
    }
}

impl Banner {
    /// Só volta com a faixa visível.
    pub(super) fn show(stop: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (over, ended) = mpsc::channel::<()>();
        let (sender, shown) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("sync-guard-banner".into())
            .spawn(move || unsafe {
                let window = Desktop::input().and_then(|desktop| {
                    desktop.enter()?;
                    // A área fica em uso até a thread terminar.
                    mem::forget(desktop);
                    open()
                });
                let window = match window {
                    Ok(window) => window,
                    Err(problem) => {
                        let _ = sender.send(Err(problem));
                        return;
                    }
                };
                let mut message: MSG = mem::zeroed();
                let mut told = false;
                loop {
                    while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if message.message == CLICKED {
                            stop();
                        } else {
                            DispatchMessageW(&message);
                        }
                    }
                    if !told {
                        told = true;
                        let _ = sender.send(if IsWindowVisible(window) != 0 {
                            Ok(())
                        } else {
                            Err(io::ErrorKind::NotFound.into())
                        });
                    }
                    match ended.recv_timeout(Duration::from_millis(40)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        _ => break,
                    }
                }
                DestroyWindow(window);
            })?;
        let banner = Self {
            over,
            thread: Some(thread),
        };
        shown
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        Ok(banner)
    }
}

unsafe fn open() -> io::Result<HWND> {
    let class = wide("SyncGuardBanner");
    let instance = GetModuleHandleW(ptr::null());
    let about = WNDCLASSW {
        lpfnWndProc: Some(answer),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        ..mem::zeroed()
    };
    // Falha quando a classe já existe, e então ela serve.
    RegisterClassW(&about);
    let screen = GetSystemMetrics(SM_CXSCREEN).max(640);
    let height = (screen / 60).clamp(30, 64);
    let width = (height * 22).min(screen);
    let window = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        wide(TEXT).as_ptr(),
        WS_POPUP,
        (screen - width) / 2,
        0,
        width,
        height,
        ptr::null_mut(),
        ptr::null_mut(),
        instance,
        ptr::null(),
    );
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, flags);
    Ok(window)
}

impl Drop for Banner {
    fn drop(&mut self) {
        let _ = self.over.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
