//! Cross-platform OS utilities (process spawning, atomic writes, recursive copy).

#[cfg(desktop)]
use std::ffi::OsStr;
use std::path::Path;
#[cfg(desktop)]
use std::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Returns a stable identifier for the current OS.
pub const fn os_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux",
        target_os = "ios",
        target_os = "android"
    )))]
    {
        "other"
    }
}

/// Returns true when compiled for iOS or Android.
pub const fn is_mobile() -> bool {
    cfg!(any(target_os = "ios", target_os = "android"))
}

/// Creates a `Command` that suppresses console window flashes on Windows GUI builds.
#[cfg(desktop)]
pub fn command<S: AsRef<OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Parses Windows `ProxyServer` registry values such as `"127.0.0.1:7890"`,
/// `"http=127.0.0.1:7897;https=127.0.0.1:7897"`, or `"socks=127.0.0.1:1080"`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parse_windows_proxy_server(raw: &str) -> (Option<String>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    let with_scheme = |val: &str, default_scheme: &str| -> Option<String> {
        let v = val.trim();
        if v.is_empty() {
            return None;
        }
        if v.contains("://") {
            Some(v.to_owned())
        } else {
            Some(format!("{default_scheme}://{v}"))
        }
    };

    if !trimmed.contains('=') {
        let p = with_scheme(trimmed, "http");
        return (p.clone(), p);
    }

    let mut http = None;
    let mut https = None;
    let mut socks = None;
    for part in trimmed.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            match k.trim().to_ascii_lowercase().as_str() {
                "http" => http = with_scheme(v, "http"),
                "https" => https = with_scheme(v, "http"),
                "socks" | "socks5" => socks = with_scheme(v, "socks5h"),
                _ => {}
            }
        }
    }
    (
        http.or_else(|| socks.clone()),
        https.or_else(|| socks),
    )
}

#[cfg(target_os = "windows")]
fn detect_windows_system_proxy() -> (Option<String>, Option<String>) {
    use std::ffi::c_void;

    // Win64 HKEY_CURRENT_USER = ((HKEY)(ULONG_PTR)((LONG)0x80000001))
    const HKEY_CURRENT_USER: isize = (0x8000_0001u32 as i32) as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let enable_name = wide("ProxyEnable");
    let mut enabled: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            enable_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut enabled as *mut u32).cast::<c_void>(),
            &mut size,
        )
    };
    if rc != 0 || enabled == 0 {
        return (None, None);
    }

    let server_name = wide("ProxyServer");
    let mut bytes: u32 = 0;
    let rc_len = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            server_name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if rc_len != 0 || bytes == 0 || bytes > 4096 {
        return (None, None);
    }
    let mut buf = vec![0u16; (bytes as usize + 1) / 2];
    let rc_val = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            server_name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast::<c_void>(),
            &mut bytes,
        )
    };
    if rc_val != 0 {
        return (None, None);
    }
    let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let server = String::from_utf16_lossy(&buf[..nul_pos]);
    parse_windows_proxy_server(&server)
}

/// Parses `scutil --proxy` output on macOS into `(http_proxy, https_proxy, all_proxy)`.
pub fn parse_macos_scutil_proxy(output: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut http_en = false;
    let mut http_host = String::new();
    let mut http_port = String::new();
    let mut https_en = false;
    let mut https_host = String::new();
    let mut https_port = String::new();
    let mut socks_en = false;
    let mut socks_host = String::new();
    let mut socks_port = String::new();

    for line in output.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "HTTPEnable" => http_en = val == "1",
            "HTTPProxy" => http_host = val.to_owned(),
            "HTTPPort" => http_port = val.to_owned(),
            "HTTPSEnable" => https_en = val == "1",
            "HTTPSProxy" => https_host = val.to_owned(),
            "HTTPSPort" => https_port = val.to_owned(),
            "SOCKSEnable" => socks_en = val == "1",
            "SOCKSProxy" => socks_host = val.to_owned(),
            "SOCKSPort" => socks_port = val.to_owned(),
            _ => {}
        }
    }

    let make_url = |scheme: &str, host: &str, port: &str| -> Option<String> {
        if host.is_empty() || port.is_empty() || port == "0" {
            return None;
        }
        Some(format!("{scheme}://{host}:{port}"))
    };

    let http = if http_en {
        make_url("http", &http_host, &http_port)
    } else {
        None
    };
    let https = if https_en {
        make_url("http", &https_host, &https_port)
    } else {
        None
    };
    let socks = if socks_en {
        make_url("socks5h", &socks_host, &socks_port)
    } else {
        None
    };
    (http, https, socks)
}

#[cfg(target_os = "macos")]
fn detect_macos_system_proxy() -> (Option<String>, Option<String>, Option<String>) {
    let Ok(out) = command("scutil").arg("--proxy").output() else {
        return (None, None, None);
    };
    if !out.status.success() {
        return (None, None, None);
    }
    parse_macos_scutil_proxy(&String::from_utf8_lossy(&out.stdout))
}

