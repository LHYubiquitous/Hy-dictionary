//! Untrusted MDict HTML sanitizer (P1-06).
//! Strips active content and event handlers, blocks external/traversal URLs,
//! and rewrites same-source MDD resources to the platform `hyres` URI scheme
//! (`http://hyres.localhost/<source_id>/...` on Windows WebView2 and Android WebView,
//! `hyres://localhost/<source_id>/...` on macOS/iOS WKWebView and Linux WebKitGTK).

use crate::resources::{resolve_resource_key, sanitize_css, ResourcePolicyResult};

const STRIPPED_WITH_BODY: &[&str] = &[
    "script", "iframe", "object", "embed", "applet", "frame", "frameset", "form", "noscript",
];
const STRIPPED_VOID_TAGS: &[&str] = &["base", "meta"];

/// Returns the platform-appropriate base URL for the `hyres` custom URI protocol.
/// Tauri 2 maps custom protocols to `http://<scheme>.localhost` on Windows (WebView2)
/// and Android (WebView), and `<scheme>://localhost` on macOS/iOS (WKWebView)
/// and Linux (WebKitGTK).
pub const fn resource_base_url() -> &'static str {
    #[cfg(any(target_os = "windows", target_os = "android"))]
    {
        "http://hyres.localhost"
    }
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    {
        "hyres://localhost"
    }
}

/// Sanitizes untrusted dictionary HTML for rendering inside a script-disabled
/// `<iframe sandbox="allow-same-origin">`.
pub fn sanitize_entry_html(raw: &str, source_id: u32) -> String {
    sanitize_entry_html_with_base(raw, source_id, resource_base_url())
}

/// Like [`sanitize_entry_html`], using an explicit resource URL prefix
/// (e.g. `"http://hyres.localhost"` or `"hyres://localhost"`).
pub fn sanitize_entry_html_with_base(raw: &str, source_id: u32, resource_base: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let Some(rel_lt) = raw[i..].find('<') else {
            out.push_str(&raw[i..]);
            break;
        };
        out.push_str(&raw[i..i + rel_lt]);
        let tag_start = i + rel_lt;

        // HTML comments: strip
        if raw[tag_start..].starts_with("<!--") {
            if let Some(end) = raw[tag_start + 4..].find("-->") {
                i = tag_start + 4 + end + 3;
                continue;
            }
            break;
        }

        let Some(tag_end_rel) = find_tag_end(&raw[tag_start..]) else {
            // Unclosed `<`: emit escaped text.
            out.push_str("&lt;");
            i = tag_start + 1;
            continue;
        };
        let tag_end = tag_start + tag_end_rel;
        let inner = &raw[tag_start + 1..tag_end];
        let trimmed = inner.trim();

        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('?') {
            i = tag_end + 1;
            continue;
        }

        let is_closing = trimmed.starts_with('/');
        let name_part = if is_closing {
            trimmed[1..].trim_start()
        } else {
            trimmed
        };
        let tag_name_end = name_part
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(name_part.len());
        let tag_name = name_part[..tag_name_end].to_ascii_lowercase();

        if !is_closing && STRIPPED_WITH_BODY.contains(&tag_name.as_str()) {
            i = skip_until_closing(&raw, tag_end + 1, &tag_name);
            continue;
        }
        if STRIPPED_WITH_BODY.contains(&tag_name.as_str())
            || STRIPPED_VOID_TAGS.contains(&tag_name.as_str())
        {
            i = tag_end + 1;
            continue;
        }
        if !is_closing && tag_name == "style" {
            let body_start = tag_end + 1;
            let body_end = find_closing_start(&raw, body_start, "style").unwrap_or(raw.len());
            let cleaned = sanitize_css(&raw[body_start..body_end]);
            out.push_str("<style>");
            out.push_str(&cleaned);
            out.push_str("</style>");
            i = skip_until_closing(&raw, body_start, "style");
            continue;
        }

        if is_closing {
            out.push_str("</");
            out.push_str(&tag_name);
            out.push('>');
            i = tag_end + 1;
            continue;
        }

        let self_closing = trimmed.ends_with('/');
        let attr_str = if self_closing && name_part.len() > tag_name_end {
            name_part[tag_name_end..name_part.len() - 1].trim()
        } else {
            name_part[tag_name_end..].trim()
        };

        out.push('<');
        out.push_str(&tag_name);
        rewrite_attributes(attr_str, &tag_name, source_id, resource_base, &mut out);
        if self_closing {
            out.push_str(" /");
        }
        out.push('>');
        i = tag_end + 1;
    }

    out
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, b) in s.bytes().enumerate().skip(1) {
        match (quote, b) {
            (Some(q), c) if c == q => quote = None,
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(idx),
            _ => {}
        }
    }
    None
}

fn find_closing_start(raw: &str, from: usize, tag: &str) -> Option<usize> {
    let needle = format!("</{tag}");
    let lower = raw[from..].to_ascii_lowercase();
    let pos = lower.find(&needle)?;
    Some(from + pos)
}

fn skip_until_closing(raw: &str, from: usize, tag: &str) -> usize {
    let Some(close_start) = find_closing_start(raw, from, tag) else {
        return raw.len();
    };
    match raw[close_start..].find('>') {
        Some(rel) => close_start + rel + 1,
        None => raw.len(),
    }
}

