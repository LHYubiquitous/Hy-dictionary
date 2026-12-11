//! Pure-Rust ABBYY Lingvo `.dsl` / `.dsl.dz` / `.dsl.gz` dictionary reader.
//!
//! ABBYY Lingvo DSL is the dominant open/community dictionary format for
//! Russian and Eastern European bilingual dictionaries (including UTF-16LE
//! `.dsl` files and dictzip-compressed `.dsl.dz` archives).
//!
//! Security & safety properties:
//! - Bounded RFC 1952 GZIP / dictzip decompression (`MAX_DSL_DECOMPRESSED_BYTES`)
//!   to protect against zip bombs.
//! - HTML-escapes all untrusted dictionary text before converting DSL markup
//!   tags (`[b]`, `[i]`, `[p]`, `[ex]`, `[trn]`, `[t]`, `[ref]`, `[mN]`) into
//!   safe HTML compatible with `crate::structured` and `crate::sanitize`.
//! - Preserves full entry content with zero silent truncation.

use crate::language;
use crate::{Hit, LookupError, MatchKind, RedirectStatus, MAX_QUERY_CHARS, MAX_REDIRECT_HOPS};
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Hard upper bound on decompressed `.dsl` / `.dsl.dz` payload size (256 MiB).
const MAX_DSL_DECOMPRESSED_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DslMetadata {
    pub name: Option<String>,
    pub index_language: Option<String>,
    pub contents_language: Option<String>,
}

#[derive(Debug, Clone)]
struct DslEntry {
    headword: String,
    raw_dsl: String,
    rendered_html: String,
}

/// In-memory indexed ABBYY Lingvo `.dsl` / `.dsl.dz` / `.dsl.gz` dictionary.
#[derive(Debug)]
pub struct DslDictionary {
    metadata: DslMetadata,
    entries: Vec<DslEntry>,
    /// Normalized lowercase headword -> indices into `entries`.
    index: HashMap<String, Vec<usize>>,
}

/// Returns `true` when `path` has a `.dsl`, `.dsl.dz`, or `.dsl.gz` extension
/// (case-insensitive).
pub fn is_dsl_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".dsl") || lower.ends_with(".dsl.dz") || lower.ends_with(".dsl.gz")
}

impl DslDictionary {
    /// Opens and indexes a `.dsl`, `.dsl.dz`, or `.dsl.gz` file from disk.
    pub fn open(path: &Path) -> Result<Self, LookupError> {
        let bytes = std::fs::read(path)
            .map_err(|e| LookupError::Dictionary(format!("failed to read DSL file: {e}")))?;
        Self::from_bytes(&bytes)
    }

