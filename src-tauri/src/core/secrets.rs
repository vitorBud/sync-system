//! Segredos no cofre do sistema: DPAPI no Windows e Keychain no macOS. Só o Rust lê o valor.

use std::{io, path::Path};
use zeroize::Zeroizing;

/// Cabe a chave do Connect e os tokens de uma conta.
const LIMIT: usize = 32 * 1024;

/// Onde um segredo fica. No Windows, num arquivo protegido por DPAPI; no macOS, num item do
/// Keychain. `binding` impede abrir o arquivo de um segredo no lugar de outro.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Slot<'a> {
    pub(crate) directory: &'a Path,
    pub(crate) file: &'a str,
    pub(crate) binding: &'a str,
    pub(crate) service: &'a str,
    pub(crate) account: &'a str,
}

pub(crate) enum Stored {
    Value(Zeroizing<Vec<u8>>),
    /// O segredo está íntegro no disco, mas foi protegido para outra conta ou instalação.
    #[cfg_attr(not(windows), allow(dead_code))]
    Unreadable,
}

impl Slot<'_> {
    pub(crate) fn load(&self) -> io::Result<Option<Stored>> {
        platform::load(self)
    }

    /// Guarda sem trocar um segredo que já existe.
    pub(crate) fn create(&self, value: &[u8]) -> io::Result<()> {
        platform::save(self, value, false)
    }

    pub(crate) fn replace(&self, value: &[u8]) -> io::Result<()> {
        platform::save(self, value, true)
    }

    pub(crate) fn remove(&self) -> io::Result<()> {
        platform::remove(self)
    }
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

    fn dpapi(data: &[u8], entropy: &str, encrypt: bool) -> io::Result<Zeroizing<Vec<u8>>> {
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
        let result = (raw.len() <= LIMIT).then(|| Zeroizing::new(raw.to_vec()));
        raw.zeroize();
        unsafe { windows_sys::Win32::Foundation::LocalFree(output.data.cast()) };
        result.ok_or_else(|| io::Error::other("invalid protected secret"))
    }

    pub(super) fn load(slot: &Slot<'_>) -> io::Result<Option<Stored>> {
        let path = slot.directory.join(slot.file);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.is_file()
            || metadata.file_attributes() & 0x400 != 0
            || metadata.len() > LIMIT as u64
        {
            return Err(io::Error::other("invalid protected secret"));
        }
        Ok(Some(match dpapi(&fs::read(path)?, slot.binding, false) {
            Ok(value) => Stored::Value(value),
            Err(_) => Stored::Unreadable,
        }))
    }

    pub(super) fn remove(slot: &Slot<'_>) -> io::Result<()> {
        match fs::remove_file(slot.directory.join(slot.file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub(super) fn save(slot: &Slot<'_>, value: &[u8], replace: bool) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(slot.directory)?;
        file.write_all(&dpapi(value, slot.binding, true)?)?;
        file.as_file().sync_all()?;
        let path = slot.directory.join(slot.file);
        if replace {
            return file.persist(path).map(|_| ()).map_err(|error| error.error);
        }
        match file.persist_noclobber(path) {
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

    const MISSING: i32 = -25300;
    const DUPLICATE: i32 = -25299;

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
        fn SecKeychainItemDelete(item: *mut c_void) -> i32;
        fn SecKeychainItemModifyAttributesAndData(
            item: *mut c_void,
            attributes: *const c_void,
            len: u32,
            data: *const c_void,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(value: *const c_void);
    }

    fn unavailable() -> io::Error {
        io::Error::other("login keychain unavailable")
    }

    struct Item(*mut c_void);
    impl Drop for Item {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    fn find(slot: &Slot<'_>) -> io::Result<Option<Item>> {
        let mut item = ptr::null_mut();
        let status = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null(),
                slot.service.len() as u32,
                slot.service.as_ptr(),
                slot.account.len() as u32,
                slot.account.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item,
            )
        };
        match status {
            0 if !item.is_null() => Ok(Some(Item(item))),
            MISSING => Ok(None),
            _ => Err(unavailable()),
        }
    }

    pub(super) fn load(slot: &Slot<'_>) -> io::Result<Option<Stored>> {
        let (mut size, mut data) = (0, ptr::null_mut());
        let status = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null(),
                slot.service.len() as u32,
                slot.service.as_ptr(),
                slot.account.len() as u32,
                slot.account.as_ptr(),
                &mut size,
                &mut data,
                ptr::null_mut(),
            )
        };
        if status == MISSING {
            return Ok(None);
        }
        if status != 0 || data.is_null() {
            return Err(unavailable());
        }
        let value = (size as usize <= LIMIT).then(|| {
            Zeroizing::new(unsafe {
                std::slice::from_raw_parts(data.cast::<u8>(), size as usize).to_vec()
            })
        });
        unsafe {
            SecKeychainItemFreeContent(ptr::null_mut(), data);
        }
        value
            .map(|value| Some(Stored::Value(value)))
            .ok_or_else(|| io::Error::other("invalid keychain secret"))
    }

    pub(super) fn remove(slot: &Slot<'_>) -> io::Result<()> {
        match find(slot)? {
            Some(item) if unsafe { SecKeychainItemDelete(item.0) } != 0 => Err(unavailable()),
            _ => Ok(()),
        }
    }

    pub(super) fn save(slot: &Slot<'_>, value: &[u8], replace: bool) -> io::Result<()> {
        if replace {
            if let Some(item) = find(slot)? {
                let status = unsafe {
                    SecKeychainItemModifyAttributesAndData(
                        item.0,
                        ptr::null(),
                        value.len() as u32,
                        value.as_ptr().cast(),
                    )
                };
                return if status == 0 {
                    Ok(())
                } else {
                    Err(unavailable())
                };
            }
        }
        let status = unsafe {
            SecKeychainAddGenericPassword(
                ptr::null(),
                slot.service.len() as u32,
                slot.service.as_ptr(),
                slot.account.len() as u32,
                slot.account.as_ptr(),
                value.len() as u32,
                value.as_ptr().cast(),
                ptr::null_mut(),
            )
        };
        if status == 0 || (status == DUPLICATE && !replace) {
            Ok(())
        } else {
            Err(unavailable())
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::*;

    fn unsupported() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "credential store unavailable")
    }
    pub(super) fn load(_: &Slot<'_>) -> io::Result<Option<Stored>> {
        Err(unsupported())
    }
    pub(super) fn save(_: &Slot<'_>, _: &[u8], _: bool) -> io::Result<()> {
        Err(unsupported())
    }
    pub(super) fn remove(_: &Slot<'_>) -> io::Result<()> {
        Err(unsupported())
    }
}
