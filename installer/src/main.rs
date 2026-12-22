//! FileSqueezer setup / uninstaller.
//!
//! One executable embeds a compressed payload with the application, the
//! Explorer context-menu DLL, the sparse MSIX package, the icon and the
//! public signing certificate.  Running it installs everything per user
//! under `%LOCALAPPDATA%\Programs\FileSqueezer`:
//!
//! * extracts the files,
//! * trusts the embedded certificate in the user and machine TrustedPeople
//!   (and Root) stores so the signed sparse package is accepted,
//! * registers the signed sparse MSIX package with its external location
//!   (this provides the Windows 11 top-level Explorer context menu),
//! * adds classic HKCU shell verbs as a fallback for other menu surfaces,
//! * creates Desktop and Start-Menu shortcuts,
//! * registers an Apps & Features uninstall entry.
//!
//! `--uninstall` removes all of the above; `/S` runs silently.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

const PACKAGE_NAME: &str = "FileSqueezer.ContextMenu";
const APP_NAME: &str = "FileSqueezer";
const SETUP_EXE: &str = "FileSqueezerSetup.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FileSqueezer";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm", "potx", "ppsx",
    "pdf",
];

const MB_OK: u32 = 0x0;
const MB_ICONERROR: u32 = 0x10;
const MB_ICONQUESTION: u32 = 0x20;
const MB_ICONINFORMATION: u32 = 0x40;
const MB_YESNO: u32 = 0x4;
const IDYES: i32 = 6;

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn message_box(text: &str, caption: &str, flags: u32) -> i32 {
    let text = to_wide(text);
    let caption = to_wide(caption);
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), flags) }
}

fn main() {
    let mut silent = false;
    let mut uninstall_mode = false;
    for arg in std::env::args().skip(1) {
        let lower = arg.to_ascii_lowercase();
        match lower.as_str() {
            "/s" | "--silent" | "/silent" | "-s" | "/quiet" | "--quiet" => silent = true,
            "--uninstall" | "/uninstall" | "-uninstall" | "--remove" | "/remove" => {
                uninstall_mode = true
            }
            _ => {}
        }
    }

    let result = if uninstall_mode {
        uninstall(silent)
    } else {
        install(silent)
    };

    if let Err(error) = result {
        if silent {
            let _ = writeln!(std::io::stderr(), "FileSqueezer Setup: {error}");
        } else {
            message_box(
                &format!("FileSqueezer quraşdırılarkən xəta baş verdi:\n\n{error}"),
                "FileSqueezer Setup",
                MB_OK | MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}

fn install_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|profile| PathBuf::from(profile).join(r"AppData\Local"))
        })
        .ok_or_else(|| "LOCALAPPDATA və USERPROFILE mühit dəyişənləri tapılmadı.".to_string())?;
    Ok(base.join("Programs").join("FileSqueezer"))
}

fn ps_quote(value: &str) -> String {
    value.replace('\'', "''")
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let a = chunk[0] as u32;
        let b = *chunk.get(1).unwrap_or(&0) as u32;
        let c = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (a << 16) | (b << 8) | c;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn encoded_powershell(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64(&bytes)
}

fn run_powershell(script: &str) -> Result<String, String> {
    let encoded = encoded_powershell(script);
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("PowerShell işə salına bilmədi: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let details = if stderr.is_empty() { stdout } else { stderr };
        return Err(if details.is_empty() {
            format!(
                "PowerShell əmri uğursuz oldu (kod {:?}).",
                output.status.code()
            )
        } else {
            format!("PowerShell xətası: {details}")
        });
    }
    Ok(stdout)
}

fn spawn_powershell(script: &str) {
    let encoded = encoded_powershell(script);
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn extract_payload(dir: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(PAYLOAD))
        .map_err(|error| format!("Quraşdırma paketi açıla bilmədi: {error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Paket faylı oxuna bilmədi: {error}"))?;
        let Some(name) = entry.enclosed_name() else {
            return Err("Paketdə etibarsız fayl adı var.".to_string());
        };
        let target = dir.join(&name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("{} yaradıla bilmədi: {error}", parent.display()))?;
        }
        let mut file = File::create(&target)
            .map_err(|error| format!("{} yazıla bilmədi: {error}", target.display()))?;
        let mut buffer = Vec::new();
        entry
            .read_to_end(&mut buffer)
            .map_err(|error| format!("{} oxuna bilmədi: {error}", target.display()))?;
        file.write_all(&buffer)
            .map_err(|error| format!("{} yazıla bilmədi: {error}", target.display()))?;
    }
    Ok(())
}

