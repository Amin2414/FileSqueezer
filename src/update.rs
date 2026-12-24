//! Check GitHub for a newer FileSqueezer release and download it.
//!
//! The application is an ordinary desktop program, so the update path uses
//! WinHTTP (already part of Windows) instead of pulling in a TLS stack. Only
//! HTTPS URLs from GitHub are accepted.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;

use serde::Deserialize;
use winapi::shared::minwindef::{DWORD, LPVOID};
use winapi::um::winhttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, HINTERNET,
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use crate::i18n::Language;

const REPO: &str = "Amin2414/FileSqueezer";
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/Amin2414/FileSqueezer/releases/latest";
const APP_ASSET: &str = "FileSqueezer.exe";

/// One newer release returned by the GitHub API.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    #[allow(dead_code)]
    pub tag: String,
    pub html_url: String,
    pub download_url: Option<String>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

fn last_error(context: &str) -> String {
    format!("{}: {}", context, std::io::Error::last_os_error())
}

struct Handle(HINTERNET);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Split an HTTPS URL into the host and the path passed to WinHTTP.
fn split_https(url: &str, language: Language) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| language.err_https_only().to_string())?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return Err(language.err_update_no_host().to_string());
    }
    Ok((host.to_string(), path.to_string()))
}

/// An open request together with the session and connection handles it
/// depends on. WinHTTP closes child handles together with their parent, so the
/// two parents must stay alive until the response body has been read.
struct Request {
    handle: Handle,
    _connect: Handle,
    _session: Handle,
}

/// Open a request and return it after the headers have been received. The
/// caller reads the body with `read_response`.
fn request(url: &str, user_agent: &str, language: Language) -> Result<Request, String> {
    let (host, path) = split_https(url, language)?;
    let agent = wide(user_agent);
    let session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    };
    let session = Handle(session);
    if session.0.is_null() {
        return Err(last_error(language.update_ctx_session()));
    }
    unsafe {
        WinHttpSetTimeouts(session.0, 10_000, 15_000, 15_000, 30_000);
    }

    let host_w = wide(&host);
    let connect = Handle(unsafe {
        WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0)
    });
    if connect.0.is_null() {
        return Err(last_error(language.update_ctx_connect()));
    }

    let verb = wide("GET");
    let object = wide(&path);
    let req = Handle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            object.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if req.0.is_null() {
        return Err(last_error(language.update_ctx_create_request()));
    }

    let headers = wide(&format!(
        "User-Agent: {}\r\nAccept: application/vnd.github+json\r\n",
        user_agent
    ));
    let sent = unsafe {
        WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            (headers.len() - 1) as DWORD,
            ptr::null_mut(),
            0,
            0,
            0,
        )
    };
    if sent == 0 {
        return Err(last_error(language.update_ctx_send_request()));
    }
    if unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) } == 0 {
        return Err(last_error(language.update_ctx_no_answer()));
    }

    let mut status: DWORD = 0;
    let mut status_len = std::mem::size_of::<DWORD>() as DWORD;
    let queried = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut status as *mut DWORD as LPVOID,
            &mut status_len,
            ptr::null_mut(),
        )
    };
    if queried == 0 {
        return Err(last_error(language.update_ctx_read_status()));
    }
    if status != 200 {
        return Err(language.err_update_http_status(status));
    }
    Ok(Request {
        handle: req,
        _connect: connect,
        _session: session,
    })
}

/// Read the response body in 64 KiB chunks.
fn read_response(
    req: &Request,
    mut sink: impl FnMut(&[u8]) -> Result<(), String>,
    language: Language,
) -> Result<(), String> {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read: DWORD = 0;
        let ok = unsafe {
            WinHttpReadData(
                req.handle.0,
                buffer.as_mut_ptr() as LPVOID,
                buffer.len() as DWORD,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(last_error(language.update_ctx_read_response()));
        }
        if read == 0 {
            return Ok(());
        }
        sink(&buffer[..read as usize])?;
    }
}

fn https_get(url: &str, user_agent: &str, language: Language) -> Result<Vec<u8>, String> {
    let req = request(url, user_agent, language)?;
    let mut body = Vec::new();
    read_response(
        &req,
        |chunk| {
            body.extend_from_slice(chunk);
            Ok(())
        },
        language,
    )?;
    Ok(body)
}

/// Download a release asset to `dest`, replacing a partial file on failure.
pub fn download(url: &str, dest: &Path, language: Language) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            language.err_update_download_create(&parent.display().to_string(), &e.to_string())
        })?;
    }
    let req = request(
        url,
        &format!("FileSqueezer/{}", env!("CARGO_PKG_VERSION")),
        language,
    )?;
    let file = File::create(dest).map_err(|e| {
        language.err_update_download_create(&dest.display().to_string(), &e.to_string())
    })?;
    let mut out = BufWriter::new(file);
    let mut total: u64 = 0;
    let result = read_response(
        &req,
        |chunk| {
            out.write_all(chunk).map_err(|e| {
                language.err_update_download_write(&dest.display().to_string(), &e.to_string())
            })?;
            total += chunk.len() as u64;
            Ok(())
        },
        language,
    );
    if let Err(e) = result.and_then(|_| {
        out.flush().map_err(|e| {
            language.err_update_download_finish(&dest.display().to_string(), &e.to_string())
        })
    }) {
        drop(out);
        let _ = fs::remove_file(dest);
        return Err(e);
    }
    Ok(total)
}

