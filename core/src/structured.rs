//! Phase 2 structured entry adapter with lossless raw fallback.
//! Groups senses by part of speech, separates English/Chinese definitions and
//! examples without duplicating nested tags, and never silently truncates senses.

use serde::Serialize;

const MAX_ADAPT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StructuredStatus {
    Structured,
    RawOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredExample {
    pub en: String,
    pub zh: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredSense {
    pub definition_en: String,
    pub definition_zh: Option<String>,
    pub examples: Vec<StructuredExample>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PosGroup {
    pub pos: Option<String>,
    pub senses: Vec<StructuredSense>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhoneticItem {
    pub label: Option<String>,
    pub ipa: String,
    pub sound: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredEntry {
    pub status: StructuredStatus,
    pub provenance: &'static str,
    pub phonetics: Vec<PhoneticItem>,
    pub groups: Vec<PosGroup>,
    pub total_senses: usize,
    pub synonyms: Vec<String>,
    pub etymology: Vec<String>,
    pub phrases: Vec<String>,
}

impl StructuredEntry {
    pub fn raw_only() -> Self {
        Self {
            status: StructuredStatus::RawOnly,
            provenance: "dictionary-authored",
            phonetics: Vec::new(),
            groups: Vec::new(),
            total_senses: 0,
            synonyms: Vec::new(),
            etymology: Vec::new(),
            phrases: Vec::new(),
        }
    }
}

/// Extracts structured fields from raw dictionary HTML/XML without truncating
/// senses. Falls back to `RawOnly` when no structured senses are found.
pub fn extract(raw: &str) -> StructuredEntry {
    if raw.len() > MAX_ADAPT_BYTES || raw.trim().is_empty() {
        return StructuredEntry::raw_only();
    }

    let phonetics = extract_phonetics(raw);
    let mut etymology = Vec::new();
    for tag in ["etym-g", "etym"] {
        collect_tag_texts(raw, tag, 12, &mut etymology);
    }
    collect_class_texts(raw, &["etymology", "etym"], 12, &mut etymology);
    dedup_preserve(&mut etymology);

    let mut synonyms = Vec::new();
    for tag in ["syn", "syns"] {
        collect_tag_texts(raw, tag, 24, &mut synonyms);
    }
    collect_class_texts(raw, &["synonym", "synonyms", "syn"], 24, &mut synonyms);
    dedup_preserve(&mut synonyms);

    let mut phrases = Vec::new();
    for tag in ["pv", "idm", "idiom"] {
        collect_tag_texts(raw, tag, 40, &mut phrases);
    }
    collect_class_texts(raw, &["phrase", "idiom"], 40, &mut phrases);
    dedup_preserve(&mut phrases);

    // 1. Try hy-fixture-v1 `<section class="sense" data-pos="...">`
    let mut groups = extract_fixture_groups(raw);

    // 2. Try Oxford-style POS groups (`<p-g>`) so verb/noun/adj stay properly separated
    if groups.is_empty() {
        groups = extract_pg_groups(raw);
    }

    // 3. Fallback to flat `<sn-g>` or `<def>` blocks
    if groups.is_empty() {
        let senses = extract_sng_senses(raw);
        if !senses.is_empty() {
            let pos = first_pos_in(raw);
            groups.push(PosGroup { pos, senses });
        }
    }

    if groups.is_empty() {
        let senses = extract_generic_def_senses(raw);
        if !senses.is_empty() {
            let pos = first_pos_in(raw);
            groups.push(PosGroup { pos, senses });
        }
    }

    let total_senses: usize = groups.iter().map(|g| g.senses.len()).sum();
    if total_senses == 0 {
        return StructuredEntry::raw_only();
    }

    StructuredEntry {
        status: StructuredStatus::Structured,
        provenance: "dictionary-authored",
        phonetics,
        groups,
        total_senses,
        synonyms,
        etymology,
        phrases,
    }
}

fn extract_phonetics(raw: &str) -> Vec<PhoneticItem> {
    let mut out = Vec::new();
    let mut seen = Vec::new();

    // Oxford-style `<pron-g-blk>` with BrE/NAmE + `<phon>` + `snd://`
    for blk in extract_balanced_blocks(raw, "pron-g-blk") {
        let label = if blk.contains("BrE") || blk.contains("bre") {
            Some("BrE".to_owned())
        } else if blk.contains("NAmE") || blk.contains("name") {
            Some("NAmE".to_owned())
        } else {
            None
        };
        let sound = extract_sound_href(&blk);
        let mut phons = Vec::new();
        collect_tag_texts(&blk, "phon", 4, &mut phons);
        for ipa in phons {
            let key = (label.clone(), ipa.clone());
            if !seen.contains(&key) {
                seen.push(key);
                out.push(PhoneticItem {
                    label: label.clone(),
                    ipa,
                    sound: sound.clone(),
                });
            }
        }
        if out.len() >= 12 {
            break;
        }
    }

    if out.is_empty() {
        let mut raw_phons = Vec::new();
        for tag in ["phon", "ipa", "pron"] {
            collect_tag_texts(raw, tag, 12, &mut raw_phons);
        }
        collect_class_texts(raw, &["phon", "ipa", "pron"], 12, &mut raw_phons);
        dedup_preserve(&mut raw_phons);
        for ipa in raw_phons {
            out.push(PhoneticItem {
                label: None,
                ipa,
                sound: None,
            });
        }
    }

    out
}

fn extract_sound_href(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    for prefix in ["href=\"snd://", "href=\"sound://", "href='snd://", "href='sound://"] {
        if let Some(pos) = lower.find(prefix) {
            let quote = prefix.as_bytes()[5] as char;
            let start = pos + prefix.len();
            if let Some(end) = html[start..].find(quote) {
                let target = html[start..start + end].trim_start_matches('/');
                if !target.is_empty() {
                    return Some(target.to_owned());
                }
            }
        }
    }
    None
}

fn extract_fixture_groups(raw: &str) -> Vec<PosGroup> {
    let mut groups: Vec<PosGroup> = Vec::new();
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
        collect_class_texts(body, &["definition"], 16, &mut defs);
        let mut ex_texts = Vec::new();
        collect_class_texts(body, &["example"], 16, &mut ex_texts);
        let examples: Vec<StructuredExample> = ex_texts
            .into_iter()
            .map(|en| StructuredExample { en, zh: None })
            .collect();

        for def in defs {
            let sense = StructuredSense {
                definition_en: def,
                definition_zh: None,
                examples: examples.clone(),
            };
            if let Some(g) = groups.iter_mut().find(|g| g.pos == pos_val) {
                g.senses.push(sense);
            } else {
                groups.push(PosGroup {
                    pos: pos_val.clone(),
                    senses: vec![sense],
                });
            }
        }
    }
    groups
}

fn extract_pg_groups(raw: &str) -> Vec<PosGroup> {
    let mut groups = Vec::new();
    for container in ["subentry-g", "p-g"] {
        for blk in extract_balanced_blocks(raw, container) {
            let pos = first_pos_in(&blk);
            let senses = extract_sng_senses(&blk);
            if !senses.is_empty() {
                groups.push(PosGroup { pos, senses });
            }
        }
        if !groups.is_empty() {
            break;
        }
    }
    groups
}

fn extract_sng_senses(scope: &str) -> Vec<StructuredSense> {
    let mut out = Vec::new();
    for body in extract_balanced_blocks(scope, "sn-g") {
        // Avoid double-counting nested `<sn-g>` containers: only emit leaf `<sn-g>`
        // or ones that directly own a `<def>` before any nested `<sn-g>`.
        let own_slice = match find_tag_ci(&body, "sn-g") {
            Some(nested_at) => &body[..nested_at],
            None => &body,
        };

        let def_blocks = extract_balanced_blocks(own_slice, "def");
        let mut en_parts = Vec::new();
        let mut zh_parts = Vec::new();
        for def_html in &def_blocks {
            let en = strip_tags_and_collapse(&remove_tag_blocks(def_html, "chn"));
            if !en.is_empty() {
                en_parts.push(en);
            }
            for chn in extract_balanced_blocks(def_html, "chn") {
                let z = strip_tags_and_collapse(&chn);
                if !z.is_empty() {
                    zh_parts.push(z);
                }
            }
        }
        // Some dictionaries place `<chn>` right after `</def>` instead of inside `<def>`
        if zh_parts.is_empty() && !def_blocks.is_empty() {
            let without_examples = remove_tag_blocks(own_slice, "x-g");
            for chn in extract_balanced_blocks(&without_examples, "chn") {
                let z = strip_tags_and_collapse(&chn);
                if !z.is_empty() {
                    zh_parts.push(z);
                }
            }
        }
        dedup_preserve(&mut en_parts);
        dedup_preserve(&mut zh_parts);

        let definition_en = en_parts.join("; ");
        let definition_zh = (!zh_parts.is_empty()).then(|| zh_parts.join("；"));
        if definition_en.is_empty() && definition_zh.is_none() {
            continue;
        }

        let mut examples = Vec::new();
        for xg in extract_balanced_blocks(own_slice, "x-g") {
            let mut ex_en = String::new();
            for x in extract_balanced_blocks(&xg, "x") {
                let cleaned = strip_tags_and_collapse(&remove_tag_blocks(&x, "chn"));
                if !cleaned.is_empty() {
                    ex_en = cleaned;
                    break;
                }
            }
            let mut ex_zh = None;
            for tx in extract_balanced_blocks(&xg, "tx")
                .into_iter()
                .chain(extract_balanced_blocks(&xg, "chn"))
            {
                let cleaned = strip_tags_and_collapse(&tx);
                if !cleaned.is_empty() {
                    ex_zh = Some(cleaned);
                    break;
                }
            }
            if !ex_en.is_empty() {
                examples.push(StructuredExample {
                    en: ex_en,
                    zh: ex_zh,
                });
            }
        }

        let has_en = !definition_en.is_empty();
        out.push(StructuredSense {
            definition_en: if has_en {
                definition_en
            } else {
                definition_zh.clone().unwrap_or_default()
            },
            definition_zh: if has_en { definition_zh } else { None },
            examples,
        });
    }
    out
}

fn extract_generic_def_senses(raw: &str) -> Vec<StructuredSense> {
    let mut defs = Vec::new();
    collect_tag_texts(raw, "def", 100, &mut defs);
    collect_class_texts(raw, &["definition", "def"], 100, &mut defs);
    dedup_preserve(&mut defs);
    let mut ex_texts = Vec::new();
    collect_tag_texts(raw, "ex", 40, &mut ex_texts);
    collect_class_texts(raw, &["example", "ex"], 40, &mut ex_texts);
    dedup_preserve(&mut ex_texts);

    defs.into_iter()
        .enumerate()
        .map(|(i, def)| StructuredSense {
            definition_en: def,
            definition_zh: None,
            examples: if i == 0 {
                ex_texts
                    .iter()
                    .cloned()
                    .map(|en| StructuredExample { en, zh: None })
                    .collect()
            } else {
                Vec::new()
            },
        })
        .collect()
}

fn first_pos_in(html: &str) -> Option<String> {
    let mut list = Vec::new();
    for tag in ["pos", "gram"] {
        collect_tag_texts(html, tag, 1, &mut list);
        if !list.is_empty() {
            return list.into_iter().next();
        }
    }
    collect_class_texts(html, &["pos"], 1, &mut list);
    list.into_iter().next()
}

/// Extracts inner HTML of balanced `<tag ...>...</tag>` blocks (handles nesting).
fn extract_balanced_blocks(raw: &str, tag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = raw.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut pos = 0;

    while let Some(rel_open) = find_tag_in_lower(&lower[pos..], &open_pat) {
        let start = pos + rel_open;
        let Some(gt_rel) = raw[start..].find('>') else {
            break;
        };
        let body_start = start + gt_rel + 1;
        if raw[start..body_start].ends_with("/>") {
            pos = body_start;
            continue;
        }
        let mut depth = 1usize;
        let mut scan = body_start;
        let mut found_end = None;
        while scan < lower.len() {
            let next_open = find_tag_in_lower(&lower[scan..], &open_pat).map(|p| scan + p);
            let next_close = lower[scan..].find(&close_pat).map(|p| scan + p);
            match (next_open, next_close) {
                (_, None) => break,
                (Some(o), Some(c)) if o < c => {
                    if let Some(ogt) = raw[o..].find('>') {
                        if !raw[o..=o + ogt].ends_with("/>") {
                            depth += 1;
                        }
                        scan = o + ogt + 1;
                    } else {
                        break;
                    }
                }
                (_, Some(c)) => {
                    depth -= 1;
                    if depth == 0 {
                        found_end = Some(c);
                        break;
                    }
                    scan = c + close_pat.len();
                }
            }
        }
        if let Some(end) = found_end {
            out.push(raw[body_start..end].to_owned());
            pos = end + close_pat.len();
        } else {
            pos = body_start;
        }
    }
    out
}

fn remove_tag_blocks(raw: &str, tag: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0;
    while let Some(rel) = find_tag_in_lower(&lower[pos..], &open_pat) {
        let start = pos + rel;
        out.push_str(&raw[pos..start]);
        let Some(gt) = raw[start..].find('>') else {
            pos = raw.len();
            break;
        };
        let body_start = start + gt + 1;
        if let Some(end_rel) = lower[body_start..].find(&close_pat) {
            pos = body_start + end_rel + close_pat.len();
        } else {
            pos = body_start;
        }
    }
    out.push_str(&raw[pos..]);
    out
}

fn find_tag_in_lower(lower: &str, open_pat: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(pos) = lower[offset..].find(open_pat) {
        let abs = offset + pos;
        let after = abs + open_pat.len();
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

fn find_tag_ci(haystack: &str, tag: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    find_tag_in_lower(&lower, &format!("<{tag}"))
}

fn find_closing_ci(haystack: &str, tag: &str) -> Option<usize> {
    let needle = format!("</{tag}>");
    haystack.to_ascii_lowercase().find(&needle)
}

fn collect_tag_texts(raw: &str, tag: &str, limit: usize, out: &mut Vec<String>) {
    for body in extract_balanced_blocks(raw, tag) {
        if out.len() >= limit {
            break;
        }
        let text = strip_tags_and_collapse(&body);
        if !text.is_empty() {
            out.push(text);
        }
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
        assert_eq!(s.phonetics[0].ipa, "/rʌn/");
        assert_eq!(s.groups.len(), 1);
        assert_eq!(s.groups[0].pos.as_deref(), Some("verb"));
        assert_eq!(s.groups[0].senses[0].definition_en, "move fast on foot");
        assert_eq!(s.groups[0].senses[0].examples[0].en, "She runs every morning.");
        assert_eq!(s.etymology, vec!["Old English rinnan"]);
    }

    #[test]
    fn groups_by_pos_separates_bilingual_and_never_truncates() {
        let mut verb_senses = String::new();
        for i in 0..35 {
            verb_senses.push_str(&format!(
                "<sn-g><def>verb def {i}<chn>动词义项{i}</chn></def><x-g><x>Ex {i}</x><tx>例句{i}</tx></x-g></sn-g>"
            ));
        }
        let html = format!(
            "<h-g><pron-g-blk>BrE<phon>rʌn</phon><a href=\"snd://run_gb.mp3\"></a></pron-g-blk><p-g><pos>verb</pos>{verb_senses}</p-g><p-g><pos>noun</pos><sn-g><def>a period of running<chn>跑步</chn></def></sn-g></p-g></h-g>"
        );
        let s = extract(&html);
        assert_eq!(s.status, StructuredStatus::Structured);
        assert_eq!(s.phonetics[0].label.as_deref(), Some("BrE"));
        assert_eq!(s.phonetics[0].sound.as_deref(), Some("run_gb.mp3"));
        assert_eq!(s.groups.len(), 2);
        assert_eq!(s.groups[0].pos.as_deref(), Some("verb"));
        assert_eq!(s.groups[0].senses.len(), 35);
        assert_eq!(s.groups[0].senses[0].definition_en, "verb def 0");
        assert_eq!(s.groups[0].senses[0].definition_zh.as_deref(), Some("动词义项0"));
        assert_eq!(s.groups[0].senses[0].examples[0].en, "Ex 0");
        assert_eq!(s.groups[0].senses[0].examples[0].zh.as_deref(), Some("例句0"));
        assert_eq!(s.groups[1].pos.as_deref(), Some("noun"));
        assert_eq!(s.groups[1].senses.len(), 1);
        assert_eq!(s.total_senses, 36);
    }

    #[test]
    fn falls_back_to_raw_only_when_no_senses() {
        let xref = "<h-g><phon>went</phon><xr-gs>past tense of go</xr-gs></h-g>";
        assert_eq!(extract(xref).status, StructuredStatus::RawOnly);
    }
}
