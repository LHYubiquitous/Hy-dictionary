//! Phase A Document Import & Layout-Preserving Bilingual Translation module (`PD-02`).
//! Supports Markdown (`.md`/`.markdown`), Plain Text (`.txt`), and HTML (`.html`/`.htm`).
//! Preserves structural blocks (headings, paragraphs, blockquotes, lists, tables, non-translatable
//! code blocks & rules), splits paragraphs into abbreviation-aware sentences for 1-to-1 bilingual
//! alignment across all translation engines, caches translations locally per document fingerprint,
//! and exports layout-preserving bilingual Markdown / HTML.

use crate::ai::AiProfile;
use crate::translate::{self, TranslatedSegment, TranslationSettings};
use crate::vision::fnv1a_64_hex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 2 MiB ceiling for imported text/markdown/html documents.
pub const MAX_DOC_BYTES: usize = 2 * 1024 * 1024;
/// 80 MiB ceiling for imported PDF documents.
pub const MAX_PDF_BYTES: usize = 80 * 1024 * 1024;
/// Maximum parsed structural blocks per document.
pub const MAX_BLOCKS: usize = 4000;
/// Safe byte budget per single translation request (well below `translate.rs`'s 12 KiB cap).
const CHUNK_BYTE_BUDGET: usize = 5500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocBlock {
    pub id: usize,
    /// `"heading"` | `"paragraph"` | `"list_item"` | `"blockquote"` | `"code_block"` | `"table"` | `"hr"`
    pub kind: String,
    /// Heading level 1..=6, or list nesting depth 0..=4.
    pub level: u8,
    /// Preserved list marker (e.g. `"- "`, `"1. "`).
    pub prefix: String,
    /// Code block language hint (for `kind == "code_block"`).
    pub lang: String,
    /// Block text content (Markdown/TXT/HTML normalized prose or raw code).
    pub text: String,
    /// Table rows (`rows[0]` = header, `rows[1..]` = body) for `kind == "table"`.
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
    /// False for code blocks, rules, pure URLs, pure numbers/symbols.
    pub translatable: bool,
    /// Stable content fingerprint for caching.
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocBlockTranslation {
    pub block_hash: String,
    pub segments: Vec<TranslatedSegment>,
    #[serde(default)]
    pub table_rows: Vec<Vec<String>>,
    pub translation: String,
    pub provider: String,
    pub network: String,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedPdfMeta {
    pub title: String,
    pub doc_hash: String,
    pub byte_len: usize,
    pub pdf_url: String,
    pub engine_sig: String,
    pub cached_translations: HashMap<String, DocBlockTranslation>,
}

/// Raw positioned text run extracted from `PDF.js` `page.getTextContent()`.
/// Coordinates are in top-left normalized or PDF viewport points (`x`, `y` top-left origin).
#[derive(Debug, Clone, Deserialize)]
pub struct PdfTextItem {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedDocument {
    pub title: String,
    pub format: String,
    pub doc_hash: String,
    pub blocks: Vec<DocBlock>,
    pub translatable_count: usize,
    pub cached_translations: HashMap<String, DocBlockTranslation>,
    pub engine_sig: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BlockTranslateResponse {
    pub status: &'static str,
    pub provenance: &'static str,
    pub block_id: usize,
    pub result: Option<DocBlockTranslation>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DocDiskCache {
    entries: HashMap<String, DocBlockTranslation>,
}

pub fn detect_format(filename: &str) -> Result<&'static str, String> {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "md" | "markdown" => Ok("markdown"),
        "txt" => Ok("txt"),
        "html" | "htm" => Ok("html"),
        "" => Err(
            "Unsupported file format (missing extension). Supported: .pdf, .md, .markdown, .txt, .html, .htm."
                .to_owned(),
        ),
        _ => Err(format!(
            "Unsupported file format '.{ext}'. Supported: .pdf, .md, .markdown, .txt, .html, .htm."
        )),
    }
}

#[allow(dead_code)]
pub fn engine_signature(settings: &TranslationSettings, ai_profile: Option<&AiProfile>) -> String {
    engine_signature_for_target(settings, ai_profile, None)
}

pub fn engine_signature_for_target(
    settings: &TranslationSettings,
    ai_profile: Option<&AiProfile>,
    target_lang: Option<&str>,
) -> String {
    let eff_target = target_lang
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(translate::normalize_target_lang)
        .unwrap_or_else(|| translate::normalize_target_lang(&settings.default_target_lang));
    let foreign = translate::normalize_foreign_target_lang(&settings.foreign_target_lang);
    let lang_part = format!("tgt:{eff_target}:{foreign}");
    if settings.online_enabled {
        let model = if settings.online_provider == "ai-profile" {
            ai_profile.map(|p| p.model.as_str()).unwrap_or("")
        } else {
            ""
        };
        format!(
            "off:{}:{}|on:{}:{}|{lang_part}",
            settings.offline_engine, settings.offline_model, settings.online_provider, model
        )
    } else {
        format!(
            "off:{}:{}|{lang_part}",
            settings.offline_engine, settings.offline_model
        )
    }
}

fn cache_file_path(app_data_dir: &Path, doc_hash: &str) -> Result<PathBuf, String> {
    if doc_hash.is_empty() || !doc_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid document hash.".to_owned());
    }
    Ok(app_data_dir
        .join("doc_cache")
        .join(format!("{doc_hash}.json")))
}

fn load_disk_cache(app_data_dir: &Path, doc_hash: &str) -> DocDiskCache {
    let Ok(path) = cache_file_path(app_data_dir, doc_hash) else {
        return DocDiskCache::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<DocDiskCache>(&s).ok())
        .unwrap_or_default()
}

fn save_disk_cache(app_data_dir: &Path, doc_hash: &str, cache: &DocDiskCache) -> Result<(), String> {
    let path = cache_file_path(app_data_dir, doc_hash)?;
    let json = serde_json::to_string_pretty(cache).map_err(|e| e.to_string())?;
    crate::platform::atomic_write(&path, json.as_bytes())
}

pub fn clear_doc_cache(app_data_dir: &Path, doc_hash: &str) -> Result<(), String> {
    let path = cache_file_path(app_data_dir, doc_hash)?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Failed to clear doc cache: {e}"))?;
    }
    Ok(())
}

pub fn hydrate_cache_for_engine(
    app_data_dir: &Path,
    doc_hash: &str,
    engine_sig: &str,
) -> HashMap<String, DocBlockTranslation> {
    let disk = load_disk_cache(app_data_dir, doc_hash);
    let prefix = format!("{engine_sig}|");
    let mut out = HashMap::new();
    for (k, mut v) in disk.entries {
        if let Some(block_hash) = k.strip_prefix(&prefix) {
            v.cached = true;
            out.insert(block_hash.to_owned(), v);
        }
    }
    out
}

pub fn load_pdf_from_path(
    path: &Path,
    app_data_dir: &Path,
    engine_sig: &str,
) -> Result<(LoadedPdfMeta, Vec<u8>), String> {
    let title = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled.pdf")
        .to_owned();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "pdf" {
        return Err(format!("Expected a .pdf file, got '.{ext}'."));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read PDF file: {e}"))?;
    if !meta.is_file() {
        return Err("Selected PDF path is not a regular file.".to_owned());
    }
    if meta.len() as usize > MAX_PDF_BYTES {
        return Err(format!(
            "PDF exceeds size limit ({} MiB max).",
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read PDF: {e}"))?;
    let head = &bytes[..bytes.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err("File does not have a valid %PDF- header.".to_owned());
    }
    let doc_hash = fnv1a_64_hex(&bytes);
    let pdf_url = format!("{}/pdf/{doc_hash}", hy_core::sanitize::resource_base_url());
    let cached_translations = hydrate_cache_for_engine(app_data_dir, &doc_hash, engine_sig);
    let byte_len = bytes.len();
    Ok((
        LoadedPdfMeta {
            title,
            doc_hash,
            byte_len,
            pdf_url,
            engine_sig: engine_sig.to_owned(),
            cached_translations,
        },
        bytes,
    ))
}

fn is_page_number_noise(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.len() > 24 {
        return false;
    }
    let stripped = t.trim_matches(|c: char| matches!(c, '-' | '–' | '—' | '[' | ']' | '(' | ')' | ' ' | '|'));
    if !stripped.is_empty() && stripped.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let low = t.to_ascii_lowercase();
    (low.starts_with("page ") || low.starts_with("p. "))
        && low.chars().any(|c| c.is_ascii_digit())
        && low.split_whitespace().count() <= 4
}

fn join_pdf_lines(prev: &str, next: &str) -> String {
    let p = prev.trim_end();
    let n = next.trim_start();
    if p.is_empty() {
        return n.to_owned();
    }
    if n.is_empty() {
        return p.to_owned();
    }
    // Rejoin hyphenated line wraps (`trans-\nformer` -> `transformer`, Cyrillic too)
    if let Some(stripped) = p.strip_suffix('-').or_else(|| p.strip_suffix('\u{00AD}')) {
        let prev_alpha = stripped
            .chars()
            .last()
            .map(|c| c.is_alphabetic() && !('\u{4E00}'..='\u{9FFF}').contains(&c))
            .unwrap_or(false);
        let next_lower = n
            .chars()
            .next()
            .map(|c| c.is_lowercase())
            .unwrap_or(false);
        if prev_alpha && next_lower {
            return format!("{stripped}{n}");
        }
    }
    let last_cjk = p
        .chars()
        .last()
        .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .unwrap_or(false);
    let next_cjk = n
        .chars()
        .next()
        .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .unwrap_or(false);
    if last_cjk && next_cjk {
        format!("{p}{n}")
    } else {
        format!("{p} {n}")
    }
}

#[derive(Debug, Clone)]
struct PdfLine {
    text: String,
    x: f32,
    right: f32,
    y: f32,
    height: f32,
}

fn assemble_pdf_lines(mut items: Vec<PdfTextItem>) -> Vec<PdfLine> {
    if items.is_empty() {
        return Vec::new();
    }
    items.sort_by(|a, b| {
        let tol = a.height.min(b.height).max(6.0) * 0.45;
        if (a.y - b.y).abs() <= tol {
            a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    let mut lines: Vec<PdfLine> = Vec::new();
    for item in items {
        let txt = item.text.trim();
        if txt.is_empty() {
            continue;
        }
        let h = item.height.max(6.0);
        let right = item.x + item.width.max(0.0);

        if let Some(last) = lines.last_mut() {
            let tol = last.height.min(h) * 0.48;
            if (item.y - last.y).abs() <= tol {
                let gap = item.x - last.right;
                let need_space = gap > h * 0.14
                    && !last.text.ends_with(' ')
                    && !txt.starts_with(' ')
                    && !matches!(txt.chars().next(), Some(',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '。' | '，' | '；' | '：'));
                let last_cjk = last
                    .text
                    .chars()
                    .last()
                    .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
                    .unwrap_or(false);
                let next_cjk = txt
                    .chars()
                    .next()
                    .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
                    .unwrap_or(false);
                if need_space && !(last_cjk && next_cjk && gap < h * 0.6) {
                    last.text.push(' ');
                }
                last.text.push_str(txt);
                last.right = last.right.max(right);
                last.height = last.height.max(h);
                continue;
            }
        }
        lines.push(PdfLine {
            text: txt.to_owned(),
            x: item.x,
            right,
            y: item.y,
            height: h,
        });
    }
    lines
}

fn lines_to_blocks(
    lines: Vec<PdfLine>,
    col_width: f32,
    body_font: f32,
    page_num: usize,
    start_id: usize,
) -> Vec<DocBlock> {
    let mut blocks = Vec::new();
    let mut cur_text = String::new();
    let mut cur_kind = "paragraph";
    let mut cur_level: u8 = 0;
    let mut cur_prefix = String::new();
    let mut prev_line: Option<PdfLine> = None;

    let flush = |blocks: &mut Vec<DocBlock>,
                 text: &mut String,
                 kind: &str,
                 level: u8,
                 prefix: &mut String| {
        let cleaned = normalize_ws(text);
        text.clear();
        let pre = std::mem::take(prefix);
        if cleaned.is_empty() {
            return;
        }
        let tr = is_translatable_prose(&cleaned);
        let id = start_id + blocks.len();
        let hash_in = format!("pdf:p{page_num}:{kind}:{pre}:{cleaned}");
        blocks.push(DocBlock {
            id,
            kind: kind.to_owned(),
            level,
            prefix: pre,
            lang: String::new(),
            text: cleaned,
            rows: Vec::new(),
            translatable: tr,
            hash: fnv1a_64_hex(hash_in.as_bytes()),
        });
    };

    for line in lines {
        let is_heading = line.height >= body_font * 1.18
            && line.text.chars().count() <= 140
            && !line.text.ends_with(',');

        if is_heading {
            flush(&mut blocks, &mut cur_text, cur_kind, cur_level, &mut cur_prefix);
            let lvl = if line.height >= body_font * 1.55 {
                1
            } else if line.height >= body_font * 1.32 {
                2
            } else {
                3
            };
            cur_kind = "heading";
            cur_level = lvl;
            cur_text = line.text.clone();
            prev_line = Some(line);
            continue;
        }

        if let Some((indent, marker, body)) = parse_list_marker(&line.text) {
            flush(&mut blocks, &mut cur_text, cur_kind, cur_level, &mut cur_prefix);
            cur_kind = "list_item";
            cur_level = indent;
            cur_prefix = marker;
            cur_text = body;
            prev_line = Some(line);
            continue;
        }

        let should_merge = if let Some(prev) = &prev_line {
            if cur_kind == "heading" {
                // Allow multi-line heading if same large font size and tight vertical gap
                let same_big = (line.height - prev.height).abs() <= prev.height * 0.15;
                let v_gap = line.y - (prev.y + prev.height);
                same_big && v_gap >= -prev.height * 0.3 && v_gap <= prev.height * 0.8
            } else {
                let avg_h = (prev.height + line.height) * 0.5;
                let v_gap = line.y - (prev.y + prev.height);
                let prev_w = (prev.right - prev.x).max(0.0);
                let prev_ended_short = prev_w < col_width * 0.68
                    && prev
                        .text
                        .trim_end()
                        .ends_with(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | ':'));
                let indented_new_para = (line.x - prev.x) > avg_h * 1.1
                    && prev
                        .text
                        .trim_end()
                        .ends_with(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？'));
                v_gap >= -avg_h * 0.35
                    && v_gap <= avg_h * 0.95
                    && !prev_ended_short
                    && !indented_new_para
            }
        } else {
            false
        };

        if should_merge && !cur_text.is_empty() {
            cur_text = join_pdf_lines(&cur_text, &line.text);
            prev_line = Some(line);
        } else {
            flush(&mut blocks, &mut cur_text, cur_kind, cur_level, &mut cur_prefix);
            cur_kind = "paragraph";
            cur_level = 0;
            cur_text = line.text.clone();
            prev_line = Some(line);
        }
    }
    flush(&mut blocks, &mut cur_text, cur_kind, cur_level, &mut cur_prefix);
    blocks
}

/// Reconstructs clean, reading-order structural blocks from raw positioned `PDF.js` text items.
/// Handles single-column and two-column academic papers, removes header/footer page-number noise,
/// classifies headings/lists, and repairs hyphenated line wraps.
pub fn reconstruct_pdf_page_blocks(
    items: Vec<PdfTextItem>,
    page_width: f32,
    page_height: f32,
    page_num: usize,
) -> Vec<DocBlock> {
    let pw = page_width.max(100.0);
    let ph = page_height.max(100.0);

    // 1. Filter empty items and obvious header/footer page-number noise
    let filtered: Vec<PdfTextItem> = items
        .into_iter()
        .filter(|it| {
            let t = it.text.trim();
            if t.is_empty() {
                return false;
            }
            let in_margin = it.y < ph * 0.065 || it.y > ph * 0.925;
            !(in_margin && is_page_number_noise(t))
        })
        .collect();
    if filtered.is_empty() {
        return Vec::new();
    }

    // 2. Estimate median body font height
    let mut heights: Vec<f32> = filtered
        .iter()
        .filter(|it| it.text.trim().chars().count() >= 3)
        .map(|it| it.height.max(6.0))
        .collect();
    if heights.is_empty() {
        heights.push(11.0);
    }
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let body_font = heights[heights.len() / 2];

    // 3. Detect two-column layout in the page body region
    let gutter_left = pw * 0.46;
    let gutter_right = pw * 0.54;
    let mut left_count = 0usize;
    let mut right_count = 0usize;
    let mut cross_count = 0usize;

    for it in &filtered {
        if it.y < ph * 0.10 || it.y > ph * 0.90 {
            continue;
        }
        let r = it.x + it.width.max(0.0);
        if r <= gutter_right {
            left_count += 1;
        } else if it.x >= gutter_left {
            right_count += 1;
        } else {
            cross_count += 1;
        }
    }
    let body_total = left_count + right_count + cross_count;
    let is_two_col = body_total >= 14
        && left_count * 4 >= body_total
        && right_count * 4 >= body_total
        && cross_count * 8 <= body_total;

    if !is_two_col {
        let lines = assemble_pdf_lines(filtered);
        return lines_to_blocks(lines, pw * 0.82, body_font, page_num, 0);
    }

    // Two-column split: top wide banner -> left column -> right column -> bottom wide footer
    let mid_x = pw * 0.5;
    let mut top_wide = Vec::new();
    let mut col_left = Vec::new();
    let mut col_right = Vec::new();
    let mut bot_wide = Vec::new();

    for it in filtered {
        let r = it.x + it.width.max(0.0);
        let spans_center = it.x < gutter_left && r > gutter_right;
        if spans_center {
            if it.y < ph * 0.45 {
                top_wide.push(it);
            } else {
                bot_wide.push(it);
            }
        } else if (it.x + r) * 0.5 < mid_x {
            col_left.push(it);
        } else {
            col_right.push(it);
        }
    }

    let mut all_blocks = Vec::new();
    for (region, width) in [
        (top_wide, pw * 0.82),
        (col_left, pw * 0.42),
        (col_right, pw * 0.42),
        (bot_wide, pw * 0.82),
    ] {
        if region.is_empty() {
            continue;
        }
        let lines = assemble_pdf_lines(region);
        let part = lines_to_blocks(lines, width, body_font, page_num, all_blocks.len());
        all_blocks.extend(part);
    }
    all_blocks
}

/// Returns true if the text contains meaningful natural language prose worth translating.
pub fn is_translatable_prose(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("mailto:") {
        if !t.contains(' ') {
            return false;
        }
    }
    let has_cjk = t.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let alpha_count = t
        .chars()
        .filter(|c| c.is_alphabetic() && !('\u{4E00}'..='\u{9FFF}').contains(c))
        .count();
    has_cjk || alpha_count >= 2
}

fn make_block(
    id: usize,
    kind: &str,
    level: u8,
    prefix: String,
    lang: String,
    text: String,
    rows: Vec<Vec<String>>,
    translatable: bool,
) -> DocBlock {
    let hash_input = if kind == "table" {
        format!(
            "table:{}",
            rows.iter()
                .map(|r| r.join("\t"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    } else {
        format!("{kind}:{prefix}:{text}")
    };
    DocBlock {
        id,
        kind: kind.to_owned(),
        level,
        prefix,
        lang,
        text,
        rows,
        translatable,
        hash: fnv1a_64_hex(hash_input.as_bytes()),
    }
}

fn parse_list_marker(line: &str) -> Option<(u8, String, String)> {
    let leading_spaces = line.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    let indent_level = (leading_spaces / 2).min(4) as u8;
    let rest = line[leading_spaces..].trim_start();

    for bullet in ["- ", "* ", "+ ", "• "] {
        if let Some(body) = rest.strip_prefix(bullet) {
            return Some((indent_level, bullet.to_owned(), body.trim().to_owned()));
        }
    }
    // Ordered list: `1. ` or `1) `
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && digits <= 4 {
        let after = &rest[digits..];
        if let Some(body) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
            let marker = format!("{}{} ", &rest[..digits], &after[..1]);
            return Some((indent_level, marker, body.trim().to_owned()));
        }
    }
    None
}

fn is_hr_line(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let no_space: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if no_space.len() < 3 {
        return false;
    }
    let first = no_space.chars().next().unwrap();
    matches!(first, '-' | '*' | '_') && no_space.chars().all(|c| c == first)
}

fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    if !t.contains('|') || !t.contains('-') {
        return false;
    }
    t.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(stripped) = s.strip_prefix('|') {
        s = stripped;
    }
    if let Some(stripped) = s.strip_suffix('|') {
        s = stripped;
    }
    s.split('|').map(|cell| cell.trim().to_owned()).collect()
}

fn parse_markdown(content: &str) -> Vec<DocBlock> {
    let lines: Vec<&str> = content.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;

    while i < lines.len() && blocks.len() < MAX_BLOCKS {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block (``` or ~~~)
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence_char = trimmed.chars().next().unwrap();
            let fence_len = trimmed.chars().take_while(|&c| c == fence_char).count();
            let lang = trimmed[fence_len..].trim().to_owned();
            let mut code_lines = Vec::new();
            i += 1;
            while i < lines.len() {
                let l = lines[i];
                let lt = l.trim();
                let close_len = lt.chars().take_while(|&c| c == fence_char).count();
                if close_len >= fence_len && lt[close_len..].trim().is_empty() {
                    i += 1;
                    break;
                }
                code_lines.push(l);
                i += 1;
            }
            let id = blocks.len();
            blocks.push(make_block(
                id,
                "code_block",
                0,
                String::new(),
                lang,
                code_lines.join("\n"),
                Vec::new(),
                false,
            ));
            continue;
        }

        // ATX Heading (`#` .. `######`)
        if trimmed.starts_with('#') {
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) {
                let after = &trimmed[hashes..];
                if after.is_empty() || after.starts_with(' ') || after.starts_with('\t') {
                    let heading_text = after.trim().trim_end_matches('#').trim().to_owned();
                    let tr = is_translatable_prose(&heading_text);
                    let id = blocks.len();
                    blocks.push(make_block(
                        id,
                        "heading",
                        hashes as u8,
                        String::new(),
                        String::new(),
                        heading_text,
                        Vec::new(),
                        tr,
                    ));
                    i += 1;
                    continue;
                }
            }
        }

        // Horizontal rule
        if is_hr_line(trimmed) {
            let id = blocks.len();
            blocks.push(make_block(
                id,
                "hr",
                0,
                String::new(),
                String::new(),
                "---".to_owned(),
                Vec::new(),
                false,
            ));
            i += 1;
            continue;
        }

        // Markdown Table (`| a | b |` followed by `|---|---|`)
        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
            let mut rows = Vec::new();
            rows.push(split_table_row(line));
            i += 2; // skip header + separator
            while i < lines.len() {
                let row_line = lines[i].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                rows.push(split_table_row(row_line));
                i += 1;
            }
            let has_prose = rows
                .iter()
                .any(|r| r.iter().any(|c| is_translatable_prose(c)));
            let id = blocks.len();
            blocks.push(make_block(
                id,
                "table",
                0,
                String::new(),
                String::new(),
                String::new(),
                rows,
                has_prose,
            ));
            continue;
        }

        // Blockquote (`> ...`)
        if trimmed.starts_with('>') {
            let mut q_lines = Vec::new();
            while i < lines.len() {
                let lt = lines[i].trim();
                if let Some(rest) = lt.strip_prefix('>') {
                    let content_part = rest.trim();
                    if !content_part.is_empty() {
                        q_lines.push(content_part);
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            let text = q_lines.join(" ");
            if !text.is_empty() {
                let tr = is_translatable_prose(&text);
                let id = blocks.len();
                blocks.push(make_block(
                    id,
                    "blockquote",
                    0,
                    "> ".to_owned(),
                    String::new(),
                    text,
                    Vec::new(),
                    tr,
                ));
            }
            continue;
        }

        // List item
        if let Some((indent, prefix, first_body)) = parse_list_marker(line) {
            let mut parts = vec![first_body];
            i += 1;
            while i < lines.len() {
                let next = lines[i];
                let nt = next.trim();
                if nt.is_empty()
                    || parse_list_marker(next).is_some()
                    || nt.starts_with('#')
                    || nt.starts_with("```")
                    || nt.starts_with("~~~")
                    || nt.starts_with('>')
                    || is_hr_line(nt)
                {
                    break;
                }
                // Indented continuation line belongs to this list item
                if next.starts_with(' ') || next.starts_with('\t') {
                    parts.push(nt.to_owned());
                    i += 1;
                } else {
                    break;
                }
            }
            let text = parts.join(" ");
            let tr = is_translatable_prose(&text);
            let id = blocks.len();
            blocks.push(make_block(
                id,
                "list_item",
                indent,
                prefix,
                String::new(),
                text,
                Vec::new(),
                tr,
            ));
            continue;
        }

        // Normal paragraph (merge consecutive soft-wrapped lines)
        let mut p_lines = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i];
            let nt = next.trim();
            if nt.is_empty()
                || nt.starts_with('#')
                || nt.starts_with("```")
                || nt.starts_with("~~~")
                || nt.starts_with('>')
                || is_hr_line(nt)
                || parse_list_marker(next).is_some()
                || (nt.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]))
            {
                break;
            }
            p_lines.push(nt);
            i += 1;
        }
        let text = p_lines.join(" ");
        let tr = is_translatable_prose(&text);
        let id = blocks.len();
        blocks.push(make_block(
            id,
            "paragraph",
            0,
            String::new(),
            String::new(),
            text,
            Vec::new(),
            tr,
        ));
    }

    blocks
}

fn parse_txt(content: &str) -> Vec<DocBlock> {
    let mut blocks = Vec::new();
    let mut para = Vec::new();

    let flush_para = |para: &mut Vec<String>, blocks: &mut Vec<DocBlock>| {
        if para.is_empty() || blocks.len() >= MAX_BLOCKS {
            para.clear();
            return;
        }
        let text = para.join(" ");
        para.clear();
        let tr = is_translatable_prose(&text);
        let id = blocks.len();
        blocks.push(make_block(
            id,
            "paragraph",
            0,
            String::new(),
            String::new(),
            text,
            Vec::new(),
            tr,
        ));
    };

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush_para(&mut para, &mut blocks);
            continue;
        }
        if let Some((indent, prefix, body)) = parse_list_marker(line) {
            flush_para(&mut para, &mut blocks);
            if blocks.len() < MAX_BLOCKS {
                let tr = is_translatable_prose(&body);
                let id = blocks.len();
                blocks.push(make_block(
                    id,
                    "list_item",
                    indent,
                    prefix,
                    String::new(),
                    body,
                    Vec::new(),
                    tr,
                ));
            }
            continue;
        }
        para.push(trimmed.to_owned());
    }
    flush_para(&mut para, &mut blocks);
    blocks
}

fn strip_html_tag_block(html: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find(&open) {
        let start = cursor + rel_start;
        // Verify tag boundary after `<tag`
        let after_idx = start + open.len();
        let next_b = lower.as_bytes().get(after_idx).copied();
        if !matches!(next_b, None | Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'/')) {
            out.push_str(&html[cursor..after_idx]);
            cursor = after_idx;
            continue;
        }
        out.push_str(&html[cursor..start]);
        if let Some(rel_end) = lower[after_idx..].find(&close) {
            cursor = after_idx + rel_end + close.len();
        } else {
            cursor = html.len();
            break;
        }
    }
    out.push_str(&html[cursor..]);
    out
}

fn strip_html_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    while let Some(rel) = html[cursor..].find("<!--") {
        let start = cursor + rel;
        out.push_str(&html[cursor..start]);
        if let Some(end_rel) = html[start + 4..].find("-->") {
            cursor = start + 4 + end_rel + 3;
        } else {
            cursor = html.len();
            break;
        }
    }
    out.push_str(&html[cursor..]);
    out
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = s[i..].find(';') {
                if semi_rel <= 12 {
                    let ent = &s[i + 1..i + semi_rel];
                    let decoded = match ent {
                        "amp" => Some("&".to_owned()),
                        "lt" => Some("<".to_owned()),
                        "gt" => Some(">".to_owned()),
                        "quot" => Some("\"".to_owned()),
                        "apos" | "#39" | "#x27" => Some("'".to_owned()),
                        "nbsp" => Some(" ".to_owned()),
                        "mdash" => Some("—".to_owned()),
                        "ndash" => Some("–".to_owned()),
                        "hellip" => Some("…".to_owned()),
                        _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                            u32::from_str_radix(&ent[2..], 16)
                                .ok()
                                .and_then(char::from_u32)
                                .map(|c| c.to_string())
                        }
                        _ if ent.starts_with('#') => ent[1..]
                            .parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string()),
                        _ => None,
                    };
                    if let Some(val) = decoded {
                        out.push_str(&val);
                        i += semi_rel + 1;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_html(content: &str) -> Vec<DocBlock> {
    // Strip untrusted active/non-prose elements completely first.
    let mut cleaned = strip_html_comments(content);
    for tag in ["script", "style", "noscript", "iframe", "svg", "head"] {
        cleaned = strip_html_tag_block(&cleaned, tag);
    }

    let mut blocks = Vec::new();
    let mut cur_kind = "paragraph";
    let mut cur_level: u8 = 0;
    let mut cur_buf = String::new();
    let mut in_pre = false;

    let flush = |blocks: &mut Vec<DocBlock>, kind: &str, level: u8, buf: &mut String, pre: bool| {
        if blocks.len() >= MAX_BLOCKS {
            buf.clear();
            return;
        }
        let decoded = decode_html_entities(buf);
        buf.clear();
        let text = if pre {
            decoded.trim_matches('\n').to_owned()
        } else {
            normalize_ws(&decoded)
        };
        if text.is_empty() {
            return;
        }
        let prefix = match kind {
            "list_item" => "• ".to_owned(),
            "blockquote" => "> ".to_owned(),
            _ => String::new(),
        };
        let translatable = !pre && is_translatable_prose(&text);
        let id = blocks.len();
        blocks.push(make_block(
            id,
            if pre { "code_block" } else { kind },
            level,
            prefix,
            String::new(),
            text,
            Vec::new(),
            translatable,
        ));
    };

    let bytes = cleaned.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && blocks.len() < MAX_BLOCKS {
        if bytes[i] == b'<' {
            if let Some(gt_rel) = cleaned[i..].find('>') {
                let raw_tag = cleaned[i + 1..i + gt_rel].trim();
                let is_closing = raw_tag.starts_with('/');
                let name = raw_tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();

                match name.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        if !is_closing {
                            cur_kind = "heading";
                            cur_level = name.as_bytes()[1] - b'0';
                        } else {
                            cur_kind = "paragraph";
                            cur_level = 0;
                        }
                    }
                    "pre" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        in_pre = !is_closing;
                        cur_kind = if in_pre { "code_block" } else { "paragraph" };
                        cur_level = 0;
                    }
                    "blockquote" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        cur_kind = if is_closing { "paragraph" } else { "blockquote" };
                        cur_level = 0;
                    }
                    "li" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        cur_kind = if is_closing { "paragraph" } else { "list_item" };
                        cur_level = 0;
                    }
                    "p" | "div" | "section" | "article" | "tr" | "dt" | "dd" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        cur_kind = "paragraph";
                        cur_level = 0;
                    }
                    "hr" => {
                        flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
                        if blocks.len() < MAX_BLOCKS {
                            let id = blocks.len();
                            blocks.push(make_block(
                                id,
                                "hr",
                                0,
                                String::new(),
                                String::new(),
                                "---".to_owned(),
                                Vec::new(),
                                false,
                            ));
                        }
                    }
                    "br" => {
                        cur_buf.push('\n');
                    }
                    "td" | "th" => {
                        if !is_closing && !cur_buf.is_empty() {
                            cur_buf.push_str(" | ");
                        }
                    }
                    _ => {}
                }
                i += gt_rel + 1;
                continue;
            }
        }
        let ch = cleaned[i..].chars().next().unwrap();
        cur_buf.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut blocks, cur_kind, cur_level, &mut cur_buf, in_pre);
    blocks
}

pub fn parse_document_content(
    title: &str,
    content: &str,
    format: &str,
    app_data_dir: &Path,
    engine_sig: &str,
    warning: Option<String>,
) -> Result<LoadedDocument, String> {
    if content.len() > MAX_DOC_BYTES {
        return Err(format!(
            "Document exceeds size limit ({:.1} MiB max).",
            MAX_DOC_BYTES as f64 / (1024.0 * 1024.0)
        ));
    }
    let blocks = match format {
        "markdown" => parse_markdown(content),
        "txt" => parse_txt(content),
        "html" => parse_html(content),
        other => return Err(format!("Unsupported document format: {other}")),
    };
    let doc_hash = fnv1a_64_hex(content.as_bytes());
    let translatable_count = blocks.iter().filter(|b| b.translatable).count();

    // Hydrate cached block translations matching the current engine signature
    let disk = load_disk_cache(app_data_dir, &doc_hash);
    let prefix = format!("{engine_sig}|");
    let mut cached_translations = HashMap::new();
    for b in &blocks {
        let key = format!("{prefix}{}", b.hash);
        if let Some(mut hit) = disk.entries.get(&key).cloned() {
            hit.cached = true;
            cached_translations.insert(b.hash.clone(), hit);
        }
    }

    Ok(LoadedDocument {
        title: title.to_owned(),
        format: format.to_owned(),
        doc_hash,
        blocks,
        translatable_count,
        cached_translations,
        engine_sig: engine_sig.to_owned(),
        warning,
    })
}

pub fn load_document_from_path(
    path: &Path,
    app_data_dir: &Path,
    engine_sig: &str,
) -> Result<LoadedDocument, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read file: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a regular file.".to_owned());
    }
    let title = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_owned();
    let format = detect_format(&title)?;
    if meta.len() as usize > MAX_DOC_BYTES {
        return Err(format!(
            "Document exceeds size limit ({:.1} MiB max).",
            MAX_DOC_BYTES as f64 / (1024.0 * 1024.0)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read file: {e}"))?;
    let (content, warning) = match String::from_utf8(bytes) {
        Ok(s) => (s, None),
        Err(e) => (
            String::from_utf8_lossy(e.as_bytes()).into_owned(),
            Some("Non-UTF-8 bytes were decoded lossily.".to_owned()),
        ),
    };
    parse_document_content(&title, &content, format, app_data_dir, engine_sig, warning)
}

fn is_abbreviation(token: &str) -> bool {
    let clean = token
        .trim_matches(|c: char| matches!(c, '(' | '[' | '"' | '\'' | '“' | '‘' | '«'))
        .to_lowercase();
    matches!(
        clean.as_str(),
        "dr."
            | "mr."
            | "mrs."
            | "ms."
            | "prof."
            | "sr."
            | "jr."
            | "st."
            | "vs."
            | "etc."
            | "e.g."
            | "i.e."
            | "fig."
            | "figs."
            | "eq."
            | "eqs."
            | "no."
            | "al."
            | "vol."
            | "ch."
            | "sec."
            | "p."
            | "pp."
            | "inc."
            | "ltd."
            | "corp."
            | "u.s."
            | "u.k."
            | "jan."
            | "feb."
            | "mar."
            | "apr."
            | "aug."
            | "sep."
            | "sept."
            | "oct."
            | "nov."
            | "dec."
            | "z.b."
            | "d.h."
            | "bzw."
            | "u.a."
            | "ca."
            | "nr."
            | "usw."
            | "v.a."
            | "o.ä."
            | "s.o."
            | "s.u."
            | "z."
            | "d."
            | "u."
            | "г."
            | "гг."
            | "т.д."
            | "т.п."
            | "т.е."
            | "др."
            | "ул."
            | "стр."
            | "руб."
            | "см."
            | "н.э."
    )
}

/// Abbreviation-aware sentence splitter supporting both English and Chinese prose.
pub fn split_sentences(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let chars: Vec<(usize, char)> = trimmed.char_indices().collect();
    let mut sentences = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;

    while i < chars.len() {
        let (byte_idx, ch) = chars[i];

        // Chinese sentence-ending punctuation
        if matches!(ch, '。' | '！' | '？') {
            let mut end_i = i + 1;
            while end_i < chars.len()
                && matches!(chars[end_i].1, '”' | '’' | '」' | '』' | ')' | '）' | '"' | '\'')
            {
                end_i += 1;
            }
            let end_byte = if end_i < chars.len() {
                chars[end_i].0
            } else {
                trimmed.len()
            };
            let seg = trimmed[start..end_byte].trim();
            if !seg.is_empty() {
                sentences.push(seg.to_owned());
            }
            start = end_byte;
            i = end_i;
            continue;
        }

        // English sentence-ending punctuation (`.` `!` `?`)
        if matches!(ch, '.' | '!' | '?') {
            // Skip ellipsis `...`
            if ch == '.'
                && i + 1 < chars.len()
                && chars[i + 1].1 == '.'
            {
                i += 1;
                continue;
            }
            // Skip decimal numbers like `3.14`
            if ch == '.'
                && i > 0
                && chars[i - 1].1.is_ascii_digit()
                && i + 1 < chars.len()
                && chars[i + 1].1.is_ascii_digit()
            {
                i += 1;
                continue;
            }
            // Consume optional closing quote/paren
            let mut end_i = i + 1;
            while end_i < chars.len()
                && matches!(
                    chars[end_i].1,
                    '"' | '\'' | ')' | ']' | '“' | '”' | '‘' | '’' | '«' | '»'
                )
            {
                end_i += 1;
            }
            let at_end = end_i >= chars.len();
            let followed_by_space = !at_end && chars[end_i].1.is_whitespace();

            if at_end || followed_by_space {
                // Check abbreviation for `.`
                let end_punct = byte_idx + ch.len_utf8();
                let current_slice = &trimmed[start..end_punct];
                let last_word = current_slice.split_whitespace().last().unwrap_or("");
                let mut lw_chars = last_word.chars();
                let single_initial = ch == '.'
                    && lw_chars.next().is_some_and(|c| c.is_uppercase())
                    && lw_chars.next() == Some('.')
                    && lw_chars.next().is_none();
                let inside_url = last_word.contains("://") || last_word.starts_with("www.");

                if !(ch == '.' && (is_abbreviation(last_word) || single_initial || inside_url)) {
                    let end_byte = if end_i < chars.len() {
                        chars[end_i].0
                    } else {
                        trimmed.len()
                    };
                    let seg = trimmed[start..end_byte].trim();
                    if !seg.is_empty() {
                        sentences.push(seg.to_owned());
                    }
                    start = end_byte;
                    i = end_i;
                    continue;
                }
            }
        }

        i += 1;
    }

    if start < trimmed.len() {
        let tail = trimmed[start..].trim();
        if !tail.is_empty() {
            sentences.push(tail.to_owned());
        }
    }

    if sentences.is_empty() {
        vec![trimmed.to_owned()]
    } else {
        sentences
    }
}

fn translate_lines_chunked(
    lines: &[String],
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&AiProfile>,
    target_lang: Option<&str>,
) -> Result<(Vec<String>, String, String), (&'static str, String)> {
    let mut translated_all = Vec::with_capacity(lines.len());
    let mut provider_out = String::new();
    let mut network_out = String::new();

    let mut idx = 0usize;
    while idx < lines.len() {
        let mut chunk = Vec::new();
        let mut bytes = 0usize;
        while idx < lines.len() {
            let next_len = lines[idx].len() + 1;
            if !chunk.is_empty() && bytes + next_len > CHUNK_BYTE_BUDGET {
                break;
            }
            chunk.push(lines[idx].as_str());
            bytes += next_len;
            idx += 1;
        }
        let joined = chunk.join("\n");
        let res = translate::translate_sentence_with_ai_target(
            &joined,
            settings,
            app_data_dir,
            ai_profile,
            target_lang,
        );
        if res.status != "translated" {
            let msg = res
                .message
                .unwrap_or_else(|| format!("Translation error: {}", res.status));
            return Err((res.status, msg));
        }
        provider_out = res.provider.to_owned();
        network_out = res.network.to_owned();

        let tr_lines: Vec<String> = res
            .translation
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();

        if tr_lines.len() == chunk.len() {
            translated_all.extend(tr_lines);
        } else if res.segments.len() == chunk.len() {
            translated_all.extend(res.segments.into_iter().map(|s| s.translation));
        } else if chunk.len() == 1 {
            translated_all.push(res.translation.trim().to_owned());
        } else {
            // Provider merged/split lines differently: fall back to per-sentence calls so alignment stays 1:1.
            for item in chunk {
                let single = translate::translate_sentence_with_ai_target(
                    item,
                    settings,
                    app_data_dir,
                    ai_profile,
                    target_lang,
                );
                if single.status == "translated" {
                    translated_all.push(single.translation.trim().to_owned());
                } else {
                    translated_all.push(res.translation.trim().to_owned());
                }
            }
        }
    }

    Ok((translated_all, provider_out, network_out))
}

#[allow(dead_code)]
pub fn translate_doc_block(
    doc_hash: &str,
    block: &DocBlock,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&AiProfile>,
    bypass_cache: bool,
) -> BlockTranslateResponse {
    translate_doc_block_with_target(
        doc_hash,
        block,
        settings,
        app_data_dir,
        ai_profile,
        bypass_cache,
        None,
    )
}

pub fn translate_doc_block_with_target(
    doc_hash: &str,
    block: &DocBlock,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&AiProfile>,
    bypass_cache: bool,
    target_lang: Option<&str>,
) -> BlockTranslateResponse {
    if !block.translatable {
        return BlockTranslateResponse {
            status: "skipped",
            provenance: "translation",
            block_id: block.id,
            result: None,
            message: Some("Block does not require translation.".to_owned()),
        };
    }

    let sig = engine_signature_for_target(settings, ai_profile, target_lang);
    let cache_key = format!("{sig}|{}", block.hash);

    if !bypass_cache {
        let disk = load_disk_cache(app_data_dir, doc_hash);
        if let Some(mut hit) = disk.entries.get(&cache_key).cloned() {
            hit.cached = true;
            return BlockTranslateResponse {
                status: "ok",
                provenance: "translation",
                block_id: block.id,
                result: Some(hit),
                message: None,
            };
        }
    }

    let translation_result = if block.kind == "table" {
        let mut flat_cells = Vec::new();
        let mut coords = Vec::new();
        for (r_idx, row) in block.rows.iter().enumerate() {
            for (c_idx, cell) in row.iter().enumerate() {
                if is_translatable_prose(cell) {
                    flat_cells.push(cell.clone());
                    coords.push((r_idx, c_idx));
                }
            }
        }
        if flat_cells.is_empty() {
            return BlockTranslateResponse {
                status: "skipped",
                provenance: "translation",
                block_id: block.id,
                result: None,
                message: None,
            };
        }
        match translate_lines_chunked(&flat_cells, settings, app_data_dir, ai_profile, target_lang) {
            Ok((tr_cells, provider, network)) => {
                let mut table_rows = block.rows.clone();
                for ((r_idx, c_idx), tr) in coords.into_iter().zip(tr_cells.into_iter()) {
                    table_rows[r_idx][c_idx] = tr;
                }
                let joined = table_rows
                    .iter()
                    .map(|r| r.join(" | "))
                    .collect::<Vec<_>>()
                    .join("\n");
                DocBlockTranslation {
                    block_hash: block.hash.clone(),
                    segments: Vec::new(),
                    table_rows,
                    translation: joined,
                    provider,
                    network,
                    cached: false,
                }
            }
            Err((status, msg)) => {
                return BlockTranslateResponse {
                    status,
                    provenance: "translation",
                    block_id: block.id,
                    result: None,
                    message: Some(msg),
                };
            }
        }
    } else {
        let sentences = split_sentences(&block.text);
        match translate_lines_chunked(&sentences, settings, app_data_dir, ai_profile, target_lang) {
            Ok((tr_sentences, provider, network)) => {
                let segments: Vec<TranslatedSegment> = sentences
                    .iter()
                    .zip(tr_sentences.iter())
                    .enumerate()
                    .map(|(i, (src, tr))| TranslatedSegment {
                        prefix: if i == 0 {
                            block.prefix.clone()
                        } else {
                            String::new()
                        },
                        source: src.clone(),
                        translation: tr.clone(),
                        line_break: i == 0,
                    })
                    .collect();
                let full_tr = tr_sentences.join(" ");
                DocBlockTranslation {
                    block_hash: block.hash.clone(),
                    segments,
                    table_rows: Vec::new(),
                    translation: full_tr,
                    provider,
                    network,
                    cached: false,
                }
            }
            Err((status, msg)) => {
                return BlockTranslateResponse {
                    status,
                    provenance: "translation",
                    block_id: block.id,
                    result: None,
                    message: Some(msg),
                };
            }
        }
    };

    // Persist to document cache atomically
    let mut disk = load_disk_cache(app_data_dir, doc_hash);
    disk.entries.insert(cache_key, translation_result.clone());
    let _ = save_disk_cache(app_data_dir, doc_hash, &disk);

    BlockTranslateResponse {
        status: "ok",
        provenance: "translation",
        block_id: block.id,
        result: Some(translation_result),
        message: None,
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn export_bilingual_markdown(
    blocks: &[DocBlock],
    translations: &HashMap<String, DocBlockTranslation>,
) -> String {
    let mut out = String::new();
    for b in blocks {
        let tr = translations.get(&b.hash);
        match b.kind.as_str() {
            "heading" => {
                let hashes = "#".repeat(b.level.clamp(1, 6) as usize);
                out.push_str(&format!("{hashes} {}\n", b.text));
                if let Some(t) = tr {
                    if !t.translation.trim().is_empty() {
                        out.push_str(&format!("> {}\n", t.translation.trim()));
                    }
                }
                out.push('\n');
            }
            "code_block" => {
                out.push_str(&format!("```{}\n{}\n```\n\n", b.lang, b.text));
            }
            "hr" => {
                out.push_str("---\n\n");
            }
            "table" => {
                for (r_idx, row) in b.rows.iter().enumerate() {
                    let tr_row = tr.and_then(|t| t.table_rows.get(r_idx));
                    let cells: Vec<String> = row
                        .iter()
                        .enumerate()
                        .map(|(c_idx, c)| {
                            if let Some(tc) = tr_row.and_then(|r| r.get(c_idx)) {
                                if !tc.trim().is_empty() && tc.trim() != c.trim() {
                                    return format!("{c} / {tc}");
                                }
                            }
                            c.clone()
                        })
                        .collect();
                    out.push_str(&format!("| {} |\n", cells.join(" | ")));
                    if r_idx == 0 {
                        let sep = vec!["---"; row.len()].join(" | ");
                        out.push_str(&format!("| {sep} |\n"));
                    }
                }
                out.push('\n');
            }
            "list_item" => {
                let indent = "  ".repeat(b.level as usize);
                if let Some(t) = tr {
                    if !t.segments.is_empty() {
                        for (idx, seg) in t.segments.iter().enumerate() {
                            if idx == 0 {
                                out.push_str(&format!("{indent}{}{}\n", b.prefix, seg.source));
                            } else {
                                out.push_str(&format!("{indent}  {}\n", seg.source));
                            }
                            if !seg.translation.trim().is_empty() {
                                out.push_str(&format!("{indent}  *{}*\n", seg.translation.trim()));
                            }
                        }
                        out.push('\n');
                        continue;
                    }
                }
                out.push_str(&format!("{indent}{}{}\n\n", b.prefix, b.text));
            }
            "blockquote" => {
                if let Some(t) = tr {
                    if !t.segments.is_empty() {
                        for seg in &t.segments {
                            out.push_str(&format!("> {}\n", seg.source));
                            if !seg.translation.trim().is_empty() {
                                out.push_str(&format!("> *{}*\n", seg.translation.trim()));
                            }
                        }
                        out.push('\n');
                        continue;
                    }
                }
                out.push_str(&format!("> {}\n\n", b.text));
            }
            _ => {
                if let Some(t) = tr {
                    if !t.segments.is_empty() {
                        for seg in &t.segments {
                            out.push_str(&format!("{}\n", seg.source));
                            if !seg.translation.trim().is_empty() {
                                out.push_str(&format!("{}\n\n", seg.translation.trim()));
                            } else {
                                out.push('\n');
                            }
                        }
                        continue;
                    }
                }
                out.push_str(&format!("{}\n\n", b.text));
            }
        }
    }
    out.trim_end().to_owned() + "\n"
}

pub fn export_bilingual_html(
    title: &str,
    blocks: &[DocBlock],
    translations: &HashMap<String, DocBlockTranslation>,
) -> String {
    let mut body = String::new();
    for b in blocks {
        let tr = translations.get(&b.hash);
        match b.kind.as_str() {
            "heading" => {
                let lvl = b.level.clamp(1, 6);
                body.push_str(&format!("<h{lvl}>{}</h{lvl}>\n", escape_html(&b.text)));
                if let Some(t) = tr {
                    if !t.translation.trim().is_empty() {
                        body.push_str(&format!(
                            "<div class=\"bi-zh heading-zh\">{}</div>\n",
                            escape_html(t.translation.trim())
                        ));
                    }
                }
            }
            "code_block" => {
                body.push_str(&format!(
                    "<pre><code>{}</code></pre>\n",
                    escape_html(&b.text)
                ));
            }
            "hr" => body.push_str("<hr>\n"),
            "table" => {
                body.push_str("<table>\n");
                for (r_idx, row) in b.rows.iter().enumerate() {
                    let tag = if r_idx == 0 { "th" } else { "td" };
                    let tr_row = tr.and_then(|t| t.table_rows.get(r_idx));
                    body.push_str("<tr>");
                    for (c_idx, cell) in row.iter().enumerate() {
                        body.push_str(&format!("<{tag}><div>{}</div>", escape_html(cell)));
                        if let Some(tc) = tr_row.and_then(|r| r.get(c_idx)) {
                            if !tc.trim().is_empty() && tc.trim() != cell.trim() {
                                body.push_str(&format!(
                                    "<div class=\"bi-zh\">{}</div>",
                                    escape_html(tc.trim())
                                ));
                            }
                        }
                        body.push_str(&format!("</{tag}>"));
                    }
                    body.push_str("</tr>\n");
                }
                body.push_str("</table>\n");
            }
            "blockquote" => {
                body.push_str("<blockquote>");
                if let Some(t) = tr.filter(|t| !t.segments.is_empty()) {
                    for seg in &t.segments {
                        body.push_str(&format!(
                            "<div class=\"sent\"><div class=\"bi-src\">{}</div><div class=\"bi-zh\">{}</div></div>",
                            escape_html(&seg.source),
                            escape_html(&seg.translation)
                        ));
                    }
                } else {
                    body.push_str(&format!("<div class=\"bi-src\">{}</div>", escape_html(&b.text)));
                }
                body.push_str("</blockquote>\n");
            }
            "list_item" => {
                let pad = (b.level as usize) * 20;
                body.push_str(&format!("<div class=\"list-item\" style=\"margin-left:{pad}px\">"));
                if let Some(t) = tr.filter(|t| !t.segments.is_empty()) {
                    for (idx, seg) in t.segments.iter().enumerate() {
                        let pre = if idx == 0 { escape_html(&b.prefix) } else { String::new() };
                        body.push_str(&format!(
                            "<div class=\"sent\"><div class=\"bi-src\"><span class=\"prefix\">{pre}</span>{}</div><div class=\"bi-zh\">{}</div></div>",
                            escape_html(&seg.source),
                            escape_html(&seg.translation)
                        ));
                    }
                } else {
                    body.push_str(&format!(
                        "<div class=\"bi-src\"><span class=\"prefix\">{}</span>{}</div>",
                        escape_html(&b.prefix),
                        escape_html(&b.text)
                    ));
                }
                body.push_str("</div>\n");
            }
            _ => {
                body.push_str("<div class=\"para\">");
                if let Some(t) = tr.filter(|t| !t.segments.is_empty()) {
                    for seg in &t.segments {
                        body.push_str(&format!(
                            "<div class=\"sent\"><div class=\"bi-src\">{}</div><div class=\"bi-zh\">{}</div></div>",
                            escape_html(&seg.source),
                            escape_html(&seg.translation)
                        ));
                    }
                } else {
                    body.push_str(&format!("<div class=\"bi-src\">{}</div>", escape_html(&b.text)));
                }
                body.push_str("</div>\n");
            }
        }
    }

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{} — Bilingual</title>
<style>
:root {{ color-scheme: light dark; font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif; }}
body {{ max-width: 820px; margin: 32px auto; padding: 0 20px 64px; line-height: 1.6; background: Canvas; color: CanvasText; }}
h1, h2, h3, h4, h5, h6 {{ margin: 1.4em 0 0.25em; line-height: 1.3; }}
.heading-zh {{ margin-bottom: 0.9em; font-size: 0.95em; }}
.para, .list-item {{ margin: 0.85em 0; }}
.sent {{ margin: 0.4em 0; }}
.bi-src {{ font-size: 15px; }}
.bi-zh {{ font-size: 14.5px; color: color-mix(in srgb, CanvasText 72%, Canvas); border-left: 2px solid #7E1322; padding-left: 10px; margin-top: 3px; }}
.prefix {{ font-weight: 600; color: #7E1322; margin-right: 4px; }}
blockquote {{ margin: 1em 0; padding: 6px 14px; border-left: 3px solid #7E1322; background: color-mix(in srgb, CanvasText 4%, Canvas); border-radius: 0 6px 6px 0; }}
pre {{ padding: 12px 14px; border-radius: 8px; overflow-x: auto; background: color-mix(in srgb, CanvasText 6%, Canvas); font-size: 13px; }}
table {{ border-collapse: collapse; width: 100%; margin: 1em 0; }}
th, td {{ border: 1px solid color-mix(in srgb, CanvasText 18%, transparent); padding: 8px 10px; text-align: left; vertical-align: top; }}
th {{ background: color-mix(in srgb, CanvasText 5%, Canvas); }}
hr {{ border: 0; border-top: 1px solid color-mix(in srgb, CanvasText 16%, transparent); margin: 1.5em 0; }}
@media print {{ body {{ max-width: none; margin: 0; }} }}
</style>
</head>
<body>
{body}
</body>
</html>
"#,
        escape_html(title)
    )
}

pub fn write_export_file(path: &Path, content: &str) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "md" | "markdown" | "html" | "htm") {
        return Err("Export path must end in .md or .html.".to_owned());
    }
    crate::platform::atomic_write(path, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_preserving_headings_lists_tables_quotes_and_code() {
        let md = r#"# Introduction

Dr. Smith visited the U.S. in 2025. She studied Fig. 2 carefully!

> Important quote line one
> and line two.

- First bullet item
  continued here
- Second bullet

| Term | Meaning |
| --- | --- |
| Cache | Fast storage |

```rust
fn main() { println!("keep untouched"); }
```

---
"#;
        let blocks = parse_markdown(md);
        let kinds: Vec<&str> = blocks.iter().map(|b| b.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec![
                "heading",
                "paragraph",
                "blockquote",
                "list_item",
                "list_item",
                "table",
                "code_block",
                "hr"
            ]
        );
        assert_eq!(blocks[0].level, 1);
        assert_eq!(blocks[0].text, "Introduction");
        assert!(blocks[1].translatable);
        assert_eq!(blocks[3].text, "First bullet item continued here");
        assert_eq!(blocks[5].rows.len(), 2);
        assert_eq!(blocks[5].rows[1], vec!["Cache", "Fast storage"]);
        assert!(!blocks[6].translatable);
        assert_eq!(blocks[6].lang, "rust");
        assert!(!blocks[7].translatable);
    }

    #[test]
    fn splits_sentences_without_breaking_abbreviations_or_decimals() {
        let text = "Dr. Smith checked Fig. 2 (v3.14) in the U.S. today. Did it work? Yes! 第一句。第二句！";
        let sents = split_sentences(text);
        assert_eq!(
            sents,
            vec![
                "Dr. Smith checked Fig. 2 (v3.14) in the U.S. today.",
                "Did it work?",
                "Yes!",
                "第一句。",
                "第二句！"
            ]
        );
    }

    #[test]
    fn html_parser_strips_hostile_scripts_and_decodes_entities() {
        let html = r#"<html><head><title>x</title><style>body{color:red}</style></head>
<body>
<script>alert('xss')</script>
<h1>Tom &amp; Jerry</h1>
<p>Hello &quot;world&quot;.</p>
<pre>const x = 1 &lt; 2;</pre>
</body></html>"#;
        let blocks = parse_html(html);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].kind, "heading");
        assert_eq!(blocks[0].text, "Tom & Jerry");
        assert_eq!(blocks[1].text, "Hello \"world\".");
        assert_eq!(blocks[2].kind, "code_block");
        assert!(!blocks[2].translatable);
        assert_eq!(blocks[2].text, "const x = 1 < 2;");
        assert!(!blocks.iter().any(|b| b.text.contains("alert")));
    }

    #[test]
    fn exports_bilingual_markdown_and_escaped_html() {
        let md = "# Title\n\nFirst sentence. Second sentence.\n\n```js\nalert(1)\n```\n";
        let blocks = parse_markdown(md);
        let mut trs = HashMap::new();
        trs.insert(
            blocks[0].hash.clone(),
            DocBlockTranslation {
                block_hash: blocks[0].hash.clone(),
                segments: vec![TranslatedSegment {
                    prefix: String::new(),
                    source: "Title".to_owned(),
                    translation: "标题".to_owned(),
                    line_break: true,
                }],
                table_rows: Vec::new(),
                translation: "标题".to_owned(),
                provider: "test".to_owned(),
                network: "offline".to_owned(),
                cached: false,
            },
        );
        trs.insert(
            blocks[1].hash.clone(),
            DocBlockTranslation {
                block_hash: blocks[1].hash.clone(),
                segments: vec![
                    TranslatedSegment {
                        prefix: String::new(),
                        source: "First sentence.".to_owned(),
                        translation: "第一句。".to_owned(),
                        line_break: true,
                    },
                    TranslatedSegment {
                        prefix: String::new(),
                        source: "Second sentence.".to_owned(),
                        translation: "第二句。".to_owned(),
                        line_break: false,
                    },
                ],
                table_rows: Vec::new(),
                translation: "第一句。 第二句。".to_owned(),
                provider: "test".to_owned(),
                network: "offline".to_owned(),
                cached: false,
            },
        );

        let md_out = export_bilingual_markdown(&blocks, &trs);
        assert!(md_out.contains("# Title\n> 标题"));
        assert!(md_out.contains("First sentence.\n第一句。"));
        assert!(md_out.contains("```js\nalert(1)\n```"));

        let html_out = export_bilingual_html("<script>x</script>", &blocks, &trs);
        assert!(html_out.contains("&lt;script&gt;x&lt;/script&gt;"));
        assert!(!html_out.contains("<script>"));
        assert!(html_out.contains("第一句。"));
    }

    #[test]
    fn disk_cache_hydrates_by_engine_sig_and_export_rejects_bad_ext() {
        let dir = std::env::temp_dir().join(format!("hy-doc-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let content = "# Hello\n\nThis is a sample paragraph.";
        let sig = "off:argos-local:|on:deepl:";
        let doc1 =
            parse_document_content("demo.md", content, "markdown", &dir, sig, None).unwrap();
        assert_eq!(doc1.translatable_count, 2);
        assert!(doc1.cached_translations.is_empty());

        let mut disk = DocDiskCache::default();
        let b0 = &doc1.blocks[0];
        disk.entries.insert(
            format!("{sig}|{}", b0.hash),
            DocBlockTranslation {
                block_hash: b0.hash.clone(),
                segments: vec![TranslatedSegment {
                    prefix: String::new(),
                    source: "Hello".to_owned(),
                    translation: "你好".to_owned(),
                    line_break: true,
                }],
                table_rows: Vec::new(),
                translation: "你好".to_owned(),
                provider: "deepl".to_owned(),
                network: "online".to_owned(),
                cached: false,
            },
        );
        save_disk_cache(&dir, &doc1.doc_hash, &disk).unwrap();

        let doc2 =
            parse_document_content("demo.md", content, "markdown", &dir, sig, None).unwrap();
        assert_eq!(doc2.cached_translations.len(), 1);
        assert!(doc2.cached_translations[&b0.hash].cached);

        // Different engine signature must NOT return stale cache
        let doc3 = parse_document_content(
            "demo.md",
            content,
            "markdown",
            &dir,
            "off:argos-local:",
            None,
        )
        .unwrap();
        assert!(doc3.cached_translations.is_empty());

        clear_doc_cache(&dir, &doc1.doc_hash).unwrap();
        let doc4 =
            parse_document_content("demo.md", content, "markdown", &dir, sig, None).unwrap();
        assert!(doc4.cached_translations.is_empty());

        assert!(write_export_file(&dir.join("evil.sh"), "rm -rf /").is_err());
        let ok_path = dir.join("out.md");
        write_export_file(&ok_path, "# ok\n").unwrap();
        assert_eq!(std::fs::read_to_string(&ok_path).unwrap(), "# ok\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reconstructs_two_column_pdf_reading_order_hyphens_and_strips_page_numbers() {
        let pw = 600.0;
        let ph = 800.0;
        let mut items = vec![
            // Top full-width title
            PdfTextItem { text: "Neural Translation Study".into(), x: 140.0, y: 50.0, width: 320.0, height: 18.0 },
            // Left column (8 items across lines)
            PdfTextItem { text: "Left col para one".into(), x: 40.0, y: 120.0, width: 220.0, height: 11.0 },
            PdfTextItem { text: "tests an algo-".into(), x: 40.0, y: 134.0, width: 210.0, height: 11.0 },
            PdfTextItem { text: "rithm cleanly.".into(), x: 40.0, y: 148.0, width: 120.0, height: 11.0 },
            PdfTextItem { text: "Left col line four".into(), x: 40.0, y: 180.0, width: 210.0, height: 11.0 },
            PdfTextItem { text: "continues nicely.".into(), x: 40.0, y: 194.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Left col extra A.".into(), x: 40.0, y: 220.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Left col extra B.".into(), x: 40.0, y: 250.0, width: 180.0, height: 11.0 },
            // Right column (7 items)
            PdfTextItem { text: "Right col begins here".into(), x: 320.0, y: 120.0, width: 220.0, height: 11.0 },
            PdfTextItem { text: "after left column ends.".into(), x: 320.0, y: 134.0, width: 210.0, height: 11.0 },
            PdfTextItem { text: "Right col extra A.".into(), x: 320.0, y: 170.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Right col extra B.".into(), x: 320.0, y: 200.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Right col extra C.".into(), x: 320.0, y: 230.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Right col extra D.".into(), x: 320.0, y: 260.0, width: 180.0, height: 11.0 },
            PdfTextItem { text: "Right col extra E.".into(), x: 320.0, y: 290.0, width: 180.0, height: 11.0 },
            // Bottom page number noise
            PdfTextItem { text: "12".into(), x: 290.0, y: 765.0, width: 20.0, height: 10.0 },
        ];
        // Shuffle slightly to verify sorting
        items.reverse();
        let blocks = reconstruct_pdf_page_blocks(items, pw, ph, 1);
        assert_eq!(blocks[0].kind, "heading");
        assert_eq!(blocks[0].text, "Neural Translation Study");
        assert_eq!(blocks[1].text, "Left col para one tests an algorithm cleanly.");
        // Right column must come AFTER all left column blocks
        let left_pos = blocks.iter().position(|b| b.text.contains("Left col extra B")).unwrap();
        let right_pos = blocks.iter().position(|b| b.text.contains("Right col begins here")).unwrap();
        assert!(right_pos > left_pos);
        // Page number "12" must be stripped
        assert!(!blocks.iter().any(|b| b.text == "12"));
    }

    #[test]
    fn supports_russian_prose_sentence_splitting_and_target_signature_isolation() {
        assert!(is_translatable_prose("Привет, мир!"));
        assert!(is_translatable_prose("Москва"));
        assert_eq!(join_pdf_lines("програм-", "мирование"), "программирование");

        let sents = split_sentences("В 2026 г. мы поехали в Москву. Это было здорово!");
        assert_eq!(
            sents,
            vec![
                "В 2026 г. мы поехали в Москву.",
                "Это было здорово!"
            ]
        );

        let settings = TranslationSettings::default();
        let sig_zh = engine_signature_for_target(&settings, None, Some("zh"));
        let sig_ru = engine_signature_for_target(&settings, None, Some("ru"));
        let sig_de = engine_signature_for_target(&settings, None, Some("de"));
        assert_ne!(sig_zh, sig_ru);
        assert_ne!(sig_zh, sig_de);
        assert_ne!(sig_ru, sig_de);
    }

    #[test]
    fn supports_german_abbreviations_quotes_and_hyphen_rejoin() {
        assert!(is_translatable_prose("Größe, Übung und Straße in München."));
        assert_eq!(join_pdf_lines("Geschwindigkeits-", "begrenzung"), "Geschwindigkeitsbegrenzung");

        let sents = split_sentences(
            "Dr. Müller sagte z.B. ca. 10 Jahre bzw. Prof. Weber u.a. d.h. bald. „Das ist gut.“ Danach gingen wir weiter.",
        );
        assert_eq!(
            sents,
            vec![
                "Dr. Müller sagte z.B. ca. 10 Jahre bzw. Prof. Weber u.a. d.h. bald.",
                "„Das ist gut.“",
                "Danach gingen wir weiter.",
            ]
        );
    }

    #[test]
    fn load_document_from_path_rejects_directory_before_extension() {
        let dir = std::env::temp_dir().join(format!("hy-doc-drop-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let err = load_document_from_path(&dir, &dir, "sig").unwrap_err();
        assert!(err.contains("not a regular file"), "got: {err}");

        let no_ext = dir.join("README");
        std::fs::write(&no_ext, b"Hello world").unwrap();
        let err_ext = load_document_from_path(&no_ext, &dir, "sig").unwrap_err();
        assert!(err_ext.contains(".pdf"), "got: {err_ext}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