/// Compare dotted version numbers. Missing parts count as zero, so `0.1.1` is
/// newer than `0.1.0` and equal to `0.1.1.0`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(text: &str) -> Vec<u64> {
        text.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
            .collect()
    }
    let a = parts(candidate);
    let b = parts(current);
    let len = a.len().max(b.len());
    for index in 0..len {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn parse_release(
    json: &[u8],
    current: &str,
    language: Language,
) -> Result<Option<Release>, String> {
    let api: ApiRelease = serde_json::from_slice(json)
        .map_err(|e| language.err_update_invalid_release(&e.to_string()))?;
    let version = api
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if version.is_empty() || !is_newer(&version, current) {
        return Ok(None);
    }
    let download_url = api
        .assets
        .iter()
        .find(|asset| asset.name.eq_ignore_ascii_case(APP_ASSET))
        .map(|asset| asset.browser_download_url.clone());
    Ok(Some(Release {
        version,
        tag: api.tag_name,
        html_url: api.html_url,
        download_url,
    }))
}

/// Return the newest release when it is newer than the running build.
pub fn check_latest(language: Language) -> Result<Option<Release>, String> {
    let body = https_get(
        &format!("https://{}{}", API_HOST, API_PATH),
        &format!("FileSqueezer/{}", env!("CARGO_PKG_VERSION")),
        language,
    )?;
    parse_release(&body, env!("CARGO_PKG_VERSION"), language)
}

/// Release page for the project.
pub fn releases_url() -> String {
    format!("https://github.com/{}/releases", REPO)
}

/// Folder that holds a downloaded update until it is applied.
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("FileSqueezer-Update")
}

/// Remove leftovers from a finished or abandoned update.
pub fn cleanup_downloads() {
    let dir = download_dir();
    if dir.is_dir() {
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Replace the running executable with the downloaded update after this
/// process exits, then start the new version.
///
/// Windows refuses to overwrite a running executable, so a tiny detached
/// command script waits for the process to end, swaps the files and relaunches.
pub fn apply_downloaded_update(downloaded: &Path, language: Language) -> Result<(), String> {
    let current =
        std::env::current_exe().map_err(|e| language.err_update_locate_exe(&e.to_string()))?;
    let script = download_dir().join("apply-update.cmd");
    let text = format!(
        "@echo off\r\nsetlocal\r\nset \"NEW={new}\"\r\nset \"CUR={cur}\"\r\nset /a tries=0\r\n:retry\r\nset /a tries+=1\r\nmove /Y \"%NEW%\" \"%CUR%\" >nul 2>&1\r\nif not errorlevel 1 goto done\r\nif %tries% GEQ 45 goto fallback\r\ntimeout /t 1 /nobreak >nul\r\ngoto retry\r\n:done\r\nstart \"\" \"%CUR%\"\r\ngoto end\r\n:fallback\r\nstart \"\" \"%NEW%\"\r\n:end\r\ndel \"%~f0\"\r\n",
        new = downloaded.display(),
        cur = current.display()
    );
    fs::write(&script, text).map_err(|e| language.err_update_write_launcher(&e.to_string()))?;
    Command::new("cmd")
        .args(["/C", &script.to_string_lossy()])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map(|_| ())
        .map_err(|e| language.err_update_start_launcher(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.2", "0.1.99"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.1.1", "0.1.1.0"));
    }

    #[test]
    fn splits_https_urls() {
        assert_eq!(
            split_https(
                "https://api.github.com/repos/Amin2414/FileSqueezer/releases/latest",
                Language::English
            )
            .unwrap(),
            (
                "api.github.com".to_string(),
                "/repos/Amin2414/FileSqueezer/releases/latest".to_string()
            )
        );
        assert!(split_https("http://example.com", Language::English).is_err());
        assert!(split_https("https://", Language::English).is_err());
    }

    #[test]
    fn localizes_update_errors() {
        assert_eq!(
            split_https("http://example.com", Language::Russian).unwrap_err(),
            "Поддерживаются только HTTPS-адреса обновлений."
        );
        assert_eq!(
            Language::Azerbaijani.err_update_http_status(404),
            "GitHub HTTP 404 qaytardı."
        );
        assert_eq!(
            Language::English.err_update_http_status(404),
            "GitHub returned HTTP 404."
        );
    }

    #[test]
    fn finds_the_app_asset_in_a_release() {
        let json = br#"{
            "tag_name": "v0.1.1",
            "html_url": "https://github.com/Amin2414/FileSqueezer/releases/tag/v0.1.1",
            "assets": [
                {"name": "FileSqueezer-win64.zip", "browser_download_url": "https://example.com/portable.zip"},
                {"name": "FileSqueezer.exe", "browser_download_url": "https://example.com/FileSqueezer.exe"}
            ]
        }"#;
        let release = parse_release(json, "0.1.0", Language::English)
            .unwrap()
            .unwrap();
        assert_eq!(release.version, "0.1.1");
        assert_eq!(
            release.download_url.as_deref(),
            Some("https://example.com/FileSqueezer.exe")
        );
        assert!(parse_release(json, "0.1.1", Language::English)
            .unwrap()
            .is_none());
    }
}
