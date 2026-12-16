use std::{mem::size_of, ptr};
use windows_sys::Win32::System::RemoteDesktop::{
    WTSActive, WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_UNLOCK,
};

pub(crate) fn session_unlocked() -> Option<bool> {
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