    /// Parses a `.dsl` or gzip/dictzip-compressed `.dsl.dz`/`.dsl.gz` payload.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LookupError> {
        let payload = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            decompress_gzip_bounded(bytes, MAX_DSL_DECOMPRESSED_BYTES)?
        } else {
            if bytes.len() > MAX_DSL_DECOMPRESSED_BYTES {
                return Err(LookupError::Dictionary(format!(
                    "DSL file exceeds size limit ({} bytes)",
                    MAX_DSL_DECOMPRESSED_BYTES
                )));
            }
            bytes.to_vec()
        };

        let text = decode_dsl_text(&payload);
        Ok(Self::from_str(&text))
    }

    /// Parses decoded DSL text into an indexed dictionary.
    pub fn from_str(text: &str) -> Self {
        let mut metadata = DslMetadata::default();
        let mut entries: Vec<DslEntry> = Vec::new();
        let mut index: HashMap<String, Vec<usize>> = HashMap::new();

        let mut pending_headwords: Vec<String> = Vec::new();
        let mut body_lines: Vec<String> = Vec::new();

        let flush = |headwords: &mut Vec<String>,
                     body: &mut Vec<String>,
                     entries: &mut Vec<DslEntry>,
                     index: &mut HashMap<String, Vec<usize>>| {
            if headwords.is_empty() || body.is_empty() {
                headwords.clear();
                body.clear();
                return;
            }
            let raw_dsl = body.join("\n");
            let primary_hw = clean_display_headword(&headwords[0]);
            let rendered_html = render_dsl_entry_html(&primary_hw, &raw_dsl);
            let entry_idx = entries.len();
            entries.push(DslEntry {
                headword: primary_hw,
                raw_dsl,
                rendered_html,
            });

            let mut seen_keys: HashSet<String> = HashSet::new();
            for raw_hw in headwords.iter() {
                for variant in expand_headword_variants(raw_hw) {
                    let norm = language::normalize_query(&variant);
                    if norm.is_empty() {
                        continue;
                    }
                    let lower = norm.to_lowercase();
                    if seen_keys.insert(lower.clone()) {
                        index.entry(lower).or_default().push(entry_idx);
                    }
                }
            }
            headwords.clear();
            body.clear();
        };

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');

            // Header directives appear before entries (or at top of file).
            if pending_headwords.is_empty() && body_lines.is_empty() && line.starts_with('#') {
                parse_header_line(line, &mut metadata);
                continue;
            }

            if line.trim().is_empty() {
                flush(&mut pending_headwords, &mut body_lines, &mut entries, &mut index);
                continue;
            }

            let is_indented = line.starts_with('\t') || line.starts_with(' ');
            if is_indented {
                if !pending_headwords.is_empty() {
                    let trimmed = line.strip_prefix('\t').unwrap_or_else(|| line.trim_start());
                    body_lines.push(trimmed.to_owned());
                }
            } else {
                // New headword after a previous entry's body without a blank separator.
                if !body_lines.is_empty() {
                    flush(&mut pending_headwords, &mut body_lines, &mut entries, &mut index);
                }
                if !line.starts_with('#') {
                    pending_headwords.push(line.trim().to_owned());
                }
            }
        }
        flush(&mut pending_headwords, &mut body_lines, &mut entries, &mut index);

        Self {
            metadata,
            entries,
            index,
        }
    }

    pub fn metadata(&self) -> &DslMetadata {
        &self.metadata
    }

    pub fn entry_count(&self) -> u64 {
        self.entries.len() as u64
    }

    /// Returns the raw unmodified DSL markup for an exact headword if present.
    pub fn raw_dsl_for(&self, headword: &str) -> Option<&str> {
        let key = language::normalize_query(headword).to_lowercase();
        let idx = self.index.get(&key)?.first().copied()?;
        Some(self.entries[idx].raw_dsl.as_str())
    }

    /// Exact, Unicode-lowercased, stress-stripped, inflection, and phrase lookup.
    pub fn lookup(&self, query: &str) -> Result<Vec<Hit>, LookupError> {
        let normalized = language::normalize_query(query);
        if normalized.is_empty() {
            return Err(LookupError::EmptyQuery);
        }
        if normalized.chars().count() > MAX_QUERY_CHARS {
            return Err(LookupError::QueryTooLong);
        }

        let lowered = normalized.to_lowercase();
        let exact = self.lookup_key(&lowered, MatchKind::Exact);
        if !exact.is_empty() {
            return Ok(exact);
        }

        let is_phrase = normalized.contains(' ');
        let inflections = if is_phrase {
            language::phrase_inflection_candidates(&normalized)
        } else {
            language::inflection_candidates(&normalized)
        };
        for lemma in inflections {
            let hits = self.lookup_key(
                &lemma.to_lowercase(),
                MatchKind::Inflection {
                    lemma: lemma.clone(),
                },
            );
            if !hits.is_empty() {
                return Ok(hits);
            }
        }

        if is_phrase {
            for prefix in language::phrase_prefixes(&normalized) {
                let hits = self.lookup_key(
                    &prefix.to_lowercase(),
                    MatchKind::PhraseFallback {
                        matched: prefix.clone(),
                    },
                );
                if !hits.is_empty() {
                    return Ok(hits);
                }
            }
        }

        Ok(Vec::new())
    }

    fn lookup_key(&self, key_lower: &str, match_kind: MatchKind) -> Vec<Hit> {
        let Some(indices) = self.index.get(key_lower) else {
            return Vec::new();
        };
        let mut hits = Vec::with_capacity(indices.len());
        for &idx in indices {
            let entry = &self.entries[idx];
            hits.push(self.resolve_entry(entry, match_kind.clone()));
        }
        hits
    }

    fn resolve_entry(&self, entry: &DslEntry, match_kind: MatchKind) -> Hit {
        let Some(first_target) = pure_dsl_redirect_target(&entry.raw_dsl) else {
            return Hit {
                headword: entry.headword.clone(),
                raw: entry.rendered_html.clone(),
                redirect: RedirectStatus::None,
                match_kind,
            };
        };

        let miss = |status| Hit {
            headword: entry.headword.clone(),
            raw: entry.rendered_html.clone(),
            redirect: status,
            match_kind: match_kind.clone(),
        };

        let mut target = first_target;
        let mut visited: HashSet<String> = HashSet::new();
        visited.insert(language::normalize_query(&entry.headword).to_lowercase());

        for hop in 0..MAX_REDIRECT_HOPS {
            let norm_target = language::normalize_query(&target).to_lowercase();
            if norm_target.is_empty() {
                return miss(RedirectStatus::Malformed);
            }
            if !visited.insert(norm_target.clone()) {
                return miss(RedirectStatus::Cycle);
            }
            let Some(target_idx) = self.index.get(&norm_target).and_then(|v| v.first().copied())
            else {
                return miss(RedirectStatus::Missing);
            };
            let target_entry = &self.entries[target_idx];
            match pure_dsl_redirect_target(&target_entry.raw_dsl) {
                None => {
                    return Hit {
                        headword: target_entry.headword.clone(),
                        raw: target_entry.rendered_html.clone(),
                        redirect: RedirectStatus::Followed {
                            from: entry.headword.clone(),
                        },
                        match_kind,
                    };
                }
                Some(next) => {
                    if hop + 1 == MAX_REDIRECT_HOPS {
                        return miss(RedirectStatus::DepthExceeded);
                    }
                    target = next;
                }
            }
        }
        miss(RedirectStatus::DepthExceeded)
    }
}