fn install(silent: bool) -> Result<(), String> {
    let dir = install_dir()?;
    let dir_text = dir.to_string_lossy().to_string();
    fs::create_dir_all(&dir)
        .map_err(|error| format!("{} yaradıla bilmədi: {error}", dir.display()))?;

    // Stop a previously running copy so its executable and the Explorer DLL
    // are not locked while the files are replaced.
    let _ = run_powershell(
        "Get-Process -Name 'FileSqueezer' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 400",
    );

    extract_payload(&dir)?;

    // Keep a copy of the setup executable as the uninstaller.
    let setup_target = dir.join(SETUP_EXE);
    if let Ok(current) = std::env::current_exe() {
        let same = fs::canonicalize(&current)
            .ok()
            .zip(fs::canonicalize(&setup_target).ok())
            .map(|(a, b)| {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            })
            .unwrap_or(false);
        if !same {
            let _ = fs::remove_file(&setup_target);
            fs::copy(&current, &setup_target).map_err(|error| {
                format!("{} kopyalana bilmədi: {error}", setup_target.display())
            })?;
        }
    }

    let cer_path = dir.join("FileSqueezer.cer");
    let msix_path = dir.join("FileSqueezer.msix");
    let ico_path = dir.join("FileSqueezer.ico");
    let exe_path = dir.join("FileSqueezer.exe");

    // Trust the embedded signing certificate in TrustedPeople (no Root
    // import, which would show an interactive certificate warning dialog).
    let cert_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
$cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2('{cer}')
foreach ($loc in @('CurrentUser', 'LocalMachine')) {{
    try {{
        $store = New-Object System.Security.Cryptography.X509Certificates.X509Store('TrustedPeople', $loc)
        $store.Open('ReadWrite')
        $found = $store.Certificates | Where-Object {{ $_.Thumbprint -eq $cert.Thumbprint }}
        if (-not $found) {{ $store.Add($cert) }}
        $store.Close()
    }} catch {{
        if ($loc -eq 'LocalMachine') {{ throw }}
    }}
}}
Write-Output $cert.Thumbprint
"#,
        cer = ps_quote(&cer_path.to_string_lossy())
    );
    run_powershell(&cert_script)?;

    // Install the signed sparse package.  The package stays registered from
    // the external location, so the installed files are reachable from
    // Explorer's packaged COM surrogate.
    let appx_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
$pkgs = Get-AppxPackage -Name '{name}' -ErrorAction SilentlyContinue
foreach ($pkg in $pkgs) {{
    Remove-AppxPackage -Package $pkg.PackageFullName -ErrorAction SilentlyContinue
}}
Start-Sleep -Milliseconds 500
Add-AppxPackage -Path '{msix}' -ExternalLocation '{dir}' -ErrorAction Stop
"#,
        name = PACKAGE_NAME,
        msix = ps_quote(&msix_path.to_string_lossy()),
        dir = ps_quote(&dir_text),
    );
    run_powershell(&appx_script)?;

    register_verbs(&dir)?;

    let shortcut_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
$shell = New-Object -ComObject WScript.Shell
$exe = '{exe}'
$dir = '{dir}'
$icon = '{icon}'
foreach ($folder in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'))) {{
    $lnkPath = Join-Path $folder 'FileSqueezer.lnk'
    $lnk = $shell.CreateShortcut($lnkPath)
    $lnk.TargetPath = $exe
    $lnk.WorkingDirectory = $dir
    $lnk.IconLocation = "$icon,0"
    $lnk.Description = 'FileSqueezer'
    $lnk.Save()
}}
"#,
        exe = ps_quote(&exe_path.to_string_lossy()),
        dir = ps_quote(&dir_text),
        icon = ps_quote(&ico_path.to_string_lossy()),
    );
    run_powershell(&shortcut_script)?;

    write_uninstall_entry(&dir)?;

    if !silent {
        message_box(
            &format!(
                "FileSqueezer uğurla quraşdırıldı.\n\n\
                 İstənilən dəstəklənən Office və ya PDF faylı üzərində sağ düymə ilə klikləyin \
                 və \"FileSqueezer ilə sıx\" seçin.\n\n\
                 Nəticə faylın yanında <ad>_1.<uzantı> adı ilə yazılır; növbəti sıxmalarda \
                 _2, _3, _4 və s. istifadə olunur.\n\n\
                 Quraşdırma qovluğu:\n{dir_text}"
            ),
            "FileSqueezer Setup",
            MB_OK | MB_ICONINFORMATION,
        );
    }
    Ok(())
}

fn register_verbs(dir: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let icon = dir.join("FileSqueezer.ico");
    let exe = dir.join("FileSqueezer.exe");
    let exe_text = format!("\"{}\" --squeeze \"%1\"", exe.display());
    for ext in EXTENSIONS {
        let base = format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\FileSqueezer");
        let (key, _) = hkcu
            .create_subkey(&base)
            .map_err(|error| format!("Reyestr açarı yaradıla bilmədi ({base}): {error}"))?;
        let _ = key.set_value("", &"FileSqueezer ilə sıx");
        let _ = key.set_value("Icon", &icon.to_string_lossy().to_string());
        let _ = key.set_value("MultiSelectModel", &"Player");
        let (command, _) = hkcu
            .create_subkey(format!(r"{base}\command"))
            .map_err(|error| format!("Reyestr əmri yaradıla bilmədi ({base}): {error}"))?;
        command
            .set_value("", &exe_text)
            .map_err(|error| format!("Reyestr dəyəri yazıla bilmədi ({base}): {error}"))?;
    }
    Ok(())
}

