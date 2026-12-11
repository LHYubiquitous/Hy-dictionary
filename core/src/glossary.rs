//! Open-source glossary and compact `.hydict` dictionary backend.
//!
//! Supports:
//! - CSV (`.csv`) and TSV (`.tsv`) 2–4+ column term lists (headered or headerless)
//! - JSON (`.json`) arrays, `{"entries": [...]}` objects, or `{"word": "translation"}` maps
//! - Compact gzipped packs (`.hydict.tsv.gz`, `.hydict.json.gz`, plus uncompressed `.hydict.tsv` / `.hydict.json`)
//!
//! Entries are rendered to escaped `hy-fixture-v1` semantic HTML so they display as
//! first-class structured bilingual cards while preserving a lossless raw view.

use crate::{DictionarySource, Hit, LookupError, MatchKind, RedirectStatus};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

/// Maximum decompressed byte ceiling (128 MiB) to guard against zip/gzip bombs.
const MAX_DECOMPRESSED_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GlossaryEntry {
    pub headword: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain_or_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonetic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GlossaryMetadata {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution_url: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlossaryKind {
    Csv,
    Tsv,
    Json,
    HyDictTsvGz,
    HyDictJsonGz,
    HyDictTsv,
    HyDictJson,
    Cedict,
    CedictGz,
}

impl GlossaryKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".hydict.tsv.gz") {
            return Some(Self::HyDictTsvGz);
        }
        if name.ends_with(".hydict.json.gz") {
            return Some(Self::HyDictJsonGz);
        }
        if name.ends_with(".hydict.tsv") {
            return Some(Self::HyDictTsv);
        }
        if name.ends_with(".hydict.json") {
            return Some(Self::HyDictJson);
        }
        if name.ends_with(".cedict.gz")
            || name.ends_with(".u8.gz")
            || (name.contains("cedict") && name.ends_with(".txt.gz"))
        {
            return Some(Self::CedictGz);
        }
        if name.ends_with(".cedict") || name.ends_with(".u8") {
            return Some(Self::Cedict);
        }
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "json" => Some(Self::Json),
            _ => None,
        }
    }

    pub fn is_gzipped(self) -> bool {
        matches!(
            self,
            Self::HyDictTsvGz | Self::HyDictJsonGz | Self::CedictGz
        )
    }
}

pub struct GlossaryDictionary {
    entries: Vec<GlossaryEntry>,
    index: HashMap<String, Vec<usize>>,
    metadata: GlossaryMetadata,
}

impl GlossaryDictionary {
    pub fn open(path: &Path) -> Result<Self, String> {
        let kind = GlossaryKind::from_path(path)
            .ok_or_else(|| format!("unsupported glossary format: {}", path.display()))?;
        let text = read_text_bounded(path, kind.is_gzipped())?;
        if text.trim().is_empty() {
            return Err("glossary file is empty".to_owned());
        }
        if text.as_bytes().contains(&0) {
            return Err("glossary file contains binary NUL bytes".to_owned());
        }

        let (metadata, entries) = match kind {
            GlossaryKind::Csv => (GlossaryMetadata::default(), parse_delimited(&text, b',')?),
            GlossaryKind::Tsv | GlossaryKind::HyDictTsv | GlossaryKind::HyDictTsvGz => {
                parse_hydict_or_tsv(&text)?
            }
            GlossaryKind::Json | GlossaryKind::HyDictJson | GlossaryKind::HyDictJsonGz => {
                parse_json_glossary(&text)?
            }
            GlossaryKind::Cedict | GlossaryKind::CedictGz => parse_cedict(&text)?,
        };

        if entries.is_empty() {
            return Err("glossary contains no valid entries".to_owned());
        }

        let mut index: HashMap<String, Vec<usize>> = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            let key = normalize_key(&e.headword);
            let extra_key = e
                .domain_or_note
                .as_deref()
                .and_then(|n| n.strip_prefix("Traditional: "))
                .map(|s| normalize_key(s.split(" · ").next().unwrap_or(s)))
                .filter(|tkey| !tkey.is_empty() && *tkey != key);
            if !key.is_empty() {
                index.entry(key).or_default().push(i);
            }
            if let Some(tkey) = extra_key {
                index.entry(tkey).or_default().push(i);
            }
        }
        if metadata
            .name
            .as_deref()
            .is_some_and(|n| n.contains("HanDeDict"))
        {
            index_handedict_german_glosses(&entries, &mut index);
        }
        if index.is_empty() {
            return Err("glossary contains no searchable headwords".to_owned());
        }

        Ok(Self {
            entries,
            index,
            metadata,
        })
    }

    pub fn metadata(&self) -> &GlossaryMetadata {
        &self.metadata
    }

    pub fn entry_count(&self) -> u64 {
        self.entries.len() as u64
    }
}

impl DictionarySource for GlossaryDictionary {
    fn entry_count(&self) -> u64 {
        self.entries.len() as u64
    }

    fn lookup_exact(&self, headword: &str, match_kind: MatchKind) -> Result<Vec<Hit>, LookupError> {
        let key = normalize_key(headword);
        let fallback_hits;
        let indices = match self.index.get(&key) {
            Some(indices) => indices,
            None => {
                fallback_hits = german_sharp_s_fallback(&key)
                    .into_iter()
                    .find_map(|alt| self.index.get(&alt));
                match fallback_hits {
                    Some(indices) => indices,
                    None => return Ok(Vec::new()),
                }
            }
        };
        // Prefer exact-case matches first, then case variants (preserving file order within each).
        let mut exact_case = Vec::new();
        let mut other_case = Vec::new();
        for &idx in indices {
            let entry = &self.entries[idx];
            if entry.headword == headword {
                exact_case.push(entry);
            } else {
                other_case.push(entry);
            }
        }
        let mut hits = Vec::with_capacity(indices.len());
        for entry in exact_case.into_iter().chain(other_case) {
            hits.push(Hit {
                headword: entry.headword.clone(),
                raw: format_entry_html(entry),
                redirect: RedirectStatus::None,
                match_kind: match_kind.clone(),
            });
        }
        Ok(hits)
    }
}

