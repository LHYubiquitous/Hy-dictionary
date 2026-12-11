use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_POPUP_CHARS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardSettings {
    #[serde(default)]
    pub enabled: bool,
    /// `"single"` (every copy) | `"double"` (2× Cmd+C / Ctrl+C within `double_window_ms`)
    #[serde(default = "default_trigger_mode")]
    pub trigger_mode: String,
    /// `"popup"` (floating window near cursor) | `"main"` (focus main window & search)
    #[serde(default = "default_action")]
    pub action: String,
    #[serde(default = "default_double_window_ms")]
    pub double_window_ms: u64,
    #[serde(default = "default_shortcut")]
    pub toggle_shortcut: String,
    #[serde(default = "default_open_shortcut")]
    pub open_app_shortcut: String,
}

fn default_trigger_mode() -> String {
    "double".to_owned()
}

fn default_action() -> String {
    "popup".to_owned()
}

fn default_double_window_ms() -> u64 {
    900
}

fn default_shortcut() -> String {
    "Alt+Shift+C".to_owned()
}

fn default_open_shortcut() -> String {
    "Alt+Shift+D".to_owned()
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger_mode: default_trigger_mode(),
            action: default_action(),
            double_window_ms: default_double_window_ms(),
            toggle_shortcut: default_shortcut(),
            open_app_shortcut: default_open_shortcut(),
        }
    }
}

