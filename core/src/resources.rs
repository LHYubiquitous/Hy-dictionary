//! Same-source MDD resource policy and bounded reader (P1-06).
//! Mirrors the Phase 0 `resource_policy.py` rules in Rust.

use mdictlib::{ChecksumPolicy, MddFile, OpenOptions};
use std::path::Path;

const MAX_URL_BYTES: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourcePolicyResult {
    Allowed(String),
    Blocked,
}

/// Validates and normalizes an untrusted resource URL from dictionary HTML.
/// Rejects external schemes, UNC paths, query/fragment, double/invalid percent
/// encoding, control characters, and path traversal.
pub fn resolve_resource_key(raw_url: &str) -> ResourcePolicyResult {
    if raw_url.is_empty() || raw_url.len() > MAX_URL_BYTES {
        return ResourcePolicyResult::Blocked;
    }
    let Some(decoded) = percent_decode_strict(raw_url) else {
        return ResourcePolicyResult::Blocked;
    };
    if decoded.chars().any(|c| (c as u32) < 32 || (c as u32) == 127) {
        return ResourcePolicyResult::Blocked;
    }
    if decoded.chars().any(|c| matches!(c, ':' | '?' | '#' | '%')) {
        return ResourcePolicyResult::Blocked;
    }
    let normalized = decoded.replace('\\', "/");
    if normalized.starts_with("//") {
        return ResourcePolicyResult::Blocked;
    }
    let trimmed = normalized.strip_prefix('/').unwrap_or(&normalized);
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.iter().any(|p| matches!(*p, "" | "." | "..")) {
        return ResourcePolicyResult::Blocked;
    }
    ResourcePolicyResult::Allowed(format!("/{}", parts.join("/")))
}

fn percent_decode_strict(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub struct ResourceStore {
    mdd: MddFile,
}

pub struct ResourcePayload {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

impl ResourceStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
        let mdd = MddFile::open_with_options(path, &options).map_err(|e| e.to_string())?;
        Ok(Self { mdd })
    }

    /// Reads an allowlisted resource by normalized `/a/b.ext` key.
    /// Rejects non-UTF-8 CSS and mismatched image magic bytes; blocks raw SVG.
    pub fn get(&self, raw_url: &str) -> Option<ResourcePayload> {
        let ResourcePolicyResult::Allowed(slash_key) = resolve_resource_key(raw_url) else {
            return None;
        };
        let backslash_key = slash_key.replace('/', "\\");
        let record = self
            .mdd
            .lookup(&backslash_key)
            .ok()
            .flatten()
            .or_else(|| self.mdd.lookup(&slash_key).ok().flatten())
            .or_else(|| {
                let no_lead = slash_key.strip_prefix('/').unwrap_or(&slash_key);
                self.mdd.lookup(no_lead).ok().flatten()
            })?;

        let bytes = record.bytes().to_vec();
        let lower = slash_key.to_ascii_lowercase();
        let mime = classify_and_validate(&lower, &bytes)?;
        if mime == "text/css" {
            let text = std::str::from_utf8(&bytes).ok()?;
            let sanitized = sanitize_css(text);
            return Some(ResourcePayload {
                mime,
                bytes: sanitized.into_bytes(),
            });
        }
        Some(ResourcePayload { mime, bytes })
    }
}

fn classify_and_validate(lower_key: &str, bytes: &[u8]) -> Option<&'static str> {
    if lower_key.ends_with(".css") {
        return std::str::from_utf8(bytes).ok().map(|_| "text/css");
    }
    if lower_key.ends_with(".png") && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if (lower_key.ends_with(".jpg") || lower_key.ends_with(".jpeg"))
        && bytes.starts_with(&[0xff, 0xd8, 0xff])
    {
        return Some("image/jpeg");
    }
    if lower_key.ends_with(".gif") && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"))
    {
        return Some("image/gif");
    }
    if lower_key.ends_with(".webp")
        && bytes.len() >= 12
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
    {
        return Some("image/webp");
    }
    if lower_key.ends_with(".mp3") {
        return Some("audio/mpeg");
    }
    if lower_key.ends_with(".wav") {
        return Some("audio/wav");
    }
    if lower_key.ends_with(".ogg") {
        return Some("audio/ogg");
    }
    if lower_key.ends_with(".m4a") {
        return Some("audio/mp4");
    }
    // Block .svg and unknown binary types until an SVG sanitizer is validated.
    None
}

/// Strips `@import` rules and external/script `url(...)` references from CSS.
pub fn sanitize_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    for line in css.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.trim_start().starts_with("@import") {
            continue;
        }
        if lower.contains("expression(")
            || lower.contains("javascript:")
            || lower.contains("http://")
            || lower.contains("https://")
        {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdictlib::MddBuilder;

    #[test]
    fn blocks_hostile_urls_and_allows_safe_keys() {
        assert_eq!(
            resolve_resource_key("oalecd9.css"),
            ResourcePolicyResult::Allowed("/oalecd9.css".into())
        );
        assert_eq!(
            resolve_resource_key("\\thumb\\pic.jpg"),
            ResourcePolicyResult::Allowed("/thumb/pic.jpg".into())
        );
        for bad in [
            "",
            "https://evil.com/a.css",
            "javascript:alert(1)",
            "data:text/html,hi",
            "//server/share/a.png",
            "../secret.txt",
            "a/%2e%2e/secret.txt",
            "a/%252e%252e/secret.txt",
            "a.css?x=1",
            "a.css#frag",
            "a\x00.png",
            &"a".repeat(2049),
        ] {
            assert_eq!(
                resolve_resource_key(bad),
                ResourcePolicyResult::Blocked,
                "expected blocked for {bad:?}"
            );
        }
    }

    #[test]
    fn reads_valid_mdd_and_rejects_mismatched_or_svg() {
        let mut b = MddBuilder::new();
        b.add_resource("\\style.css", b"@import url('https://evil');\nbody { color: red; }")
            .unwrap();
        b.add_resource("\\bad.png", b"not-a-png").unwrap();
        b.add_resource("\\icon.svg", b"<svg></svg>").unwrap();
        let mut bytes = Vec::new();
        b.finish(&mut bytes).unwrap();
        let path = std::env::temp_dir().join(format!("hy-res-{}.mdd", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let store = ResourceStore::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        let css = store.get("style.css").unwrap();
        assert_eq!(css.mime, "text/css");
        let css_text = String::from_utf8(css.bytes).unwrap();
        assert!(!css_text.contains("@import"));
        assert!(css_text.contains("color: red"));

        assert!(store.get("bad.png").is_none());
        assert!(store.get("icon.svg").is_none());
        assert!(store.get("../style.css").is_none());
    }
}