/// Atomically writes a compact `.hydict.tsv.gz` file (cross-platform temp+replace).
pub fn write_hydict_tsv_gz(
    path: &Path,
    metadata: &GlossaryMetadata,
    entries: &[GlossaryEntry],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let tmp = path.with_extension("gz.tmp");
    let file = std::fs::File::create(&tmp).map_err(|e| format!("create temp file failed: {e}"))?;
    let mut enc = GzEncoder::new(file, Compression::default());
    let meta_json = serde_json::to_string(metadata).map_err(|e| e.to_string())?;
    writeln!(enc, "# hydict-tsv-v1\t{meta_json}").map_err(|e| e.to_string())?;
    writeln!(
        enc,
        "headword\tphonetic\tpos\tdefinition\ttranslation\tdomain_or_note"
    )
    .map_err(|e| e.to_string())?;
    for e in entries {
        writeln!(
            enc,
            "{}\t{}\t{}\t{}\t{}\t{}",
            escape_tsv_field(&e.headword),
            escape_tsv_field(e.phonetic.as_deref().unwrap_or("")),
            escape_tsv_field(e.pos.as_deref().unwrap_or("")),
            escape_tsv_field(e.definition.as_deref().unwrap_or("")),
            escape_tsv_field(e.translation.as_deref().unwrap_or("")),
            escape_tsv_field(e.domain_or_note.as_deref().unwrap_or("")),
        )
        .map_err(|err| err.to_string())?;
    }
    let inner = enc.finish().map_err(|e| e.to_string())?;
    drop(inner);
    crate::replace_file(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("atomic replace failed: {e}")
    })
}

fn read_text_bounded(path: &Path, gzipped: bool) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("cannot open file: {e}"))?;
    let mut buf = Vec::new();
    let limit = (MAX_DECOMPRESSED_BYTES as u64) + 1;
    if gzipped {
        let mut decoder = GzDecoder::new(file).take(limit);
        decoder
            .read_to_end(&mut buf)
            .map_err(|e| format!("corrupt gzip stream: {e}"))?;
    } else {
        file.take(limit)
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read file: {e}"))?;
    }
    if buf.len() > MAX_DECOMPRESSED_BYTES {
        return Err(format!(
            "dictionary file exceeds maximum size limit ({} MiB)",
            MAX_DECOMPRESSED_BYTES / (1024 * 1024)
        ));
    }
    // Strip UTF-8 BOM if present.
    let slice = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);
    String::from_utf8(slice.to_vec()).map_err(|_| "file is not valid UTF-8".to_owned())
}

