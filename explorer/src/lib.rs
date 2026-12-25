//! FileSqueezer Explorer context-menu integration.
//!
//! This DLL implements `IExplorerCommand` and is registered as a COM
//! surrogate server inside the sparse MSIX package. Windows 11 then shows
//! the command in Explorer's top-level right-click menu (the first click)
//! and Windows 11 also copies it into "Show more options", so no separate
//! classic registry verb is registered (that would list it twice there).
//!
//! The implementation uses raw COM vtables so the DLL has no runtime
//! dependencies and stays small.

#![allow(non_snake_case)]

use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

type HRESULT = i32;

const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_FAIL: HRESULT = 0x8000_4005u32 as i32;
#[cfg(test)]
const E_INVALIDARG: HRESULT = 0x8007_0057u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000Eu32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;
const HRESULT_FROM_WIN32_FILE_NOT_FOUND: HRESULT = 0x8007_0002u32 as i32;

const ECS_ENABLED: u32 = 0;
const ECS_HIDDEN: u32 = 2;
const ECF_DEFAULT: u32 = 0;
const SIGDN_FILESYSPATH: i32 = 0x8005_8000u32 as i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> GUID {
    GUID {
        data1,
        data2,
        data3,
        data4,
    }
}

const CLSID_FILESQUEEZER_COMMAND: GUID = guid(
    0x3E9C7E4B,
    0x6A2D,
    0x4F8E,
    [0x9B, 0x1C, 0x5D, 0x7A, 0x2F, 0x4C, 0x8E, 0x61],
);
const IID_IUNKNOWN: GUID = guid(
    0x0000_0000,
    0x0000,
    0x0000,
    [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
);
const IID_ICLASS_FACTORY: GUID = guid(
    0x0000_0001,
    0x0000,
    0x0000,
    [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
);
const IID_IEXPLORER_COMMAND: GUID = guid(
    0xA08C_E4D0,
    0xFA25,
    0x44AB,
    [0xB5, 0x7C, 0xC7, 0xB1, 0xC3, 0x23, 0xE0, 0xB9],
);

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm", "potx", "ppsx",
    "pdf",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuLanguage {
    Azerbaijani,
    Russian,
    English,
}

impl MenuLanguage {
    fn from_settings(text: &str) -> Self {
        let text = text.trim_start_matches('\u{feff}');
        match json_string_field(text, "language").as_deref() {
            Some("ru") => Self::Russian,
            Some("en") => Self::English,
            _ => Self::Azerbaijani,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Azerbaijani => "FileSqueezer ilə sıx",
            Self::Russian => "Сжать с помощью FileSqueezer",
            Self::English => "Squeeze with FileSqueezer",
        }
    }

    fn tooltip(self) -> &'static str {
        match self {
            Self::Azerbaijani => "Office və PDF fayllarını 5 MB hədəfinə qədər sıx",
            Self::Russian => "Сжать файлы Office и PDF до целевого размера 5 МБ",
            Self::English => "Squeeze Office and PDF files to the 5 MB target",
        }
    }
}

/// Minimal exact-key string lookup for the flat settings JSON written by the
/// app, so the shell extension stays dependency-free and works before the app
/// has ever run or with its settings missing.
fn json_string_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_start = text.find(&needle)?;
    let rest = text[key_start + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut value = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(value),
            '\\' => {
                let escaped = chars.next()?;
                match escaped {
                    '"' | '\\' | '/' => value.push(escaped),
                    'b' => value.push('\u{0008}'),
                    'f' => value.push('\u{000c}'),
                    'n' => value.push('\n'),
                    'r' => value.push('\r'),
                    't' => value.push('\t'),
                    _ => return None,
                }
            }
            other => value.push(other),
        }
    }
    None
}

fn current_menu_language() -> MenuLanguage {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return MenuLanguage::Azerbaijani;
    };
    let path = PathBuf::from(base)
        .join("FileSqueezer")
        .join("settings.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return MenuLanguage::Azerbaijani;
    };
    MenuLanguage::from_settings(&text)
}

