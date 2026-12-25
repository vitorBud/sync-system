use std::{ffi::c_void, path::Path, ptr, slice, sync::OnceLock, thread, time::Duration};

use windows_sys::Win32::{
    Foundation::{CloseHandle, GlobalFree, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        DataExchange::{
            AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
            GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
            OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
        },
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT},
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
        GetForegroundWindow, GetMessageW, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible, SetWindowLongPtrW, GWLP_WNDPROC, HWND_MESSAGE, MSG, WM_CLIPBOARDUPDATE,
    },
};

use super::{dib, Access, Application, Bell, Board, Capture};
use crate::clipboard::content::{Content, Kind, Refusal, MAX_TEXT};

const MAX_RAW: usize = 160 * 1024 * 1024;

struct Formats {
    /// A presença já basta, qualquer que seja o valor.
    exclude: u32,
    history: u32,
    cloud: u32,
    png: u32,
    /// Marca o que o SYNC trouxe de outro computador.
    mine: u32,
}

fn formats() -> &'static Formats {
    static FORMATS: OnceLock<Formats> = OnceLock::new();
    FORMATS.get_or_init(|| {
        let register = |name: &str| {
            let name = name.encode_utf16().chain([0]).collect::<Vec<_>>();
            unsafe { RegisterClipboardFormatW(name.as_ptr()) }
        };
        Formats {
            exclude: register("ExcludeClipboardContentFromMonitorProcessing"),
            history: register("CanIncludeInClipboardHistory"),
            cloud: register("CanUploadToCloudClipboard"),
            png: register("PNG"),
            mine: register("SYNC System Received"),
        }
    })
}

/// Janela que nunca aparece. Vale enquanto existir, na linha que a criou.
struct Hidden(HWND);
impl Hidden {
    fn new() -> Option<Self> {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        (!window.is_null()).then_some(Self(window))
    }
}
impl Drop for Hidden {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

struct Open;
impl Open {
    fn new(window: HWND) -> Result<Self, Refusal> {
        // Outro aplicativo costuma soltar a área em poucos milissegundos.
        for attempt in 0..6 {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(15));
            }
            if unsafe { OpenClipboard(window) } != 0 {
                return Ok(Self);
            }
        }
        Err(Refusal::Busy)
    }

    fn data(&self, format: u32, limit: usize) -> Result<Vec<u8>, Refusal> {
        unsafe {
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return Err(Refusal::Busy);
            }
            let size = GlobalSize(handle);
            if size > limit {
                return Err(Refusal::TooLarge);
            }
            let bytes = GlobalLock(handle).cast::<u8>();
            if bytes.is_null() {
                return Err(Refusal::Busy);
            }
            let copy = slice::from_raw_parts(bytes, size).to_vec();
            GlobalUnlock(handle);
            Ok(copy)
        }
    }

    fn put(&self, format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
            if handle.is_null() {
                return false;
            }
            let target = GlobalLock(handle).cast::<u8>();
            if target.is_null() {
                GlobalFree(handle);
                return false;
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            GlobalUnlock(handle);
            // Depois de aceita, a memória passa a ser do sistema.
            if SetClipboardData(format, handle).is_null() {
                GlobalFree(handle);
                return false;
            }
            true
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn has(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) != 0 }
}

fn process_of(window: HWND) -> Option<Application> {
    if window.is_null() {
        return None;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut image = [0u16; 1024];
        let mut length = image.len() as u32;
        let found = QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length) != 0;
        CloseHandle(process);
        if !found {
            return None;
        }
        // Só o nome do executável. O caminho não é guardado.
        let path = String::from_utf16_lossy(&image[..length as usize]);
        let id = Path::new(&path).file_name()?.to_str()?.to_owned();
        let name = Path::new(&id).file_stem()?.to_str()?.to_owned();
        Some(Application { id, name })
    }
}

pub(in crate::clipboard) struct General;
impl General {
    pub(in crate::clipboard) fn new() -> Self {
        Self
    }
}

impl Board for General {
    fn change(&self) -> i64 {
        i64::from(unsafe { GetClipboardSequenceNumber() })
    }

    fn source(&self) -> Option<Application> {
        // O dono é quem copiou. Alguns aplicativos copiam sem janela.
        process_of(unsafe { GetClipboardOwner() })
            .or_else(|| process_of(unsafe { GetForegroundWindow() }))
    }

    fn access(&self) -> Access {
        Access::Allowed
    }

