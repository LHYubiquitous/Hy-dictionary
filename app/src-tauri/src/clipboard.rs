//! Cross-platform plain-text clipboard read/write.
//!
//! - macOS: `pbpaste` / `pbcopy` (UTF-8 locale)
//! - Windows: Native Win32 `CF_UNICODETEXT` via `user32.dll` + `kernel32.dll` (zero subprocess overhead)
//! - Linux: Wayland (`wl-paste` / `wl-copy`) with X11 (`xclip` / `xsel`) fallback
//! - iOS / Android: `tauri-plugin-clipboard-manager` (explicit user-triggered Paste / Copy only)

/// Reads plain text from the system clipboard using the platform-native backend.
pub fn read_text_for_app(app: &tauri::AppHandle) -> Result<String, String> {
    #[cfg(mobile)]
    {
        use tauri_plugin_clipboard_manager::ClipboardExt;
        app.clipboard()
            .read_text()
            .map_err(|e| format!("Clipboard read failed: {e}"))
    }
    #[cfg(desktop)]
    {
        let _ = app;
        read_impl()
    }
}

/// Writes plain text to the system clipboard using the platform-native backend.
pub fn write_text_for_app(app: &tauri::AppHandle, text: &str) -> Result<(), String> {
    #[cfg(mobile)]
    {
        use tauri_plugin_clipboard_manager::ClipboardExt;
        app.clipboard()
            .write_text(text.to_owned())
            .map_err(|e| format!("Clipboard write failed: {e}"))
    }
    #[cfg(desktop)]
    {
        let _ = app;
        write_impl(text)
    }
}

/// Reads plain text from the system clipboard (desktop helper).
#[cfg(desktop)]
#[allow(dead_code)]
pub fn read_text() -> Result<String, String> {
    read_impl()
}

/// Writes plain text to the system clipboard (desktop helper).
#[cfg(desktop)]
#[allow(dead_code)]
pub fn write_text(text: &str) -> Result<(), String> {
    write_impl(text)
}

#[cfg(target_os = "macos")]
fn read_impl() -> Result<String, String> {
    let out = crate::platform::command("pbpaste")
        .env("LANG", "en_US.UTF-8")
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "macos")]
fn write_impl(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = crate::platform::command("pbcopy")
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("pbcopy failed".to_owned())
    }
}

#[cfg(target_os = "windows")]
mod winclip {
    use std::ffi::c_void;

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const MAX_CLIP_UTF16_UNITS: usize = 65_536;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    pub fn read() -> Result<String, String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return Ok(String::new());
            }
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                // Another application may momentarily hold the clipboard during polling.
                return Ok(String::new());
            }
            let _guard = ClipboardGuard;
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return Ok(String::new());
            }
            let ptr = GlobalLock(handle).cast::<u16>();
            if ptr.is_null() {
                return Ok(String::new());
            }
            let mut len = 0usize;
            while len < MAX_CLIP_UTF16_UNITS && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            GlobalUnlock(handle);
            Ok(text)
        }
    }

    pub fn write(text: &str) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * std::mem::size_of::<u16>();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("Clipboard is busy".to_owned());
            }
            let _guard = ClipboardGuard;
            if EmptyClipboard() == 0 {
                return Err("Failed to clear Windows clipboard".to_owned());
            }
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                return Err("Failed to allocate clipboard memory".to_owned());
            }
            let dst = GlobalLock(hmem).cast::<u16>();
            if dst.is_null() {
                GlobalFree(hmem);
                return Err("Failed to lock clipboard memory".to_owned());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            GlobalUnlock(hmem);
            if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                GlobalFree(hmem);
                return Err("Failed to set Windows clipboard data".to_owned());
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
fn read_impl() -> Result<String, String> {
    winclip::read()
}

#[cfg(target_os = "windows")]
fn write_impl(text: &str) -> Result<(), String> {
    winclip::write(text)
}

#[cfg(target_os = "linux")]
fn run_read_tool(program: &str, args: &[&str]) -> Option<Result<String, String>> {
    match crate::platform::command(program).args(args).output() {
        Ok(out) if out.status.success() => {
            Some(Ok(String::from_utf8_lossy(&out.stdout).into_owned()))
        }
        // Tool exists, but clipboard is empty or holds non-text data (normal during polling).
        Ok(_) => Some(Ok(String::new())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(format!("{program}: {e}"))),
    }
}

#[cfg(target_os = "linux")]
fn run_write_tool(program: &str, args: &[&str], text: &str) -> Option<Result<(), String>> {
    use std::io::Write;
    use std::process::Stdio;

    // Redirect stdout/stderr to null so xclip/wl-copy daemons do not block wait().
    let mut child = match crate::platform::command(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(Err(format!("{program}: {e}"))),
    };
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(text.as_bytes()) {
            return Some(Err(format!("{program} write error: {e}")));
        }
    }
    match child.wait() {
        Ok(st) if st.success() => Some(Ok(())),
        Ok(_) => Some(Err(format!("{program} failed"))),
        Err(e) => Some(Err(format!("{program} wait error: {e}"))),
    }
}

#[cfg(target_os = "linux")]
fn read_wayland_text() -> Option<Result<String, String>> {
    match run_read_tool("wl-paste", &["--no-newline", "--type", "text/plain;charset=utf-8"]) {
        Some(Ok(s)) if !s.is_empty() => Some(Ok(s)),
        Some(Ok(_)) => run_read_tool("wl-paste", &["--no-newline", "--type", "text/plain"]),
        other => other,
    }
}

#[cfg(target_os = "linux")]
fn read_impl() -> Result<String, String> {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    if is_wayland {
        if let Some(res) = read_wayland_text() {
            return res;
        }
    }
    if let Some(res) = run_read_tool("xclip", &["-o", "-selection", "clipboard"]) {
        return res;
    }
    if let Some(res) = run_read_tool("xsel", &["--clipboard", "--output"]) {
        return res;
    }
    if !is_wayland {
        if let Some(res) = read_wayland_text() {
            return res;
        }
    }
    Ok(String::new())
}

#[cfg(target_os = "linux")]
fn write_impl(text: &str) -> Result<(), String> {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    if is_wayland {
        if let Some(res) = run_write_tool("wl-copy", &[], text) {
            return res;
        }
    }
    if let Some(res) = run_write_tool("xclip", &["-selection", "clipboard"], text) {
        return res;
    }
    if let Some(res) = run_write_tool("xsel", &["--clipboard", "--input"], text) {
        return res;
    }
    if !is_wayland {
        if let Some(res) = run_write_tool("wl-copy", &[], text) {
            return res;
        }
    }
    Err("No clipboard utility found (install wl-clipboard on Wayland, or xclip/xsel on X11).".to_owned())
}

#[cfg(all(desktop, not(any(target_os = "macos", target_os = "windows", target_os = "linux"))))]
fn read_impl() -> Result<String, String> {
    Ok(String::new())
}

#[cfg(all(desktop, not(any(target_os = "macos", target_os = "windows", target_os = "linux"))))]
fn write_impl(_text: &str) -> Result<(), String> {
    Err("Clipboard write is not implemented on this platform".to_owned())
}