static LIVE_OBJECTS: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct IClassFactoryVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    create_instance: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const GUID,
        *mut *mut c_void,
    ) -> HRESULT,
    lock_server: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}

#[repr(C)]
struct ClassFactory {
    vtbl: *const IClassFactoryVtbl,
    refs: AtomicU32,
}

#[repr(C)]
struct IExplorerCommandVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_title: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_icon: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_tooltip: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_canonical_name: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT,
    get_state: unsafe extern "system" fn(*mut c_void, *mut c_void, i32, *mut u32) -> HRESULT,
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
    get_flags: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    enum_sub_commands: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct ExplorerCommand {
    vtbl: *const IExplorerCommandVtbl,
    refs: AtomicU32,
}

static CLASS_FACTORY_VTBL: IClassFactoryVtbl = IClassFactoryVtbl {
    query_interface: factory_query_interface,
    add_ref: factory_add_ref,
    release: factory_release,
    create_instance: factory_create_instance,
    lock_server: factory_lock_server,
};

static EXPLORER_COMMAND_VTBL: IExplorerCommandVtbl = IExplorerCommandVtbl {
    query_interface: command_query_interface,
    add_ref: command_add_ref,
    release: command_release,
    get_title: command_get_title,
    get_icon: command_get_icon,
    get_tooltip: command_get_tooltip,
    get_canonical_name: command_get_canonical_name,
    get_state: command_get_state,
    invoke: command_invoke,
    get_flags: command_get_flags,
    enum_sub_commands: command_enum_sub_commands,
};

fn guid_eq(a: *const GUID, b: &GUID) -> bool {
    if a.is_null() {
        return false;
    }
    unsafe {
        (*a).data1 == b.data1
            && (*a).data2 == b.data2
            && (*a).data3 == b.data3
            && (*a).data4 == b.data4
    }
}

fn is_unknown_or_iid(riid: *const GUID, specific: &GUID) -> bool {
    guid_eq(riid, &IID_IUNKNOWN) || guid_eq(riid, specific)
}

