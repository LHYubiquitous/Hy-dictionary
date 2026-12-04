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
    mdd: Option<MddFile>,
    base_dir: Option<std::path::PathBuf>,
}

pub struct ResourcePayload {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

impl ResourceStore {
    /// Opens an MDD file only (used in unit tests).
    pub fn open(path: &Path) -> Result<Self, String> {
        let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
        let mdd = MddFile::open_with_options(path, &options).map_err(|e| e.to_string())?;
        Ok(Self {
            mdd: Some(mdd),
            base_dir: None,
        })
    }

    /// Opens a same-source resource store backed by an optional paired `.mdd`
    /// and the MDX's own directory (for companion loose `.css`/media files).
    pub fn open_for_source(mdx_path: &Path, mdd_path: Option<&Path>) -> Self {
        let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
        let mdd = mdd_path.and_then(|p| MddFile::open_with_options(p, &options).ok());
        let base_dir = mdx_path.parent().and_then(|d| d.canonicalize().ok());
        Self { mdd, base_dir }
    }

    /// Reads an allowlisted resource by normalized `/a/b.ext` key.
    /// Checks loose companion files inside `base_dir` first, then the paired MDD.
    /// Rejects non-UTF-8 CSS and mismatched image magic bytes; blocks raw SVG.
    pub fn get(&self, raw_url: &str) -> Option<ResourcePayload> {
        let ResourcePolicyResult::Allowed(slash_key) = resolve_resource_key(raw_url) else {
            return None;
        };
        let rel = slash_key.strip_prefix('/').unwrap_or(&slash_key);
        let bytes = self.read_loose(rel).or_else(|| self.read_mdd(&slash_key, rel))?;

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

    fn read_loose(&self, rel: &str) -> Option<Vec<u8>> {
        let base = self.base_dir.as_ref()?;
        let joined = rel
            .split('/')
            .filter(|part| !part.is_empty())
            .fold(base.to_path_buf(), |acc, part| acc.join(part));
        let candidate = joined.canonicalize().ok()?;
        if !candidate.starts_with(base) || !candidate.is_file() {
            return None;
        }
        let meta = std::fs::metadata(&candidate).ok()?;
        if meta.len() > 16 * 1024 * 1024 {
            return None;
        }
        std::fs::read(&candidate).ok()
    }

    fn read_mdd(&self, slash_key: &str, rel: &str) -> Option<Vec<u8>> {
        let mdd = self.mdd.as_ref()?;
        let backslash_key = slash_key.replace('/', "\\");
        let record = mdd
            .lookup(&backslash_key)
            .ok()
            .flatten()
            .or_else(|| mdd.lookup(slash_key).ok().flatten())
            .or_else(|| mdd.lookup(rel).ok().flatten())?;
        Some(record.bytes().to_vec())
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
    if lower_key.ends_with(".woff2") {
        return Some("font/woff2");
    }
    if lower_key.ends_with(".woff") {
        return Some("font/woff");
    }
    if lower_key.ends_with(".ttf") {
        return Some("font/ttf");
    }
    if lower_key.ends_with(".otf") {
        return Some("font/otf");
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

        let css = store.get("style.css").unwrap();
        assert_eq!(css.mime, "text/css");
        let css_text = String::from_utf8(css.bytes).unwrap();
        assert!(!css_text.contains("@import"));
        assert!(css_text.contains("color: red"));

        assert!(store.get("bad.png").is_none());
        assert!(store.get("icon.svg").is_none());
        assert!(store.get("../style.css").is_none());
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_nested_loose_companion_files_and_blocks_escape() {
        let dir = std::env::temp_dir().join(format!("hy-res-loose-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub").join("css")).unwrap();
        std::fs::write(dir.join("secret.css"), b"body{color:red}").unwrap();
        let mdx = dir.join("sub").join("dict.mdx");
        std::fs::write(&mdx, b"").unwrap();
        std::fs::write(dir.join("sub").join("css").join("theme.css"), b"a{color:blue}").unwrap();

        let store = ResourceStore::open_for_source(&mdx, None);
        let css = store.get("css/theme.css").unwrap();
        assert_eq!(css.mime, "text/css");
        assert!(String::from_utf8(css.bytes).unwrap().contains("color:blue"));
        assert!(store.get("../secret.css").is_none());
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
