//! Textos do `Info.plist` de um aplicativo do macOS. Nenhum programa é aberto.

use std::{
    ffi::{CStr, CString},
    path::Path,
};

use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool},
};

/// Lê as chaves pedidas, na mesma ordem. Links e arquivos grandes demais são recusados.
pub(crate) fn texts<const N: usize>(path: &Path, keys: [&CStr; N]) -> [Option<String>; N] {
    let mut found = [const { None }; N];
    let manifest = path.join("Contents/Info.plist");
    if !std::fs::symlink_metadata(path.join("Contents"))
        .is_ok_and(|meta| meta.is_dir() && !meta.is_symlink())
        || !std::fs::symlink_metadata(&manifest)
            .is_ok_and(|meta| meta.is_file() && !meta.is_symlink() && meta.len() <= 128 * 1024)
    {
        return found;
    }
    let Ok(path) = CString::new(path.to_string_lossy().as_bytes()) else {
        return found;
    };
    // NSBundle lê só o dicionário estático.
    objc2::rc::autoreleasepool(|_| unsafe {
        let text: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
        let bundle: *mut AnyObject = msg_send![class!(NSBundle), bundleWithPath: text];
        let dictionary: *mut AnyObject = msg_send![bundle, infoDictionary];
        for (key, found) in keys.into_iter().zip(&mut found) {
            let key: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: key.as_ptr()];
            let item: *mut AnyObject = msg_send![dictionary, objectForKey: key];
            let is_text: Bool = msg_send![item, isKindOfClass: class!(NSString)];
            if !is_text.as_bool() {
                continue;
            }
            let raw: *const std::os::raw::c_char = msg_send![item, UTF8String];
            if raw.is_null() {
                continue;
            }
            *found = CStr::from_ptr(raw)
                .to_str()
                .ok()
                .filter(|text| {
                    !text.is_empty() && text.len() <= 300 && !text.chars().any(char::is_control)
                })
                .map(str::to_owned);
        }
    });
    found
}
