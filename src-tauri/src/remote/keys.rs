//! Teclas aceitas numa sessão, pela posição no teclado. Quem não está aqui é recusado: energia,
//! volume, mídia e as teclas próprias de cada fabricante.

/// Nome de `KeyboardEvent.code`, código virtual do macOS e código de varredura do Windows. Os
/// códigos estendidos do Windows vêm com `0xE0` no byte alto.
const KEYS: &[(&str, u16, u16)] = &[
    ("AltLeft", 0x3A, 0x38),
    ("AltRight", 0x3D, 0xE038),
    ("ArrowDown", 0x7D, 0xE050),
    ("ArrowLeft", 0x7B, 0xE04B),
    ("ArrowRight", 0x7C, 0xE04D),
    ("ArrowUp", 0x7E, 0xE048),
    ("Backquote", 0x32, 0x29),
    ("Backslash", 0x2A, 0x2B),
    ("Backspace", 0x33, 0x0E),
    ("BracketLeft", 0x21, 0x1A),
    ("BracketRight", 0x1E, 0x1B),
    ("CapsLock", 0x39, 0x3A),
    ("Comma", 0x2B, 0x33),
    ("ContextMenu", 0x6E, 0xE05D),
    ("ControlLeft", 0x3B, 0x1D),
    ("ControlRight", 0x3E, 0xE01D),
    ("Delete", 0x75, 0xE053),
    ("Digit0", 0x1D, 0x0B),
    ("Digit1", 0x12, 0x02),
    ("Digit2", 0x13, 0x03),
    ("Digit3", 0x14, 0x04),
    ("Digit4", 0x15, 0x05),
    ("Digit5", 0x17, 0x06),
    ("Digit6", 0x16, 0x07),
    ("Digit7", 0x1A, 0x08),
    ("Digit8", 0x1C, 0x09),
    ("Digit9", 0x19, 0x0A),
    ("End", 0x77, 0xE04F),
    ("Enter", 0x24, 0x1C),
    ("Equal", 0x18, 0x0D),
    ("Escape", 0x35, 0x01),
    ("F1", 0x7A, 0x3B),
    ("F10", 0x6D, 0x44),
    ("F11", 0x67, 0x57),
    ("F12", 0x6F, 0x58),
    ("F2", 0x78, 0x3C),
    ("F3", 0x63, 0x3D),
    ("F4", 0x76, 0x3E),
    ("F5", 0x60, 0x3F),
    ("F6", 0x61, 0x40),
    ("F7", 0x62, 0x41),
    ("F8", 0x64, 0x42),
    ("F9", 0x65, 0x43),
    ("Home", 0x73, 0xE047),
    ("Insert", 0x72, 0xE052),
    ("IntlBackslash", 0x0A, 0x56),
    ("IntlRo", 0x5E, 0x73),
    ("IntlYen", 0x5D, 0x7D),
    ("KeyA", 0x00, 0x1E),
    ("KeyB", 0x0B, 0x30),
    ("KeyC", 0x08, 0x2E),
    ("KeyD", 0x02, 0x20),
    ("KeyE", 0x0E, 0x12),
    ("KeyF", 0x03, 0x21),
    ("KeyG", 0x05, 0x22),
    ("KeyH", 0x04, 0x23),
    ("KeyI", 0x22, 0x17),
    ("KeyJ", 0x26, 0x24),
    ("KeyK", 0x28, 0x25),
    ("KeyL", 0x25, 0x26),
    ("KeyM", 0x2E, 0x32),
    ("KeyN", 0x2D, 0x31),
    ("KeyO", 0x1F, 0x18),
    ("KeyP", 0x23, 0x19),
    ("KeyQ", 0x0C, 0x10),
    ("KeyR", 0x0F, 0x13),
    ("KeyS", 0x01, 0x1F),
    ("KeyT", 0x11, 0x14),
    ("KeyU", 0x20, 0x16),
    ("KeyV", 0x09, 0x2F),
    ("KeyW", 0x0D, 0x11),
    ("KeyX", 0x07, 0x2D),
    ("KeyY", 0x10, 0x15),
    ("KeyZ", 0x06, 0x2C),
    ("MetaLeft", 0x37, 0xE05B),
    ("MetaRight", 0x36, 0xE05C),
    ("Minus", 0x1B, 0x0C),
    ("NumLock", 0x47, 0xE045),
    ("Numpad0", 0x52, 0x52),
    ("Numpad1", 0x53, 0x4F),
    ("Numpad2", 0x54, 0x50),
    ("Numpad3", 0x55, 0x51),
    ("Numpad4", 0x56, 0x4B),
    ("Numpad5", 0x57, 0x4C),
    ("Numpad6", 0x58, 0x4D),
    ("Numpad7", 0x59, 0x47),
    ("Numpad8", 0x5B, 0x48),
    ("Numpad9", 0x5C, 0x49),
    ("NumpadAdd", 0x45, 0x4E),
    ("NumpadComma", 0x5F, 0x7E),
    ("NumpadDecimal", 0x41, 0x53),
    ("NumpadDivide", 0x4B, 0xE035),
    ("NumpadEnter", 0x4C, 0xE01C),
    ("NumpadEqual", 0x51, 0x59),
    ("NumpadMultiply", 0x43, 0x37),
    ("NumpadSubtract", 0x4E, 0x4A),
    ("PageDown", 0x79, 0xE051),
    ("PageUp", 0x74, 0xE049),
    ("Period", 0x2F, 0x34),
    ("PrintScreen", 0x69, 0xE037),
    ("Quote", 0x27, 0x28),
    ("Semicolon", 0x29, 0x27),
    ("ShiftLeft", 0x38, 0x2A),
    ("ShiftRight", 0x3C, 0x36),
    ("Slash", 0x2C, 0x35),
    ("Space", 0x31, 0x39),
    ("Tab", 0x30, 0x0F),
];

fn find(code: &str) -> Option<&'static (&'static str, u16, u16)> {
    KEYS.binary_search_by(|(name, ..)| (*name).cmp(code))
        .ok()
        .map(|index| &KEYS[index])
}

pub(super) fn known(code: &str) -> bool {
    find(code).is_some()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn mac(code: &str) -> Option<u16> {
    find(code).map(|key| key.1)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(super) fn windows(code: &str) -> Option<u16> {
    find(code).map(|key| key.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_once_on_each_system() {
        assert!(KEYS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for index in [1, 2] {
            let mut codes: Vec<_> = KEYS
                .iter()
                .map(|key| if index == 1 { key.1 } else { key.2 })
                .collect();
            codes.sort_unstable();
            codes.dedup();
            assert_eq!(codes.len(), KEYS.len());
        }
        assert_eq!((mac("KeyA"), windows("ArrowLeft")), (Some(0), Some(0xE04B)));
        assert!(!known("Power") && !known(""));
    }
}
