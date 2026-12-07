use std::path::Path;
use std::{mem::size_of, ptr};

use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        RemoteDesktop::{
            WTSActive, WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
            WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_UNLOCK,
        },
        SystemInformation::GetTickCount,
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

use super::{Application, Sample};

fn session_unlocked() -> Option<bool> {
    let mut info = ptr::null_mut();
    let mut bytes = 0;
    // WTS returns a buffer allocated by the OS. Its size and level determine whether the union may be read.
    unsafe {
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut bytes,
        ) == 0
            || info.is_null()
        {
            return None;
        }
        let result = if bytes as usize >= size_of::<WTSINFOEXW>() {
            let info = &*info.cast::<WTSINFOEXW>();
            (info.Level == 1).then(|| {
                let session = info.Data.WTSInfoExLevel1;
                session.SessionState == WTSActive
                    && session.SessionFlags == WTS_SESSIONSTATE_UNLOCK as i32
            })
        } else {
            None
        };
        WTSFreeMemory(info.cast());
        result
    }
}

pub(in crate::memory::collectors) fn sample() -> Sample {
    match session_unlocked() {
        Some(true) => {}
        Some(false) => return Sample::Idle,
        None => return Sample::PermissionRequired,
    }
    // The process is used only to resolve the executable basename. No title or command line is queried.
    unsafe {
        let mut input = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut input) == 0 {
            return Sample::PermissionRequired;
        }
        let idle = i64::from(GetTickCount().wrapping_sub(input.dwTime));
        let window = GetForegroundWindow();
        if window.is_null() {
            return Sample::Idle;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return Sample::Idle;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Sample::Idle;
        }
        let mut image = [0u16; 1024];
        let mut len = image.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return Sample::Idle;
        }
        let path = String::from_utf16_lossy(&image[..len as usize]);
        let Some(key) = Path::new(&path).file_name().and_then(|name| name.to_str()) else {
            return Sample::Idle;
        };
        let name = key
            .get(..key.len().saturating_sub(4))
            .filter(|_| key.to_ascii_lowercase().ends_with(".exe"))
            .unwrap_or(key);
        Application::new(key, name, "windows").map_or(Sample::Idle, |app| Sample::Active(app, idle))
    }
}