fn normalize_key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn escape_tsv_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn unescape_field(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => {}
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_hydict_or_tsv(text: &str) -> Result<(GlossaryMetadata, Vec<GlossaryEntry>), String> {
    let mut metadata = GlossaryMetadata::default();
    let mut body_start = 0usize;
    if let Some(first_line) = text.lines().next() {
        if let Some(rest) = first_line.strip_prefix("# hydict-tsv-v1") {
            if let Some(json_str) = rest.trim().strip_prefix('{') {
                let full_json = format!("{{{json_str}");
                if let Ok(m) = serde_json::from_str::<GlossaryMetadata>(&full_json) {
                    metadata = m;
                }
            }
            body_start = first_line.len();
            if text[body_start..].starts_with("\r\n") {
                body_start += 2;
            } else if text[body_start..].starts_with('\n') {
                body_start += 1;
            }
        }
    }
    let entries = parse_delimited(&text[body_start..], b'\t')?;
    Ok((metadata, entries))
}

#[derive(Debug, Default)]
struct ColumnMap {
    headword: Option<usize>,
    translation: Option<usize>,
    definition: Option<usize>,
    domain_or_note: Option<usize>,
    phonetic: Option<usize>,
    pos: Option<usize>,
    example: Option<usize>,
}

impl ColumnMap {
    fn from_header(fields: &[String]) -> Option<Self> {
        let mut map = Self::default();
        let mut matched = 0usize;
        for (i, raw) in fields.iter().enumerate() {
            let norm = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
            match norm.as_str() {
                "headword" | "word" | "term" | "entry" | "en" | "source" => {
                    map.headword.get_or_insert(i);
                    matched += 1;
                }
                "translation" | "zh" | "cn" | "meaning" | "trans" | "target" | "chinese" => {
                    map.translation.get_or_insert(i);
                    matched += 1;
                }
                "definition" | "def" | "definition_en" | "en_def" | "desc" | "description" => {
                    map.definition.get_or_insert(i);
                    matched += 1;
                }
                "domain_or_note" | "domain" | "note" | "notes" | "tag" | "tags" | "category"
                | "field" => {
                    map.domain_or_note.get_or_insert(i);
                    matched += 1;
                }
                "phonetic" | "ipa" | "pron" | "pronunciation" => {
                    map.phonetic.get_or_insert(i);
                    matched += 1;
                }
                "pos" | "part_of_speech" => {
                    map.pos.get_or_insert(i);
                    matched += 1;
                }
                "example" | "examples" => {
                    map.example.get_or_insert(i);
                    matched += 1;
                }
                _ => {}
            }
        }
        if map.headword.is_some() && matched >= 2 {
            Some(map)
        } else {
            None
        }
    }

    fn positional() -> Self {
        Self {
            headword: Some(0),
            translation: Some(1),
            definition: Some(2),
            domain_or_note: Some(3),
            phonetic: None,
            pos: None,
            example: None,
        }
    }
}

fn parse_delimited(text: &str, delim: u8) -> Result<Vec<GlossaryEntry>, String> {
    let rows = if delim == b',' {
        parse_csv_rows(text)?
    } else {
        parse_tsv_rows(text)
    };

    let mut non_empty_rows = rows
        .into_iter()
        .filter(|r| !r.is_empty() && !(r.len() == 1 && r[0].trim().is_empty()))
        .peekable();

    let Some(first) = non_empty_rows.peek() else {
        return Err("file has no data rows".to_owned());
    };
    if first.len() < 2 {
        return Err("expected at least 2 columns (headword and translation/definition)".to_owned());
    }

    let col_map = if let Some(m) = ColumnMap::from_header(first) {
        let _ = non_empty_rows.next();
        m
    } else {
        ColumnMap::positional()
    };

    let mut entries = Vec::new();
    for row in non_empty_rows {
        let get = |idx: Option<usize>| -> Option<String> {
            let i = idx?;
            let val = row.get(i)?.trim();
            if val.is_empty() {
                None
            } else {
                Some(unescape_field(val))
            }
        };

        let Some(headword) = get(col_map.headword) else {
            continue;
        };
        let translation = get(col_map.translation);
        let definition = get(col_map.definition);
        let domain_or_note = get(col_map.domain_or_note);
        let phonetic = get(col_map.phonetic);
        let pos = get(col_map.pos);
        let examples = get(col_map.example)
            .map(|s| {
                s.split('\n')
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        if translation.is_none() && definition.is_none() && domain_or_note.is_none() {
            continue;
        }

        entries.push(GlossaryEntry {
            headword,
            translation,
            definition,
            domain_or_note,
            phonetic,
            pos,
            examples,
        });
    }
    Ok(entries)
}

fn parse_tsv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        rows.push(line.split('\t').map(str::to_owned).collect());
    }
    rows
}

/// RFC-4180 CSV parser handling quoted fields, escaped `""`, and embedded newlines.
fn parse_csv_rows(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if !field_started => {
                    in_quotes = true;
                    field_started = true;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    field_started = false;
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    field_started = false;
                }
                _ => {
                    field.push(ch);
                    field_started = true;
                }
            }
        }
    }
    if in_quotes {
        return Err("malformed CSV: unclosed quoted field".to_owned());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

fn parse_cedict(text: &str) -> Result<(GlossaryMetadata, Vec<GlossaryEntry>), String> {
    let is_handedict = text
        .lines()
        .take(25)
        .any(|line| line.trim_start().starts_with('#') && line.to_ascii_lowercase().contains("handedict"));
    let (metadata, source_tag) = if is_handedict {
        (
            GlossaryMetadata {
                name: Some("HanDeDict Chinese ↔ German · CC BY-SA 3.0".to_owned()),
                license: Some("CC BY-SA 3.0".to_owned()),
                attribution_url: Some("https://handedict.zydeo.net/".to_owned()),
                domain: Some("German-Chinese".to_owned()),
            },
            "HanDeDict",
        )
    } else {
        (
            GlossaryMetadata {
                name: Some("CC-CEDICT Chinese-English · CC BY-SA 4.0".to_owned()),
                license: Some("CC BY-SA 4.0".to_owned()),
                attribution_url: Some("https://www.mdbg.net/chinese/dictionary?page=cc-cedict".to_owned()),
                domain: Some("General".to_owned()),
            },
            "CC-CEDICT",
        )
    };
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Standard CC-CEDICT / HanDeDict format: `Traditional Simplified [pin1 yin1] /gloss1/gloss2/`
        let Some(lb) = trimmed.find('[') else {
            continue;
        };
        let Some(rb_rel) = trimmed[lb + 1..].find(']') else {
            continue;
        };
        let rb = lb + 1 + rb_rel;
        let head_part = trimmed[..lb].trim();
        let mut heads = head_part.split_whitespace();
        let Some(trad) = heads.next() else { continue };
        let simp = heads.next().unwrap_or(trad);
        let pinyin = trimmed[lb + 1..rb].trim();
        let rest = trimmed[rb + 1..].trim();
        let defs: Vec<&str> = rest
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if defs.is_empty() {
            continue;
        }
        let domain_or_note = if trad != simp {
            Some(format!("Traditional: {trad} · {source_tag}"))
        } else {
            Some(source_tag.to_owned())
        };
        entries.push(GlossaryEntry {
            headword: simp.to_owned(),
            phonetic: (!pinyin.is_empty()).then(|| pinyin.to_owned()),
            pos: None,
            definition: Some(defs.join("\n")),
            translation: None,
            domain_or_note,
            examples: Vec::new(),
        });
    }
    if entries.is_empty() {
        return Err(format!("{source_tag} file contains no valid entries"));
    }
    Ok((metadata, entries))
}

