use std::ffi::{c_char, c_void, CStr};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;

use super::{Application, Sample};

type CfObject = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGSessionCopyCurrentDictionary() -> CfObject;
    fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CfObject);
    fn CFStringCreateWithCString(
        allocator: CfObject,
        text: *const c_char,
        encoding: u32,
    ) -> CfObject;
    fn CFDictionaryGetValue(dictionary: CfObject, key: CfObject) -> CfObject;
    fn CFGetTypeID(object: CfObject) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(value: CfObject) -> u8;
}

fn flag(dictionary: CfObject, name: &CStr) -> Option<bool> {
    // The dictionary is retained by the caller. The value remains borrowed until it is released.
    unsafe {
        let key = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), 0x0800_0100);
        if key.is_null() {
            return None;
        }
        let value = CFDictionaryGetValue(dictionary, key);
        CFRelease(key);
        if value.is_null() || CFGetTypeID(value) != CFBooleanGetTypeID() {
            return None;
        }
        Some(CFBooleanGetValue(value) != 0)
    }
}

pub(in crate::memory::collectors) fn sample() -> Sample {
    // Quartz only supplies session flags and the aggregate time elapsed since the last input.
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    if session.is_null() {
        return Sample::PermissionRequired;
    }
    let active = flag(session, c"kCGSSessionOnConsoleKey") == Some(true)
        && flag(session, c"kCGSessionLoginDoneKey") != Some(false)
        && flag(session, c"CGSSessionScreenIsLocked") != Some(true);
    unsafe { CFRelease(session) };
    if !active {
        return Sample::Idle;
    }
    // Combined session state, any input type. No event tap or input content is accessed.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
    if !seconds.is_finite() || seconds < 0.0 {
        return Sample::PermissionRequired;
    }
    autoreleasepool(|_| {
        let Some(front) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return Sample::Idle;
        };
        let Some(id) = front.bundleIdentifier().map(|name| name.to_string()) else {
            return Sample::Idle;
        };
        if matches!(
            id.as_str(),
            "com.apple.loginwindow"
                | "com.apple.ScreenSaver.Engine"
                | "com.apple.ScreenSaverEngine"
        ) {
            return Sample::Idle;
        }
        let name = front
            .localizedName()
            .map(|name| name.to_string())
            .unwrap_or_else(|| id.clone());
        Application::new(&id, &name, "macos").map_or(Sample::Idle, |app| {
            Sample::Active(app, (seconds * 1000.0) as i64)
        })
    })
}