fn parse_header_line(line: &str, meta: &mut DslMetadata) {
    let rest = line.trim();
    if let Some(v) = extract_quoted_directive(rest, "#NAME") {
        meta.name = Some(v);
    } else if let Some(v) = extract_quoted_directive(rest, "#INDEX_LANGUAGE") {
        meta.index_language = Some(v);
    } else if let Some(v) = extract_quoted_directive(rest, "#CONTENTS_LANGUAGE") {
        meta.contents_language = Some(v);
    }
}

fn extract_quoted_directive(line: &str, key: &str) -> Option<String> {
    let after = line.strip_prefix(key)?;
    if !after.starts_with(char::is_whitespace) {
        return None;
    }
    let val = after.trim();
    let unquoted = val
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(val)
        .trim();
    if unquoted.is_empty() {
        None
    } else {
        Some(unquoted.to_owned())
    }
}

/// Decodes UTF-16LE (BOM), UTF-16BE (BOM), UTF-8 (with optional BOM) into UTF-8.
fn decode_dsl_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]));
        return char::decode_utf16(u16s)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]));
        return char::decode_utf16(u16s)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    let body = bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(bytes);
    String::from_utf8_lossy(body).into_owned()
}

/// Bounded RFC 1952 GZIP / dictzip (`.dsl.dz`) multi-member decompressor.
fn decompress_gzip_bounded(input: &[u8], max_bytes: usize) -> Result<Vec<u8>, LookupError> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    let mut member_count = 0usize;

    while pos < input.len() {
        if input.len() - pos < 18 || input[pos] != 0x1f || input[pos + 1] != 0x8b {
            if member_count > 0 && input[pos..].iter().all(|&b| b == 0) {
                break;
            }
            return Err(LookupError::Dictionary(
                "corrupt gzip/dictzip header in DSL file".into(),
            ));
        }
        if input[pos + 2] != 8 {
            return Err(LookupError::Dictionary(
                "unsupported gzip compression method in DSL file".into(),
            ));
        }
        let flags = input[pos + 3];
        // Skip fixed 10-byte RFC 1952 header.
        pos += 10;

        // FEXTRA (bit 2): dictzip stores its `RA` chunk table here.
        if flags & 0x04 != 0 {
            if input.len() - pos < 2 {
                return Err(LookupError::Dictionary("truncated gzip FEXTRA".into()));
            }
            let xlen = u16::from_le_bytes([input[pos], input[pos + 1]]) as usize;
            pos += 2;
            if input.len() - pos < xlen {
                return Err(LookupError::Dictionary("truncated gzip FEXTRA payload".into()));
            }
            pos += xlen;
        }
        // FNAME (bit 3): null-terminated original file name.
        if flags & 0x08 != 0 {
            let Some(nul) = input[pos..].iter().position(|&b| b == 0) else {
                return Err(LookupError::Dictionary("unterminated gzip FNAME".into()));
            };
            pos += nul + 1;
        }
        // FCOMMENT (bit 4): null-terminated comment.
        if flags & 0x10 != 0 {
            let Some(nul) = input[pos..].iter().position(|&b| b == 0) else {
                return Err(LookupError::Dictionary("unterminated gzip FCOMMENT".into()));
            };
            pos += nul + 1;
        }
        // FHCRC (bit 1): 2-byte header CRC16.
        if flags & 0x02 != 0 {
            if input.len() - pos < 2 {
                return Err(LookupError::Dictionary("truncated gzip FHCRC".into()));
            }
            pos += 2;
        }

        let mut state = InflateState::new_boxed(DataFormat::Raw);
        let mut chunk = vec![0u8; 64 * 1024];
        let mut member_out_len: u32 = 0;

        loop {
            let res = inflate(&mut state, &input[pos..], &mut chunk, MZFlush::None);
            pos += res.bytes_consumed;
            if res.bytes_written > 0 {
                if out.len().saturating_add(res.bytes_written) > max_bytes {
                    return Err(LookupError::Dictionary(format!(
                        "decompressed DSL exceeds safety limit ({max_bytes} bytes)"
                    )));
                }
                out.extend_from_slice(&chunk[..res.bytes_written]);
                member_out_len = member_out_len.wrapping_add(res.bytes_written as u32);
            }
            match res.status {
                Ok(MZStatus::StreamEnd) => break,
                Ok(MZStatus::Ok) => {
                    if res.bytes_consumed == 0 && res.bytes_written == 0 {
                        return Err(LookupError::Dictionary(
                            "truncated deflate stream in DSL archive".into(),
                        ));
                    }
                }
                Ok(MZStatus::NeedDict) | Err(_) => {
                    return Err(LookupError::Dictionary(
                        "corrupt deflate stream in DSL archive".into(),
                    ));
                }
            }
        }

        // 8-byte RFC 1952 trailer: CRC32 (4) + ISIZE (4).
        if input.len() - pos < 8 {
            return Err(LookupError::Dictionary("truncated gzip trailer".into()));
        }
        let expected_isize = u32::from_le_bytes([
            input[pos + 4],
            input[pos + 5],
            input[pos + 6],
            input[pos + 7],
        ]);
        if expected_isize != member_out_len {
            return Err(LookupError::Dictionary(
                "gzip trailer size mismatch in DSL archive".into(),
            ));
        }
        pos += 8;
        member_count += 1;
    }

    Ok(out)
}

