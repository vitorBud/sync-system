use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GraphicsAdapter {
    name: String,
    dedicated_video_bytes: Option<u64>,
    unified_memory: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LocalVolume {
    pub(super) name: String,
    pub(super) total_bytes: u64,
    pub(super) free_bytes: u64,
    pub(super) used_bytes: u64,
}

#[cfg(windows)]
pub(super) fn adapters() -> Vec<GraphicsAdapter> {
    use std::ffi::c_void;
    use windows_sys::core::GUID;

    #[repr(C)]
    struct FactoryTable {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut Factory) -> u32,
        dxgi_object: [usize; 4],
        dxgi_factory: [usize; 5],
        enum_adapters: unsafe extern "system" fn(*mut Factory, u32, *mut *mut Adapter) -> i32,
    }
    #[repr(C)]
    struct Factory {
        table: *const FactoryTable,
    }
    #[repr(C)]
    struct AdapterTable {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut Adapter) -> u32,
        dxgi_object: [usize; 4],
        dxgi_adapter: [usize; 3],
        description: unsafe extern "system" fn(*mut Adapter, *mut Description) -> i32,
    }
    #[repr(C)]
    struct Adapter {
        table: *const AdapterTable,
    }
    #[repr(C)]
    struct Description {
        name: [u16; 128],
        vendor: u32,
        device: u32,
        subsystem: u32,
        revision: u32,
        dedicated_video: usize,
        dedicated_system: usize,
        shared_system: usize,
        luid: windows_sys::Win32::Foundation::LUID,
        flags: u32,
    }
    #[link(name = "dxgi")]
    extern "system" {
        fn CreateDXGIFactory1(id: *const GUID, result: *mut *mut c_void) -> i32;
    }
    let id = GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
    let mut factory: *mut Factory = std::ptr::null_mut();
    let mut list = Vec::new();
    // DXGI returns owned COM interface pointers. The tables match IDXGIFactory1 and
    // IDXGIAdapter1 through the last method used below. Every successful call is released.
    unsafe {
        if CreateDXGIFactory1(&id, (&mut factory as *mut *mut Factory).cast()) < 0
            || factory.is_null()
        {
            return list;
        }
        let table = &*(*factory).table;
        for index in 0..16 {
            let mut adapter = std::ptr::null_mut();
            if (table.enum_adapters)(factory, index, &mut adapter) < 0 || adapter.is_null() {
                break;
            }
            let adapter_table = &*(*adapter).table;
            let mut details = std::mem::zeroed::<Description>();
            let result = (adapter_table.description)(adapter, &mut details);
            (adapter_table.release)(adapter);
            if result >= 0 && details.flags & 2 == 0 {
                let len = details
                    .name
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(details.name.len());
                let name = String::from_utf16_lossy(&details.name[..len])
                    .trim()
                    .to_owned();
                if !name.is_empty() {
                    list.push(GraphicsAdapter {
                        name,
                        dedicated_video_bytes: (details.dedicated_video > 0)
                            .then_some(details.dedicated_video as u64),
                        unified_memory: None,
                    });
                }
            }
        }
        (table.release)(factory);
    }
    list
}

#[cfg(windows)]
pub(super) fn physical_cores() -> Option<u32> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
    };
    let mut size = 0u32;
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut size);
    }
    if !(8..=256 * 1024).contains(&size) {
        return None;
    }
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let bytes = unsafe {
        if GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr().cast(),
            &mut size,
        ) == 0
            || size as usize > buffer.len() * std::mem::size_of::<u64>()
        {
            return None;
        }
        std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size as usize)
    };
    let (mut cursor, mut cores) = (0, 0);
    while cursor < bytes.len() {
        let len = u32::from_ne_bytes(bytes.get(cursor + 4..cursor + 8)?.try_into().ok()?) as usize;
        if len < 8 || len > bytes.len() - cursor {
            return None;
        }
        cursor += len;
        cores += 1;
    }
    (cores > 0).then_some(cores)
}

#[cfg(windows)]
pub(super) fn volumes() -> Vec<LocalVolume> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| drives & (1 << index) != 0)
        .filter_map(|index| {
            let drive = b'A' + index as u8;
            let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
            let (mut total_bytes, mut free_bytes) = (0, 0);
            let accessible = unsafe {
                GetDriveTypeW(root.as_ptr()) == 3
                    && GetDiskFreeSpaceExW(
                        root.as_ptr(),
                        std::ptr::null_mut(),
                        &mut total_bytes,
                        &mut free_bytes,
                    ) != 0
            };
            accessible.then(|| LocalVolume {
                name: format!("{}:", char::from(drive)),
                total_bytes,
                free_bytes,
                used_bytes: total_bytes.saturating_sub(free_bytes),
            })
        })
        .collect()
}

#[cfg(target_os = "macos")]
pub(super) fn adapters() -> Vec<GraphicsAdapter> {
    use objc2::{
        msg_send,
        rc::Retained,
        runtime::{AnyObject, Bool},
    };
    use std::{ffi::CStr, os::raw::c_char};

    #[link(name = "Metal", kind = "framework")]
    extern "C" {
        fn MTLCopyAllDevices() -> *mut AnyObject;
    }
    objc2::rc::autoreleasepool(|_| unsafe {
        let Some(devices) = Retained::from_raw(MTLCopyAllDevices()) else {
            return Vec::new();
        };
        let count: usize = msg_send![&*devices, count];
        (0..count.min(16))
            .filter_map(|index| {
                let device: *mut AnyObject = msg_send![&*devices, objectAtIndex: index];
                let device = device.as_ref()?;
                let name: *mut AnyObject = msg_send![device, name];
                let text: *const c_char = msg_send![name.as_ref()?, UTF8String];
                if text.is_null() {
                    return None;
                }
                let name = CStr::from_ptr(text).to_str().ok()?.to_owned();
                let supported: Bool =
                    msg_send![device, respondsToSelector: objc2::sel!(hasUnifiedMemory)];
                let unified_memory = supported.as_bool().then(|| {
                    let value: Bool = msg_send![device, hasUnifiedMemory];
                    value.as_bool()
                });
                Some(GraphicsAdapter {
                    name,
                    dedicated_video_bytes: None,
                    unified_memory,
                })
            })
            .collect()
    })
}

#[cfg(all(windows, test))]
#[test]
fn windows_hardware_queries_return_coherent_fields() {
    let adapters = adapters();
    let volumes = volumes();
    let cores = physical_cores();
    assert!(adapters
        .iter()
        .all(|gpu| !gpu.name.is_empty() && gpu.dedicated_video_bytes != Some(0)));
    assert!(volumes
        .iter()
        .all(|volume| volume.used_bytes + volume.free_bytes == volume.total_bytes));
    assert!(cores.is_none_or(|value| value > 0));
    println!(
        "Win32/DXGI: {} hardware adapters, {} fixed volumes, physical core data: {}.",
        adapters.len(),
        volumes.len(),
        cores.is_some()
    );
}
