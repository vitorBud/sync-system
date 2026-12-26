//! Leitura do registro do Windows, sem abrir nenhum outro programa. Só lê textos e números.

use std::ptr::null_mut;

type Raw = isize;
const USER: Raw = 0x8000_0001_u32 as i32 as isize;
const MACHINE: Raw = 0x8000_0002_u32 as i32 as isize;

/// Uma raiz e a visão de 64 ou 32 bits dela.
#[derive(Clone, Copy)]
pub(crate) struct View(Raw, u32);

impl View {
    pub(crate) const USER: Self = Self(USER, 0);
    pub(crate) const MACHINE_64: Self = Self(MACHINE, 0x100);
    pub(crate) const MACHINE_32: Self = Self(MACHINE, 0x200);

    /// Identifica a origem de uma entrada. O texto é guardado pelo Índice pessoal.
    pub(crate) fn tag(self) -> String {
        format!("{}:{}", self.0, self.1)
    }
}

pub(crate) const UNINSTALL_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
pub(crate) const UNINSTALL: [(View, &str); 3] = [
    (View::MACHINE_64, "Instalação do sistema (64 bits)"),
    (View::MACHINE_32, "Instalação do sistema (32 bits)"),
    (View::USER, "Instalação do usuário"),
];

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(root: Raw, name: *const u16, options: u32, access: u32, key: *mut Raw) -> i32;
    fn RegCloseKey(key: Raw) -> i32;
    fn RegEnumKeyExW(
        key: Raw,
        index: u32,
        name: *mut u16,
        len: *mut u32,
        reserved: *mut u32,
        class: *mut u16,
        class_len: *mut u32,
        time: *mut core::ffi::c_void,
    ) -> i32;
    fn RegQueryValueExW(
        key: Raw,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        bytes: *mut u32,
    ) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) struct Key(Raw, u32);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

impl Key {
    pub(crate) fn open(view: View, path: &str) -> Option<Self> {
        Self::at(view.0, path, view.1)
    }

    fn at(root: Raw, path: &str, view: u32) -> Option<Self> {
        let mut result = 0;
        // KEY_QUERY_VALUE e KEY_ENUMERATE_SUB_KEYS. Nenhuma escrita.
        (unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, 0x0009 | view, &mut result) } == 0)
            .then_some(Self(result, view))
    }

    /// Tipo e bytes de um valor que cabe em `output`.
    fn value(&self, name: &str, output: &mut [u16]) -> Option<(u32, usize)> {
        let mut bytes = std::mem::size_of_val(output) as u32;
        let mut kind = 0;
        let failed = unsafe {
            RegQueryValueExW(
                self.0,
                wide(name).as_ptr(),
                null_mut(),
                &mut kind,
                output.as_mut_ptr().cast(),
                &mut bytes,
            )
        } != 0;
        (!failed && bytes as usize <= std::mem::size_of_val(output))
            .then_some((kind, bytes as usize))
    }

    pub(crate) fn text(&self, name: &str) -> Option<String> {
        let mut output = [0u16; 1024];
        let (kind, bytes) = self.value(name, &mut output)?;
        if !matches!(kind, 1 | 2) || bytes % 2 != 0 {
            return None;
        }
        let text = String::from_utf16(&output[..bytes / 2]).ok()?;
        let text = text.trim_matches(char::from(0)).trim();
        (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
    }

    pub(crate) fn number(&self, name: &str) -> Option<u32> {
        let mut output = [0u16; 2];
        let (kind, bytes) = self.value(name, &mut output)?;
        (kind == 4 && bytes == 4).then(|| u32::from(output[0]) | u32::from(output[1]) << 16)
    }

    fn child(&self, index: u32) -> Option<String> {
        let mut name = [0u16; 256];
        let mut size = name.len() as u32;
        let result = unsafe {
            RegEnumKeyExW(
                self.0,
                index,
                name.as_mut_ptr(),
                &mut size,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if result != 0 || size as usize >= name.len() {
            return None;
        }
        String::from_utf16(&name[..size as usize]).ok()
    }

    /// As chaves logo abaixo desta. Uma que não abre fica de fora.
    pub(crate) fn children(&self, limit: u32) -> impl Iterator<Item = (String, Self)> + '_ {
        (0..limit)
            .map_while(|index| self.child(index))
            .filter_map(|name| Some((name.clone(), Self::at(self.0, &name, self.1)?)))
    }
}

/// Um valor de uma chave do sistema.
pub(crate) fn system(path: &str, name: &str) -> Option<String> {
    Key::open(View::MACHINE_64, path)?.text(name)
}