unsafe extern "system" fn factory_query_interface(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if is_unknown_or_iid(riid, &IID_ICLASS_FACTORY) {
        factory_add_ref(this);
        *ppv = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn factory_add_ref(this: *mut c_void) -> u32 {
    let factory = &*(this as *const ClassFactory);
    factory.refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn factory_release(this: *mut c_void) -> u32 {
    let factory = &*(this as *const ClassFactory);
    let remaining = factory.refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if remaining == 0 {
        drop(Box::from_raw(this as *mut ClassFactory));
        LIVE_OBJECTS.fetch_sub(1, Ordering::Relaxed);
    }
    remaining
}

unsafe extern "system" fn factory_create_instance(
    _this: *mut c_void,
    outer: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    if !is_unknown_or_iid(riid, &IID_IEXPLORER_COMMAND) {
        return E_NOINTERFACE;
    }
    LIVE_OBJECTS.fetch_add(1, Ordering::Relaxed);
    let command = Box::new(ExplorerCommand {
        vtbl: &EXPLORER_COMMAND_VTBL,
        refs: AtomicU32::new(1),
    });
    *ppv = Box::into_raw(command) as *mut c_void;
    S_OK
}

unsafe extern "system" fn factory_lock_server(_this: *mut c_void, _lock: i32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn command_query_interface(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if is_unknown_or_iid(riid, &IID_IEXPLORER_COMMAND) {
        command_add_ref(this);
        *ppv = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn command_add_ref(this: *mut c_void) -> u32 {
    let command = &*(this as *const ExplorerCommand);
    command.refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn command_release(this: *mut c_void) -> u32 {
    let command = &*(this as *const ExplorerCommand);
    let remaining = command.refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if remaining == 0 {
        drop(Box::from_raw(this as *mut ExplorerCommand));
        LIVE_OBJECTS.fetch_sub(1, Ordering::Relaxed);
    }
    remaining
}

unsafe extern "system" fn command_get_title(
    _this: *mut c_void,
    _items: *mut c_void,
    title: *mut *mut u16,
) -> HRESULT {
    if title.is_null() {
        return E_POINTER;
    }
    match alloc_wide(current_menu_language().title()) {
        Some(value) => {
            *title = value;
            S_OK
        }
        None => {
            *title = std::ptr::null_mut();
            E_OUTOFMEMORY
        }
    }
}

unsafe extern "system" fn command_get_icon(
    _this: *mut c_void,
    _items: *mut c_void,
    icon: *mut *mut u16,
) -> HRESULT {
    if icon.is_null() {
        return E_POINTER;
    }
    *icon = std::ptr::null_mut();
    let Some(dir) = module_directory() else {
        return E_FAIL;
    };
    let ico = dir.join("FileSqueezer.ico");
    let candidate = if ico.is_file() {
        ico
    } else {
        let exe = dir.join("FileSqueezer.exe");
        if exe.is_file() {
            exe
        } else {
            return E_FAIL;
        }
    };
    match alloc_wide(&candidate.to_string_lossy()) {
        Some(value) => {
            *icon = value;
            S_OK
        }
        None => E_OUTOFMEMORY,
    }
}

unsafe extern "system" fn command_get_tooltip(
    _this: *mut c_void,
    _items: *mut c_void,
    tooltip: *mut *mut u16,
) -> HRESULT {
    if tooltip.is_null() {
        return E_POINTER;
    }
    match alloc_wide(current_menu_language().tooltip()) {
        Some(value) => {
            *tooltip = value;
            S_OK
        }
        None => {
            *tooltip = std::ptr::null_mut();
            E_OUTOFMEMORY
        }
    }
}

unsafe extern "system" fn command_get_canonical_name(
    _this: *mut c_void,
    name: *mut GUID,
) -> HRESULT {
    if name.is_null() {
        return E_POINTER;
    }
    *name = CLSID_FILESQUEEZER_COMMAND;
    S_OK
}

unsafe extern "system" fn command_get_state(
    _this: *mut c_void,
    items: *mut c_void,
    _slow: i32,
    state: *mut u32,
) -> HRESULT {
    if state.is_null() {
        return E_POINTER;
    }
    let paths = collect_item_paths(items);
    if paths.iter().any(|path| is_supported(path)) {
        *state = ECS_ENABLED;
    } else {
        *state = ECS_HIDDEN;
    }
    S_OK
}

unsafe extern "system" fn command_invoke(
    _this: *mut c_void,
    items: *mut c_void,
    _bind_ctx: *mut c_void,
) -> HRESULT {
    let paths: Vec<PathBuf> = collect_item_paths(items)
        .into_iter()
        .filter(|path| is_supported(path) && path.is_file())
        .collect();
    if paths.is_empty() {
        return S_OK;
    }
    let Some(dir) = module_directory() else {
        return E_FAIL;
    };
    let executable = dir.join("FileSqueezer.exe");
    if !executable.is_file() {
        return HRESULT_FROM_WIN32_FILE_NOT_FOUND;
    }
    let mut command = Command::new(&executable);
    command.arg("--squeeze");
    for path in &paths {
        command.arg(path);
    }
    match command.spawn() {
        Ok(_) => S_OK,
        Err(_) => E_FAIL,
    }
}

unsafe extern "system" fn command_get_flags(_this: *mut c_void, flags: *mut u32) -> HRESULT {
    if flags.is_null() {
        return E_POINTER;
    }
    *flags = ECF_DEFAULT;
    S_OK
}

unsafe extern "system" fn command_enum_sub_commands(
    _this: *mut c_void,
    commands: *mut *mut c_void,
) -> HRESULT {
    if !commands.is_null() {
        *commands = std::ptr::null_mut();
    }
    E_NOTIMPL
}

fn is_supported(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&extension.as_str())
}

/// Reads every selected item's filesystem path through the
/// `IShellItemArray`/`IShellItem` vtables.
unsafe fn collect_item_paths(items: *mut c_void) -> Vec<PathBuf> {
    if items.is_null() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let items_vtbl = *(items as *const *const *const c_void);
    if items_vtbl.is_null() {
        return paths;
    }
    let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT =
        std::mem::transmute(*items_vtbl.add(7));
    let get_item_at: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*items_vtbl.add(8));
    let mut count = 0u32;
    if get_count(items, &mut count) != S_OK {
        return paths;
    }
    let count = count.min(10_000);
    for index in 0..count {
        let mut item: *mut c_void = std::ptr::null_mut();
        if get_item_at(items, index, &mut item) != S_OK || item.is_null() {
            continue;
        }
        if let Some(path) = shell_item_path(item) {
            paths.push(path);
        }
        let item_vtbl = *(item as *const *const *const c_void);
        if !item_vtbl.is_null() {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*item_vtbl.add(2));
            release(item);
        }
    }
    paths
}

unsafe fn shell_item_path(item: *mut c_void) -> Option<PathBuf> {
    let item_vtbl = *(item as *const *const *const c_void);
    if item_vtbl.is_null() {
        return None;
    }
    let get_display_name: unsafe extern "system" fn(*mut c_void, i32, *mut *mut u16) -> HRESULT =
        std::mem::transmute(*item_vtbl.add(5));
    let mut name: *mut u16 = std::ptr::null_mut();
    if get_display_name(item, SIGDN_FILESYSPATH, &mut name) != S_OK || name.is_null() {
        return None;
    }
    let mut length = 0usize;
    while *name.add(length) != 0 {
        length += 1;
        if length > 32_768 {
            break;
        }
    }
    let slice = std::slice::from_raw_parts(name, length);
    let value = OsString::from_wide(slice);
    release_task_memory(name as *mut c_void);
    let path = PathBuf::from(value);
    if path.as_os_str().is_empty() {
        None
    } else {
        Some(path)
    }
}

unsafe fn alloc_wide(text: &str) -> Option<*mut u16> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let bytes = (wide.len() + 1).checked_mul(2)?;
    let memory = task_alloc(bytes);
    if memory.is_null() {
        return None;
    }
    let destination = memory as *mut u16;
    std::ptr::copy_nonoverlapping(wide.as_ptr(), destination, wide.len());
    *destination.add(wide.len()) = 0;
    Some(destination)
}

fn module_directory() -> Option<PathBuf> {
    unsafe {
        let mut module: *mut c_void = std::ptr::null_mut();
        let address = DllGetClassObject as *const () as *const u16;
        // GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT
        if get_module_handle_ex_w(0x0000_0002 | 0x0000_0004, address, &mut module) == 0
            || module.is_null()
        {
            return None;
        }
        let mut buffer = vec![0u16; 32_768];
        let length = get_module_file_name_w(module, buffer.as_mut_ptr(), buffer.len() as u32);
        if length == 0 {
            return None;
        }
        buffer.truncate(length as usize);
        let path = PathBuf::from(OsString::from_wide(&buffer));
        path.parent().map(Path::to_path_buf)
    }
}

#[link(name = "kernel32")]
extern "system" {
    #[link_name = "GetModuleHandleExW"]
    fn get_module_handle_ex_w(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    #[link_name = "GetModuleFileNameW"]
    fn get_module_file_name_w(module: *mut c_void, filename: *mut u16, size: u32) -> u32;
}

#[link(name = "ole32")]
extern "system" {
    #[link_name = "CoTaskMemAlloc"]
    fn task_alloc(bytes: usize) -> *mut c_void;
    #[link_name = "CoTaskMemFree"]
    fn release_task_memory(memory: *mut c_void);
}

/// Standard COM in-process server entry point.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if !guid_eq(rclsid, &CLSID_FILESQUEEZER_COMMAND) {
        return 0x8004_0154u32 as i32; // CLASS_E_CLASSNOTAVAILABLE
    }
    if !is_unknown_or_iid(riid, &IID_ICLASS_FACTORY) {
        return E_NOINTERFACE;
    }
    LIVE_OBJECTS.fetch_add(1, Ordering::Relaxed);
    let factory = Box::new(ClassFactory {
        vtbl: &CLASS_FACTORY_VTBL,
        refs: AtomicU32::new(1),
    });
    *ppv = Box::into_raw(factory) as *mut c_void;
    S_OK
}

/// Standard COM in-process server unload check.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE_OBJECTS.load(Ordering::Relaxed) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_creates_a_working_command() {
        unsafe {
            let mut factory: *mut c_void = std::ptr::null_mut();
            assert_eq!(
                DllGetClassObject(
                    &CLSID_FILESQUEEZER_COMMAND,
                    &IID_ICLASS_FACTORY,
                    &mut factory
                ),
                S_OK
            );
            assert!(!factory.is_null());
            let factory_vtbl = *(factory as *const *const IClassFactoryVtbl);
            let create = (*factory_vtbl).create_instance;
            let mut command: *mut c_void = std::ptr::null_mut();
            assert_eq!(
                create(
                    factory,
                    std::ptr::null_mut(),
                    &IID_IEXPLORER_COMMAND,
                    &mut command
                ),
                S_OK
            );
            assert!(!command.is_null());

            let command_vtbl = *(command as *const *const IExplorerCommandVtbl);

            let mut title: *mut u16 = std::ptr::null_mut();
            assert_eq!(
                ((*command_vtbl).get_title)(command, std::ptr::null_mut(), &mut title),
                S_OK
            );
            assert!(!title.is_null());
            let text = {
                let mut len = 0usize;
                while *title.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(title, len))
            };
            assert_eq!(text, current_menu_language().title());
            release_task_memory(title as *mut c_void);

            let mut icon: *mut u16 = std::ptr::null_mut();
            let icon_result = ((*command_vtbl).get_icon)(command, std::ptr::null_mut(), &mut icon);
            // The test binary directory has no installed icon; the installed
            // DLL sits next to FileSqueezer.ico and returns S_OK.
            assert!(icon_result == S_OK || icon_result == E_FAIL);
            if !icon.is_null() {
                release_task_memory(icon as *mut c_void);
            }

            let mut state = 99u32;
            assert_eq!(
                ((*command_vtbl).get_state)(command, std::ptr::null_mut(), 0, &mut state),
                S_OK
            );
            assert_eq!(state, ECS_HIDDEN);

            let mut flags = 99u32;
            assert_eq!(((*command_vtbl).get_flags)(command, &mut flags), S_OK);
            assert_eq!(flags, ECF_DEFAULT);

            let mut canonical = GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            };
            assert_eq!(
                ((*command_vtbl).get_canonical_name)(command, &mut canonical),
                S_OK
            );
            assert_eq!(canonical.data1, CLSID_FILESQUEEZER_COMMAND.data1);

            assert_eq!(((*command_vtbl).release)(command), 0);
            let factory_release = (*factory_vtbl).release;
            assert_eq!(factory_release(factory), 0);
            assert_eq!(DllCanUnloadNow(), S_OK);
        }
    }

    #[test]
    fn context_menu_text_follows_settings_language() {
        assert_eq!(
            MenuLanguage::from_settings(r#"{"theme":"light","language":"az"}"#),
            MenuLanguage::Azerbaijani
        );
        assert_eq!(
            MenuLanguage::from_settings(r#"{"theme":"light","language":"ru"}"#),
            MenuLanguage::Russian
        );
        assert_eq!(
            MenuLanguage::from_settings(r#"{"theme":"light","language":"en"}"#),
            MenuLanguage::English
        );
        assert_eq!(
            MenuLanguage::from_settings(
                "\u{feff}{\n  \"theme\": \"midnight\",\n  \"language\": \"ru\",\n  \"zoom_percent\": 100\n}"
            ),
            MenuLanguage::Russian
        );
        assert_eq!(
            MenuLanguage::from_settings(r#"{"theme":"midnight"}"#),
            MenuLanguage::Azerbaijani
        );
        assert_eq!(
            MenuLanguage::from_settings(r#"{"language":"xx"}"#),
            MenuLanguage::Azerbaijani
        );
        assert_eq!(MenuLanguage::Azerbaijani.title(), "FileSqueezer ilə sıx");
        assert_eq!(
            MenuLanguage::Russian.title(),
            "Сжать с помощью FileSqueezer"
        );
        assert_eq!(MenuLanguage::English.title(), "Squeeze with FileSqueezer");
        assert_eq!(
            MenuLanguage::Azerbaijani.tooltip(),
            "Office və PDF fayllarını 5 MB hədəfinə qədər sıx"
        );
        assert_eq!(
            MenuLanguage::Russian.tooltip(),
            "Сжать файлы Office и PDF до целевого размера 5 МБ"
        );
        assert_eq!(
            MenuLanguage::English.tooltip(),
            "Squeeze Office and PDF files to the 5 MB target"
        );
    }

    #[test]
    fn get_state_checks_the_selected_files() {
        let enabled = state_for_path("C:\\somewhere\\report.pdf");
        assert_eq!(enabled, ECS_ENABLED);
        let hidden = state_for_path("C:\\somewhere\\notes.txt");
        assert_eq!(hidden, ECS_HIDDEN);
    }

    #[repr(C)]
    struct MockItem {
        vtbl: *const *const c_void,
        path: Vec<u16>,
    }

    #[repr(C)]
    struct MockItems {
        vtbl: *const *const c_void,
        item: *mut MockItem,
        count: u32,
    }

    unsafe extern "system" fn mock_qi(
        _this: *mut c_void,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOINTERFACE
    }

    unsafe extern "system" fn mock_add_ref(_this: *mut c_void) -> u32 {
        2
    }

    unsafe extern "system" fn mock_release(_this: *mut c_void) -> u32 {
        1
    }

    unsafe extern "system" fn mock_item_bind(
        _this: *mut c_void,
        _handler: *const GUID,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_item_parent(
        _this: *mut c_void,
        _parent: *mut *mut c_void,
    ) -> HRESULT {
        E_FAIL
    }

    unsafe extern "system" fn mock_item_display_name(
        this: *mut c_void,
        sigdn: i32,
        name: *mut *mut u16,
    ) -> HRESULT {
        if name.is_null() {
            return E_POINTER;
        }
        *name = std::ptr::null_mut();
        if sigdn != SIGDN_FILESYSPATH {
            return E_INVALIDARG;
        }
        let item = &*(this as *const MockItem);
        let bytes = item.path.len() * 2;
        let memory = task_alloc(bytes) as *mut u16;
        if memory.is_null() {
            return E_OUTOFMEMORY;
        }
        std::ptr::copy_nonoverlapping(item.path.as_ptr(), memory, item.path.len());
        *name = memory;
        S_OK
    }

    unsafe extern "system" fn mock_item_attrs(_this: *mut c_void, _attrs: *mut u32) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_item_compare(
        _this: *mut c_void,
        _other: *mut c_void,
        _hint: u32,
        _order: *mut i32,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_items_bind(
        _this: *mut c_void,
        _handler: *const GUID,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_items_props(
        _this: *mut c_void,
        _flags: u32,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_items_descriptions(
        _this: *mut c_void,
        _mask: u32,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_items_attrs(
        _this: *mut c_void,
        _flags: u32,
        _attrs: *mut u32,
    ) -> HRESULT {
        E_NOTIMPL
    }

    unsafe extern "system" fn mock_items_count(this: *mut c_void, count: *mut u32) -> HRESULT {
        if count.is_null() {
            return E_POINTER;
        }
        *count = (*(this as *const MockItems)).count;
        S_OK
    }

    unsafe extern "system" fn mock_items_item_at(
        this: *mut c_void,
        index: u32,
        item: *mut *mut c_void,
    ) -> HRESULT {
        if item.is_null() {
            return E_POINTER;
        }
        let items = &*(this as *const MockItems);
        if index >= items.count {
            return E_FAIL;
        }
        *item = items.item as *mut c_void;
        S_OK
    }

    unsafe extern "system" fn mock_items_enum(
        _this: *mut c_void,
        _riid: *const GUID,
        _ppv: *mut *mut c_void,
    ) -> HRESULT {
        E_NOTIMPL
    }

    fn state_for_path(path: &str) -> u32 {
        let mut wide: Vec<u16> = path.encode_utf16().collect();
        wide.push(0);
        let item_vtbl: &'static [*const c_void; 8] = Box::leak(Box::new([
            mock_qi as *const c_void,
            mock_add_ref as *const c_void,
            mock_release as *const c_void,
            mock_item_bind as *const c_void,
            mock_item_parent as *const c_void,
            mock_item_display_name as *const c_void,
            mock_item_attrs as *const c_void,
            mock_item_compare as *const c_void,
        ]));
        let items_vtbl: &'static [*const c_void; 10] = Box::leak(Box::new([
            mock_qi as *const c_void,
            mock_add_ref as *const c_void,
            mock_release as *const c_void,
            mock_items_bind as *const c_void,
            mock_items_props as *const c_void,
            mock_items_descriptions as *const c_void,
            mock_items_attrs as *const c_void,
            mock_items_count as *const c_void,
            mock_items_item_at as *const c_void,
            mock_items_enum as *const c_void,
        ]));
        let mut item = MockItem {
            vtbl: item_vtbl.as_ptr(),
            path: wide,
        };
        let mut items = MockItems {
            vtbl: items_vtbl.as_ptr(),
            item: &mut item,
            count: 1,
        };
        unsafe {
            let mut loader: *mut c_void = std::ptr::null_mut();
            assert_eq!(
                DllGetClassObject(
                    &CLSID_FILESQUEEZER_COMMAND,
                    &IID_ICLASS_FACTORY,
                    &mut loader
                ),
                S_OK
            );
            let loader_vtbl = *(loader as *const *const IClassFactoryVtbl);
            let mut command: *mut c_void = std::ptr::null_mut();
            assert_eq!(
                ((*loader_vtbl).create_instance)(
                    loader,
                    std::ptr::null_mut(),
                    &IID_IEXPLORER_COMMAND,
                    &mut command
                ),
                S_OK
            );
            let command_vtbl = *(command as *const *const IExplorerCommandVtbl);
            let mut state = 99u32;
            assert_eq!(
                ((*command_vtbl).get_state)(
                    command,
                    &mut items as *mut MockItems as *mut c_void,
                    0,
                    &mut state
                ),
                S_OK
            );
            ((*command_vtbl).release)(command);
            ((*loader_vtbl).release)(loader);
            state
        }
    }

    #[test]
    fn rejects_unknown_class_and_interface() {
        unsafe {
            let mut object: *mut c_void = std::ptr::null_mut();
            assert_ne!(
                DllGetClassObject(&IID_IUNKNOWN, &IID_ICLASS_FACTORY, &mut object),
                S_OK
            );
            assert_ne!(
                DllGetClassObject(
                    &CLSID_FILESQUEEZER_COMMAND,
                    &IID_IEXPLORER_COMMAND,
                    &mut object
                ),
                S_OK
            );
        }
    }
}