fn strip_parentheticals(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut prev_space = true;
    for ch in raw.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            _ if paren_depth == 0 && bracket_depth == 0 => {
                if ch.is_whitespace() {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    out.push(ch);
                    prev_space = false;
                }
            }
            _ => {}
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn index_handedict_german_glosses(
    entries: &[GlossaryEntry],
    index: &mut HashMap<String, Vec<usize>>,
) {
    type DeGlossScore = (bool, bool, usize, usize, usize, bool, usize, usize);
    const MAX_DE_GLOSS_HITS: usize = 6;
    let mut de_candidates: HashMap<String, Vec<(DeGlossScore, usize)>> = HashMap::new();

    for (entry_idx, entry) in entries.iter().enumerate() {
        let Some(def) = entry.definition.as_deref() else {
            continue;
        };
        let zh_char_count = entry.headword.chars().count();
        let entry_gloss_count = def.lines().count();
        for (gloss_idx, gloss_line) in def.lines().enumerate() {
            let gloss_core = gloss_line
                .split_once("; Bsp.:")
                .map(|(head, _)| head)
                .or_else(|| gloss_line.split_once("Bsp.:").map(|(head, _)| head))
                .unwrap_or(gloss_line);
            let has_bsp = gloss_core.len() < gloss_line.len();
            let is_specialized = gloss_core.contains("(Flussname)")
                || gloss_core.contains("(Eig")
                || gloss_core.contains("(Fam")
                || gloss_core.contains("(Ortsname)")
                || gloss_core.contains("Radikal Nr.");
            let cleaned = strip_parentheticals(gloss_core);
            if cleaned.is_empty() {
                continue;
            }
            let subs: Vec<&str> = cleaned
                .split([',', ';'])
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.chars().any(char::is_alphanumeric))
                .collect();
            let is_multi_sub = subs.len() > 1;
            for (sub_idx, sub) in subs.into_iter().enumerate() {
                let key = normalize_key(sub);
                if key.is_empty() || key.chars().count() > 80 || index.contains_key(&key) {
                    continue;
                }
                let score: DeGlossScore = (
                    is_specialized,
                    is_multi_sub,
                    sub_idx.min(10),
                    gloss_idx.min(10),
                    zh_char_count,
                    !has_bsp,
                    usize::MAX - entry_gloss_count.min(20),
                    entry_idx,
                );
                de_candidates.entry(key).or_default().push((score, entry_idx));
            }
        }
    }

    for (key, mut candidates) in de_candidates {
        candidates.sort_unstable_by_key(|item| item.0);
        let mut top = Vec::with_capacity(MAX_DE_GLOSS_HITS);
        for (_, entry_idx) in candidates {
            if !top.contains(&entry_idx) {
                top.push(entry_idx);
                if top.len() == MAX_DE_GLOSS_HITS {
                    break;
                }
            }
        }
        if !top.is_empty() {
            index.insert(key, top);
        }
    }
}

fn german_sharp_s_fallback(key: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    if key.contains('ß') {
        candidates.push(key.replace('ß', "ss"));
    }
    if key.contains("ss") {
        let all_ss = key.replace("ss", "ß");
        if all_ss != key {
            candidates.push(all_ss);
        }
        if let Some(pos) = key.rfind("ss") {
            let mut last_ss = String::with_capacity(key.len());
            last_ss.push_str(&key[..pos]);
            last_ss.push('ß');
            last_ss.push_str(&key[pos + 2..]);
            if !candidates.contains(&last_ss) {
                candidates.push(last_ss);
            }
        }
    }
    candidates
}

fn parse_json_glossary(text: &str) -> Result<(GlossaryMetadata, Vec<GlossaryEntry>), String> {
    let val: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("malformed JSON glossary: {e}"))?;

    let mut metadata = GlossaryMetadata::default();
    let entries_val = if let Some(arr) = val.as_array() {
        arr.clone()
    } else if let Some(obj) = val.as_object() {
        if let Some(meta_v) = obj.get("meta").or_else(|| obj.get("metadata")) {
            if let Ok(m) = serde_json::from_value::<GlossaryMetadata>(meta_v.clone()) {
                metadata = m;
            }
        }
        if let Some(arr) = obj.get("entries").and_then(|v| v.as_array()) {
            arr.clone()
        } else if !obj.is_empty() && obj.values().all(|v| v.is_string()) {
            // Simple `{ "headword": "translation" }` map format
            let entries = obj
                .iter()
                .filter_map(|(k, v)| {
                    let hw = k.trim();
                    let tr = v.as_str()?.trim();
                    if hw.is_empty() || tr.is_empty() {
                        return None;
                    }
                    Some(GlossaryEntry {
                        headword: hw.to_owned(),
                        translation: Some(tr.to_owned()),
                        ..Default::default()
                    })
                })
                .collect::<Vec<_>>();
            return Ok((metadata, entries));
        } else {
            return Err("JSON glossary must be an array, {\"entries\": [...]}, or string map".to_owned());
        }
    } else {
        return Err("JSON glossary root must be an array or object".to_owned());
    };

    let mut entries = Vec::with_capacity(entries_val.len());
    for item in entries_val {
        let Some(obj) = item.as_object() else {
            return Err("malformed JSON glossary: entry item must be an object".to_owned());
        };
        let pick_str = |keys: &[&str]| -> Option<String> {
            for k in keys {
                if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
                    let t = s.trim();
                    if !t.is_empty() {
                        return Some(t.to_owned());
                    }
                }
            }
            None
        };
        let Some(headword) = pick_str(&["headword", "word", "term", "entry", "en"]) else {
            continue;
        };
        let translation = pick_str(&["translation", "zh", "cn", "meaning", "trans"]);
        let definition = pick_str(&["definition", "def", "definition_en", "desc", "description"]);
        let domain_or_note = pick_str(&["domain_or_note", "domain", "note", "notes", "tag", "tags"]);
        let phonetic = pick_str(&["phonetic", "ipa", "pron", "pronunciation"]);
        let pos = pick_str(&["pos", "part_of_speech"]);
        let mut examples = Vec::new();
        if let Some(ex_arr) = obj.get("examples").and_then(|v| v.as_array()) {
            for e in ex_arr {
                if let Some(s) = e.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    examples.push(s.to_owned());
                }
            }
        } else if let Some(ex) = pick_str(&["example"]) {
            examples.push(ex);
        }

        if translation.is_none() && definition.is_none() && domain_or_note.is_none() {
            continue;
        }
        entries.push(GlossaryEntry {
            headword,
            translation,
            definition,
            domain_or_note,
            phonetic,
            pos,
            examples,
        });
    }
    Ok((metadata, entries))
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