impl ClipboardSettings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .map(|mut cfg| {
                if cfg.double_window_ms == 650 {
                    cfg.double_window_ms = default_double_window_ms();
                }
                cfg.double_window_ms = cfg.double_window_ms.clamp(250, 2000);
                if cfg.trigger_mode != "single" && cfg.trigger_mode != "double" {
                    cfg.trigger_mode = default_trigger_mode();
                }
                if cfg.action != "popup" && cfg.action != "main" {
                    cfg.action = default_action();
                }
                cfg
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

/// Filters out clipboard noise (empty, overlong, pure URLs, pure file paths, pure numbers/symbols).
pub fn should_ignore_text(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_POPUP_CHARS {
        return true;
    }
    let low = trimmed.to_ascii_lowercase();
    if !trimmed.contains(char::is_whitespace)
        && (low.starts_with("http://")
            || low.starts_with("https://")
            || low.starts_with("ftp://")
            || low.starts_with("file://")
            || low.starts_with("mailto:")
            || trimmed.starts_with('/')
            || trimmed.starts_with("~/")
            || (trimmed.len() >= 3
                && trimmed.as_bytes()[1] == b':'
                && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/')))
    {
        return true;
    }
    let has_readable_letter = trimmed
        .chars()
        .any(|c| c.is_alphabetic() || ('\u{4E00}'..='\u{9FFF}').contains(&c));
    !has_readable_letter
}

/// Skips self-copies inside Hy-dictionary and sensitive password managers.
pub fn is_blocked_frontmost_app(bundle_or_name: Option<&str>) -> bool {
    let Some(id) = bundle_or_name else {
        return false;
    };
    let low = id.to_ascii_lowercase();
    const BLOCKED: &[&str] = &[
        "dev.hy.dictionary",
        "hy-dictionary",
        "1password",
        "bitwarden",
        "keepass",
        "lastpass",
        "dashlane",
        "enpass",
        "keychainaccess",
        "com.apple.passwords",
        "com.apple.keychain",
        "secrets",
    ];
    BLOCKED.iter().any(|b| low.contains(b))
}

/// Pure state machine for single-copy vs double-copy (2× Cmd+C / Ctrl+C) detection.
#[derive(Debug, Default)]
pub struct CopyTriggerDetector {
    pending: Option<(Instant, String)>,
}

impl CopyTriggerDetector {
    pub fn reset(&mut self) {
        self.pending = None;
    }

    /// Processes a newly detected clipboard change event (`changeCount` incremented).
    /// Returns `Some(text)` when the configured trigger condition is satisfied.
    pub fn on_copy_event(
        &mut self,
        text: &str,
        settings: &ClipboardSettings,
        now: Instant,
    ) -> Option<String> {
        let trimmed = text.trim();
        if should_ignore_text(trimmed) {
            self.pending = None;
            return None;
        }
        if settings.trigger_mode == "single" {
            self.pending = None;
            return Some(trimmed.to_owned());
        }
        // Double-copy mode: same text copied twice within `double_window_ms`.
        let window = Duration::from_millis(settings.double_window_ms.clamp(250, 2000));
        if let Some((prev_at, prev_text)) = &self.pending {
            if now.duration_since(*prev_at) <= window && prev_text == trimmed {
                self.pending = None;
                return Some(trimmed.to_owned());
            }
        }
        self.pending = Some((now, trimmed.to_owned()));
        None
    }
}

/// Native platform clipboard sequence number (increments on every Cmd+C / Ctrl+C,
/// even when the copied text is identical to the previous clipboard contents).
#[cfg(target_os = "macos")]
pub fn clipboard_change_count() -> u64 {
    use objc2_app_kit::NSPasteboard;
    let pb = NSPasteboard::generalPasteboard();
    pb.changeCount() as u64
}

#[cfg(target_os = "macos")]
pub fn read_clipboard_native() -> Option<String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    let pb = NSPasteboard::generalPasteboard();
    if let Some(ns_str) = unsafe { pb.stringForType(NSPasteboardTypeString) } {
        let s = ns_str.to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    crate::clipboard::read_text().ok().filter(|s| !s.is_empty())
}

#[cfg(target_os = "macos")]
pub fn frontmost_app_id() -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    let ws = NSWorkspace::sharedWorkspace();
    let app = ws.frontmostApplication()?;
    let bid = app.bundleIdentifier()?;
    Some(bid.to_string())
}

/// Raises Hy-dictionary's floating popup above other macOS apps so it reliably becomes
/// visible when triggered from Chrome, Preview, WeChat, or fullscreen spaces.
#[cfg(target_os = "macos")]
#[allow(deprecated)]
pub fn activate_app_for_popup() {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    let app = NSRunningApplication::currentApplication();
    let _ = app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
}

#[cfg(not(target_os = "macos"))]
pub fn activate_app_for_popup() {}

#[cfg(target_os = "windows")]
pub fn clipboard_change_count() -> u64 {
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    unsafe { GetClipboardSequenceNumber() as u64 }
}

#[cfg(target_os = "windows")]
pub fn read_clipboard_native() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

#[cfg(target_os = "windows")]
pub fn frontmost_app_id() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn clipboard_change_count() -> u64 {
    0
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn read_clipboard_native() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn frontmost_app_id() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_noise_and_password_managers() {
        assert!(should_ignore_text(""));
        assert!(should_ignore_text("   "));
        assert!(should_ignore_text("https://example.com/path"));
        assert!(should_ignore_text("/Users/haoyu/file.pdf"));
        assert!(should_ignore_text("123456.78"));
        assert!(!should_ignore_text("back out of"));
        assert!(!should_ignore_text("机器学习"));

        assert!(is_blocked_frontmost_app(Some("dev.hy.dictionary")));
        assert!(is_blocked_frontmost_app(Some("com.1password.1password")));
        assert!(is_blocked_frontmost_app(Some("com.apple.Passwords")));
        assert!(!is_blocked_frontmost_app(Some("com.apple.Preview")));
        assert!(!is_blocked_frontmost_app(Some("com.google.Chrome")));
    }

    #[test]
    fn single_and_double_copy_trigger_logic() {
        let mut det = CopyTriggerDetector::default();
        let t0 = Instant::now();

        let single = ClipboardSettings {
            enabled: true,
            trigger_mode: "single".to_owned(),
            ..ClipboardSettings::default()
        };
        assert_eq!(
            det.on_copy_event("  serendipity  ", &single, t0),
            Some("serendipity".to_owned())
        );

        let dbl = ClipboardSettings {
            enabled: true,
            trigger_mode: "double".to_owned(),
            double_window_ms: 600,
            ..ClipboardSettings::default()
        };
        // First copy arms detector, does not fire.
        assert_eq!(det.on_copy_event("ephemeral", &dbl, t0), None);
        // Second copy of same text within 600 ms fires!
        assert_eq!(
            det.on_copy_event("ephemeral", &dbl, t0 + Duration::from_millis(300)),
            Some("ephemeral".to_owned())
        );
        // Third copy starts a new pair, does not immediately refire.
        assert_eq!(
            det.on_copy_event("ephemeral", &dbl, t0 + Duration::from_millis(450)),
            None
        );
        // Different text resets pair.
        assert_eq!(
            det.on_copy_event("ubiquitous", &dbl, t0 + Duration::from_millis(550)),
            None
        );
        // Expired window (> 600 ms) does not fire.
        assert_eq!(
            det.on_copy_event("ubiquitous", &dbl, t0 + Duration::from_millis(1300)),
            None
        );
    }
}
