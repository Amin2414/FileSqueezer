//! Smoke test: activate the installed packaged COM server and query the
//! `IExplorerCommand` metadata. Optionally pass a file path to test
//! `GetState` with a real shell item array, and `invoke` to launch the app.
//!
//! Examples:
//!   smoke.exe 4 3E9C7E4B-6A2D-4F8E-9B1C-5D7A2F4C8E61
//!   smoke.exe 4 3E9C7E4B-6A2D-4F8E-9B1C-5D7A2F4C8E61 "C:\tmp\file.pdf" invoke

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

type HRESULT = i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID: GUID = GUID {
    data1: 0x3E9C7E4B,
    data2: 0x6A2D,
    data3: 0x4F8E,
    data4: [0x9B, 0x1C, 0x5D, 0x7A, 0x2F, 0x4C, 0x8E, 0x61],
};
const IID_IEXPLORER_COMMAND: GUID = GUID {
    data1: 0xA08C_E4D0,
    data2: 0xFA25,
    data3: 0x44AB,
    data4: [0xB5, 0x7C, 0xC7, 0xB1, 0xC3, 0x23, 0xE0, 0xB9],
};
const IID_ISHELL_ITEM: GUID = GUID {
    data1: 0x4382_6D1E,
    data2: 0xE718,
    data3: 0x42EE,
    data4: [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE],
};
const IID_ISHELL_ITEM_ARRAY: GUID = GUID {
    data1: 0xB63E_A76D,
    data2: 0x1F85,
    data3: 0x456F,
    data4: [0xA1, 0x9C, 0x48, 0x15, 0x9E, 0xFA, 0x85, 0x8B],
};

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HRESULT;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const GUID,
        outer: *mut c_void,
        clsctx: u32,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(
        path: *const u16,
        bind_ctx: *mut c_void,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
    fn SHCreateShellItemArrayFromShellItem(
        item: *mut c_void,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
}

unsafe fn wide_to_string(ptr: *mut u16) -> String {
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

unsafe fn call_string(command: *mut c_void, index: usize) -> Result<String, HRESULT> {
    let vtbl = *(command as *const *const *const c_void);
    let function: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT =
        std::mem::transmute(*vtbl.add(index));
    let mut value: *mut u16 = std::ptr::null_mut();
    let hr = function(command, std::ptr::null_mut(), &mut value);
    if hr < 0 {
        return Err(hr);
    }
    let text = wide_to_string(value);
    CoTaskMemFree(value as *mut c_void);
    Ok(text)
}

unsafe fn release_object(object: *mut c_void) {
    if object.is_null() {
        return;
    }
    let vtbl = *(object as *const *const *const c_void);
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
    release(object);
}

unsafe fn create_item_array(path: &str) -> Option<*mut c_void> {
    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut item: *mut c_void = std::ptr::null_mut();
    let hr = SHCreateItemFromParsingName(
        wide.as_ptr(),
        std::ptr::null_mut(),
        &IID_ISHELL_ITEM,
        &mut item,
    );
    if hr < 0 || item.is_null() {
        println!("SHCreateItemFromParsingName({path}) failed: hr={hr:#x}");
        return None;
    }
    let mut array: *mut c_void = std::ptr::null_mut();
    let hr = SHCreateShellItemArrayFromShellItem(item, &IID_ISHELL_ITEM_ARRAY, &mut array);
    release_object(item);
    if hr < 0 || array.is_null() {
        println!("SHCreateShellItemArrayFromShellItem({path}) failed: hr={hr:#x}");
        return None;
    }
    Some(array)
}

fn parse_guid(text: &str) -> Option<GUID> {
    let hex: String = text.chars().filter(|ch| ch.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return None;
    }
    let part = |range: std::ops::Range<usize>| u32::from_str_radix(&hex[range], 16).ok();
    let mut data4 = [0u8; 8];
    for (index, byte) in data4.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2 + 16..index * 2 + 18], 16).ok()?;
    }
    Some(GUID {
        data1: part(0..8)?,
        data2: part(8..12)? as u16,
        data3: part(12..16)? as u16,
        data4,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let clsid = args
        .get(2)
        .and_then(|value| parse_guid(value))
        .unwrap_or(CLSID);
    let file_path = args.get(3).cloned();
    let invoke = args
        .get(4)
        .map(|value| value.eq_ignore_ascii_case("invoke"))
        == Some(true);
    unsafe {
        let hr = CoInitializeEx(std::ptr::null_mut(), 2);
        println!("CoInitializeEx: {hr:#x}");
        let contexts: [u32; 4] = [0x1, 0x4, 0x15, 0x17];
        let selected = args
            .get(1)
            .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
            .map(|value| vec![value])
            .unwrap_or_else(|| contexts.to_vec());
        for clsctx in selected {
            println!("trying ctx {clsctx:#x}");
            use std::io::Write;
            let _ = std::io::stdout().flush();
            let mut command: *mut c_void = std::ptr::null_mut();
            let _ = std::fs::write(
                std::env::temp_dir().join("fs-smoke-before.txt"),
                format!("calling ctx {clsctx:#x}"),
            );
            let hr = CoCreateInstance(
                &clsid,
                std::ptr::null_mut(),
                clsctx,
                &IID_IEXPLORER_COMMAND,
                &mut command,
            );
            let _ = std::fs::write(
                std::env::temp_dir().join("fs-smoke-after.txt"),
                format!("hr={hr:#x} ptr={command:p}"),
            );
            println!("CoCreateInstance ctx {clsctx:#x}: hr={hr:#x} ptr={command:p}");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            if hr >= 0 && !command.is_null() {
                println!("Title: {:?}", call_string(command, 3));
                println!("Icon: {:?}", call_string(command, 4));
                println!("Tooltip: {:?}", call_string(command, 5));
                let vtbl = *(command as *const *const *const c_void);
                let get_state: unsafe extern "system" fn(
                    *mut c_void,
                    *mut c_void,
                    i32,
                    *mut u32,
                ) -> HRESULT = std::mem::transmute(*vtbl.add(7));
                let mut state = 999u32;
                let hr = get_state(command, std::ptr::null_mut(), 0, &mut state);
                println!("GetState(null): hr={hr:#x} state={state}");
                if let Some(path) = &file_path {
                    if let Some(items) = create_item_array(path) {
                        let mut state = 999u32;
                        let hr = get_state(command, items, 0, &mut state);
                        println!("GetState({path}): hr={hr:#x} state={state}");
                        if invoke {
                            let invoke_fn: unsafe extern "system" fn(
                                *mut c_void,
                                *mut c_void,
                                *mut c_void,
                            )
                                -> HRESULT = std::mem::transmute(*vtbl.add(8));
                            let hr = invoke_fn(command, items, std::ptr::null_mut());
                            println!("Invoke: hr={hr:#x}");
                        }
                        release_object(items);
                    }
                }
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtbl.add(2));
                let remaining = release(command);
                println!("Release: {remaining}");
                break;
            }
        }
        CoUninitialize();
    }
}