/// Normalizes common POS abbreviations found in WordNet, ECDICT, and open glossaries.
/// When `allow_bare_wordnet` is true (English definition lines), also handles bare
/// single-letter WordNet prefixes without a dot (`n `, `v `, `s `, `r `).
fn split_pos_prefix(line: &str, allow_bare_wordnet: bool, has_adj_zh: bool) -> (Option<&'static str>, &str) {
    let trimmed = line.trim();
    const DOTTED_PREFIXES: &[(&str, &str)] = &[
        ("n.", "noun"),
        ("v.", "verb"),
        ("vt.", "verb"),
        ("vi.", "verb"),
        ("vbl.", "verb"),
        ("adj.", "adjective"),
        ("a.", "adjective"),
        ("s.", "adjective"), // WordNet adjective satellite used in ECDICT `definition`
        ("adv.", "adverb"),
        ("ad.", "adverb"),
        ("r.", "adverb"), // WordNet adverb used in ECDICT `definition`
        ("prep.", "preposition"),
        ("conj.", "conjunction"),
        ("pron.", "pronoun"),
        ("art.", "article"),
        ("num.", "numeral"),
        ("interj.", "interjection"),
        ("int.", "interjection"),
        ("aux.", "auxiliary"),
        ("abbr.", "abbreviation"),
        ("pl.", "plural"),
        ("pref.", "prefix"),
        ("imp.", "verb"),
        ("na.", "noun / adj."),
    ];
    for &(abbr, full) in DOTTED_PREFIXES {
        if let Some(rest) = trimmed.strip_prefix(abbr) {
            if rest.is_empty()
                || rest.starts_with(char::is_whitespace)
                || rest.starts_with('、')
                || rest.starts_with('（')
                || rest.starts_with('(')
            {
                return (Some(full), rest.trim());
            }
        }
    }
    if allow_bare_wordnet {
        // ECDICT contains 21,000+ WordNet definition lines using bare `n `, `v `, `s `, `r ` (no dot).
        const BARE_WORDNET: &[(&str, &str)] = &[
            ("n ", "noun"),
            ("v ", "verb"),
            ("s ", "adjective"),
            ("r ", "adverb"),
        ];
        for &(prefix, full) in BARE_WORDNET {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let body = rest.trim();
                if !body.is_empty() {
                    return (Some(full), body);
                }
            }
        }
        // Only treat bare `"a "` as WordNet adjective when the entry has an adjective Chinese gloss
        // and the line doesn't start like a typical noun gloss (`a person...`, `a device...`).
        if has_adj_zh {
            if let Some(rest) = trimmed.strip_prefix("a ") {
                let body = rest.trim();
                let low = body.to_ascii_lowercase();
                let looks_like_adj = low.starts_with("of or ")
                    || low.starts_with("relating to ")
                    || low.starts_with("characterized by ")
                    || low.starts_with("having ")
                    || low.starts_with("pertaining to ")
                    || low.starts_with("marked by ")
                    || low.starts_with("capable of ")
                    || low.starts_with("involving ")
                    || low.starts_with("lacking ")
                    || low.starts_with("not ");
                if looks_like_adj {
                    return (Some("adjective"), body);
                }
            }
        }
    }
    (None, trimmed)
}

/// Detects ECDICT domain-bracketed translation lines such as `[计] 算法` or `[医] 暂时的`.
fn split_domain_bracket(line: &str) -> Option<(&'static str, &str)> {
    let trimmed = line.trim();
    const DOMAINS: &[(&str, &str)] = &[
        ("[计]", "CS · 计算机"),
        ("[数]", "Math · 数学"),
        ("[统]", "Stats · 统计"),
        ("[医]", "Med · 医学"),
        ("[经]", "Econ · 金融经济"),
        ("[法]", "Law · 法律"),
        ("[化]", "Chem · 化学"),
        ("[物]", "Phys · 物理"),
        ("[电]", "Elec · 电子"),
        ("[机]", "Mech · 机械"),
        ("[建]", "Arch · 建筑"),
        ("[生]", "Bio · 生物"),
        ("[军]", "Mil · 军事"),
        ("[体]", "Sports · 体育"),
        ("[音]", "Music · 音乐"),
        ("[人名]", "人名"),
        ("[地名]", "地名"),
        ("[复]", "plural"),
    ];
    for &(prefix, label) in DOMAINS {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let body = rest.trim();
            if !body.is_empty() {
                return Some((label, body));
            }
        }
    }
    None
}

fn is_ecdict_morphology_note(line: &str) -> bool {
    let t = line.trim();
    t.contains("的过去式")
        || t.contains("的过去分词")
        || t.contains("的现在分词")
        || t.contains("的第三人称单数")
        || t.contains("的复数")
        || t.contains("的比较级")
        || t.contains("的最高级")
}

fn normalize_zh_punctuation(s: &str) -> String {
    // ECDICT joins Chinese glosses with ASCII `, ` or `; `; render with clean `；`.
    s.replace("; ", "；")
        .replace(", ", "；")
        .replace(';', "；")
}