/// Returns a `Command` targeting the platform `curl` binary without console windows on Windows.
/// On Windows and macOS, automatically inherits the OS system proxy (WinINet / `scutil --proxy`)
/// when no explicit proxy env var is set.
/// Desktop-only: mobile platforms (iOS/Android) use pure-Rust `crate::http`.
#[cfg(desktop)]
pub fn curl_command() -> Command {
    let has_env_proxy = std::env::var_os("HTTPS_PROXY").is_some()
        || std::env::var_os("https_proxy").is_some()
        || std::env::var_os("HTTP_PROXY").is_some()
        || std::env::var_os("http_proxy").is_some()
        || std::env::var_os("ALL_PROXY").is_some()
        || std::env::var_os("all_proxy").is_some();

    #[cfg(target_os = "windows")]
    {
        let mut cmd = command("curl.exe");
        if !has_env_proxy {
            let (http_p, https_p) = detect_windows_system_proxy();
            if let Some(p) = http_p {
                cmd.env("HTTP_PROXY", p);
            }
            if let Some(p) = https_p {
                cmd.env("HTTPS_PROXY", p);
            }
            cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
        }
        cmd
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = command("curl");
        if !has_env_proxy {
            let (http_p, https_p, socks_p) = detect_macos_system_proxy();
            if let Some(p) = http_p {
                cmd.env("HTTP_PROXY", p);
            }
            if let Some(p) = https_p {
                cmd.env("HTTPS_PROXY", p);
            }
            if let Some(p) = socks_p {
                cmd.env("ALL_PROXY", p);
            }
            cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
        }
        cmd
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = has_env_proxy;
        command("curl")
    }
}

/// Atomically replaces `path` by writing to a sibling temp file and renaming.
/// Handles Windows existing-destination replacement cleanly.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        #[cfg(target_os = "windows")]
        Err(_) if path.exists() => {
            let _ = std::fs::remove_file(path);
            std::fs::rename(&tmp, path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                e.to_string()
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e.to_string())
        }
    }
}

/// Pure-Rust recursive directory copy (cross-platform replacement for `cp -R`).
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            #[cfg(unix)]
            {
                let link_target = std::fs::read_link(&from)?;
                let _ = std::fs::remove_file(&to);
                std::os::unix::fs::symlink(link_target, &to)?;
            }
            #[cfg(not(unix))]
            {
                if from.is_dir() {
                    copy_dir_recursive(&from, &to)?;
                } else {
                    std::fs::copy(&from, &to)?;
                }
            }
        } else if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_creates_and_replaces() {
        let dir = std::env::temp_dir().join(format!("hy-plat-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("nested").join("data.json");

        atomic_write(&file, b"v1").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"v1");

        atomic_write(&file, b"v2-updated").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"v2-updated");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_dir_recursive_copies_nested_tree() {
        let dir = std::env::temp_dir().join(format!("hy-plat-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("src");
        let dst = dir.join("dst");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), b"hello").unwrap();
        std::fs::write(src.join("sub").join("b.txt"), b"world").unwrap();

        copy_dir_recursive(&src, &dst).unwrap();
        assert_eq!(std::fs::read(dst.join("a.txt")).unwrap(), b"hello");
        assert_eq!(std::fs::read(dst.join("sub").join("b.txt")).unwrap(), b"world");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_macos_scutil_proxy_output() {
        let sample = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n  HTTPSEnable : 1\n  HTTPSPort : 7890\n  HTTPSProxy : 127.0.0.1\n  SOCKSEnable : 1\n  SOCKSPort : 7891\n  SOCKSProxy : 127.0.0.1\n}\n";
        let (http, https, socks) = parse_macos_scutil_proxy(sample);
        assert_eq!(http.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(https.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(socks.as_deref(), Some("socks5h://127.0.0.1:7891"));

        let disabled = "<dictionary> {\n  HTTPEnable : 0\n  HTTPSEnable : 0\n  SOCKSEnable : 0\n}\n";
        assert_eq!(parse_macos_scutil_proxy(disabled), (None, None, None));
    }

    #[test]
    fn parses_windows_proxy_registry_formats() {
        assert_eq!(
            parse_windows_proxy_server("127.0.0.1:7890"),
            (
                Some("http://127.0.0.1:7890".to_owned()),
                Some("http://127.0.0.1:7890".to_owned())
            )
        );
        assert_eq!(
            parse_windows_proxy_server("http=127.0.0.1:7897;https=127.0.0.1:7898"),
            (
                Some("http://127.0.0.1:7897".to_owned()),
                Some("http://127.0.0.1:7898".to_owned())
            )
        );
        assert_eq!(
            parse_windows_proxy_server("socks=127.0.0.1:1080"),
            (
                Some("socks5h://127.0.0.1:1080".to_owned()),
                Some("socks5h://127.0.0.1:1080".to_owned())
            )
        );
        assert_eq!(parse_windows_proxy_server("  "), (None, None));
    }
}