fn rewrite_attributes(
    attr_str: &str,
    tag_name: &str,
    source_id: u32,
    resource_base: &str,
    out: &mut String,
) {
    let bytes = attr_str.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = attr_str[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let v = &attr_str[v_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                Some(v)
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                Some(&attr_str[v_start..i])
            }
        } else {
            None
        };

        if name.starts_with("on") || name == "srcdoc" || name == "formaction" {
            continue;
        }
        if name == "style" {
            if let Some(v) = val {
                let lv = v.to_ascii_lowercase();
                if lv.contains("expression(")
                    || lv.contains("javascript:")
                    || lv.contains("http://")
                    || lv.contains("https://")
                    || lv.contains("url(")
                {
                    continue;
                }
                push_attr(out, "style", Some(v));
            }
            continue;
        }
        if name == "href" {
            if let Some(v) = val {
                rewrite_href(v.trim(), tag_name, source_id, resource_base, out);
            }
            continue;
        }
        if matches!(name.as_str(), "src" | "poster" | "data-src") {
            if let Some(v) = val {
                if let ResourcePolicyResult::Allowed(key) = resolve_resource_key(v.trim()) {
                    let rewritten = format!("{resource_base}/{source_id}{key}");
                    push_attr(out, &name, Some(&rewritten));
                }
            }
            continue;
        }
        push_attr(out, &name, val);
    }
}

fn rewrite_href(
    url: &str,
    tag_name: &str,
    source_id: u32,
    resource_base: &str,
    out: &mut String,
) {
    let lower = url.to_ascii_lowercase();
    if let Some(target) = strip_prefix_ci(url, "entry://") {
        let headword = target.trim_start_matches('/').split('#').next().unwrap_or("");
        if !headword.is_empty() {
            push_attr(out, "href", Some("#"));
            push_attr(out, "data-entry-link", Some(headword));
        }
        return;
    }
    if let Some(sound) = strip_prefix_ci(url, "sound://").or_else(|| strip_prefix_ci(url, "snd://"))
    {
        push_attr(out, "href", Some("#"));
        push_attr(out, "data-sound-link", Some(sound.trim_start_matches('/')));
        return;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        push_attr(out, "href", Some("#"));
        push_attr(out, "data-external-link", Some(url));
        return;
    }
    if tag_name == "link" {
        if let ResourcePolicyResult::Allowed(key) = resolve_resource_key(url) {
            let rewritten = format!("{resource_base}/{source_id}{key}");
            push_attr(out, "href", Some(&rewritten));
        }
        return;
    }
    if url.starts_with('#') {
        push_attr(out, "href", Some(url));
    }
    // javascript:, vbscript:, data:, file:, etc. are dropped.
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.is_char_boundary(prefix.len()) && s[..prefix.len()].eq_ignore_ascii_case(prefix))
        .then(|| &s[prefix.len()..])
}

fn push_attr(out: &mut String, name: &str, val: Option<&str>) {
    out.push(' ');
    out.push_str(name);
    if let Some(v) = val {
        out.push_str("=\"");
        for c in v.chars() {
            match c {
                '"' => out.push_str("&quot;"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(c),
            }
        }
        out.push('"');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_scripts_handlers_and_hostile_urls() {
        let hostile = concat!(
            "<script>alert(1)</script>",
            "<img src=\"x\" onerror=\"alert(2)\">",
            "<img src=\"../secret.png\">",
            "<a href=\"javascript:alert(3)\">bad</a>",
            "<a href=\"https://evil.example/track\">ext</a>",
            "<iframe src=\"https://evil.example\"></iframe>",
            "<div style=\"width:expression(alert(4))\">ok</div>"
        );
        let clean = sanitize_entry_html(hostile, 7);
        assert!(!clean.contains("<script"));
        assert!(!clean.contains("alert(1)"));
        assert!(!clean.contains("onerror"));
        assert!(!clean.contains("secret.png"));
        assert!(!clean.contains("javascript:"));
        assert!(!clean.contains("<iframe"));
        assert!(!clean.contains("expression("));
        let base = resource_base_url();
        assert!(clean.contains(&format!("{base}/7/x")));
        assert!(clean.contains("data-external-link=\"https://evil.example/track\""));
    }

    #[test]
    fn rewrites_css_and_entry_links() {
        let html = "<link rel=\"stylesheet\" href=\"oalecd9.css\"><a href=\"entry://go\">go</a><a href=\"中文……\">utf8</a>";
        let base = resource_base_url();
        let clean = sanitize_entry_html(html, 3);
        assert!(clean.contains(&format!("href=\"{base}/3/oalecd9.css\"")));
        assert!(clean.contains("data-entry-link=\"go\""));

        let win_android_clean = sanitize_entry_html_with_base(html, 3, "http://hyres.localhost");
        assert!(win_android_clean.contains("href=\"http://hyres.localhost/3/oalecd9.css\""));
        let unix_ios_clean = sanitize_entry_html_with_base(html, 3, "hyres://localhost");
        assert!(unix_ios_clean.contains("href=\"hyres://localhost/3/oalecd9.css\""));

        #[cfg(any(target_os = "windows", target_os = "android"))]
        assert_eq!(resource_base_url(), "http://hyres.localhost");
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        assert_eq!(resource_base_url(), "hyres://localhost");
    }
}