/// Formats a `GlossaryEntry` into escaped `hy-fixture-v1` HTML that extracts cleanly
/// into `StructuredEntry` and renders cleanly in both `Structured` and `Rendered` modes.
pub fn format_entry_html(entry: &GlossaryEntry) -> String {
    let mut html = String::with_capacity(256);
    html.push_str(r#"<article data-schema="hy-fixture-v1"><h1 class="headword">"#);
    html.push_str(&escape_html(&entry.headword));
    html.push_str("</h1>");

    if let Some(phon) = entry.phonetic.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        html.push_str(r#"<span class="phon">"#);
        html.push_str(&escape_html(phon));
        html.push_str("</span>");
    }

    let def_lines: Vec<&str> = entry
        .definition
        .as_deref()
        .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default();
    let tr_lines: Vec<&str> = entry
        .translation
        .as_deref()
        .map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default();

    let default_pos = entry
        .pos
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    // Collect (pos, en_lines, zh_lines) preserving order.
    let mut grouped: Vec<(Option<String>, Vec<String>, Vec<String>)> = Vec::new();
    let mut extra_tags: Vec<String> = Vec::new();
    let mut domain_glosses: Vec<(&'static str, String)> = Vec::new();

    let push_line = |groups: &mut Vec<(Option<String>, Vec<String>, Vec<String>)>,
                     pos: Option<String>,
                     text: String,
                     is_zh: bool| {
        if let Some(g) = groups.iter_mut().find(|g| g.0 == pos) {
            if is_zh {
                if !g.2.contains(&text) {
                    g.2.push(text);
                }
            } else if !g.1.contains(&text) {
                g.1.push(text);
            }
        } else if is_zh {
            groups.push((pos, Vec::new(), vec![text]));
        } else {
            groups.push((pos, vec![text], Vec::new()));
        }
    };

    // Parse Chinese translations first so POS ordering prioritizes groups with Chinese meanings.
    for line in &tr_lines {
        if line.starts_with("[网络]") {
            continue;
        }
        if let Some((dom_label, body)) = split_domain_bracket(line) {
            domain_glosses.push((dom_label, normalize_zh_punctuation(body)));
            continue;
        }
        let (detected, body) = split_pos_prefix(line, false, false);
        if detected.is_none() && is_ecdict_morphology_note(line) {
            extra_tags.push((*line).to_owned());
            continue;
        }
        let pos = detected
            .map(str::to_owned)
            .or_else(|| default_pos.clone());
        let text = normalize_zh_punctuation(if body.is_empty() { *line } else { body });
        push_line(&mut grouped, pos, text, true);
    }

    let has_adj_zh = grouped
        .iter()
        .any(|g| g.0.as_deref() == Some("adjective") && !g.2.is_empty());

    // Attach English definitions to their matching POS group (handling bare WordNet `n `/`v `/`s `/`r `).
    for line in &def_lines {
        let (detected, body) = split_pos_prefix(line, true, has_adj_zh);
        let pos = detected
            .map(str::to_owned)
            .or_else(|| {
                if grouped.len() == 1 {
                    grouped[0].0.clone()
                } else {
                    default_pos.clone()
                }
            });
        let text = if body.is_empty() { *line } else { body };
        push_line(&mut grouped, pos, text.to_owned(), false);
    }

    // Attach non-duplicate domain-bracketed glosses (e.g. `[计] 运行`) cleanly.
    for (dom_label, gloss) in domain_glosses {
        let already_present = grouped
            .iter()
            .any(|g| g.2.iter().any(|z| z == &gloss || z.split('；').any(|p| p.trim() == gloss)));
        if !already_present {
            push_line(&mut grouped, Some(dom_label.to_owned()), gloss, true);
        }
    }

    if grouped.is_empty() {
        if let Some(note) = entry
            .domain_or_note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            grouped.push((default_pos.clone(), vec![note.to_owned()], Vec::new()));
        }
    }

    // If this entry has Chinese meanings (e.g. English-Chinese dictionary or domain pack),
    // drop extra English-only WordNet POS groups that have zero Chinese translation so every
    // displayed sense carries a Chinese meaning. English-only dictionaries (e.g. CC-CEDICT)
    // have `has_any_zh == false` and retain all English senses.
    let has_any_zh = grouped.iter().any(|g| !g.2.is_empty());
    if has_any_zh {
        grouped.retain(|g| !g.2.is_empty());
    }

    let mut emitted_examples = false;
    for (pos_opt, en_list, zh_list) in grouped {
        // Produce crisp, always-aligned senses:
        // - Single 1:1 pair (curated glossaries & clean single-sense entries): emit directly.
        // - Multi-line bilingual group (ECDICT WordNet synsets + Chinese summary): pair the
        //   primary English gloss with the complete Chinese translation so there are zero
        //   orphaned English-only rows and zero misaligned `vt.`/`vi.` vs WordNet pairings.
        // - Chinese-only group (domain packs): emit complete Chinese terminology cleanly.
        // - English-only dictionary (CC-CEDICT): keep up to 6 distinct English glosses.
        let pairs: Vec<(String, String)> = if !zh_list.is_empty() && !en_list.is_empty() {
            if zh_list.len() == 1 && en_list.len() == 1 {
                vec![(en_list[0].clone(), zh_list[0].clone())]
            } else {
                vec![(en_list[0].clone(), zh_list.join("；"))]
            }
        } else if !zh_list.is_empty() {
            vec![(String::new(), zh_list.join("；"))]
        } else {
            en_list
                .into_iter()
                .take(6)
                .map(|en| (en, String::new()))
                .collect()
        };

        for (en, zh) in pairs {
            if en.is_empty() && zh.is_empty() {
                continue;
            }
            html.push_str(r#"<section class="sense""#);
            if let Some(p) = pos_opt.as_deref() {
                html.push_str(r#" data-pos=""#);
                html.push_str(&escape_html(p));
                html.push('"');
            }
            html.push('>');
            if !en.is_empty() {
                html.push_str(r#"<p class="definition">"#);
                html.push_str(&escape_html(&en));
                html.push_str("</p>");
            }
            if !zh.is_empty() {
                html.push_str(r#"<p class="translation">"#);
                html.push_str(&escape_html(&zh));
                html.push_str("</p>");
            }
            if !emitted_examples && !entry.examples.is_empty() {
                for ex in &entry.examples {
                    html.push_str(r#"<p class="example">"#);
                    html.push_str(&escape_html(ex));
                    html.push_str("</p>");
                }
                emitted_examples = true;
            }
            html.push_str("</section>");
        }
    }

    if let Some(note) = entry
        .domain_or_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        for part in note.split(" · ").map(str::trim).filter(|s| !s.is_empty()) {
            html.push_str(r#"<span class="domain-tag">"#);
            html.push_str(&escape_html(part));
            html.push_str("</span>");
        }
    }
    for tag in extra_tags {
        html.push_str(r#"<span class="domain-tag">"#);
        html.push_str(&escape_html(&tag));
        html.push_str("</span>");
    }

    html.push_str("</article>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured::{self, StructuredStatus};

    fn tmpdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hy-gloss-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn csv_tsv_json_lookup_case_structured_and_malformed() {
        let d = tmpdir("formats");

        // 1. Headered CSV with quoted commas and bilingual fields
        let csv_path = d.join("cs.csv");
        std::fs::write(
            &csv_path,
            "headword,translation,definition,domain_or_note,phonetic,pos\n\
             algorithm,\"算法, 演算法\",\"a finite sequence of rigorous instructions\",Computer Science,/ˈælɡərɪðəm/,noun\n\
             Back Propagation,反向传播,gradient computation via chain rule,AI / ML,,noun\n",
        )
        .unwrap();
        let csv_dict = GlossaryDictionary::open(&csv_path).unwrap();
        assert_eq!(csv_dict.entry_count(), 2);
        let hits = csv_dict.lookup_exact("ALGORITHM", MatchKind::Exact).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].headword, "algorithm");
        let st = structured::extract(&hits[0].raw);
        assert_eq!(st.status, StructuredStatus::Structured);
        assert_eq!(st.phonetics[0].ipa, "/ˈælɡərɪðəm/");
        assert_eq!(st.groups[0].pos.as_deref(), Some("noun"));
        assert_eq!(
            st.groups[0].senses[0].definition_en,
            "a finite sequence of rigorous instructions"
        );
        assert_eq!(
            st.groups[0].senses[0].definition_zh.as_deref(),
            Some("算法；演算法")
        );
        assert_eq!(st.tags, vec!["Computer Science"]);
        assert!(st.etymology.is_empty());

        // 2. Headerless 2-column TSV
        let tsv_path = d.join("terms.tsv");
        std::fs::write(&tsv_path, "ephemeral\t短暂的；瞬息的\nrun\t跑；运行\n").unwrap();
        let tsv_dict = GlossaryDictionary::open(&tsv_path).unwrap();
        let h = tsv_dict.lookup_exact("ephemeral", MatchKind::Exact).unwrap();
        assert_eq!(h.len(), 1);
        let st2 = structured::extract(&h[0].raw);
        assert_eq!(st2.status, StructuredStatus::Structured);
        assert_eq!(
            st2.groups[0].senses[0].definition_zh.as_deref(),
            Some("短暂的；瞬息的")
        );

        // 3. JSON array and simple map
        let json_path = d.join("ml.json");
        std::fs::write(
            &json_path,
            r#"{"meta":{"name":"ML","license":"MIT"},"entries":[{"headword":"transformer","translation":"变换器架构","definition":"attention-based sequence model","domain_or_note":"AI / ML","pos":"noun"}]}"#,
        )
        .unwrap();
        let json_dict = GlossaryDictionary::open(&json_path).unwrap();
        assert_eq!(json_dict.metadata().license.as_deref(), Some("MIT"));
        let h3 = json_dict.lookup_exact("transformer", MatchKind::Exact).unwrap();
        assert_eq!(h3.len(), 1);

        // 4. Compact .hydict.tsv.gz atomic write + reload + multi-POS ECDICT style
        let gz_path = d.join("starter.hydict.tsv.gz");
        write_hydict_tsv_gz(
            &gz_path,
            &GlossaryMetadata {
                name: Some("Starter".into()),
                license: Some("MIT".into()),
                attribution_url: Some("https://github.com/skywind3000/ECDICT".into()),
                domain: Some("General".into()),
            },
            &[GlossaryEntry {
                headword: "run".into(),
                phonetic: Some("rʌn".into()),
                pos: None,
                definition: Some("v. move fast by using one's feet\nn. a score in baseball".into()),
                translation: Some("v. 跑, 运转\nn. 奔跑, 行程".into()),
                domain_or_note: Some("Oxford 3000 · CET4".into()),
                examples: vec![],
            }],
        )
        .unwrap();
        let gz_dict = GlossaryDictionary::open(&gz_path).unwrap();
        let rh = gz_dict.lookup_exact("run", MatchKind::Exact).unwrap();
        let rst = structured::extract(&rh[0].raw);
        assert_eq!(rst.status, StructuredStatus::Structured);
        assert_eq!(rst.groups.len(), 2);
        assert_eq!(rst.groups[0].pos.as_deref(), Some("verb"));
        assert_eq!(rst.groups[1].pos.as_deref(), Some("noun"));
        assert_eq!(rst.groups[0].senses[0].definition_zh.as_deref(), Some("跑；运转"));

        // 4b. Real ECDICT WordNet `s.` / `r.` prefixes pair cleanly and drop English-only POS noise
        let bi_html = format_entry_html(&GlossaryEntry {
            headword: "bilingual".into(),
            phonetic: Some("bai'liŋgwəl".into()),
            definition: Some(
                "n. a person who speaks two languages fluently\ns. using or knowing two languages"
                    .into(),
            ),
            translation: Some("a. 双语的".into()),
            domain_or_note: Some("Collins ★1 · IELTS · GRE".into()),
            ..Default::default()
        });
        let bi = structured::extract(&bi_html);
        assert_eq!(bi.status, StructuredStatus::Structured);
        assert_eq!(bi.groups.len(), 1);
        assert_eq!(bi.groups[0].pos.as_deref(), Some("adjective"));
        assert_eq!(
            bi.groups[0].senses[0].definition_en,
            "using or knowing two languages"
        );
        assert_eq!(
            bi.groups[0].senses[0].definition_zh.as_deref(),
            Some("双语的")
        );
        assert_eq!(bi.tags, vec!["Collins ★1", "IELTS", "GRE"]);
        assert!(bi.etymology.is_empty());

        // 4c. Real ECDICT bare WordNet prefixes (`n `, `v `) are stripped with zero orphaned English senses
        let imp_html = format_entry_html(&GlossaryEntry {
            headword: "imports".into(),
            phonetic: None,
            definition: Some(
                "n commodities (goods or services) bought from a foreign country\n\
                 n an imported person brought from a foreign country\n\
                 n the message that is intended or expressed or signified\n\
                 v bring in from abroad"
                    .into(),
            ),
            translation: Some("n. 进口商品；进口总额（import的复数）".into()),
            domain_or_note: Some("IELTS".into()),
            ..Default::default()
        });
        let imp = structured::extract(&imp_html);
        assert_eq!(imp.status, StructuredStatus::Structured);
        assert_eq!(imp.groups.len(), 1);
        assert_eq!(imp.groups[0].pos.as_deref(), Some("noun"));
        assert_eq!(imp.groups[0].senses.len(), 1);
        assert_eq!(
            imp.groups[0].senses[0].definition_en,
            "commodities (goods or services) bought from a foreign country"
        );
        assert_eq!(
            imp.groups[0].senses[0].definition_zh.as_deref(),
            Some("进口商品；进口总额（import的复数）")
        );

        // 4d. Domain-pack terminology entry keeps its clear domain badge (`CS · 计算机`)
        let dom_html = format_entry_html(&GlossaryEntry {
            headword: "import".into(),
            phonetic: Some("im'pɒ:t".into()),
            pos: Some("CS · 计算机".into()),
            definition: None,
            translation: Some("引入；导入".into()),
            domain_or_note: Some("Computer Science".into()),
            ..Default::default()
        });
        let dom = structured::extract(&dom_html);
        assert_eq!(dom.status, StructuredStatus::Structured);
        assert_eq!(dom.groups.len(), 1);
        assert_eq!(dom.groups[0].pos.as_deref(), Some("CS · 计算机"));
        assert_eq!(dom.groups[0].senses[0].definition_en, "");
        assert_eq!(
            dom.groups[0].senses[0].definition_zh.as_deref(),
            Some("引入；导入")
        );

        // 4e. English-only dictionary (CC-CEDICT) retains multiple distinct English senses
        let ce_html = format_entry_html(&GlossaryEntry {
            headword: "传统".into(),
            phonetic: Some("chuan2 tong3".into()),
            definition: Some("tradition\ntraditional\nconvention".into()),
            translation: None,
            domain_or_note: Some("Traditional: 傳統 · CC-CEDICT".into()),
            ..Default::default()
        });
        let ce = structured::extract(&ce_html);
        assert_eq!(ce.groups.len(), 1);
        assert_eq!(ce.groups[0].senses.len(), 3);

        // 5. Malformed files rejected cleanly
        let empty_csv = d.join("empty.csv");
        std::fs::write(&empty_csv, "   \n").unwrap();
        assert!(GlossaryDictionary::open(&empty_csv).is_err());

        let bad_csv = d.join("bad_quote.csv");
        std::fs::write(&bad_csv, "word,translation\n\"unclosed,val").unwrap();
        assert!(GlossaryDictionary::open(&bad_csv).is_err());

        let bad_json = d.join("bad.json");
        std::fs::write(&bad_json, "{not valid json").unwrap();
        assert!(GlossaryDictionary::open(&bad_json).is_err());

        let bad_gz = d.join("corrupt.hydict.tsv.gz");
        std::fs::write(&bad_gz, b"not a gzip stream").unwrap();
        assert!(GlossaryDictionary::open(&bad_gz).is_err());

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn handedict_metadata_bidirectional_ranking_and_sharp_s_fallback() {
        let d = std::env::temp_dir().join(format!(
            "hy_dict_handedict_unit_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("handedict_sample.u8");
        let sample = "\
# HanDeDict @ https://handedict.zydeo.net/
# License: CC BY-SA 3.0
溍 溍 [jin4] /Wasser (S), (Flussname)/
水電煤 水电煤 [shui3 dian4 mei2] /Wasser, Strom und Kohle (u.E.)/
水 水 [shui3] /Wasser (S); Bsp.: 喝水 喝水 -- Wasser trinken/Fluss (S)/
街 街 [jie1] /Straße (S)/Gasse (S)/
";
        std::fs::write(&p, sample).unwrap();

        let dict = GlossaryDictionary::open(&p).expect("open handedict sample");
        assert_eq!(
            dict.metadata().name.as_deref(),
            Some("HanDeDict Chinese ↔ German · CC BY-SA 3.0")
        );
        assert_eq!(dict.metadata().license.as_deref(), Some("CC BY-SA 3.0"));
        assert_eq!(dict.metadata().domain.as_deref(), Some("German-Chinese"));

        // Chinese lookup (Simplified & Traditional)
        let zh_hits = dict.lookup_exact("水", MatchKind::Exact).unwrap();
        assert_eq!(zh_hits.len(), 1);
        assert_eq!(zh_hits[0].headword, "水");

        let trad_hits = dict.lookup_exact("水電煤", MatchKind::Exact).unwrap();
        assert_eq!(trad_hits.len(), 1);
        assert_eq!(trad_hits[0].headword, "水电煤");

        // German gloss lookup ranks "水" before "水电煤" and specialized river name "溍"
        let wasser_hits = dict.lookup_exact("Wasser", MatchKind::Exact).unwrap();
        assert_eq!(wasser_hits.len(), 3);
        assert_eq!(wasser_hits[0].headword, "水");
        assert_eq!(wasser_hits[1].headword, "水电煤");
        assert_eq!(wasser_hits[2].headword, "溍");

        // German ß <-> ss fallback
        let strasse_hits = dict.lookup_exact("Strasse", MatchKind::Exact).unwrap();
        assert_eq!(strasse_hits.len(), 1);
        assert_eq!(strasse_hits[0].headword, "街");

        let strasse_sz_hits = dict.lookup_exact("Straße", MatchKind::Exact).unwrap();
        assert_eq!(strasse_sz_hits.len(), 1);
        assert_eq!(strasse_sz_hits[0].headword, "街");

        let _ = std::fs::remove_dir_all(&d);
    }
}
