use std::{io, path::Path};
use zeroize::Zeroizing;

/// A chave existe, mas não abre, ou sumiu com computadores ainda pareados. Só uma pessoa decide
/// criar outra, porque isso exige parear de novo.
#[derive(Debug)]
pub(super) struct Lost;

impl std::fmt::Display for Lost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the Connect identity is not available")
    }
}
impl std::error::Error for Lost {}

pub(super) fn is_lost(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|cause| cause.is::<Lost>())
}

fn lost() -> io::Error {
    io::Error::other(Lost)
}

/// Abre a chave deste computador. `create` só é verdadeiro quando não há pareamento a perder.
pub(super) fn load(
    directory: &Path,
    installation: &str,
    create: bool,
) -> io::Result<Zeroizing<Vec<u8>>> {
    if let Some(key) = platform::load(directory, installation)? {
        return Ok(key);
    }
    if !create {
        return Err(lost());
    }
    let document =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| io::Error::other("secure random unavailable"))?;
    platform::save(directory, installation, document.as_ref())?;
    platform::load(directory, installation)?
        .ok_or_else(|| io::Error::other("identity did not persist"))
}

/// Retira uma chave que não abre mais, para outra poder ser criada.
pub(super) fn discard(directory: &Path) -> io::Result<()> {
    platform::discard(directory)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::c_void, fs, io::Write, os::windows::fs::MetadataExt, ptr};
    use zeroize::Zeroize;

    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }

    fn dpapi(data: &[u8], installation: &str, encrypt: bool) -> io::Result<Zeroizing<Vec<u8>>> {
        let entropy = format!("SYNC Connect identity v1:{installation}");
        let input = Blob {
            size: data.len() as u32,
            data: data.as_ptr().cast_mut(),
        };
        let binding = Blob {
            size: entropy.len() as u32,
            data: entropy.as_ptr().cast_mut(),
        };
        let mut output = Blob {
            size: 0,
            data: ptr::null_mut(),
        };
        // User-scoped DPAPI with UI forbidden. DPAPI owns the output allocation.
        let result = unsafe {
            if encrypt {
                CryptProtectData(
                    &input,
                    ptr::null(),
                    &binding,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    ptr::null_mut(),
                    &binding,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    &mut output,
                )
            }
        };
        if result == 0 || output.data.is_null() {
            return Err(io::Error::last_os_error());
        }
        let raw = unsafe { std::slice::from_raw_parts_mut(output.data, output.size as usize) };
        let result = (raw.len() <= 8192).then(|| Zeroizing::new(raw.to_vec()));
        raw.zeroize();
        unsafe { windows_sys::Win32::Foundation::LocalFree(output.data.cast()) };
        result.ok_or_else(|| io::Error::other("invalid protected identity"))
    }

    pub(super) fn load(
        directory: &Path,
        installation: &str,
    ) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        let path = directory.join("connect-key.dpapi");
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 || metadata.len() > 8192 {
            return Err(io::Error::other("invalid protected identity"));
        }
        // O arquivo está íntegro no disco, mas foi protegido para outra identidade ou conta.
        dpapi(&fs::read(path)?, installation, false)
            .map(Some)
            .map_err(|_| lost())
    }

    pub(super) fn discard(directory: &Path) -> io::Result<()> {
        match fs::remove_file(directory.join("connect-key.dpapi")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub(super) fn save(directory: &Path, installation: &str, key: &[u8]) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&dpapi(key, installation, true)?)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(directory.join("connect-key.dpapi")) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error.error),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::{ffi::c_void, ptr};

    const SERVICE: &[u8] = b"com.sync.desktop.connect.identity.v1";

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecKeychainFindGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const u8,
            account_len: u32,
            account: *const u8,
            len: *mut u32,
            data: *mut *mut c_void,
            item: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainAddGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const u8,
            account_len: u32,
            account: *const u8,
            len: u32,
            data: *const c_void,
            item: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainItemFreeContent(attributes: *mut c_void, data: *mut c_void) -> i32;
    }

    pub(super) fn load(_: &Path, installation: &str) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        let (mut size, mut data) = (0, ptr::null_mut());
        let status = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null(),
                SERVICE.len() as u32,
                SERVICE.as_ptr(),
                installation.len() as u32,
                installation.as_ptr(),
                &mut size,
                &mut data,
                ptr::null_mut(),
            )
        };
        if status == -25300 {
            return Ok(None);
        }
        if status != 0 || data.is_null() {
            return Err(io::Error::other("login keychain unavailable"));
        }
        let key = (size <= 8192).then(|| {
            Zeroizing::new(unsafe {
                std::slice::from_raw_parts(data.cast::<u8>(), size as usize).to_vec()
            })
        });
        unsafe {
            SecKeychainItemFreeContent(ptr::null_mut(), data);
        }
        key.map(Some)
            .ok_or_else(|| io::Error::other("invalid keychain identity"))
    }

    /// No macOS a chave só é dada como perdida quando não está mais no chaveiro.
    pub(super) fn discard(_: &Path) -> io::Result<()> {
        Ok(())
    }

    pub(super) fn save(_: &Path, installation: &str, key: &[u8]) -> io::Result<()> {
        let status = unsafe {
            SecKeychainAddGenericPassword(
                ptr::null(),
                SERVICE.len() as u32,
                SERVICE.as_ptr(),
                installation.len() as u32,
                installation.as_ptr(),
                key.len() as u32,
                key.as_ptr().cast(),
                ptr::null_mut(),
            )
        };
        if matches!(status, 0 | -25299) {
            Ok(())
        } else {
            Err(io::Error::other("login keychain unavailable"))
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::*;
    pub(super) fn load(_: &Path, _: &str) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "credential store unavailable",
        ))
    }
    pub(super) fn save(_: &Path, _: &str, _: &[u8]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "credential store unavailable",
        ))
    }
    pub(super) fn discard(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