    fn read(&self) -> Result<Capture, Refusal> {
        let open = Open::new(ptr::null_mut())?;
        let known = formats();
        // Sem conseguir registrar os marcadores, não há como saber se o conteúdo é oculto.
        if [known.exclude, known.history, known.cloud].contains(&0) {
            return Err(Refusal::Busy);
        }
        if has(known.exclude) {
            return Err(Refusal::Hidden);
        }
        // O próprio SYNC põe o aviso da nuvem no que recebe, e a pessoa ainda pode reenviar.
        let received = has(known.mine);
        for format in [known.history, known.cloud] {
            // Zero proíbe. Um valor que não dá para ler também conta como proibição.
            if !received
                && has(format)
                && !open
                    .data(format, 64)
                    .is_ok_and(|value| value.get(..4).is_some_and(|value| value != [0; 4]))
            {
                return Err(Refusal::Hidden);
            }
        }
        if has(CF_HDROP.into()) {
            return Err(Refusal::Unsupported);
        }
        let content = if has(CF_UNICODETEXT.into()) {
            let bytes = open.data(CF_UNICODETEXT.into(), MAX_TEXT * 4)?;
            let units = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .take_while(|unit| *unit != 0)
                .collect::<Vec<_>>();
            Content::text(&String::from_utf16(&units).map_err(|_| Refusal::Unsupported)?)?
        } else if has(known.png) {
            Content::image(&open.data(known.png, MAX_RAW)?)?
        } else if has(CF_DIB.into()) {
            Content::image(&dib::to_png(&open.data(CF_DIB.into(), MAX_RAW)?)?)?
        } else {
            return Err(Refusal::Unsupported);
        };
        Ok(Capture { content, received })
    }

    fn write(&self, content: &Content, received: bool) -> Result<i64, Refusal> {
        let known = formats();
        // Preparado antes de abrir, para não segurar a área durante a conversão.
        let items = match content.as_text() {
            Some(text) => {
                let text = text.replace('\n', "\r\n");
                let bytes = text
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>();
                vec![(u32::from(CF_UNICODETEXT), bytes)]
            }
            None => {
                debug_assert!(content.kind() == Kind::Image);
                vec![
                    (known.png, content.bytes().to_vec()),
                    (CF_DIB.into(), dib::from_png(content.bytes())?),
                ]
            }
        };
        let window = Hidden::new().ok_or(Refusal::Busy)?;
        let open = Open::new(window.0)?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(Refusal::Busy);
        }
        if received {
            open.put(known.mine, &[1]);
            // O que chegou pelo SYNC não segue para a nuvem da Microsoft.
            open.put(known.cloud, &0u32.to_le_bytes());
        }
        let written = items
            .iter()
            .filter(|(format, bytes)| *format != 0 && open.put(*format, bytes))
            .count();
        drop(open);
        if written == 0 {
            return Err(Refusal::Busy);
        }
        Ok(self.change())
    }

    fn listen(&self, bell: &'static Bell) -> bool {
        static BELL: OnceLock<&'static Bell> = OnceLock::new();

        unsafe extern "system" fn handle(
            window: HWND,
            message: u32,
            first: WPARAM,
            second: LPARAM,
        ) -> LRESULT {
            if message == WM_CLIPBOARDUPDATE {
                if let Some(bell) = BELL.get() {
                    bell.ring();
                }
                return 0;
            }
            unsafe { DefWindowProcW(window, message, first, second) }
        }

        if BELL.set(bell).is_err() {
            return false;
        }
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let spawned = thread::Builder::new()
            .name("sync-clipboard-listen".into())
            .spawn(move || unsafe {
                let Some(window) = Hidden::new() else {
                    let _ = ready.send(false);
                    return;
                };
                let handler: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                    handle;
                SetWindowLongPtrW(window.0, GWLP_WNDPROC, handler as usize as isize);
                let listening = AddClipboardFormatListener(window.0) != 0;
                let _ = ready.send(listening);
                if !listening {
                    return;
                }
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
            });
        spawned.is_ok()
            && started
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or(false)
    }

    fn running(&self) -> Vec<Application> {
        unsafe extern "system" fn each(window: HWND, list: LPARAM) -> i32 {
            unsafe {
                if IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0 {
                    let list = &mut *(list as *mut Vec<Application>);
                    if let Some(app) = process_of(window) {
                        list.push(app);
                    }
                }
            }
            1
        }
        let mut list = Vec::<Application>::new();
        unsafe { EnumWindows(Some(each), (&raw mut list).cast::<c_void>() as LPARAM) };
        list
    }
}