/// Cleans DSL headword escapes and optional/unsorted braces for display.
fn clean_display_headword(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
            continue;
        }
        if c == '{' || c == '}' {
            continue;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

/// Expands DSL `{optional}` headword syntax into lookup variants:
/// - full text with braces removed (e.g. `{to }run` -> `to run`)
/// - text with `{...}` sections omitted (e.g. `{to }run` -> `run`)
/// - optional `(part)` collapsed when present
fn expand_headword_variants(raw: &str) -> Vec<String> {
    let mut with_braces_content = String::with_capacity(raw.len());
    let mut without_braces_content = String::with_capacity(raw.len());
    let mut in_brace = false;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                with_braces_content.push(next);
                if !in_brace {
                    without_braces_content.push(next);
                }
            }
            continue;
        }
        match c {
            '{' => in_brace = true,
            '}' => in_brace = false,
            _ => {
                with_braces_content.push(c);
                if !in_brace {
                    without_braces_content.push(c);
                }
            }
        }
    }

    let mut variants = Vec::new();
    let v1 = with_braces_content.trim().to_owned();
    if !v1.is_empty() {
        variants.push(v1.clone());
    }
    let v2 = without_braces_content.trim().to_owned();
    if !v2.is_empty() && v2 != v1 {
        variants.push(v2);
    }
    variants
}

