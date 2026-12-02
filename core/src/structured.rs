//! Phase 2 structured entry adapter with lossless raw fallback.
//! Extracts dictionary-authored fields (phonetics, POS, definitions, examples,
//! etymology, phrases) from common MDict/XHTML tags without inventing content.

use serde::Serialize;

const MAX_ADAPT_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StructuredStatus {
    Structured,
    RawOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredSense {
    pub pos: Option<String>,
    pub definition: String,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredEntry {
    pub status: StructuredStatus,
    pub provenance: &'static str,
    pub phonetics: Vec<String>,
    pub senses: Vec<StructuredSense>,
    pub etymology: Vec<String>,
    pub phrases: Vec<String>,
}

impl StructuredEntry {
    pub fn raw_only() -> Self {
        Self {
            status: StructuredStatus::RawOnly,
            provenance: "dictionary-authored",
            phonetics: Vec::new(),
            senses: Vec::new(),
            etymology: Vec::new(),
            phrases: Vec::new(),
        }
    }
}

/// Extracts structured fields from raw dictionary HTML/XML. Falls back to
/// `RawOnly` when input is oversized or no structured senses/fields are found.
pub fn extract(raw: &str) -> StructuredEntry {
    if raw.len() > MAX_ADAPT_BYTES || raw.trim().is_empty() {
        return StructuredEntry::raw_only();
    }

    let mut phonetics = Vec::new();
    let mut senses = Vec::new();
    let mut etymology = Vec::new();
    let mut phrases = Vec::new();

    // 1. Phonetics
    for tag in ["phon", "ipa", "pron"] {
        collect_tag_texts(raw, tag, 12, &mut phonetics);
    }
    collect_class_texts(raw, &["phon", "ipa", "pron"], 12, &mut phonetics);
    dedup_preserve(&mut phonetics);

    // 2. Etymology
    for tag in ["etym-g", "etym"] {
        collect_tag_texts(raw, tag, 6, &mut etymology);
    }
    collect_class_texts(raw, &["etymology", "etym"], 6, &mut etymology);
    dedup_preserve(&mut etymology);

    // 3. Phrases / Idioms
    for tag in ["pv", "idm", "idiom"] {
        collect_tag_texts(raw, tag, 20, &mut phrases);
    }
    collect_class_texts(raw, &["phrase", "idiom"], 20, &mut phrases);
    dedup_preserve(&mut phrases);

    // 4. Senses: try hy-fixture-v1 `<section class="sense" data-pos="...">` first
    extract_fixture_senses(raw, &mut senses);

    // 5. Fallback to common MDict sense/definition/example tags if no fixture senses
    if senses.is_empty() {
        extract_mdict_senses(raw, &mut senses);
    }

    if senses.is_empty() {
        return StructuredEntry::raw_only();
    }

    StructuredEntry {
        status: StructuredStatus::Structured,
        provenance: "dictionary-authored",
        phonetics,
        senses,
        etymology,
        phrases,
    }
}

fn extract_fixture_senses(raw: &str, out: &mut Vec<StructuredSense>) {
    let mut pos = 0;
    while let Some(rel) = raw[pos..].find("<section") {
        let start = pos + rel;
        let Some(gt) = raw[start..].find('>') else { break };
        let open_tag = &raw[start..start + gt + 1];
        let Some(end_rel) = raw[start + gt + 1..].find("</section>") else {
            break;
        };
        let body = &raw[start + gt + 1..start + gt + 1 + end_rel];
        pos = start + gt + 1 + end_rel + "</section>".len();

        if !open_tag.contains("class=\"sense\"") && !open_tag.contains("class='sense'") {
            continue;
        }
        let pos_val = attr_value(open_tag, "data-pos").filter(|s| !s.is_empty());
        let mut defs = Vec::new();
        collect_class_texts(body, &["definition"], 8, &mut defs);
        let mut examples = Vec::new();
        collect_class_texts(body, &["example"], 12, &mut examples);
        for def in defs {
            out.push(StructuredSense {
                pos: pos_val.clone(),
                definition: def,
                examples: examples.clone(),
            });
        }
    }
}

fn extract_mdict_senses(raw: &str, out: &mut Vec<StructuredSense>) {
    // Collect top-level POS tags if present
    let mut pos_list = Vec::new();
    for tag in ["pos", "gram"] {
        collect_tag_texts(raw, tag, 10, &mut pos_list);
    }
    collect_class_texts(raw, &["pos"], 10, &mut pos_list);
    let default_pos = pos_list.into_iter().next();

    // Try `<sn-g>` blocks (Oxford-style sense groups)
    let mut pos = 0;
    while let Some(rel) = find_tag_ci(&raw[pos..], "sn-g") {
        let start = pos + rel;
        let Some(gt) = raw[start..].find('>') else { break };
        let body_start = start + gt + 1;
        let Some(end_rel) = find_closing_ci(&raw[body_start..], "sn-g") else {
            break;
        };
        let body = &raw[body_start..body_start + end_rel];
        pos = body_start + end_rel + "</sn-g>".len();

        let mut defs = Vec::new();
        for tag in ["def", "chn"] {
            collect_tag_texts(body, tag, 4, &mut defs);
        }
        let mut examples = Vec::new();
        for tag in ["x-g", "x"] {
            collect_tag_texts(body, tag, 6, &mut examples);
        }
        dedup_preserve(&mut examples);

        let combined_def = defs.join(" ");
        if !combined_def.is_empty() {
            out.push(StructuredSense {
                pos: default_pos.clone(),
                definition: combined_def,
                examples,
            });
        }
        if out.len() >= 30 {
            break;
        }
    }

    // Generic fallback: `<def>` or `<span class="definition">` outside `<sn-g>`
    if out.is_empty() {
        let mut defs = Vec::new();
        collect_tag_texts(raw, "def", 20, &mut defs);
        collect_class_texts(raw, &["definition", "def"], 20, &mut defs);
        dedup_preserve(&mut defs);
        let mut examples = Vec::new();
        collect_tag_texts(raw, "ex", 10, &mut examples);
        collect_class_texts(raw, &["example", "ex"], 10, &mut examples);
        dedup_preserve(&mut examples);

        for (idx, def) in defs.into_iter().enumerate() {
            out.push(StructuredSense {
                pos: default_pos.clone(),
                definition: def,
                examples: if idx == 0 { examples.clone() } else { Vec::new() },
            });
        }
    }
}

fn find_tag_ci(haystack: &str, tag: &str) -> Option<usize> {
    let needle = format!("<{tag}");
    let lower = haystack.to_ascii_lowercase();
    let mut offset = 0;
    while let Some(pos) = lower[offset..].find(&needle) {
        let abs = offset + pos;
        let after = abs + needle.len();
        if after < lower.len() {
            let next = lower.as_bytes()[after];
            if next == b'>' || next.is_ascii_whitespace() || next == b'/' {
                return Some(abs);
            }
        }
        offset = after;
    }
    None
}

fn find_closing_ci(haystack: &str, tag: &str) -> Option<usize> {
    let needle = format!("</{tag}>");
    haystack.to_ascii_lowercase().find(&needle)
}

fn collect_tag_texts(raw: &str, tag: &str, limit: usize, out: &mut Vec<String>) {
    let mut pos = 0;
    while out.len() < limit {
        let Some(rel) = find_tag_ci(&raw[pos..], tag) else {
            break;
        };
        let start = pos + rel;
        let Some(gt) = raw[start..].find('>') else {
            break;
        };
        let body_start = start + gt + 1;
        let Some(end_rel) = find_closing_ci(&raw[body_start..], tag) else {
            pos = body_start;
            continue;
        };
        let text = strip_tags_and_collapse(&raw[body_start..body_start + end_rel]);
        if !text.is_empty() {
            out.push(text);
        }
        pos = body_start + end_rel + tag.len() + 3;
    }
}

fn collect_class_texts(raw: &str, classes: &[&str], limit: usize, out: &mut Vec<String>) {
    let mut pos = 0;
    while out.len() < limit {
        let Some(rel) = raw[pos..].find('<') else {
            break;
        };
        let start = pos + rel;
        let Some(gt) = raw[start..].find('>') else {
            break;
        };
        let open_tag = &raw[start..start + gt + 1];
        if open_tag.starts_with("</") || open_tag.ends_with("/>") {
            pos = start + gt + 1;
            continue;
        }
        if let Some(cls) = attr_value(open_tag, "class") {
            if cls.split_whitespace().any(|c| classes.contains(&c)) {
                let tag_name_end = open_tag[1..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(open_tag.len() - 1);
                let tag_name = &open_tag[1..1 + tag_name_end];
                let body_start = start + gt + 1;
                if let Some(end_rel) = find_closing_ci(&raw[body_start..], tag_name) {
                    let text = strip_tags_and_collapse(&raw[body_start..body_start + end_rel]);
                    if !text.is_empty() {
                        out.push(text);
                    }
                    pos = body_start + end_rel + tag_name.len() + 3;
                    continue;
                }
            }
        }
        pos = start + gt + 1;
    }
}

fn attr_value(open_tag: &str, attr: &str) -> Option<String> {
    let lower = open_tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let idx = lower.find(&needle)?;
    let rest = open_tag[idx + needle.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        return Some(inner[..end].trim().to_owned());
    }
    None
}

fn strip_tags_and_collapse(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let decoded = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn dedup_preserve(items: &mut Vec<String>) {
    let mut seen = Vec::new();
    items.retain(|item| {
        if seen.contains(item) {
            false
        } else {
            seen.push(item.clone());
            true
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_hy_fixture_v1_with_etymology_and_phonetics() {
        let html = r#"<article data-schema="hy-fixture-v1"><h1 class="headword">run</h1><span class="phon">/rʌn/</span><section class="sense" data-pos="verb"><p class="definition">move fast on foot</p><p class="example">She runs every morning.</p></section><span class="etymology">Old English rinnan</span></article>"#;
        let s = extract(html);
        assert_eq!(s.status, StructuredStatus::Structured);
        assert_eq!(s.provenance, "dictionary-authored");
        assert_eq!(s.phonetics, vec!["/rʌn/"]);
        assert_eq!(s.senses.len(), 1);
        assert_eq!(s.senses[0].pos.as_deref(), Some("verb"));
        assert_eq!(s.senses[0].definition, "move fast on foot");
        assert_eq!(s.senses[0].examples, vec!["She runs every morning."]);
        assert_eq!(s.etymology, vec!["Old English rinnan"]);
    }

    #[test]
    fn extracts_mdict_tags_and_falls_back_on_unstructured_html() {
        let mdict = r#"<h-g><phon>went</phon><sn-g><def>past tense of go</def><x-g><x>He went home.</x></x-g></sn-g><etym-g>Old English</etym-g></h-g>"#;
        let s = extract(mdict);
        assert_eq!(s.status, StructuredStatus::Structured);
        assert_eq!(s.phonetics, vec!["went"]);
        assert_eq!(s.senses[0].definition, "past tense of go");
        assert_eq!(s.senses[0].examples, vec!["He went home."]);
        assert_eq!(s.etymology, vec!["Old English"]);

        let unstructured = "<div>plain unstructured note</div>";
        assert_eq!(extract(unstructured).status, StructuredStatus::RawOnly);
    }
}