fn unregister_verbs() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for ext in EXTENSIONS {
        let base = format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\FileSqueezer");
        let _ = hkcu.delete_subkey_all(&base);
    }
}

fn write_uninstall_entry(dir: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_KEY)
        .map_err(|error| format!("Proqramlar siyahısı qeydi yaradıla bilmədi: {error}"))?;
    let setup = dir.join(SETUP_EXE);
    let exe = dir.join("FileSqueezer.exe");
    let mut size_kb: u64 = 0;
    for name in [
        "FileSqueezer.exe",
        "FileSqueezerExplorer.dll",
        "FileSqueezer.msix",
        "FileSqueezer.ico",
        "FileSqueezer.cer",
        SETUP_EXE,
    ] {
        if let Ok(metadata) = fs::metadata(dir.join(name)) {
            size_kb += metadata.len();
        }
    }
    key.set_value("DisplayName", &APP_NAME)
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("Publisher", &"Amin İsmayılov")
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("DisplayIcon", &format!("{},0", exe.display()))
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("InstallLocation", &dir.to_string_lossy().to_string())
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", setup.display()),
    )
    .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value(
        "QuietUninstallString",
        &format!("\"{}\" --uninstall /S", setup.display()),
    )
    .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("NoModify", &1u32)
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("NoRepair", &1u32)
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    key.set_value("EstimatedSize", &((size_kb / 1024).max(1) as u32))
        .map_err(|error| format!("Proqramlar siyahısı qeydi yazıla bilmədi: {error}"))?;
    Ok(())
}

fn uninstall(silent: bool) -> Result<(), String> {
    if !silent {
        let answer = message_box(
            "FileSqueezer proqramını, Explorer menyu inteqrasiyasını və qısayolları silmək istədiyinizə əminsiniz?",
            "FileSqueezer Setup",
            MB_YESNO | MB_ICONQUESTION,
        );
        if answer != IDYES {
            return Ok(());
        }
    }

    let dir = install_dir()?;
    let dir_text = dir.to_string_lossy().to_string();

    let _ = run_powershell(
        "Get-Process -Name 'FileSqueezer' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 400",
    );

    // Remove the sparse package first so the shell stops calling its COM
    // server and the Explorer DLL is unloaded.
    let remove_appx = format!(
        "Get-AppxPackage -Name '{name}' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue",
        name = PACKAGE_NAME
    );
    let _ = run_powershell(&remove_appx);

    unregister_verbs();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_KEY);

    let shortcut_script = r#"
foreach ($folder in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'))) {
    $lnk = Join-Path $folder 'FileSqueezer.lnk'
    if (Test-Path -LiteralPath $lnk) { Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue }
}
"#;
    let _ = run_powershell(shortcut_script);

    let cer_path = dir.join("FileSqueezer.cer");
    if cer_path.is_file() {
        let cert_script = format!(
            r#"
$cerPath = '{cer}'
$cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($cerPath)
foreach ($loc in @('CurrentUser', 'LocalMachine')) {{
    try {{
        $store = New-Object System.Security.Cryptography.X509Certificates.X509Store('TrustedPeople', $loc)
        $store.Open('ReadWrite')
        $found = $store.Certificates | Where-Object {{ $_.Thumbprint -eq $cert.Thumbprint }}
        if ($found) {{ $store.Remove($found) }}
        $store.Close()
    }} catch {{ }}
}}
"#,
            cer = ps_quote(&cer_path.to_string_lossy())
        );
        let _ = run_powershell(&cert_script);
    }

    // Remove the installation folder after this process exits (the running
    // uninstaller executable cannot delete itself).
    let pid = std::process::id();
    let cleanup = format!(
        r#"
$deadline = (Get-Date).AddSeconds(15)
while ((Get-Process -Id {pid} -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $deadline)) {{
    Start-Sleep -Milliseconds 100
}}
Start-Sleep -Milliseconds 250
Remove-Item -LiteralPath '{dir}' -Recurse -Force -ErrorAction SilentlyContinue
"#,
        pid = pid,
        dir = ps_quote(&dir_text)
    );
    spawn_powershell(&cleanup);

    if !silent {
        message_box(
            "FileSqueezer silindi. Tətbiqin açıq pəncərələri bağlandı və Explorer menyu inteqrasiyası ləğv edildi.",
            "FileSqueezer Setup",
            MB_OK | MB_ICONINFORMATION,
        );
    }
    Ok(())
}