/// Detects pure-redirect DSL bodies like `[m1][ref]target[/ref][/m]` or `<<target>>`.
fn pure_dsl_redirect_target(raw_dsl: &str) -> Option<String> {
    let mut stripped = raw_dsl.trim();
    // Only single-line minimal redirect entries are followed automatically.
    if stripped.contains('\n') {
        return None;
    }
    for prefix in ["[m1]", "[m2]", "[m]", "[trn]", "[i]", "[b]"] {
        if let Some(rest) = stripped.strip_prefix(prefix) {
            stripped = rest.trim();
        }
    }
    for suffix in ["[/m]", "[/trn]", "[/i]", "[/b]"] {
        if let Some(rest) = stripped.strip_suffix(suffix) {
            stripped = rest.trim();
        }
    }
    if let Some(inner) = stripped
        .strip_prefix("[ref]")
        .and_then(|s| s.strip_suffix("[/ref]"))
    {
        let target = inner.trim();
        if !target.is_empty() {
            return Some(target.to_owned());
        }
    }
    if let Some(inner) = stripped
        .strip_prefix("<<")
        .and_then(|s| s.strip_suffix(">>"))
    {
        let target = inner.trim();
        if !target.is_empty() {
            return Some(target.to_owned());
        }
    }
    None
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Converts a single DSL body line into safe escaped HTML.
fn render_dsl_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 32);
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    let mut open_tags: Vec<&'static str> = Vec::new();
    let mut skip_media = false;

    while i < chars.len() {
        let c = chars[i];

        // Escaped literal character: `\[`, `\]`, `\\`, `\{`, `\}`
        if c == '\\' && i + 1 < chars.len() {
            if !skip_media {
                out.push_str(&escape_html(&chars[i + 1].to_string()));
            }
            i += 2;
            continue;
        }

        // Cross-reference shorthand `<<target>>`
        if !skip_media && c == '<' && i + 1 < chars.len() && chars[i + 1] == '<' {
            if let Some(end) = find_double_angle_close(&chars, i + 2) {
                let target: String = chars[i + 2..end].iter().collect();
                let esc = escape_html(target.trim());
                out.push_str(&format!("<a href=\"entry://{esc}\">{esc}</a>"));
                i = end + 2;
                continue;
            }
        }

        // DSL bracket tag `[tag]` or `[/tag]`
        if c == '[' {
            if let Some(close) = find_tag_close(&chars, i + 1) {
                let tag_raw: String = chars[i + 1..close].iter().collect();
                let tag = tag_raw.trim();
                let lower = tag.to_ascii_lowercase();

                if lower == "s" {
                    skip_media = true;
                    i = close + 1;
                    continue;
                }
                if lower == "/s" {
                    skip_media = false;
                    i = close + 1;
                    continue;
                }
                if skip_media {
                    i = close + 1;
                    continue;
                }

                if lower == "ref" {
                    // Find matching `[/ref]` if present to emit an entry:// link.
                    if let Some((ref_text, next_idx)) = extract_until_close_tag(&chars, close + 1, "/ref") {
                        let esc = escape_html(ref_text.trim());
                        out.push_str(&format!("<a href=\"entry://{esc}\">{esc}</a>"));
                        i = next_idx;
                        continue;
                    }
                }

                if let Some(handled) = emit_dsl_tag(&lower, &mut out, &mut open_tags) {
                    if handled {
                        i = close + 1;
                        continue;
                    }
                }
            }
        }

        if !skip_media {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                _ => out.push(c),
            }
        }
        i += 1;
    }

    // Close any unclosed inline tags cleanly so the line is always well-formed.
    while let Some(tag) = open_tags.pop() {
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }

    out
}

fn find_double_angle_close(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j + 1 < chars.len() {
        if chars[j] == '>' && chars[j + 1] == '>' {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn find_tag_close(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j < chars.len() {
        if chars[j] == ']' {
            return Some(j);
        }
        if chars[j] == '[' || j - start > 64 {
            return None;
        }
        j += 1;
    }
    None
}

fn extract_until_close_tag(chars: &[char], start: usize, close_name: &str) -> Option<(String, usize)> {
    let mut j = start;
    let mut text = String::new();
    while j < chars.len() {
        if chars[j] == '[' {
            if let Some(end) = find_tag_close(chars, j + 1) {
                let tag: String = chars[j + 1..end].iter().collect();
                if tag.trim().eq_ignore_ascii_case(close_name) {
                    return Some((text, end + 1));
                }
            }
        }
        text.push(chars[j]);
        j += 1;
    }
    None
}

fn close_matching_tag(expected: &'static str, out: &mut String, open_tags: &mut Vec<&'static str>) {
    if let Some(pos) = open_tags.iter().rposition(|&t| t == expected) {
        while open_tags.len() > pos {
            if let Some(t) = open_tags.pop() {
                out.push_str("</");
                out.push_str(t);
                out.push('>');
            }
        }
    }
}

fn emit_dsl_tag(lower: &str, out: &mut String, open_tags: &mut Vec<&'static str>) -> Option<bool> {
    match lower {
        "b" => {
            out.push_str("<strong>");
            open_tags.push("strong");
            Some(true)
        }
        "/b" => {
            close_matching_tag("strong", out, open_tags);
            Some(true)
        }
        "i" => {
            out.push_str("<em>");
            open_tags.push("em");
            Some(true)
        }
        "/i" => {
            close_matching_tag("em", out, open_tags);
            Some(true)
        }
        "u" => {
            out.push_str("<u>");
            open_tags.push("u");
            Some(true)
        }
        "/u" => {
            close_matching_tag("u", out, open_tags);
            Some(true)
        }
        "p" => {
            out.push_str("<span class=\"pos\">");
            open_tags.push("span");
            Some(true)
        }
        "/p" => {
            close_matching_tag("span", out, open_tags);
            Some(true)
        }
        "t" => {
            out.push_str("<span class=\"ipa\">");
            open_tags.push("span");
            Some(true)
        }
        "/t" => {
            close_matching_tag("span", out, open_tags);
            Some(true)
        }
        "ex" => {
            out.push_str("<span class=\"ex\">");
            open_tags.push("span");
            Some(true)
        }
        "/ex" => {
            close_matching_tag("span", out, open_tags);
            Some(true)
        }
        "trn" => {
            out.push_str("<span class=\"trn\">");
            open_tags.push("span");
            Some(true)
        }
        "/trn" => {
            close_matching_tag("span", out, open_tags);
            Some(true)
        }
        "c" => {
            out.push_str("<span class=\"dsl-c\">");
            open_tags.push("span");
            Some(true)
        }
        "/c" => {
            close_matching_tag("span", out, open_tags);
            Some(true)
        }
        "*" | "/*" | "com" | "/com" | "!trs" | "/!trs" | "m" | "/m" | "/lang" | "sub" | "/sub"
        | "sup" | "/sup" => Some(true),
        _ if lower.starts_with("c ") => {
            out.push_str("<span class=\"dsl-c\">");
            open_tags.push("span");
            Some(true)
        }
        _ if lower.starts_with("lang ") => Some(true),
        _ if lower.starts_with('m') && lower[1..].chars().all(|d| d.is_ascii_digit()) => Some(true),
        _ => None,
    }
}

/// Renders an entire DSL entry body into safe HTML structured for `crate::structured`.
fn render_dsl_entry_html(headword: &str, raw_dsl: &str) -> String {
    let mut html = String::with_capacity(raw_dsl.len() + 128);
    html.push_str("<div class=\"hy-dsl-entry\"><h2 class=\"hw\">");
    html.push_str(&escape_html(headword));
    html.push_str("</h2>");

    for line in raw_dsl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let is_ex_line = lower.contains("[ex]") && !lower.contains("[trn]");
        let is_m_line = detect_dsl_indent(trimmed);
        let rendered = render_dsl_line(trimmed);
        if rendered.trim().is_empty() {
            continue;
        }
        if is_ex_line {
            html.push_str("<div class=\"ex\">");
            html.push_str(&rendered);
            html.push_str("</div>");
        } else if let Some(level) = is_m_line {
            html.push_str(&format!("<div class=\"dsl-m dsl-m{level}\">{rendered}</div>"));
        } else {
            html.push_str("<div class=\"dsl-line\">");
            html.push_str(&rendered);
            html.push_str("</div>");
        }
    }

    html.push_str("</div>");
    html
}

fn detect_dsl_indent(line: &str) -> Option<u8> {
    let rest = line.strip_prefix("[m")?;
    let end = rest.find(']')?;
    let digits = &rest[..end];
    if digits.is_empty() {
        return Some(1);
    }
    digits.parse::<u8>().ok().map(|n| n.min(9))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured;
    use miniz_oxide::deflate::compress_to_vec;

    fn make_gzip(payload: &[u8]) -> Vec<u8> {
        let mut gz = Vec::new();
        // RFC 1952 header with FEXTRA (simulating dictzip RA header) + FNAME
        gz.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x04 | 0x08, 0, 0, 0, 0, 0, 0x03]);
        // FEXTRA: 6 bytes ("RA" + dummy chunk metadata)
        gz.extend_from_slice(&6u16.to_le_bytes());
        gz.extend_from_slice(b"RA\x01\x00\x00\x00");
        // FNAME: "sample.dsl\0"
        gz.extend_from_slice(b"sample.dsl\0");
        // Raw DEFLATE payload
        let deflated = compress_to_vec(payload, 6);
        gz.extend_from_slice(&deflated);
        // CRC32 placeholder + ISIZE
        gz.extend_from_slice(&0u32.to_le_bytes());
        gz.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        gz
    }

    #[test]
    fn parses_utf8_utf16le_and_dictzip_russian_dsl_with_inflections_and_redirects() {
        let dsl_src = r#"#NAME "Russian-Chinese Sample"
#INDEX_LANGUAGE "Russian"
#CONTENTS_LANGUAGE "Chinese"

приве́т
	[t]prʲɪˈvʲet[/t]
	[m1][p]сущ.[/p] [trn]问候；致意；你好[/trn][/m]
	[m2][ex]Передай ему привет. — 代我向他问好。[/ex][/m]

кни́га
	[t]ˈknʲiɡə[/t]
	[m1][p]сущ.[/p] [trn]1. 书，书籍[/trn][/m]
	[m2][ex]Читать интересную книгу. — 读一本有趣的书。[/ex][/m]

чита́ть
	[m1][p]гл.[/p] [trn]读，阅读[/trn][/m]

ещё
	[m1][p]нареч.[/p] [trn]还，仍然，更[/trn][/m]

книжка
	[m1][ref]книга[/ref][/m]

{to }run
	[m1][p]v.[/p] [trn]跑；运行[/trn][/m]
"#;

        // 1. UTF-8 direct
        let dict = DslDictionary::from_str(dsl_src);
        assert_eq!(dict.metadata().name.as_deref(), Some("Russian-Chinese Sample"));
        assert_eq!(dict.metadata().index_language.as_deref(), Some("Russian"));
        assert_eq!(dict.entry_count(), 6);

        // Exact + stress-stripped + uppercase Cyrillic
        let hits = dict.lookup("Привет").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].headword, "приве́т");
        assert_eq!(hits[0].match_kind, MatchKind::Exact);
        assert!(hits[0].raw.contains("问候"));

        // Verify structured extraction integrates cleanly with rendered DSL HTML
        let parsed = structured::extract(&hits[0].raw);
        assert!(parsed.phonetics.iter().any(|p| p.ipa.contains("prʲɪˈvʲet")));
        assert!(!parsed.groups.is_empty());

        // Russian noun declension (`книгу` -> `книга`) and verb conjugation (`читаю` -> `читать`)
        let book_hits = dict.lookup("книгу").unwrap();
        assert_eq!(book_hits.len(), 1);
        assert_eq!(book_hits[0].headword, "кни́га");
        assert!(matches!(book_hits[0].match_kind, MatchKind::Inflection { .. }));

        let read_hits = dict.lookup("читаю").unwrap();
        assert_eq!(read_hits.len(), 1);
        assert_eq!(read_hits[0].headword, "чита́ть");

        // `е` <-> `ё` normalization (`еще` -> `ещё`)
        let yo_hits = dict.lookup("еще").unwrap();
        assert_eq!(yo_hits.len(), 1);
        assert_eq!(yo_hits[0].headword, "ещё");

        // DSL `[ref]` redirect
        let redir_hits = dict.lookup("книжка").unwrap();
        assert_eq!(redir_hits.len(), 1);
        assert_eq!(redir_hits[0].headword, "кни́га");
        assert_eq!(
            redir_hits[0].redirect,
            RedirectStatus::Followed {
                from: "книжка".into()
            }
        );

        // Optional `{to }` headword expansion matches both `run` and `to run`
        assert_eq!(dict.lookup("run").unwrap().len(), 1);
        assert_eq!(dict.lookup("to run").unwrap().len(), 1);

        // 2. UTF-16LE with BOM (classic ABBYY Lingvo Windows format)
        let mut utf16le = vec![0xFF, 0xFE];
        for unit in dsl_src.encode_utf16() {
            utf16le.extend_from_slice(&unit.to_le_bytes());
        }
        let dict_u16 = DslDictionary::from_bytes(&utf16le).unwrap();
        assert_eq!(dict_u16.entry_count(), 6);
        assert_eq!(dict_u16.lookup("книгу").unwrap()[0].headword, "кни́га");

        // 3. Dictzip / GZIP `.dsl.dz` (UTF-16LE inside gzip with FEXTRA + FNAME)
        let dz_bytes = make_gzip(&utf16le);
        let dict_dz = DslDictionary::from_bytes(&dz_bytes).unwrap();
        assert_eq!(dict_dz.entry_count(), 6);
        assert_eq!(dict_dz.lookup("привет").unwrap()[0].headword, "приве́т");
    }

    #[test]
    fn escapes_hostile_html_inside_dsl_entries() {
        let hostile = "test\n\t[m1]<script>alert(1)</script> [b]safe[/b] <<target>>[/m]\n";
        let dict = DslDictionary::from_str(hostile);
        let hits = dict.lookup("test").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(!hits[0].raw.contains("<script>"));
        assert!(hits[0].raw.contains("&lt;script&gt;"));
        assert!(hits[0].raw.contains("<strong>safe</strong>"));
        assert!(hits[0].raw.contains("entry://target"));
    }

    #[test]
    fn detects_dsl_extensions_case_insensitively() {
        assert!(is_dsl_path(Path::new("/tmp/ru-zh.dsl")));
        assert!(is_dsl_path(Path::new("/tmp/RU-ZH.DSL.DZ")));
        assert!(is_dsl_path(Path::new("/tmp/ru-zh.dsl.gz")));
        assert!(!is_dsl_path(Path::new("/tmp/ru-zh.mdx")));
    }
}
