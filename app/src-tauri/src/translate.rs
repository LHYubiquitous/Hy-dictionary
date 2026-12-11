use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(desktop)]
use std::path::PathBuf;
#[cfg(desktop)]
use std::process::Stdio;

const MAX_TEXT_BYTES: usize = 12288;
const TR_KEYCHAIN_SERVICE: &str = "dev.hy.dictionary.translate";
const DEEPL_KEYCHAIN_ACCOUNT: &str = "deepl_api_key";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineTranslationProfile {
    pub id: String,
    pub name: String,
    /// `"mymemory"` | `"deepl"` | `"ai-profile"` | `"custom"`
    pub kind: String,
    #[serde(default)]
    pub endpoint: String,
    /// Optional AI profile ID when `kind == "ai-profile"` (empty = active AI profile).
    #[serde(default)]
    pub ai_profile_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OnlineTranslationProfileView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub endpoint: String,
    pub ai_profile_id: String,
    pub has_api_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationSettings {
    /// `"argos-local"` | `"ollama-local"` | `"custom-local"` | `"none"`
    #[serde(default = "default_offline_engine")]
    pub offline_engine: String,
    /// Optional local HTTP endpoint for `"ollama-local"` or `"custom-local"`.
    #[serde(default)]
    pub offline_endpoint: String,
    /// Local model ID when `offline_engine == "ollama-local"` (e.g. `qwen2.5:7b`).
    #[serde(default)]
    pub offline_model: String,
    /// Default target language: `"auto"` (smart routing) or explicit `"zh"|"en"|"ru"|"ja"|"ko"|"fr"|"de"|"es"`.
    #[serde(default = "default_target_lang")]
    pub default_target_lang: String,
    /// Preferred foreign target language when input is Chinese and target is `"auto"` (`"en"` by default, or `"ru"`, etc.).
    #[serde(default = "default_foreign_target_lang")]
    pub foreign_target_lang: String,
    #[serde(default = "default_online_enabled")]
    pub online_enabled: bool,
    /// Active online translation profile ID (points into `online_profiles`).
    #[serde(default)]
    pub active_online_profile_id: String,
    /// Ordered list of online translation providers (drag / ↑↓ reorderable).
    #[serde(default)]
    pub online_profiles: Vec<OnlineTranslationProfile>,
    /// Legacy single-provider fields retained for backward-compatible deserialization.
    #[serde(default = "default_online_provider")]
    pub online_provider: String,
    #[serde(default)]
    pub online_endpoint: String,
    #[serde(default)]
    pub online_ai_profile_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslationSettingsView {
    pub offline_engine: String,
    pub offline_endpoint: String,
    pub offline_model: String,
    pub default_target_lang: String,
    pub foreign_target_lang: String,
    pub online_enabled: bool,
    pub active_online_profile_id: String,
    pub online_profiles: Vec<OnlineTranslationProfileView>,
    pub online_provider: String,
    pub online_endpoint: String,
    pub online_ai_profile_id: String,
}

fn default_offline_engine() -> String {
    #[cfg(mobile)]
    {
        "none".to_owned()
    }
    #[cfg(desktop)]
    {
        "argos-local".to_owned()
    }
}

fn default_target_lang() -> String {
    "auto".to_owned()
}

fn default_foreign_target_lang() -> String {
    "en".to_owned()
}

pub fn normalize_target_lang(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "zh".to_owned(),
        "en" | "en-us" | "en-gb" => "en".to_owned(),
        "ru" | "ru-ru" => "ru".to_owned(),
        "ja" | "jp" => "ja".to_owned(),
        "ko" | "kr" => "ko".to_owned(),
        "fr" => "fr".to_owned(),
        "de" => "de".to_owned(),
        "es" => "es".to_owned(),
        _ => "auto".to_owned(),
    }
}

pub fn normalize_foreign_target_lang(raw: &str) -> String {
    match normalize_target_lang(raw).as_str() {
        "en" => "en".to_owned(),
        "ru" => "ru".to_owned(),
        "ja" => "ja".to_owned(),
        "ko" => "ko".to_owned(),
        "fr" => "fr".to_owned(),
        "de" => "de".to_owned(),
        "es" => "es".to_owned(),
        _ => "en".to_owned(),
    }
}

fn default_online_enabled() -> bool {
    cfg!(mobile)
}

fn default_online_provider() -> String {
    "mymemory".to_owned()
}

pub fn default_online_profiles() -> Vec<OnlineTranslationProfile> {
    vec![
        OnlineTranslationProfile {
            id: "mymemory".to_owned(),
            name: "MyMemory (Free)".to_owned(),
            kind: "mymemory".to_owned(),
            endpoint: String::new(),
            ai_profile_id: String::new(),
        },
        OnlineTranslationProfile {
            id: "google-free".to_owned(),
            name: "Google Translate (Free)".to_owned(),
            kind: "google-free".to_owned(),
            endpoint: String::new(),
            ai_profile_id: String::new(),
        },
        OnlineTranslationProfile {
            id: "deepl".to_owned(),
            name: "DeepL API".to_owned(),
            kind: "deepl".to_owned(),
            endpoint: String::new(),
            ai_profile_id: String::new(),
        },
        OnlineTranslationProfile {
            id: "ai-profile".to_owned(),
            name: "AI Profile (Reuse)".to_owned(),
            kind: "ai-profile".to_owned(),
            endpoint: String::new(),
            ai_profile_id: String::new(),
        },
    ]
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            offline_engine: default_offline_engine(),
            offline_endpoint: String::new(),
            offline_model: String::new(),
            default_target_lang: default_target_lang(),
            foreign_target_lang: default_foreign_target_lang(),
            online_enabled: default_online_enabled(),
            active_online_profile_id: "mymemory".to_owned(),
            online_profiles: default_online_profiles(),
            online_provider: default_online_provider(),
            online_endpoint: String::new(),
            online_ai_profile_id: String::new(),
        }
    }
}

impl TranslationSettings {
    /// Ensures `online_profiles` is populated (migrating legacy single-provider fields if needed)
    /// and `active_online_profile_id` points to an existing profile.
    pub fn normalize(&mut self) {
        self.default_target_lang = normalize_target_lang(&self.default_target_lang);
        self.foreign_target_lang = normalize_foreign_target_lang(&self.foreign_target_lang);
        if self.online_profiles.is_empty() {
            let mut profiles = default_online_profiles();
            if let Some(ai_p) = profiles.iter_mut().find(|p| p.id == "ai-profile") {
                ai_p.ai_profile_id = self.online_ai_profile_id.clone();
            }
            if self.online_provider == "custom" || !self.online_endpoint.trim().is_empty() {
                profiles.push(OnlineTranslationProfile {
                    id: "custom".to_owned(),
                    name: "Custom HTTP".to_owned(),
                    kind: "custom".to_owned(),
                    endpoint: self.online_endpoint.clone(),
                    ai_profile_id: String::new(),
                });
            }
            self.online_profiles = profiles;
            if self.active_online_profile_id.trim().is_empty() {
                let legacy = self.online_provider.trim();
                if self.online_profiles.iter().any(|p| p.id == legacy) {
                    self.active_online_profile_id = legacy.to_owned();
                } else {
                    self.active_online_profile_id = self.online_profiles[0].id.clone();
                }
            }
        }
        if !self
            .online_profiles
            .iter()
            .any(|p| p.id == self.active_online_profile_id)
        {
            self.active_online_profile_id = self.online_profiles[0].id.clone();
        }
        self.sync_legacy_fields();
    }

    /// Mirrors the currently active profile into legacy fields for compatibility.
    pub fn sync_legacy_fields(&mut self) {
        if let Some(active) = self.active_online_profile().cloned() {
            self.online_provider = active.kind;
            self.online_endpoint = active.endpoint;
            self.online_ai_profile_id = active.ai_profile_id;
        }
    }

    pub fn active_online_profile(&self) -> Option<&OnlineTranslationProfile> {
        self.online_profiles
            .iter()
            .find(|p| p.id == self.active_online_profile_id)
            .or_else(|| self.online_profiles.first())
    }

    pub fn to_view(&self) -> TranslationSettingsView {
        TranslationSettingsView {
            offline_engine: self.offline_engine.clone(),
            offline_endpoint: self.offline_endpoint.clone(),
            offline_model: self.offline_model.clone(),
            default_target_lang: normalize_target_lang(&self.default_target_lang),
            foreign_target_lang: normalize_foreign_target_lang(&self.foreign_target_lang),
            online_enabled: self.online_enabled,
            active_online_profile_id: self.active_online_profile_id.clone(),
            online_profiles: self
                .online_profiles
                .iter()
                .map(|p| OnlineTranslationProfileView {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    kind: p.kind.clone(),
                    endpoint: p.endpoint.clone(),
                    ai_profile_id: p.ai_profile_id.clone(),
                    has_api_key: read_profile_key(&p.id).is_some(),
                })
                .collect(),
            online_provider: self.online_provider.clone(),
            online_endpoint: self.online_endpoint.clone(),
            online_ai_profile_id: self.online_ai_profile_id.clone(),
        }
    }
}

fn profile_key_account(profile_id: &str) -> String {
    format!("profile:{profile_id}")
}

pub fn save_profile_key(profile_id: &str, api_key: &str) -> Result<(), String> {
    let account = profile_key_account(profile_id);
    crate::secrets::save_secret(TR_KEYCHAIN_SERVICE, &account, api_key)
}

pub fn clear_profile_key(profile_id: &str) -> Result<(), String> {
    let account = profile_key_account(profile_id);
    let _ = crate::secrets::clear_secret(TR_KEYCHAIN_SERVICE, &account);
    if profile_id == "deepl" {
        let _ = crate::secrets::clear_secret(TR_KEYCHAIN_SERVICE, DEEPL_KEYCHAIN_ACCOUNT);
    }
    Ok(())
}

pub fn read_profile_key(profile_id: &str) -> Option<String> {
    let account = profile_key_account(profile_id);
    crate::secrets::read_secret(TR_KEYCHAIN_SERVICE, &account).or_else(|| {
        if profile_id == "deepl" {
            crate::secrets::read_secret(TR_KEYCHAIN_SERVICE, DEEPL_KEYCHAIN_ACCOUNT)
        } else {
            None
        }
    })
}

pub fn save_deepl_key(api_key: &str) -> Result<(), String> {
    save_profile_key("deepl", api_key)
}

pub fn clear_deepl_key() -> Result<(), String> {
    clear_profile_key("deepl")
}

pub fn read_deepl_key() -> Option<String> {
    read_profile_key("deepl")
}

#[cfg(desktop)]
fn venv_python(venv_dir: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        venv_dir.join("Scripts").join("python.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        venv_dir.join("bin").join("python")
    }
}

#[cfg(desktop)]
fn venv_pip(venv_dir: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        venv_dir.join("Scripts").join("pip.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        venv_dir.join("bin").join("pip")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DetectedLang {
    Zh,
    En,
    Ru,
    De,
    Other,
}

impl DetectedLang {
    pub fn as_code(self) -> &'static str {
        match self {
            DetectedLang::Zh => "zh",
            DetectedLang::En => "en",
            DetectedLang::Ru => "ru",
            DetectedLang::De => "de",
            DetectedLang::Other => "auto",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLangPair {
    pub detected: DetectedLang,
    pub source_code: &'static str,
    pub target_code: String,
}

const GERMAN_STRONG_WORDS: &[&str] = &[
    "der", "das", "und", "ist", "sind", "nicht", "mit", "auf", "für", "von", "zu", "den", "dem",
    "des", "ein", "eine", "einen", "einem", "einer", "ich", "wir", "sie", "auch", "aber", "oder",
    "wenn", "dass", "wird", "werden", "haben", "habe", "sein", "kann", "muss", "wurde", "sehr",
    "noch", "schon", "hier", "heute", "diese", "dieser", "dieses", "durch", "unter", "zwischen",
    "wie", "weil", "nach", "bei", "aus", "über", "vor", "zum", "zur", "kein", "keine", "keinen",
    "keinem", "keiner", "mein", "meine", "meinen", "dein", "deine", "gibt", "geht", "machen",
    "bitte", "danke", "hallo", "guten", "morgen", "abend", "würde", "können", "müssen", "möchte",
    "immer", "wieder", "etwas", "nichts", "alles", "viele", "mehr", "sondern", "jedoch", "obwohl",
    "damit", "sodass", "während", "gegen", "ohne", "seit", "bis", "warum", "woher", "wohin",
    "buch", "straße", "übung", "größe",
];

const GERMAN_SOFT_WORDS: &[&str] = &[
    "die", "was", "war", "hat", "bin", "du", "er", "es", "ihr", "als", "um", "im", "am", "ins",
    "vom", "beim", "mir", "mich", "dir", "dich", "uns", "euch", "ihm", "ihn", "tag", "alle",
];

const ENGLISH_STOPWORDS: &[&str] = &[
    "the", "and", "is", "are", "that", "with", "this", "from", "have", "has", "had", "for", "not",
    "you", "your", "they", "their", "them", "would", "could", "should", "about", "into", "which",
    "there", "where", "what", "when", "while", "because", "through", "before", "after", "between",
    "these", "those", "been", "being", "were", "will", "does", "did", "we", "she", "he", "his",
    "her", "our", "its", "of", "to", "it", "but", "or", "if", "very", "just", "only", "also",
    "more", "most", "some", "many", "other", "than", "then", "him", "out", "over", "under",
    "again", "here", "how", "why", "who", "all", "any", "both", "each", "few", "such", "own",
    "same", "too", "can", "may", "might", "must", "don't", "doesn't", "didn't", "won't", "can't",
    "isn't", "aren't", "i'm", "it's", "we're", "they're", "hello", "please", "thank", "thanks",
];

fn is_german_latin(text: &str) -> bool {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphabetic() || ch == '\'' || ch == '’' {
            cur.push(if ch == '’' { '\'' } else { ch });
        } else if !cur.is_empty() {
            let trimmed = cur.trim_matches('\'');
            if !trimmed.is_empty() {
                words.push(trimmed.to_lowercase());
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let trimmed = cur.trim_matches('\'');
        if !trimmed.is_empty() {
            words.push(trimmed.to_lowercase());
        }
    }
    if words.is_empty() {
        return false;
    }

    // Guardrail: standalone English loanwords with umlauts/accents (e.g. `über`, `naïve`, `café`)
    if words.len() == 1 && matches!(words[0].as_str(), "über" | "naïve" | "café" | "résumé") {
        return false;
    }

    let mut de_score: i32 = 0;
    let mut en_score: i32 = 0;

    for w in &words {
        // `ß` is uniquely German (never occurs in standard English loanwords)
        if w.contains('ß') {
            de_score += 4;
        } else if w != "über" && w.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü')) {
            de_score += 2;
        }

        if GERMAN_STRONG_WORDS.contains(&w.as_str()) {
            de_score += 2;
        } else if GERMAN_SOFT_WORDS.contains(&w.as_str()) {
            de_score += 1;
        }

        if ENGLISH_STOPWORDS.contains(&w.as_str()) {
            en_score += 2;
        }

        // Productive German-only noun suffixes (e.g. Geschwindigkeitsbegrenzung, Freiheit, Wissenschaft)
        let char_len = w.chars().count();
        if (char_len >= 7 && w.ends_with("ung"))
            || (char_len >= 6
                && (w.ends_with("heit") || w.ends_with("keit") || w.ends_with("schaft")))
        {
            de_score += 2;
        }
    }

    de_score >= 2 && de_score > en_score
}

/// Detects primary language/script of `text` using Unicode script ratios
/// (CJK, Cyrillic, Latin) plus a German vs English lexical & diacritic heuristic.
pub fn detect_language(text: &str) -> DetectedLang {
    let mut cjk = 0usize;
    let mut cyrillic = 0usize;
    let mut latin = 0usize;
    let mut other_alpha = 0usize;

    for ch in text.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) || ('\u{3400}'..='\u{4DBF}').contains(&ch) {
            cjk += 1;
        } else if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            cyrillic += 1;
        } else if ch.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&ch) {
            latin += 1;
        } else if ch.is_alphabetic() {
            other_alpha += 1;
        }
    }

    if cjk == 0 && cyrillic == 0 && latin == 0 {
        return DetectedLang::Other;
    }
    if other_alpha > 0 && other_alpha >= cjk && other_alpha >= cyrillic && other_alpha >= latin {
        return DetectedLang::Other;
    }
    if cjk > 0 && cjk * 2 >= cyrillic && cjk * 2 >= latin {
        return DetectedLang::Zh;
    }
    if cyrillic > 0 && cyrillic >= latin {
        return DetectedLang::Ru;
    }
    if latin > 0 {
        if is_german_latin(text) {
            return DetectedLang::De;
        }
        return DetectedLang::En;
    }
    DetectedLang::Other
}

/// Resolves source language and target language given user settings and an optional per-request
/// target override (`"auto"` / `"zh"` / `"en"` / `"ru"` / `"ja"` / `"ko"` / `"fr"` / `"de"` / `"es"`).
pub fn resolve_lang_pair(
    text: &str,
    settings: &TranslationSettings,
    target_lang_override: Option<&str>,
) -> ResolvedLangPair {
    let detected = detect_language(text);
    let source_code = detected.as_code();
    let pref_raw = target_lang_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(settings.default_target_lang.as_str());
    let pref = normalize_target_lang(pref_raw);

    let target_code = if pref != "auto" {
        pref
    } else {
        match detected {
            DetectedLang::Ru | DetectedLang::De | DetectedLang::En | DetectedLang::Other => {
                "zh".to_owned()
            }
            DetectedLang::Zh => normalize_foreign_target_lang(&settings.foreign_target_lang),
        }
    };

    ResolvedLangPair {
        detected,
        source_code,
        target_code,
    }
}

/// Builds a translation cache key that includes the resolved `(source, target)` pair so
/// switching target language never returns stale cached results.
pub fn translation_cache_key(
    settings: &TranslationSettings,
    eff_provider_id: &str,
    text: &str,
    target_lang_override: Option<&str>,
) -> String {
    let pair = resolve_lang_pair(text, settings, target_lang_override);
    format!(
        "{}|{}|{}->{}|{}",
        settings.offline_engine,
        eff_provider_id,
        pair.source_code,
        pair.target_code,
        text.trim()
    )
}

pub fn lang_display_name(code: &str) -> &'static str {
    match code.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "Simplified Chinese",
        "en" => "English",
        "ru" => "Russian (Русский)",
        "ja" => "Japanese",
        "ko" => "Korean",
        "fr" => "French",
        "de" => "German (Deutsch)",
        "es" => "Spanish",
        _ => "Simplified Chinese",
    }
}

pub fn deepl_target_lang(target_code: &str) -> &'static str {
    match target_code.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "ZH",
        "en" => "EN",
        "ru" => "RU",
        "ja" => "JA",
        "ko" => "KO",
        "fr" => "FR",
        "de" => "DE",
        "es" => "ES",
        _ => "ZH",
    }
}

pub fn mymemory_lang_code(code: &str) -> &'static str {
    match code.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-hans" => "zh-CN",
        "en" => "en",
        "ru" => "ru",
        "ja" => "ja",
        "ko" => "ko",
        "fr" => "fr",
        "de" => "de",
        "es" => "es",
        _ => "zh-CN",
    }
}

pub fn mymemory_langpair(detected: DetectedLang, target_code: &str) -> String {
    let tgt = mymemory_lang_code(target_code);
    let src = match detected {
        DetectedLang::Zh => "zh-CN",
        DetectedLang::En => "en",
        DetectedLang::Ru => "ru",
        DetectedLang::De => "de",
        DetectedLang::Other => "Autodetect",
    };
    if src == tgt {
        format!("Autodetect|{tgt}")
    } else {
        format!("{src}|{tgt}")
    }
}

pub fn openai_translate_system_prompt(detected: DetectedLang, target_code: &str) -> String {
    let src_name = match detected {
        DetectedLang::Zh => "Simplified Chinese",
        DetectedLang::En => "English",
        DetectedLang::Ru => "Russian (Русский)",
        DetectedLang::De => "German (Deutsch)",
        DetectedLang::Other => "the detected source language",
    };
    let tgt_name = lang_display_name(target_code);
    format!(
        "You are a precise translator. Translate from {src_name} to natural {tgt_name}. \
         Preserve all line breaks and list markers exactly. Output ONLY the translation, nothing else."
    )
}

pub fn libretranslate_lang_pair(detected: DetectedLang, target_code: &str) -> (&'static str, String) {
    let src = detected.as_code();
    let tgt = match normalize_target_lang(target_code).as_str() {
        "auto" => "zh".to_owned(),
        other => other.to_owned(),
    };
    (src, tgt)
}

pub fn google_translate_lang_pair(
    detected: DetectedLang,
    target_code: &str,
) -> (&'static str, &'static str) {
    let tgt = mymemory_lang_code(target_code);
    let src = match detected {
        DetectedLang::Zh => "zh-CN",
        DetectedLang::En => "en",
        DetectedLang::Ru => "ru",
        DetectedLang::De => "de",
        DetectedLang::Other => "auto",
    };
    if src == tgt {
        ("auto", tgt)
    } else {
        (src, tgt)
    }
}

/// Splits text into UTF-8-safe chunks each containing at most `max_chars` characters,
/// preferring newline boundaries, then sentence punctuation, then whitespace.
pub fn split_text_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(32);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.chars().count() <= limit {
        return vec![trimmed.to_owned()];
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_chars = 0usize;

    let flush = |chunks: &mut Vec<String>, current: &mut String, current_chars: &mut usize| {
        if !current.trim().is_empty() {
            chunks.push(std::mem::take(current));
        } else {
            current.clear();
        }
        *current_chars = 0;
    };

    for raw_line in trimmed.replace("\r\n", "\n").split('\n') {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let line_len = line.chars().count();
        if line_len <= limit {
            let extra = if current.is_empty() { 0 } else { 1 };
            if current_chars + extra + line_len > limit && !current.is_empty() {
                flush(&mut chunks, &mut current, &mut current_chars);
            }
            if !current.is_empty() {
                current.push('\n');
                current_chars += 1;
            }
            current.push_str(line);
            current_chars += line_len;
        } else {
            flush(&mut chunks, &mut current, &mut current_chars);
            // Break long single line at sentence / word / char boundaries
            let mut rest = line;
            while !rest.is_empty() {
                if rest.chars().count() <= limit {
                    chunks.push(rest.trim().to_owned());
                    break;
                }
                let mut split_byte = None;
                let mut punct_byte = None;
                let mut space_byte = None;
                let mut count = 0usize;
                for (b_idx, ch) in rest.char_indices() {
                    if count >= limit {
                        split_byte = Some(b_idx);
                        break;
                    }
                    count += 1;
                    let after = b_idx + ch.len_utf8();
                    if matches!(ch, '.' | '!' | '?' | '。' | '！' | '？' | ';' | '；') {
                        punct_byte = Some(after);
                    } else if ch.is_whitespace() {
                        space_byte = Some(b_idx);
                    }
                }
                let cut = punct_byte
                    .filter(|&b| b > rest.len() / 4)
                    .or(space_byte)
                    .or(split_byte)
                    .unwrap_or(rest.len());
                let (head, tail) = rest.split_at(cut);
                if !head.trim().is_empty() {
                    chunks.push(head.trim().to_owned());
                }
                rest = tail.trim_start();
            }
        }
    }
    flush(&mut chunks, &mut current, &mut current_chars);
    chunks
}

/// Validates a MyMemory JSON response, catching HTTP-200 error payloads
/// (e.g. `responseStatus: "403"` / 500-char limit / `quotaFinished: true`).
pub fn parse_mymemory_response(body: &[u8]) -> Result<String, String> {
    let json: serde_json::Value = serde_json::from_slice(body)
        .map_err(|_| "Unexpected response from MyMemory translation service.".to_owned())?;
    if json.get("quotaFinished").and_then(|v| v.as_bool()) == Some(true) {
        return Err(
            "MyMemory daily free quota reached. Switch to Google Translate (Free), AI Profile, or offline Argos."
                .to_owned(),
        );
    }
    if let Some(status_val) = json.get("responseStatus") {
        let code_opt = status_val
            .as_i64()
            .or_else(|| status_val.as_str().and_then(|s| s.trim().parse::<i64>().ok()));
        if let Some(code) = code_opt {
            if code != 200 {
                let detail = json
                    .get("responseDetails")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        json.get("responseData")
                            .and_then(|d| d.get("translatedText"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("MyMemory rejected the request");
                return Err(format!("MyMemory error ({code}): {}", detail.trim()));
            }
        }
    }
    let tr = json
        .get("responseData")
        .and_then(|d| d.get("translatedText"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Unexpected response from MyMemory translation service.".to_owned())?;
    let upper = tr.to_ascii_uppercase();
    if upper.starts_with("QUERY LENGTH LIMIT EXCEEDED") || upper.starts_with("MYMEMORY WARNING:") {
        return Err(format!("MyMemory error: {tr}"));
    }
    Ok(tr.to_owned())
}

/// Parses a Google Translate `gtx` JSON array response `[[[tr, src, ...], ...], ...]`.
pub fn parse_google_gtx_response(body: &[u8]) -> Result<String, String> {
    let json: serde_json::Value = serde_json::from_slice(body)
        .map_err(|_| "Unexpected response from Google Translate (Free).".to_owned())?;
    let outer = json
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Google Translate (Free) returned an unexpected payload.".to_owned())?;
    let mut out = String::new();
    for item in outer {
        if let Some(part) = item.get(0).and_then(|v| v.as_str()) {
            out.push_str(part);
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return Err("Google Translate (Free) returned empty translation.".to_owned());
    }
    Ok(trimmed.to_owned())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ArgosInstalledPacks {
    pub en_zh: bool,
    pub zh_en: bool,
    pub ru_en: bool,
    pub en_ru: bool,
    pub de_en: bool,
    pub en_de: bool,
}

/// Computes the exact offline Argos hop sequence (1 direct hop or 2-hop pivot through English)
/// for a given `(from_code, to_code)` pair and installed packages.
pub fn argos_pivot_steps(
    packs: ArgosInstalledPacks,
    from_code: &str,
    to_code: &str,
) -> Option<Vec<(&'static str, &'static str)>> {
    match (from_code, to_code) {
        ("en", "zh") if packs.en_zh => Some(vec![("en", "zh")]),
        ("zh", "en") if packs.zh_en => Some(vec![("zh", "en")]),
        ("ru", "en") if packs.ru_en => Some(vec![("ru", "en")]),
        ("en", "ru") if packs.en_ru => Some(vec![("en", "ru")]),
        ("de", "en") if packs.de_en => Some(vec![("de", "en")]),
        ("en", "de") if packs.en_de => Some(vec![("en", "de")]),
        ("ru", "zh") if packs.ru_en && packs.en_zh => Some(vec![("ru", "en"), ("en", "zh")]),
        ("zh", "ru") if packs.zh_en && packs.en_ru => Some(vec![("zh", "en"), ("en", "ru")]),
        ("de", "zh") if packs.de_en && packs.en_zh => Some(vec![("de", "en"), ("en", "zh")]),
        ("zh", "de") if packs.zh_en && packs.en_de => Some(vec![("zh", "en"), ("en", "de")]),
        ("de", "ru") if packs.de_en && packs.en_ru => Some(vec![("de", "en"), ("en", "ru")]),
        ("ru", "de") if packs.ru_en && packs.en_de => Some(vec![("ru", "en"), ("en", "de")]),
        _ => None,
    }
}

#[allow(dead_code)]
fn is_primarily_chinese(text: &str) -> bool {
    detect_language(text) == DetectedLang::Zh
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslatedSegment {
    /// Preserved leading indentation / list marker (e.g. `"- "`, `"1. "`, `"• "`).
    #[serde(default)]
    pub prefix: String,
    pub source: String,
    pub translation: String,
    /// True when this segment begins a new line/paragraph from the original text.
    #[serde(default)]
    pub line_break: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslationResult {
    pub source: String,
    pub translation: String,
    pub segments: Vec<TranslatedSegment>,
    pub source_lang: String,
    pub target_lang: String,
    pub status: &'static str,
    pub provider: String,
    pub provider_id: Option<String>,
    pub provenance: &'static str,
    pub network: &'static str,
    pub message: Option<String>,
}

#[allow(dead_code)]
pub fn translate_sentence(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
) -> TranslationResult {
    translate_sentence_with_profiles(text, settings, app_data_dir, &[], "", None, None)
}

#[allow(dead_code)]
pub fn translate_sentence_with_ai(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&crate::ai::AiProfile>,
) -> TranslationResult {
    translate_sentence_with_ai_target(text, settings, app_data_dir, ai_profile, None)
}

pub fn translate_sentence_with_ai_target(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&crate::ai::AiProfile>,
    target_lang_override: Option<&str>,
) -> TranslationResult {
    let profiles: Vec<crate::ai::AiProfile> = ai_profile.cloned().into_iter().collect();
    let active_id = ai_profile.map(|p| p.id.as_str()).unwrap_or("");
    translate_sentence_with_profiles(
        text,
        settings,
        app_data_dir,
        &profiles,
        active_id,
        None,
        target_lang_override,
    )
}

pub fn translate_sentence_with_profiles(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profiles: &[crate::ai::AiProfile],
    active_ai_profile_id: &str,
    override_online_profile_id: Option<&str>,
    target_lang_override: Option<&str>,
) -> TranslationResult {
    let trimmed = text.trim();
    let pair = resolve_lang_pair(trimmed, settings, target_lang_override);
    if trimmed.is_empty() || trimmed.len() > MAX_TEXT_BYTES {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code,
            status: "invalid_input",
            provider: "none".to_owned(),
            provider_id: None,
            provenance: "translation",
            network: "offline",
            message: Some("Sentence is empty or exceeds 12 KB limit.".to_owned()),
        };
    }

    // 1. Offline-first (unless user explicitly requested a specific online provider override).
    if override_online_profile_id.is_none() {
        match settings.offline_engine.as_str() {
            "ollama-local" => {
                let ep = if settings.offline_endpoint.trim().is_empty() {
                    "http://127.0.0.1:11434/v1"
                } else {
                    settings.offline_endpoint.trim()
                };
                let model = settings.offline_model.trim();
                if !model.is_empty() {
                    let res = call_openai_translate(
                        ep,
                        model,
                        None,
                        trimmed,
                        &pair,
                        true,
                        "ollama-local",
                        None,
                    );
                    if res.status == "translated" || !settings.online_enabled {
                        return res;
                    }
                }
            }
            "custom-local" => {
                let ep = settings.offline_endpoint.trim();
                if crate::http::is_local_or_lan_endpoint(ep) {
                    let mut res =
                        call_libretranslate_endpoint(ep, None, trimmed, &pair, "custom-local", None);
                    if res.status == "translated" {
                        res.provider = "custom-local".to_owned();
                        res.network = "offline";
                        return res;
                    }
                }
            }
            "none" => {}
            _ => {
                #[cfg(desktop)]
                {
                    if let Some((py, root)) = find_local_argos(app_data_dir) {
                        if let Ok(out) = run_local_argos(&py, &root, trimmed, &pair) {
                            return out;
                        }
                    }
                }
                #[cfg(mobile)]
                {
                    let _ = app_data_dir;
                }
            }
        }
    }

    // 2. Online translation requires online_enabled (defaults ON on mobile, OFF on desktop).
    if !settings.online_enabled {
        #[cfg(mobile)]
        let msg = "Enable online translation in Settings → Translation (MyMemory, DeepL, AI Profile, or Custom).".to_owned();
        #[cfg(desktop)]
        let msg = if pair.source_code == "ru" || pair.target_code == "ru" {
            "Offline Russian pack unavailable; install the Russian offline pack (RU ↔ EN) or enable online fallback in Settings → Translation.".to_owned()
        } else if pair.source_code == "de" || pair.target_code == "de" {
            "Offline German pack unavailable; install the German offline pack (DE ↔ EN) or enable online fallback in Settings → Translation.".to_owned()
        } else {
            "Offline engine unavailable; install offline model or enable online fallback in Settings → Translation.".to_owned()
        };
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code,
            status: "offline_unavailable",
            provider: "none".to_owned(),
            provider_id: None,
            provenance: "translation",
            network: "offline",
            message: Some(msg),
        };
    }

    let resolved: OnlineTranslationProfile = override_online_profile_id
        .and_then(|pid| settings.online_profiles.iter().find(|p| p.id == pid))
        .or_else(|| settings.active_online_profile())
        .cloned()
        .unwrap_or_else(|| OnlineTranslationProfile {
            id: settings.online_provider.clone(),
            name: settings.online_provider.clone(),
            kind: settings.online_provider.clone(),
            endpoint: settings.online_endpoint.clone(),
            ai_profile_id: settings.online_ai_profile_id.clone(),
        });

    let label = if resolved.name.trim().is_empty() {
        resolved.kind.clone()
    } else {
        resolved.name.clone()
    };

    match resolved.kind.as_str() {
        "google-free" => call_google_free(trimmed, &pair, &label, Some(resolved.id)),
        "deepl" => call_deepl(trimmed, &pair, &resolved.id, &label),
        "ai-profile" => {
            let target_ai_id = if resolved.ai_profile_id.trim().is_empty() {
                active_ai_profile_id
            } else {
                resolved.ai_profile_id.trim()
            };
            let ai_profile = ai_profiles
                .iter()
                .find(|p| p.id == target_ai_id)
                .or_else(|| ai_profiles.first());
            let Some(profile) = ai_profile else {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code,
                    status: "not_configured",
                    provider: label,
                    provider_id: Some(resolved.id),
                    provenance: "translation",
                    network: "offline",
                    message: Some("No AI profile configured for translation.".to_owned()),
                };
            };
            if profile.model.trim().is_empty() {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code,
                    status: "not_configured",
                    provider: label,
                    provider_id: Some(resolved.id),
                    provenance: "translation",
                    network: "offline",
                    message: Some("Selected AI profile has no model set.".to_owned()),
                };
            }
            let key = crate::ai::read_api_key(&profile.id);
            call_openai_translate(
                profile.base_url.trim(),
                profile.model.trim(),
                key.as_deref(),
                trimmed,
                &pair,
                false,
                &label,
                Some(resolved.id),
            )
        }
        "custom" => {
            let endpoint = resolved.endpoint.trim();
            if endpoint.is_empty()
                || (!endpoint.starts_with("https://") && !endpoint.starts_with("http://"))
            {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code,
                    status: "endpoint_not_configured",
                    provider: label,
                    provider_id: Some(resolved.id),
                    provenance: "translation",
                    network: "offline",
                    message: Some(
                        "Custom online provider selected, but no valid http(s) URL is set."
                            .to_owned(),
                    ),
                };
            }
            let key = read_profile_key(&resolved.id);
            call_libretranslate_endpoint(
                endpoint,
                key.as_deref(),
                trimmed,
                &pair,
                &label,
                Some(resolved.id),
            )
        }
        _ => call_mymemory(trimmed, &pair, &label, Some(resolved.id)),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OfflineModelStatus {
    /// `"installed_appdata"` | `"installed_partial"` | `"installed_dev"` | `"not_installed"` | `"unsupported_mobile"`
    pub state: &'static str,
    pub path: Option<String>,
    pub detail: String,
    pub en_zh_installed: bool,
    pub zh_en_installed: bool,
    pub ru_en_installed: bool,
    pub en_ru_installed: bool,
    /// `"installed"` | `"partial"` | `"not_installed"` | `"unsupported_mobile"`
    pub ru_state: &'static str,
    pub ru_detail: String,
    pub de_en_installed: bool,
    pub en_de_installed: bool,
    /// `"installed"` | `"partial"` | `"not_installed"` | `"unsupported_mobile"`
    pub de_state: &'static str,
    pub de_detail: String,
}

#[cfg_attr(mobile, allow(dead_code))]
fn is_valid_argos_pkg_dir(path: &Path) -> bool {
    path.is_dir() && path.join("metadata.json").is_file()
}

/// Removes broken/empty package subdirectories missing `metadata.json` so a single aborted
/// install never crashes `argostranslate.package.get_installed_packages()` for healthy packs.
#[cfg_attr(mobile, allow(dead_code))]
fn prune_broken_argos_pkg_dirs(root: &Path) {
    let pkg_dir = root.join("argos-packages");
    let Ok(rd) = std::fs::read_dir(&pkg_dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() && !path.join("metadata.json").is_file() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

#[cfg_attr(mobile, allow(dead_code))]
pub fn installed_argos_packs(root: &Path) -> ArgosInstalledPacks {
    let pkg_dir = root.join("argos-packages");
    if !pkg_dir.is_dir() {
        return ArgosInstalledPacks::default();
    }
    let mut packs = ArgosInstalledPacks::default();
    if let Ok(rd) = std::fs::read_dir(&pkg_dir) {
        for entry in rd.flatten() {
            if !is_valid_argos_pkg_dir(&entry.path()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("en_zh") {
                packs.en_zh = true;
            }
            if name.contains("zh_en") {
                packs.zh_en = true;
            }
            if name.contains("ru_en") {
                packs.ru_en = true;
            }
            if name.contains("en_ru") {
                packs.en_ru = true;
            }
            if name.contains("de_en") {
                packs.de_en = true;
            }
            if name.contains("en_de") {
                packs.en_de = true;
            }
        }
    }
    packs
}

#[cfg_attr(any(mobile, not(test)), allow(dead_code))]
fn installed_argos_directions(root: &Path) -> (bool, bool) {
    let p = installed_argos_packs(root);
    (p.en_zh, p.zh_en)
}

#[cfg(desktop)]
fn ru_pack_status(packs: ArgosInstalledPacks) -> (&'static str, String) {
    if packs.ru_en && packs.en_ru {
        if packs.en_zh && packs.zh_en {
            (
                "installed",
                "Installed (RU ↔ EN; offline RU ↔ ZH pivot ready)".to_owned(),
            )
        } else {
            (
                "installed",
                "Installed (RU ↔ EN; install EN ↔ ZH to also enable offline RU ↔ ZH pivot)"
                    .to_owned(),
            )
        }
    } else if packs.ru_en || packs.en_ru {
        let missing = if packs.ru_en {
            "EN → RU (~60 MB)"
        } else {
            "RU → EN (~57 MB)"
        };
        ("partial", format!("Partial Russian pack; missing {missing}"))
    } else {
        (
            "not_installed",
            "Optional (~117 MB RU ↔ EN; pivots RU ↔ ZH offline when EN ↔ ZH is installed)"
                .to_owned(),
        )
    }
}

#[cfg(desktop)]
fn de_pack_status(packs: ArgosInstalledPacks) -> (&'static str, String) {
    if packs.de_en && packs.en_de {
        if packs.en_zh && packs.zh_en {
            (
                "installed",
                "Installed (DE ↔ EN; offline DE ↔ ZH pivot ready)".to_owned(),
            )
        } else {
            (
                "installed",
                "Installed (DE ↔ EN; install EN ↔ ZH to also enable offline DE ↔ ZH pivot)"
                    .to_owned(),
            )
        }
    } else if packs.de_en || packs.en_de {
        let missing = if packs.de_en {
            "EN → DE (~144 MB)"
        } else {
            "DE → EN (~144 MB)"
        };
        ("partial", format!("Partial German pack; missing {missing}"))
    } else {
        (
            "not_installed",
            "Optional (~287 MB DE ↔ EN; pivots DE ↔ ZH offline when EN ↔ ZH is installed)"
                .to_owned(),
        )
    }
}

#[cfg(desktop)]
pub fn offline_model_status(app_data_dir: &Path) -> OfflineModelStatus {
    let app_py = venv_python(&app_data_dir.join("argos-venv"));
    if app_py.is_file() {
        let packs = installed_argos_packs(app_data_dir);
        let (ru_state, ru_detail) = ru_pack_status(packs);
        let (de_state, de_detail) = de_pack_status(packs);
        if packs.en_zh && packs.zh_en {
            return OfflineModelStatus {
                state: "installed_appdata",
                path: Some(app_data_dir.display().to_string()),
                detail: "Installed in App Data (Argos EN ↔ ZH bidirectional)".to_owned(),
                en_zh_installed: packs.en_zh,
                zh_en_installed: packs.zh_en,
                ru_en_installed: packs.ru_en,
                en_ru_installed: packs.en_ru,
                ru_state,
                ru_detail,
                de_en_installed: packs.de_en,
                en_de_installed: packs.en_de,
                de_state,
                de_detail,
            };
        }
        if packs.en_zh || packs.zh_en {
            let missing = if packs.en_zh {
                "ZH → EN (~71 MB)"
            } else {
                "EN → ZH (~67 MB)"
            };
            return OfflineModelStatus {
                state: "installed_partial",
                path: Some(app_data_dir.display().to_string()),
                detail: format!("Available: {missing}"),
                en_zh_installed: packs.en_zh,
                zh_en_installed: packs.zh_en,
                ru_en_installed: packs.ru_en,
                en_ru_installed: packs.en_ru,
                ru_state,
                ru_detail,
                de_en_installed: packs.de_en,
                en_de_installed: packs.en_de,
                de_state,
                de_detail,
            };
        }
        if packs.ru_en || packs.en_ru || packs.de_en || packs.en_de {
            return OfflineModelStatus {
                state: "not_installed",
                path: Some(app_data_dir.display().to_string()),
                detail: "EN ↔ ZH not installed (~138 MB); optional language pack present in App Data"
                    .to_owned(),
                en_zh_installed: packs.en_zh,
                zh_en_installed: packs.zh_en,
                ru_en_installed: packs.ru_en,
                en_ru_installed: packs.en_ru,
                ru_state,
                ru_detail,
                de_en_installed: packs.de_en,
                en_de_installed: packs.en_de,
                de_state,
                de_detail,
            };
        }
    }
    if let Some((_, root)) = find_local_argos(app_data_dir) {
        let packs = installed_argos_packs(&root);
        let (ru_state, ru_detail) = ru_pack_status(packs);
        let (de_state, de_detail) = de_pack_status(packs);
        let label = if packs.en_zh && packs.zh_en {
            "EN ↔ ZH"
        } else if packs.en_zh {
            "EN → ZH"
        } else if packs.zh_en {
            "ZH → EN"
        } else if packs.ru_en || packs.en_ru {
            "RU ↔ EN"
        } else {
            "DE ↔ EN"
        };
        return OfflineModelStatus {
            state: "installed_dev",
            path: Some(root.display().to_string()),
            detail: format!(
                "Using workspace .tools ({label}; click Install to set up full EN ↔ ZH in App Data)"
            ),
            en_zh_installed: packs.en_zh,
            zh_en_installed: packs.zh_en,
            ru_en_installed: packs.ru_en,
            en_ru_installed: packs.en_ru,
            ru_state,
            ru_detail,
            de_en_installed: packs.de_en,
            en_de_installed: packs.en_de,
            de_state,
            de_detail,
        };
    }
    OfflineModelStatus {
        state: "not_installed",
        path: None,
        detail: "Not installed (~138 MB EN ↔ ZH bidirectional offline models)".to_owned(),
        en_zh_installed: false,
        zh_en_installed: false,
        ru_en_installed: false,
        en_ru_installed: false,
        ru_state: "not_installed",
        ru_detail: "Optional (~117 MB RU ↔ EN; pivots RU ↔ ZH offline when EN ↔ ZH is installed)"
            .to_owned(),
        de_en_installed: false,
        en_de_installed: false,
        de_state: "not_installed",
        de_detail: "Optional (~287 MB DE ↔ EN; pivots DE ↔ ZH offline when EN ↔ ZH is installed)"
            .to_owned(),
    }
}

#[cfg(mobile)]
pub fn offline_model_status(_app_data_dir: &Path) -> OfflineModelStatus {
    OfflineModelStatus {
        state: "unsupported_mobile",
        path: None,
        detail: "Python Argos runtime is desktop-only. Use a LAN Ollama/LM Studio server or Online Fallback on mobile.".to_owned(),
        en_zh_installed: false,
        zh_en_installed: false,
        ru_en_installed: false,
        en_ru_installed: false,
        ru_state: "unsupported_mobile",
        ru_detail: "Desktop-only offline pack.".to_owned(),
        de_en_installed: false,
        en_de_installed: false,
        de_state: "unsupported_mobile",
        de_detail: "Desktop-only offline pack.".to_owned(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OfflineModelProgress {
    /// Target pack identifier (`"en-zh"` or `"ru"`).
    pub pack: String,
    /// Human-readable live status text (e.g. `Downloading RU → EN (1/2): 24.3M / 57.3M (42%) · 1.5M/s · ETA 0:22`).
    pub message: String,
    /// Overall percentage `0..=100`, or `None` for indeterminate phases.
    pub percent: Option<u8>,
    /// Stage identifier: `"runtime"` | `"downloading"` | `"verifying"` | `"done"`.
    pub stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CurlProgress {
    percent: u8,
    total: String,
    received: String,
    speed: String,
    eta: String,
}

/// Parses a single `curl` standard progress-meter line (split on `\r` or `\n`):
/// ` 37 57.3M   37 21.2M    0     0  1420k      0  0:00:41  0:00:15  0:00:26 1680k`
fn parse_curl_progress_line(line: &str) -> Option<CurlProgress> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 12 {
        return None;
    }
    let percent = cols[0].parse::<u8>().ok()?;
    if percent > 100 {
        return None;
    }
    // Sanity check: col[2] is also a 0..=100 percentage (Received %).
    let recv_pct = cols[2].parse::<u8>().ok()?;
    if recv_pct > 100 {
        return None;
    }
    let total = cols[1].to_owned();
    let received = cols[3].to_owned();
    let avg_speed = cols[6];
    let cur_speed = cols[11];
    let speed = if cur_speed != "0" && cur_speed != "--:--:--" {
        cur_speed.to_owned()
    } else if avg_speed != "0" {
        avg_speed.to_owned()
    } else {
        String::new()
    };
    let eta = if cols[10] != "--:--:--" && cols[10] != "0:00:00" {
        cols[10].to_owned()
    } else {
        String::new()
    };
    Some(CurlProgress {
        percent,
        total,
        received,
        speed,
        eta,
    })
}

#[cfg(desktop)]
fn download_with_curl_progress<F>(
    model_url: &str,
    model_file: &Path,
    mut on_curl_progress: F,
) -> Result<(), String>
where
    F: FnMut(&CurlProgress),
{
    use std::io::Read;
    use std::time::{Duration, Instant};

    let mut child = crate::platform::curl_command()
        .args([
            "-fL",
            "-C",
            "-",
            "--connect-timeout",
            "20",
            "--retry",
            "2",
            "--retry-delay",
            "2",
            "--max-time",
            "600",
            "-o",
            &model_file.to_string_lossy(),
            model_url,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Download failed to start: {e}"))?;

    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to capture curl progress stream".to_owned())?;

    let mut buf = [0u8; 512];
    let mut pending = Vec::with_capacity(256);
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_pct: Option<u8> = None;
    let mut last_error_line = String::new();

    let mut process_line = |raw: &[u8]| {
        let line = String::from_utf8_lossy(raw).trim().to_owned();
        if line.is_empty() {
            return;
        }
        if let Some(p) = parse_curl_progress_line(&line) {
            let now = Instant::now();
            let pct_changed = last_pct != Some(p.percent);
            if pct_changed || now.duration_since(last_emit) >= Duration::from_millis(300) {
                last_pct = Some(p.percent);
                last_emit = now;
                on_curl_progress(&p);
            }
        } else if !line.starts_with("% Total") && !line.starts_with("Dload") {
            last_error_line = line;
        }
    };

    loop {
        match stderr.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !pending.is_empty() {
                            process_line(&pending);
                            pending.clear();
                        }
                    } else if pending.len() < 1024 {
                        pending.push(b);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if !pending.is_empty() {
        process_line(&pending);
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for curl: {e}"))?;
    if status.success() {
        Ok(())
    } else if last_error_line.is_empty() {
        Err(format!("curl exited with status {status}"))
    } else {
        Err(last_error_line)
    }
}

#[cfg(mobile)]
pub fn install_offline_model<F>(
    app_data_dir: &Path,
    on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(OfflineModelProgress),
{
    install_offline_model_pack(app_data_dir, "en-zh", on_progress)
}

#[cfg(mobile)]
pub fn install_offline_model_pack<F>(
    _app_data_dir: &Path,
    _pack: &str,
    _on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(OfflineModelProgress),
{
    Err("Argos Python offline runtime is not supported on iOS/Android. Configure a LAN LLM or Online Fallback in Settings → Translation.".to_owned())
}

#[cfg(mobile)]
pub fn remove_offline_model(app_data_dir: &Path) -> Result<OfflineModelStatus, String> {
    Ok(offline_model_status(app_data_dir))
}

#[cfg(mobile)]
pub fn remove_offline_model_pack(
    app_data_dir: &Path,
    _pack: Option<&str>,
) -> Result<OfflineModelStatus, String> {
    Ok(offline_model_status(app_data_dir))
}

#[cfg(desktop)]
fn python_install_hint() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Install via `brew install python@3.12`, or use Local Ollama / Online Fallback."
    }
    #[cfg(target_os = "windows")]
    {
        "Install Python 3.12 from python.org or via `winget install Python.Python.3.12`, or use Local Ollama / Online Fallback."
    }
    #[cfg(target_os = "linux")]
    {
        "Install Python 3.10–3.12 (with python3-venv) via your package manager or pyenv, or use Local Ollama / Online Fallback."
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "Install Python 3.10–3.12, or use Local Ollama / Online Fallback."
    }
}

#[cfg(desktop)]
fn find_compatible_python() -> Result<(String, Vec<&'static str>), String> {
    let mut candidates: Vec<(String, Vec<&'static str>)> = Vec::new();

    #[cfg(target_os = "macos")]
    {
        for bin in [
            "/opt/homebrew/bin/python3.12",
            "/opt/homebrew/bin/python3.11",
            "/opt/homebrew/bin/python3.10",
            "/usr/local/bin/python3.12",
            "/usr/local/bin/python3.11",
            "/usr/local/bin/python3.10",
            "/Library/Frameworks/Python.framework/Versions/3.12/bin/python3",
            "/Library/Frameworks/Python.framework/Versions/3.11/bin/python3",
            "/Library/Frameworks/Python.framework/Versions/3.10/bin/python3",
            "python3.12",
            "python3.11",
            "python3.10",
            "python3",
        ] {
            candidates.push((bin.to_owned(), Vec::new()));
        }
    }

    #[cfg(target_os = "windows")]
    {
        // Windows Python Launcher (`py`) is the canonical way to pick a specific minor version.
        candidates.push(("py".to_owned(), vec!["-3.12"]));
        candidates.push(("py".to_owned(), vec!["-3.11"]));
        candidates.push(("py".to_owned(), vec!["-3.10"]));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(local).join("Programs").join("Python");
            for dir in ["Python312", "Python311", "Python310"] {
                let exe = base.join(dir).join("python.exe");
                if exe.is_file() {
                    candidates.push((exe.to_string_lossy().into_owned(), Vec::new()));
                }
            }
        }
        for dir in ["C:\\Python312\\python.exe", "C:\\Python311\\python.exe", "C:\\Python310\\python.exe"] {
            if Path::new(dir).is_file() {
                candidates.push((dir.to_owned(), Vec::new()));
            }
        }
        candidates.push(("python".to_owned(), Vec::new()));
        candidates.push(("python3".to_owned(), Vec::new()));
    }

    #[cfg(target_os = "linux")]
    {
        for bin in [
            "/usr/bin/python3.12",
            "/usr/bin/python3.11",
            "/usr/bin/python3.10",
            "/usr/local/bin/python3.12",
            "/usr/local/bin/python3.11",
            "/usr/local/bin/python3.10",
            "python3.12",
            "python3.11",
            "python3.10",
            "python3",
        ] {
            candidates.push((bin.to_owned(), Vec::new()));
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        for bin in ["python3.12", "python3.11", "python3.10", "python3"] {
            candidates.push((bin.to_owned(), Vec::new()));
        }
    }

    let mut found_unsupported: Option<String> = None;
    for (bin, prefix_args) in candidates {
        let mut cmd = crate::platform::command(&bin);
        cmd.args(&prefix_args).args([
            "-c",
            "import sys; print(f'{sys.version_info[0]}.{sys.version_info[1]}')",
        ]);
        let Ok(out) = cmd.output() else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let ver = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if let Some((maj, min)) = ver.split_once('.') {
            if let (Ok(3), Ok(m)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                if (10..=12).contains(&m) {
                    return Ok((bin, prefix_args));
                }
                if found_unsupported.is_none() {
                    found_unsupported = Some(ver);
                }
            }
        }
    }
    let hint = python_install_hint();
    match found_unsupported {
        Some(v) => Err(format!(
            "Argos offline package requires Python 3.10–3.12 (found Python {v}). {hint}"
        )),
        None => Err(format!("Python 3.10–3.12 not found. {hint}")),
    }
}

#[cfg(desktop)]
const ARGOS_STUB_PRELUDE: &str = r#"
import sys, types
sys.modules.setdefault("stanza", types.ModuleType("stanza"))
if "minisbd" not in sys.modules:
    _ms = types.ModuleType("minisbd")
    _msm = types.ModuleType("minisbd.models")
    _msm.cache_dir = ""
    _msm.list_models = lambda: ["en", "zh", "zh-hans", "ru", "de"]
    class _SBDetect:
        def __init__(self, *a, **kw):
            pass
        def sentences(self, text):
            return [text]
    _ms.SBDetect = _SBDetect
    _ms.models = _msm
    sys.modules["minisbd"] = _ms
    sys.modules["minisbd.models"] = _msm
"#;

#[cfg(desktop)]
const PYPI_FALLBACK_MIRRORS: &[(&str, &str)] = &[
    ("Tsinghua PyPI mirror", "https://pypi.tuna.tsinghua.edu.cn/simple"),
    ("Aliyun PyPI mirror", "https://mirrors.aliyun.com/pypi/simple/"),
];

#[cfg(desktop)]
fn run_pip_install<F>(
    pip: &Path,
    extra_args: &[&str],
    packages: &[&str],
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    use std::io::{BufRead, BufReader};

    let mut indexes: Vec<(&str, Option<&str>)> = vec![("default PyPI", None)];
    // Respect explicit user PIP_INDEX_URL; otherwise fall back to fast HTTPS mirrors on timeout/network failure.
    if std::env::var_os("PIP_INDEX_URL").is_none() {
        for &(label, url) in PYPI_FALLBACK_MIRRORS {
            indexes.push((label, Some(url)));
        }
    }

    let mut last_err = String::new();
    for (idx, (label, index_url)) in indexes.iter().enumerate() {
        if idx > 0 {
            on_progress(&format!("PyPI timed out, retrying via {label}…"));
        }
        let mut cmd = crate::platform::command(pip);
        cmd.args([
            "install",
            "--no-input",
            "--progress-bar",
            "off",
            "--disable-pip-version-check",
            "--default-timeout",
            "120",
            "--retries",
            "4",
        ]);
        if let Some(url) = index_url {
            cmd.args(["-i", url]);
        }
        cmd.args(extra_args);
        cmd.args(packages);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("pip install failed: {e}"))?;
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if trimmed.starts_with("Collecting ")
                    || trimmed.starts_with("Downloading ")
                    || trimmed.starts_with("Installing collected packages")
                {
                    let compact: String = trimmed.chars().take(90).collect();
                    on_progress(&compact);
                }
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("pip install failed: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        last_err = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("pip error")
            .to_owned();
    }
    Err(last_err)
}

#[cfg(desktop)]
#[allow(dead_code)]
pub fn install_offline_model<F>(
    app_data_dir: &Path,
    on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(OfflineModelProgress),
{
    install_offline_model_pack(app_data_dir, "en-zh", on_progress)
}

#[cfg(desktop)]
pub fn install_offline_model_pack<F>(
    app_data_dir: &Path,
    pack: &str,
    mut on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(OfflineModelProgress),
{
    let pack_norm = pack.trim().to_ascii_lowercase();
    let want_en_zh = matches!(pack_norm.as_str(), "" | "en-zh" | "en_zh" | "default" | "all");
    let want_ru = matches!(pack_norm.as_str(), "ru" | "ru-en" | "ru_en" | "ru-zh" | "all");
    let want_de = matches!(pack_norm.as_str(), "de" | "de-en" | "de_en" | "de-zh" | "all");
    let pack_id = if want_de && !want_en_zh && !want_ru {
        "de"
    } else if want_ru && !want_en_zh && !want_de {
        "ru"
    } else {
        "en-zh"
    }
    .to_owned();

    let mut emit = |stage: &str, percent: Option<u8>, message: String| {
        on_progress(OfflineModelProgress {
            pack: pack_id.clone(),
            message,
            percent,
            stage: stage.to_owned(),
        });
    };

    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Failed to create app data dir: {e}"))?;
    prune_broken_argos_pkg_dirs(app_data_dir);
    let target_venv = app_data_dir.join("argos-venv");
    let target_pkgs = app_data_dir.join("argos-packages");

    // Fast path: migrate existing local `.tools` Argos runtime + packages into App Data
    if let Some((_, dev_root)) = find_local_argos(app_data_dir) {
        if dev_root != app_data_dir {
            emit("runtime", Some(10), "Copying local offline model into App Data…".into());
            if !target_pkgs.is_dir() {
                crate::platform::copy_dir_recursive(&dev_root.join("argos-packages"), &target_pkgs)
                    .map_err(|e| format!("Failed to copy argos-packages into App Data: {e}"))?;
            }
            prune_broken_argos_pkg_dirs(app_data_dir);
            if !venv_python(&target_venv).is_file() {
                emit("runtime", Some(25), "Copying lightweight Python runtime into App Data…".into());
                crate::platform::copy_dir_recursive(&dev_root.join("argos-venv"), &target_venv)
                    .map_err(|e| format!("Failed to copy argos-venv into App Data: {e}"))?;
            }
            let packs = installed_argos_packs(app_data_dir);
            let en_zh_done = !want_en_zh || (packs.en_zh && packs.zh_en);
            let ru_done = !want_ru || (packs.ru_en && packs.en_ru);
            let de_done = !want_de || (packs.de_en && packs.en_de);
            if en_zh_done && ru_done && de_done {
                emit("done", Some(100), "Offline models ready in App Data ✓".into());
                return Ok(offline_model_status(app_data_dir));
            }
        }
    }

    // Fresh download path for standalone machines (strict Python 3.10–3.12 + prebuilt wheels).
    // If a previous attempt already finished setting up the venv, reuse it and skip pip.
    let venv_py = venv_python(&target_venv);
    let runtime_ready = venv_py.is_file()
        && crate::platform::command(&venv_py)
            .args([
                "-c",
                &format!(
                    "{ARGOS_STUB_PRELUDE}\nimport ctranslate2, sentencepiece, packaging, argostranslate\n"
                ),
            ])
            .env("XDG_DATA_HOME", app_data_dir.join("argos-data"))
            .env("XDG_CONFIG_HOME", app_data_dir.join("argos-config"))
            .env("XDG_CACHE_HOME", app_data_dir.join("argos-cache"))
            .env("ARGOS_PACKAGES_DIR", &target_pkgs)
            .output()
            .is_ok_and(|o| o.status.success());

    let model_base_pct: u8 = if !runtime_ready {
        let (python_bin, python_prefix) = find_compatible_python()?;

        let _ = std::fs::remove_dir_all(&target_venv);
        emit("runtime", Some(4), "Creating Python 3.10–3.12 offline runtime…".into());
        let venv_out = crate::platform::command(&python_bin)
            .args(&python_prefix)
            .args(["-m", "venv", &target_venv.to_string_lossy()])
            .output()
            .map_err(|e| format!("Failed to create venv: {e}"))?;
        if !venv_out.status.success() {
            let _ = std::fs::remove_dir_all(&target_venv);
            let err = String::from_utf8_lossy(&venv_out.stderr).trim().to_owned();
            return Err(format!("Failed to create Python venv: {err}"));
        }

        let pip = venv_pip(&target_venv);
        emit(
            "runtime",
            Some(12),
            "Installing runtime wheels (ctranslate2, sentencepiece, sacremoses)…".into(),
        );
        if let Err(err) = run_pip_install(
            &pip,
            &["--prefer-binary"],
            &[
                "ctranslate2>=4.0,<5",
                "sentencepiece>=0.2,<0.3",
                "sacremoses>=0.1,<0.2",
                "packaging>=23",
            ],
            &mut |msg| emit("runtime", Some(18), msg.to_owned()),
        ) {
            let _ = std::fs::remove_dir_all(&target_venv);
            return Err(format!("Failed to install Python dependencies: {err}"));
        }

        emit(
            "runtime",
            Some(25),
            "Installing argostranslate (lightweight, no torch/stanza/minisbd)…".into(),
        );
        if let Err(err) = run_pip_install(
            &pip,
            &["--no-deps"],
            &["argostranslate>=1.9,<2"],
            &mut |msg| emit("runtime", Some(28), msg.to_owned()),
        ) {
            let _ = std::fs::remove_dir_all(&target_venv);
            return Err(format!("Failed to install argostranslate: {err}"));
        }
        30
    } else {
        emit("runtime", Some(5), "Reusing existing Python offline runtime…".into());
        5
    };

    std::fs::create_dir_all(&target_pkgs).map_err(|e| e.to_string())?;
    let packs = installed_argos_packs(app_data_dir);

    struct ArgosModelSpec {
        label: &'static str,
        filename: &'static str,
        size_hint: &'static str,
        already_installed: bool,
        smoke_text: &'static str,
        from_code: &'static str,
        to_code: &'static str,
    }

    let mut models: Vec<ArgosModelSpec> = Vec::new();
    if want_en_zh {
        models.push(ArgosModelSpec {
            label: "EN → ZH",
            filename: "translate-en_zh-1_9.argosmodel",
            size_hint: "~67 MB",
            already_installed: packs.en_zh,
            smoke_text: "hello",
            from_code: "en",
            to_code: "zh",
        });
        models.push(ArgosModelSpec {
            label: "ZH → EN",
            filename: "translate-zh_en-1_9.argosmodel",
            size_hint: "~71 MB",
            already_installed: packs.zh_en,
            smoke_text: "你好",
            from_code: "zh",
            to_code: "en",
        });
    }
    if want_ru {
        models.push(ArgosModelSpec {
            label: "RU → EN",
            filename: "translate-ru_en-1_9.argosmodel",
            size_hint: "~57 MB",
            already_installed: packs.ru_en,
            smoke_text: "привет",
            from_code: "ru",
            to_code: "en",
        });
        models.push(ArgosModelSpec {
            label: "EN → RU",
            filename: "translate-en_ru-1_9.argosmodel",
            size_hint: "~60 MB",
            already_installed: packs.en_ru,
            smoke_text: "hello",
            from_code: "en",
            to_code: "ru",
        });
    }
    if want_de {
        models.push(ArgosModelSpec {
            label: "DE → EN",
            filename: "translate-de_en-1_3.argosmodel",
            size_hint: "~144 MB",
            already_installed: packs.de_en,
            smoke_text: "Hallo",
            from_code: "de",
            to_code: "en",
        });
        models.push(ArgosModelSpec {
            label: "EN → DE",
            filename: "translate-en_de-1_3.argosmodel",
            size_hint: "~144 MB",
            already_installed: packs.en_de,
            smoke_text: "hello",
            from_code: "en",
            to_code: "de",
        });
    }

    let total_models = models.len().max(1);
    let span = 98u32.saturating_sub(u32::from(model_base_pct));

    for (model_idx, spec) in models.into_iter().enumerate() {
        let step_num = model_idx + 1;
        let slice_start = u32::from(model_base_pct) + (span * model_idx as u32) / total_models as u32;
        let slice_end = u32::from(model_base_pct) + (span * step_num as u32) / total_models as u32;
        let slice_len = slice_end.saturating_sub(slice_start).max(1);

        if spec.already_installed {
            emit(
                "downloading",
                Some(slice_end.min(99) as u8),
                format!("Keeping existing Argos {} model ({step_num}/{total_models})…", spec.label),
            );
            continue;
        }
        emit(
            "downloading",
            Some(slice_start.min(99) as u8),
            format!(
                "Downloading Argos {} ({step_num}/{total_models}, {})…",
                spec.label, spec.size_hint
            ),
        );
        let model_file = app_data_dir.join(spec.filename);
        let model_urls = [
            (
                "argos-net.com",
                format!("https://argos-net.com/v1/{}", spec.filename),
            ),
            (
                "argosopentech.com",
                format!("https://www.argosopentech.com/argospm/v1/{}", spec.filename),
            ),
            (
                "data.argosopentech.com",
                format!("https://data.argosopentech.com/argospm/v1/{}", spec.filename),
            ),
        ];
        let mut downloaded = false;
        let mut last_dl_err = String::new();
        for (idx, (host, model_url)) in model_urls.iter().enumerate() {
            if idx > 0 {
                emit(
                    "downloading",
                    Some(slice_start.min(99) as u8),
                    format!(
                        "Primary model host failed, retrying {} ({step_num}/{total_models}) via {host}…",
                        spec.label
                    ),
                );
            }
            match download_with_curl_progress(model_url, &model_file, |cp| {
                // Download occupies 88% of this model's slice; unpack/verify occupies the remaining 12%.
                let overall = slice_start + (slice_len * 88 * u32::from(cp.percent)) / 10000;
                let mut detail = format!(
                    "Downloading {} ({step_num}/{total_models}): {} / {} ({}%)",
                    spec.label, cp.received, cp.total, cp.percent
                );
                if !cp.speed.is_empty() {
                    detail.push_str(&format!(" · {}/s", cp.speed));
                }
                if !cp.eta.is_empty() {
                    detail.push_str(&format!(" · ETA {}", cp.eta));
                }
                emit("downloading", Some(overall.min(98) as u8), detail);
            }) {
                Ok(()) => {
                    downloaded = true;
                    break;
                }
                Err(err) => {
                    last_dl_err = format!("{host}: {err}");
                }
            }
        }
        if !downloaded {
            let suffix = if last_dl_err.is_empty() {
                String::new()
            } else {
                format!(" ({last_dl_err})")
            };
            return Err(format!(
                "Failed to download Argos {} model{suffix}. Check network/proxy and retry; download resumes automatically.",
                spec.label
            ));
        }

        let verify_pct = (slice_start + (slice_len * 90) / 100).min(98) as u8;
        emit(
            "verifying",
            Some(verify_pct),
            format!(
                "Unpacking & verifying Argos {} ({step_num}/{total_models})…",
                spec.label
            ),
        );
        let verify_script = format!(
            "{ARGOS_STUB_PRELUDE}\nimport argostranslate.package as p, argostranslate.translate as t\np.install_from_path(sys.argv[1])\nassert t.translate(sys.argv[2], sys.argv[3], sys.argv[4])\n"
        );
        let inst_out = crate::platform::command(&venv_py)
            .args([
                "-c",
                &verify_script,
                &model_file.to_string_lossy(),
                spec.smoke_text,
                spec.from_code,
                spec.to_code,
            ])
            .env("XDG_DATA_HOME", app_data_dir.join("argos-data"))
            .env("XDG_CONFIG_HOME", app_data_dir.join("argos-config"))
            .env("XDG_CACHE_HOME", app_data_dir.join("argos-cache"))
            .env("ARGOS_PACKAGES_DIR", &target_pkgs)
            .env("ARGOS_CHUNK_TYPE", "MINISBD")
            .env("ARGOS_STANZA_AVAILABLE", "0")
            .env("ARGOS_DEVICE_TYPE", "cpu")
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .output()
            .map_err(|e| format!("Install model failed: {e}"))?;
        let _ = std::fs::remove_file(&model_file);
        if !inst_out.status.success() {
            prune_broken_argos_pkg_dirs(app_data_dir);
            let err = String::from_utf8_lossy(&inst_out.stderr).trim().to_owned();
            return Err(format!(
                "Failed to verify Argos {} model: {}",
                spec.label,
                err.lines().last().unwrap_or("unpack error")
            ));
        }
        emit(
            "verifying",
            Some(slice_end.min(99) as u8),
            format!("Verified Argos {} ({step_num}/{total_models}) ✓", spec.label),
        );
    }

    if want_de && !want_en_zh && !want_ru {
        emit("done", Some(100), "German offline pack (DE ↔ EN) installed & verified ✓".into());
    } else if want_ru && !want_en_zh && !want_de {
        emit("done", Some(100), "Russian offline pack (RU ↔ EN) installed & verified ✓".into());
    } else if (want_ru || want_de) && want_en_zh {
        emit("done", Some(100), "Offline multilingual models installed & verified ✓".into());
    } else {
        emit("done", Some(100), "Bidirectional EN ↔ ZH offline models installed & verified ✓".into());
    }
    Ok(offline_model_status(app_data_dir))
}

#[cfg(desktop)]
#[allow(dead_code)]
pub fn remove_offline_model(app_data_dir: &Path) -> Result<OfflineModelStatus, String> {
    remove_offline_model_pack(app_data_dir, None)
}

#[cfg(desktop)]
pub fn remove_offline_model_pack(
    app_data_dir: &Path,
    pack: Option<&str>,
) -> Result<OfflineModelStatus, String> {
    let pack_norm = pack.unwrap_or("").trim().to_ascii_lowercase();
    if matches!(pack_norm.as_str(), "ru" | "ru-en" | "ru_en" | "ru-zh") {
        let pkg_dir = app_data_dir.join("argos-packages");
        if let Ok(rd) = std::fs::read_dir(&pkg_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("ru_en") || name.contains("en_ru") {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        return Ok(offline_model_status(app_data_dir));
    }
    if matches!(pack_norm.as_str(), "de" | "de-en" | "de_en" | "de-zh") {
        let pkg_dir = app_data_dir.join("argos-packages");
        if let Ok(rd) = std::fs::read_dir(&pkg_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("de_en") || name.contains("en_de") {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        return Ok(offline_model_status(app_data_dir));
    }
    let _ = std::fs::remove_dir_all(app_data_dir.join("argos-packages"));
    let _ = std::fs::remove_dir_all(app_data_dir.join("argos-venv"));
    Ok(offline_model_status(app_data_dir))
}

#[cfg(desktop)]
fn find_local_argos(app_data_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    // Explicit env override
    if let (Some(py), Some(root)) = (
        std::env::var_os("HY_ARGOS_PYTHON"),
        std::env::var_os("HY_ARGOS_MODEL_ROOT"),
    ) {
        let py_path = PathBuf::from(py);
        let root_path = PathBuf::from(root);
        if py_path.is_file() && root_path.join("argos-packages").is_dir() {
            return Some((py_path, root_path));
        }
    }

    // App data directory
    let app_py = venv_python(&app_data_dir.join("argos-venv"));
    if app_py.is_file() && app_data_dir.join("argos-packages").is_dir() {
        return Some((app_py, app_data_dir.to_path_buf()));
    }

    // Development workspace `.tools` next to binary or cwd
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(".tools"));
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            let tools = anc.join(".tools");
            if venv_python(&tools.join("argos-venv")).is_file() {
                candidates.push(tools);
                break;
            }
            if anc.file_name().is_some_and(|n| n == ".tools") {
                candidates.push(anc.to_path_buf());
                break;
            }
        }
    }
    for root in candidates {
        let py = venv_python(&root.join("argos-venv"));
        if py.is_file() && root.join("argos-packages").is_dir() {
            return Some((py, root));
        }
    }
    None
}

#[cfg(desktop)]
fn run_local_argos(
    py: &Path,
    root: &Path,
    text: &str,
    pair: &ResolvedLangPair,
) -> Result<TranslationResult, ()> {
    prune_broken_argos_pkg_dirs(root);
    let packs = installed_argos_packs(root);
    let steps = argos_pivot_steps(packs, pair.source_code, &pair.target_code).ok_or(())?;
    let steps_spec = steps
        .iter()
        .map(|(s, t)| format!("{s}:{t}"))
        .collect::<Vec<_>>()
        .join(",");
    let joiner = if pair.target_code == "zh" { "" } else { " " };

    let body = r#"
import json, re
import argostranslate.translate

FROM_CODE = sys.argv[1]
STEPS = [tuple(p.split(":")) for p in sys.argv[2].split(",") if ":" in p]
JOINER = sys.argv[3]

ABBREVS = {
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "vs.", "etc.",
    "e.g.", "i.e.", "fig.", "no.", "inc.", "ltd.", "st.", "u.s.", "u.k.",
    "jan.", "feb.", "mar.", "apr.", "aug.", "sep.", "sept.", "oct.", "nov.", "dec.",
    "z.b.", "d.h.", "bzw.", "u.a.", "ca.", "nr.", "usw.", "v.a.", "o.ä.", "s.o.", "s.u.",
    "z.", "d.", "u.",
    "г.", "гг.", "т.д.", "т.п.", "т.е.", "др.", "ул.", "стр.", "руб.", "см.", "н.э."
}

def split_sentences(line):
    if FROM_CODE == "zh":
        parts = re.split(r'(?<=[。！？!?]["\'”’)\]]*)', line.strip())
        sents = [p.strip() for p in parts if p.strip()]
        return sents if sents else [line.strip()]
    # Offline, zero-latency abbreviation-aware sentence splitter (EN / DE / RU / Latin / Cyrillic).
    tokens = re.split(r'(\s+)', line.strip())
    sents = []
    buf = []
    for tok in tokens:
        if not tok:
            continue
        buf.append(tok)
        stripped = tok.strip()
        if not stripped:
            continue
        low = stripped.rstrip('"\'“”‘’«»)]').lower()
        if low in ABBREVS:
            continue
        # Ignore single-letter initials (e.g. "J. K.", "А. С.") and decimals/filenames ("v1.2", "Node.js")
        if re.match(r'^[a-zäöüа-яё]\.$', low):
            continue
        if re.search(r'[.!?。！？]["\'“”‘’«»)\]]*$', stripped) and not re.search(r'\d\.\d', stripped):
            sent = "".join(buf).strip()
            if sent:
                sents.append(sent)
            buf = []
    tail = "".join(buf).strip()
    if tail:
        sents.append(tail)
    return sents if sents else [line.strip()]

def translate_hops(sent):
    cur = sent
    for src, tgt in STEPS:
        cur = argostranslate.translate.translate(cur, src, tgt).strip()
        if not cur:
            break
    return cur

list_re = re.compile(r'^(\s*(?:[-*•–—]|\d+[.)]|\([a-zA-Z0-9]+\)|[a-zA-Z][.)])\s+)(.*)$')
raw = sys.stdin.read().replace("\r\n", "\n").replace("\r", "\n")
segments = []
formatted_lines = []

for raw_line in raw.split("\n"):
    if not raw_line.strip():
        formatted_lines.append("")
        continue
    m = list_re.match(raw_line)
    if m:
        prefix, body = m.group(1), m.group(2).strip()
    else:
        leading = raw_line[:len(raw_line) - len(raw_line.lstrip(" \t"))]
        prefix, body = leading, raw_line.strip()
    if not body:
        formatted_lines.append(raw_line)
        continue
    sents = split_sentences(body)
    tr_parts = []
    for idx, sent in enumerate(sents):
        tr = translate_hops(sent)
        segments.append({
            "prefix": prefix if idx == 0 else "",
            "source": sent,
            "translation": tr,
            "line_break": idx == 0,
        })
        tr_parts.append(tr)
    formatted_lines.append(prefix + JOINER.join(tr_parts))

full_tr = "\n".join(formatted_lines).strip()
print(json.dumps({"translation": full_tr, "segments": segments}, ensure_ascii=True))
"#;
    let script = format!("{ARGOS_STUB_PRELUDE}\n{body}");
    let mut child = crate::platform::command(py)
        .args(["-c", &script, pair.source_code, &steps_spec, joiner])
        .env("XDG_DATA_HOME", root.join("argos-data"))
        .env("XDG_CONFIG_HOME", root.join("argos-config"))
        .env("XDG_CACHE_HOME", root.join("argos-cache"))
        .env("ARGOS_PACKAGES_DIR", root.join("argos-packages"))
        .env("ARGOS_CHUNK_TYPE", "MINISBD")
        .env("ARGOS_STANZA_AVAILABLE", "0")
        .env("ARGOS_DEVICE_TYPE", "cpu")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ())?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| ())?;
    let tr = parsed
        .get("translation")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(())?;
    let segments: Vec<TranslatedSegment> = parsed
        .get("segments")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    Ok(TranslationResult {
        source: text.to_owned(),
        translation: tr.to_owned(),
        segments,
        source_lang: pair.source_code.to_owned(),
        target_lang: pair.target_code.clone(),
        status: "translated",
        provider: "argos-local".to_owned(),
        provider_id: None,
        provenance: "translation",
        network: "offline",
        message: None,
    })
}

fn build_line_segments(source: &str, translated: &str) -> Vec<TranslatedSegment> {
    let src_lines: Vec<&str> = source
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let tr_lines: Vec<&str> = translated
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if src_lines.len() == tr_lines.len() && !src_lines.is_empty() {
        return src_lines
            .into_iter()
            .zip(tr_lines)
            .map(|(s, t)| TranslatedSegment {
                prefix: String::new(),
                source: s.to_owned(),
                translation: t.to_owned(),
                line_break: true,
            })
            .collect();
    }
    vec![TranslatedSegment {
        prefix: String::new(),
        source: source.to_owned(),
        translation: translated.to_owned(),
        line_break: true,
    }]
}

fn percent_encode_utf8(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

fn call_deepl(
    text: &str,
    pair: &ResolvedLangPair,
    profile_id: &str,
    provider_label: &str,
) -> TranslationResult {
    let Some(key) = read_profile_key(profile_id) else {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code.clone(),
            status: "not_configured",
            provider: provider_label.to_owned(),
            provider_id: Some(profile_id.to_owned()),
            provenance: "translation",
            network: "offline",
            message: Some(format!(
                "No DeepL API key saved in {}.",
                crate::secrets::storage_label()
            )),
        };
    };
    let url = if key.ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    };
    let target_lang = deepl_target_lang(&pair.target_code);
    let payload = serde_json::json!({
        "text": [text],
        "target_lang": target_lang,
    });
    let auth = format!("DeepL-Auth-Key {key}");
    let payload_bytes = payload.to_string().into_bytes();
    match crate::http::post_json(url, &[("Authorization", auth.as_str())], &payload_bytes, 15, false) {
        Ok(res) if res.is_success() => {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&res.body) {
                if let Some(tr) = json
                    .get("translations")
                    .and_then(|arr| arr.get(0))
                    .and_then(|item| item.get("text"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let segments = build_line_segments(text, tr);
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: tr.to_owned(),
                        segments,
                        source_lang: pair.source_code.to_owned(),
                        target_lang: pair.target_code.clone(),
                        status: "translated",
                        provider: provider_label.to_owned(),
                        provider_id: Some(profile_id.to_owned()),
                        provenance: "translation",
                        network: "online",
                        message: None,
                    };
                }
                if let Some(msg) = json.get("message").and_then(|v| v.as_str()) {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: String::new(),
                        segments: Vec::new(),
                        source_lang: pair.source_code.to_owned(),
                        target_lang: pair.target_code.clone(),
                        status: "provider_error",
                        provider: provider_label.to_owned(),
                        provider_id: Some(profile_id.to_owned()),
                        provenance: "translation",
                        network: "online",
                        message: Some(format!("DeepL error: {msg}")),
                    };
                }
            }
            TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                source_lang: pair.source_code.to_owned(),
                target_lang: pair.target_code.clone(),
                status: "provider_error",
                provider: provider_label.to_owned(),
                provider_id: Some(profile_id.to_owned()),
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response from DeepL API.".to_owned()),
            }
        }
        Ok(res) => {
            let msg = serde_json::from_slice::<serde_json::Value>(&res.body)
                .ok()
                .and_then(|j| j.get("message").and_then(|v| v.as_str()).map(str::to_owned))
                .unwrap_or_else(|| format!("HTTP {}", res.status));
            TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                source_lang: pair.source_code.to_owned(),
                target_lang: pair.target_code.clone(),
                status: "provider_error",
                provider: provider_label.to_owned(),
                provider_id: Some(profile_id.to_owned()),
                provenance: "translation",
                network: "online",
                message: Some(format!("DeepL error: {msg}")),
            }
        }
        Err(_) => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code.clone(),
            status: "network_error",
            provider: provider_label.to_owned(),
            provider_id: Some(profile_id.to_owned()),
            provenance: "translation",
            network: "offline",
            message: Some("DeepL request failed (offline or unreachable).".to_owned()),
        },
    }
}

fn call_openai_translate(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    text: &str,
    pair: &ResolvedLangPair,
    is_local: bool,
    provider: &str,
    provider_id: Option<String>,
) -> TranslationResult {
    let base = base_url.trim().trim_end_matches('/');
    let url = if is_local && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };
    let sys = openai_translate_system_prompt(pair.detected, &pair.target_code);
    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "max_tokens": 2048,
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": text }
        ]
    });

    let auth = api_key.map(|k| format!("Bearer {k}"));
    let mut hdrs: Vec<(&str, &str)> = Vec::new();
    if let Some(v) = auth.as_deref() {
        hdrs.push(("Authorization", v));
    }
    let no_proxy = is_local || crate::http::is_local_or_lan_endpoint(base);
    let payload_bytes = payload.to_string().into_bytes();
    let resp = match crate::http::post_json(&url, &hdrs, &payload_bytes, 45, no_proxy) {
        Ok(r) => r,
        Err(e) => {
            return TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                source_lang: pair.source_code.to_owned(),
                target_lang: pair.target_code.clone(),
                status: "network_error",
                provider: provider.to_owned(),
                provider_id,
                provenance: "translation",
                network: if is_local { "offline" } else { "online" },
                message: Some(format!("Translation request failed: {e}")),
            }
        }
    };

    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&resp.body) {
        if let Some(raw) = json
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c0| c0.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|v| v.as_str())
        {
            // Strip optional <think>...</think>
            let cleaned = if let (Some(s), Some(e)) = (raw.find("<think>"), raw.find("</think>")) {
                if e > s {
                    format!("{}{}", &raw[..s], &raw[e + "</think>".len()..])
                } else {
                    raw.to_owned()
                }
            } else {
                raw.to_owned()
            };
            let tr = cleaned.trim();
            if !tr.is_empty() {
                let segments = build_line_segments(text, tr);
                return TranslationResult {
                    source: text.to_owned(),
                    translation: tr.to_owned(),
                    segments,
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code.clone(),
                    status: "translated",
                    provider: provider.to_owned(),
                    provider_id,
                    provenance: "translation",
                    network: if is_local { "offline" } else { "online" },
                    message: None,
                };
            }
        }
    }

    TranslationResult {
        source: text.to_owned(),
        translation: String::new(),
        segments: Vec::new(),
        source_lang: pair.source_code.to_owned(),
        target_lang: pair.target_code.clone(),
        status: "provider_error",
        provider: provider.to_owned(),
        provider_id,
        provenance: "translation",
        network: if is_local { "offline" } else { "online" },
        message: Some(format!("Translation failed via {provider} ({model}).")),
    }
}

fn get_bytes_with_retry(url: &str, timeout_secs: u64) -> Result<crate::http::HttpResponse, String> {
    let mut attempt = 0u8;
    loop {
        match crate::http::get_bytes(url, &[], timeout_secs, false) {
            Ok(res) => return Ok(res),
            Err(err) => {
                if attempt == 0 {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    continue;
                }
                return Err(err);
            }
        }
    }
}

fn call_mymemory(
    text: &str,
    pair: &ResolvedLangPair,
    provider_label: &str,
    provider_id: Option<String>,
) -> TranslationResult {
    let langpair = percent_encode_utf8(&mymemory_langpair(pair.detected, &pair.target_code));
    // MyMemory enforces a strict 500-char ceiling per request; chunk safely at <= 420 chars.
    let chunks = split_text_chunks(text, 420);
    let mut translated_chunks = Vec::with_capacity(chunks.len());

    for chunk in &chunks {
        let url = format!(
            "https://api.mymemory.translated.net/get?q={}&langpair={langpair}",
            percent_encode_utf8(chunk)
        );
        let output = get_bytes_with_retry(&url, 25);
        match output {
            Ok(res) if res.is_success() => match parse_mymemory_response(&res.body) {
                Ok(tr) => translated_chunks.push(tr),
                Err(msg) => {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: String::new(),
                        segments: Vec::new(),
                        source_lang: pair.source_code.to_owned(),
                        target_lang: pair.target_code.clone(),
                        status: "provider_error",
                        provider: provider_label.to_owned(),
                        provider_id,
                        provenance: "translation",
                        network: "online",
                        message: Some(msg),
                    };
                }
            },
            Ok(res) => {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code.clone(),
                    status: "provider_error",
                    provider: provider_label.to_owned(),
                    provider_id,
                    provenance: "translation",
                    network: "online",
                    message: Some(format!("MyMemory HTTP error ({}).", res.status)),
                };
            }
            Err(err) => {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code.clone(),
                    status: "network_error",
                    provider: provider_label.to_owned(),
                    provider_id,
                    provenance: "translation",
                    network: "offline",
                    message: Some(format!(
                        "Online translation failed ({err}). Local dictionaries still work."
                    )),
                };
            }
        }
    }

    let combined = translated_chunks.join("\n");
    let segments = build_line_segments(text, &combined);
    TranslationResult {
        source: text.to_owned(),
        translation: combined,
        segments,
        source_lang: pair.source_code.to_owned(),
        target_lang: pair.target_code.clone(),
        status: "translated",
        provider: provider_label.to_owned(),
        provider_id,
        provenance: "translation",
        network: "online",
        message: None,
    }
}

fn call_google_free(
    text: &str,
    pair: &ResolvedLangPair,
    provider_label: &str,
    provider_id: Option<String>,
) -> TranslationResult {
    let (sl, tl) = google_translate_lang_pair(pair.detected, &pair.target_code);
    let chunks = split_text_chunks(text, 1600);
    let mut translated_chunks = Vec::with_capacity(chunks.len());

    for chunk in &chunks {
        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl={sl}&tl={tl}&dt=t&q={}",
            percent_encode_utf8(chunk)
        );
        match get_bytes_with_retry(&url, 25) {
            Ok(res) if res.is_success() => match parse_google_gtx_response(&res.body) {
                Ok(tr) => translated_chunks.push(tr),
                Err(msg) => {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: String::new(),
                        segments: Vec::new(),
                        source_lang: pair.source_code.to_owned(),
                        target_lang: pair.target_code.clone(),
                        status: "provider_error",
                        provider: provider_label.to_owned(),
                        provider_id,
                        provenance: "translation",
                        network: "online",
                        message: Some(msg),
                    };
                }
            },
            Ok(res) => {
                let msg = if res.status == 429 {
                    "Google Translate (Free) rate-limited (HTTP 429). Retry shortly or switch provider."
                        .to_owned()
                } else {
                    format!("Google Translate (Free) HTTP error ({}).", res.status)
                };
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code.clone(),
                    status: "provider_error",
                    provider: provider_label.to_owned(),
                    provider_id,
                    provenance: "translation",
                    network: "online",
                    message: Some(msg),
                };
            }
            Err(err) => {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    source_lang: pair.source_code.to_owned(),
                    target_lang: pair.target_code.clone(),
                    status: "network_error",
                    provider: provider_label.to_owned(),
                    provider_id,
                    provenance: "translation",
                    network: "offline",
                    message: Some(format!(
                        "Google Translate (Free) failed ({err}). Local dictionaries still work."
                    )),
                };
            }
        }
    }

    let combined = translated_chunks.join("\n");
    let segments = build_line_segments(text, &combined);
    TranslationResult {
        source: text.to_owned(),
        translation: combined,
        segments,
        source_lang: pair.source_code.to_owned(),
        target_lang: pair.target_code.clone(),
        status: "translated",
        provider: provider_label.to_owned(),
        provider_id,
        provenance: "translation",
        network: "online",
        message: None,
    }
}

fn call_libretranslate_endpoint(
    endpoint: &str,
    api_key: Option<&str>,
    text: &str,
    pair: &ResolvedLangPair,
    provider_label: &str,
    provider_id: Option<String>,
) -> TranslationResult {
    let (src_lang, tgt_lang) = libretranslate_lang_pair(pair.detected, &pair.target_code);
    let mut payload = serde_json::json!({
        "q": text,
        "source": src_lang,
        "target": tgt_lang,
        "format": "text"
    });
    let auth = api_key.map(|k| format!("Bearer {k}"));
    let mut hdrs: Vec<(&str, &str)> = Vec::new();
    if let Some(k) = api_key {
        payload["api_key"] = serde_json::Value::String(k.to_owned());
    }
    if let Some(v) = auth.as_deref() {
        hdrs.push(("Authorization", v));
    }
    let no_proxy = crate::http::is_local_or_lan_endpoint(endpoint);
    let payload_bytes = payload.to_string().into_bytes();
    let output = crate::http::post_json(endpoint, &hdrs, &payload_bytes, 25, no_proxy);

    match output {
        Ok(res) if res.is_success() => {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&res.body) {
                if let Some(tr) = json
                    .get("translatedText")
                    .or_else(|| json.get("translation"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: tr.to_owned(),
                        segments: Vec::new(),
                        source_lang: pair.source_code.to_owned(),
                        target_lang: pair.target_code.clone(),
                        status: "translated",
                        provider: provider_label.to_owned(),
                        provider_id,
                        provenance: "translation",
                        network: "online",
                        message: None,
                    };
                }
            }
            TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                source_lang: pair.source_code.to_owned(),
                target_lang: pair.target_code.clone(),
                status: "provider_error",
                provider: provider_label.to_owned(),
                provider_id,
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response format from translation endpoint.".to_owned()),
            }
        }
        Ok(res) => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code.clone(),
            status: "provider_error",
            provider: provider_label.to_owned(),
            provider_id,
            provenance: "translation",
            network: "online",
            message: Some(format!("Translation endpoint HTTP error ({}).", res.status)),
        },
        Err(err) => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            source_lang: pair.source_code.to_owned(),
            target_lang: pair.target_code.clone(),
            status: "network_error",
            provider: provider_label.to_owned(),
            provider_id,
            provenance: "translation",
            network: "offline",
            message: Some(format!(
                "Translation request failed ({err}). Local dictionaries still work."
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_online_never_calls_network_when_no_local_model() {
        let empty_dir = std::env::temp_dir().join("hy-no-argos-test");
        let settings = TranslationSettings {
            online_enabled: false,
            ..TranslationSettings::default()
        };
        let res = translate_sentence(
            "She decided to back out of the deal.",
            &settings,
            &empty_dir,
        );
        // Either local argos was found in dev `.tools` (offline) or offline_unavailable (offline).
        assert_eq!(res.network, "offline");
        assert_eq!(res.provenance, "translation");
    }

    #[test]
    fn custom_provider_rejects_empty_endpoint() {
        let empty_dir = std::env::temp_dir().join("hy-no-argos-test");
        let mut settings = TranslationSettings {
            online_enabled: true,
            active_online_profile_id: "custom_1".to_owned(),
            online_profiles: vec![OnlineTranslationProfile {
                id: "custom_1".to_owned(),
                name: "My Custom".to_owned(),
                kind: "custom".to_owned(),
                endpoint: String::new(),
                ai_profile_id: String::new(),
            }],
            ..TranslationSettings::default()
        };
        settings.normalize();
        let res = translate_sentence("Hello world.", &settings, &empty_dir);
        assert!(matches!(
            res.status,
            "endpoint_not_configured" | "translated"
        ));
    }

    #[test]
    fn legacy_settings_migrate_to_online_profiles() {
        let raw = r#"{
            "offline_engine": "none",
            "online_enabled": true,
            "online_provider": "custom",
            "online_endpoint": "https://libre.example/translate",
            "online_ai_profile_id": "gemini"
        }"#;
        let mut settings: TranslationSettings = serde_json::from_str(raw).unwrap();
        settings.normalize();
        assert_eq!(settings.active_online_profile_id, "custom");
        assert!(settings.online_profiles.iter().any(|p| p.id == "mymemory"));
        assert!(settings
            .online_profiles
            .iter()
            .any(|p| p.id == "custom" && p.endpoint == "https://libre.example/translate"));
        assert!(settings
            .online_profiles
            .iter()
            .any(|p| p.id == "ai-profile" && p.ai_profile_id == "gemini"));
    }

    #[test]
    fn default_online_enabled_matches_platform() {
        let defaults = TranslationSettings::default();
        assert_eq!(defaults.online_enabled, cfg!(mobile));
        assert_eq!(defaults.active_online_profile_id, "mymemory");
        assert!(defaults.online_profiles.len() >= 3);
    }

    #[test]
    fn percent_encodes_utf8_and_resolves_platform_venv_paths() {
        assert_eq!(percent_encode_utf8("back out"), "back%20out");
        assert_eq!(percent_encode_utf8("你好"), "%E4%BD%A0%E5%A5%BD");
        #[cfg(desktop)]
        {
            let py = venv_python(Path::new("argos-venv"));
            let pip = venv_pip(Path::new("argos-venv"));
            #[cfg(target_os = "windows")]
            {
                assert!(py.ends_with(Path::new("Scripts").join("python.exe")));
                assert!(pip.ends_with(Path::new("Scripts").join("pip.exe")));
            }
            #[cfg(not(target_os = "windows"))]
            {
                assert!(py.ends_with(Path::new("bin").join("python")));
                assert!(pip.ends_with(Path::new("bin").join("pip")));
            }
        }
    }

    #[test]
    fn detects_bidirectional_argos_packages_and_partial_status() {
        let dir = std::env::temp_dir().join(format!("hy-argos-bi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let py = venv_python(&dir.join("argos-venv"));
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, b"stub").unwrap();
        let pkgs = dir.join("argos-packages");
        let mk_pkg = |name: &str| {
            let p = pkgs.join(name);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("metadata.json"), b"{}").unwrap();
        };
        mk_pkg("translate-en_zh-1_9");

        assert_eq!(installed_argos_directions(&dir), (true, false));
        let partial = offline_model_status(&dir);
        assert_eq!(partial.state, "installed_partial");
        assert!(partial.detail.contains("ZH → EN"));

        mk_pkg("translate-zh_en-1_9");
        assert_eq!(installed_argos_directions(&dir), (true, true));
        let full = offline_model_status(&dir);
        assert_eq!(full.state, "installed_appdata");
        assert!(full.detail.contains("EN ↔ ZH"));

        assert!(is_primarily_chinese("她决定退出这笔交易。"));
        assert!(!is_primarily_chinese("She decided to back out of the deal."));

        // Independent RU pack status & selective removal
        assert_eq!(full.ru_state, "not_installed");
        mk_pkg("translate-ru_en-1_9");
        let ru_partial = offline_model_status(&dir);
        assert_eq!(ru_partial.state, "installed_appdata");
        assert_eq!(ru_partial.ru_state, "partial");
        assert!(ru_partial.ru_en_installed && !ru_partial.en_ru_installed);

        mk_pkg("translate-en_ru-1_9");
        let ru_full = offline_model_status(&dir);
        assert_eq!(ru_full.state, "installed_appdata");
        assert_eq!(ru_full.ru_state, "installed");
        assert!(ru_full.ru_en_installed && ru_full.en_ru_installed);
        assert!(ru_full.ru_detail.contains("RU ↔ ZH pivot ready"));

        let after_ru_rm = remove_offline_model_pack(&dir, Some("ru")).unwrap();
        assert_eq!(after_ru_rm.state, "installed_appdata");
        assert_eq!(after_ru_rm.ru_state, "not_installed");
        assert!(after_ru_rm.en_zh_installed && after_ru_rm.zh_en_installed);

        // Independent DE pack status & selective removal
        assert_eq!(after_ru_rm.de_state, "not_installed");
        mk_pkg("translate-de_en-1_3");
        let de_partial = offline_model_status(&dir);
        assert_eq!(de_partial.state, "installed_appdata");
        assert_eq!(de_partial.de_state, "partial");
        assert!(de_partial.de_en_installed && !de_partial.en_de_installed);

        mk_pkg("translate-en_de-1_3");
        let de_full = offline_model_status(&dir);
        assert_eq!(de_full.state, "installed_appdata");
        assert_eq!(de_full.de_state, "installed");
        assert!(de_full.de_en_installed && de_full.en_de_installed);
        assert!(de_full.de_detail.contains("DE ↔ ZH pivot ready"));

        let after_de_rm = remove_offline_model_pack(&dir, Some("de")).unwrap();
        assert_eq!(after_de_rm.state, "installed_appdata");
        assert_eq!(after_de_rm.de_state, "not_installed");
        assert!(after_de_rm.en_zh_installed && after_de_rm.zh_en_installed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_and_prunes_incomplete_argos_package_dirs() {
        let dir = std::env::temp_dir().join(format!("hy-argos-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let py = venv_python(&dir.join("argos-venv"));
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, b"stub").unwrap();

        let pkgs = dir.join("argos-packages");
        for valid in ["translate-en_zh-1_9", "translate-zh_en-1_9"] {
            let p = pkgs.join(valid);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("metadata.json"), b"{}").unwrap();
        }
        for broken in ["translate-ru_en-1_9", "translate-en_ru-1_9"] {
            std::fs::create_dir_all(pkgs.join(broken)).unwrap();
        }

        let packs = installed_argos_packs(&dir);
        assert!(packs.en_zh && packs.zh_en);
        assert!(!packs.ru_en && !packs.en_ru);

        let status = offline_model_status(&dir);
        assert_eq!(status.state, "installed_appdata");
        assert_eq!(status.ru_state, "not_installed");

        prune_broken_argos_pkg_dirs(&dir);
        assert!(pkgs.join("translate-en_zh-1_9").is_dir());
        assert!(pkgs.join("translate-zh_en-1_9").is_dir());
        assert!(!pkgs.join("translate-ru_en-1_9").exists());
        assert!(!pkgs.join("translate-en_ru-1_9").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_scripts_and_routes_ru_zh_en_with_cache_isolation() {
        assert_eq!(detect_language("Привет, как дела?"), DetectedLang::Ru);
        assert_eq!(detect_language("Я использую Rust каждый день."), DetectedLang::Ru);
        assert_eq!(detect_language("她决定退出这笔交易。"), DetectedLang::Zh);
        assert_eq!(detect_language("用 Python 写一段脚本"), DetectedLang::Zh);
        assert_eq!(detect_language("She decided to back out of the deal."), DetectedLang::En);
        assert_eq!(detect_language("12345 !@#"), DetectedLang::Other);

        let mut settings = TranslationSettings::default();
        // Default ZH <-> EN mode
        let ru_auto = resolve_lang_pair("Привет, мир!", &settings, None);
        assert_eq!(ru_auto.source_code, "ru");
        assert_eq!(ru_auto.target_code, "zh");

        let en_auto = resolve_lang_pair("Hello world!", &settings, None);
        assert_eq!(en_auto.source_code, "en");
        assert_eq!(en_auto.target_code, "zh");

        let zh_en = resolve_lang_pair("你好世界", &settings, None);
        assert_eq!(zh_en.source_code, "zh");
        assert_eq!(zh_en.target_code, "en");

        // Switch preferred foreign language to Russian (ZH <-> RU mode)
        settings.foreign_target_lang = "ru".to_owned();
        let zh_ru = resolve_lang_pair("你好世界", &settings, None);
        assert_eq!(zh_ru.source_code, "zh");
        assert_eq!(zh_ru.target_code, "ru");

        // Explicit target override: RU -> EN
        let ru_en = resolve_lang_pair("Привет, мир!", &settings, Some("en"));
        assert_eq!(ru_en.source_code, "ru");
        assert_eq!(ru_en.target_code, "en");

        // Cache key isolation across target languages
        let k_zh = translation_cache_key(&settings, "mymemory", "Привет, мир!", Some("zh"));
        let k_en = translation_cache_key(&settings, "mymemory", "Привет, мир!", Some("en"));
        assert_ne!(k_zh, k_en);
        assert!(k_zh.contains("|ru->zh|"));
        assert!(k_en.contains("|ru->en|"));

        // Settings normalization preserves legacy JSON without language fields
        let mut legacy: TranslationSettings =
            serde_json::from_str(r#"{"online_enabled": false}"#).unwrap();
        legacy.normalize();
        assert_eq!(legacy.default_target_lang, "auto");
        assert_eq!(legacy.foreign_target_lang, "en");
    }

    #[test]
    fn generates_provider_language_pairs_and_argos_pivots() {
        // DeepL
        assert_eq!(deepl_target_lang("zh"), "ZH");
        assert_eq!(deepl_target_lang("en"), "EN");
        assert_eq!(deepl_target_lang("ru"), "RU");
        assert_eq!(deepl_target_lang("ja"), "JA");

        // MyMemory
        assert_eq!(mymemory_langpair(DetectedLang::Ru, "zh"), "ru|zh-CN");
        assert_eq!(mymemory_langpair(DetectedLang::Zh, "ru"), "zh-CN|ru");
        assert_eq!(mymemory_langpair(DetectedLang::En, "zh"), "en|zh-CN");
        assert_eq!(mymemory_langpair(DetectedLang::Zh, "en"), "zh-CN|en");
        assert_eq!(mymemory_langpair(DetectedLang::Ru, "en"), "ru|en");
        assert_eq!(mymemory_langpair(DetectedLang::En, "ru"), "en|ru");
        assert_eq!(mymemory_langpair(DetectedLang::Ru, "ru"), "Autodetect|ru");

        // OpenAI / Local LLM prompts
        let p_ru_zh = openai_translate_system_prompt(DetectedLang::Ru, "zh");
        assert!(p_ru_zh.contains("Russian (Русский)"));
        assert!(p_ru_zh.contains("Simplified Chinese"));
        let p_zh_ru = openai_translate_system_prompt(DetectedLang::Zh, "ru");
        assert!(p_zh_ru.contains("Simplified Chinese"));
        assert!(p_zh_ru.contains("Russian (Русский)"));

        // LibreTranslate
        assert_eq!(
            libretranslate_lang_pair(DetectedLang::Ru, "zh"),
            ("ru", "zh".to_owned())
        );

        // Argos direct and 2-hop pivot planning
        let full = ArgosInstalledPacks {
            en_zh: true,
            zh_en: true,
            ru_en: true,
            en_ru: true,
            de_en: true,
            en_de: true,
        };
        assert_eq!(
            argos_pivot_steps(full, "ru", "zh"),
            Some(vec![("ru", "en"), ("en", "zh")])
        );
        assert_eq!(
            argos_pivot_steps(full, "zh", "ru"),
            Some(vec![("zh", "en"), ("en", "ru")])
        );
        assert_eq!(argos_pivot_steps(full, "ru", "en"), Some(vec![("ru", "en")]));
        assert_eq!(argos_pivot_steps(full, "en", "ru"), Some(vec![("en", "ru")]));
        assert_eq!(argos_pivot_steps(full, "de", "en"), Some(vec![("de", "en")]));
        assert_eq!(argos_pivot_steps(full, "en", "de"), Some(vec![("en", "de")]));
        assert_eq!(
            argos_pivot_steps(full, "de", "zh"),
            Some(vec![("de", "en"), ("en", "zh")])
        );
        assert_eq!(
            argos_pivot_steps(full, "zh", "de"),
            Some(vec![("zh", "en"), ("en", "de")])
        );
        assert_eq!(
            argos_pivot_steps(full, "de", "ru"),
            Some(vec![("de", "en"), ("en", "ru")])
        );
        assert_eq!(
            argos_pivot_steps(full, "ru", "de"),
            Some(vec![("ru", "en"), ("en", "de")])
        );

        let only_en_zh = ArgosInstalledPacks {
            en_zh: true,
            zh_en: true,
            ru_en: false,
            en_ru: false,
            de_en: false,
            en_de: false,
        };
        assert_eq!(argos_pivot_steps(only_en_zh, "ru", "zh"), None);
        assert_eq!(argos_pivot_steps(only_en_zh, "zh", "ru"), None);
        assert_eq!(argos_pivot_steps(only_en_zh, "de", "zh"), None);
        assert_eq!(argos_pivot_steps(only_en_zh, "zh", "de"), None);
        assert_eq!(
            argos_pivot_steps(only_en_zh, "en", "zh"),
            Some(vec![("en", "zh")])
        );
    }

    #[test]
    fn detects_german_vs_english_and_routes_de_providers() {
        // German with umlauts / ß
        assert_eq!(detect_language("Größe, Übung und Straße in München."), DetectedLang::De);
        assert_eq!(detect_language("Straße"), DetectedLang::De);
        assert_eq!(detect_language("Übung"), DetectedLang::De);
        // ASCII-only German sentences without umlauts
        assert_eq!(detect_language("Ich habe das Buch nicht gelesen."), DetectedLang::De);
        assert_eq!(detect_language("Wie geht es dir?"), DetectedLang::De);
        assert_eq!(detect_language("Der Mann kommt heute nicht mit."), DetectedLang::De);
        assert_eq!(detect_language("Geschwindigkeitsbegrenzung"), DetectedLang::De);
        // English guardrails (loanwords & sentences with German proper nouns)
        assert_eq!(detect_language("naïve"), DetectedLang::En);
        assert_eq!(detect_language("über"), DetectedLang::En);
        assert_eq!(detect_language("café"), DetectedLang::En);
        assert_eq!(
            detect_language("We visited München and Berlin last summer."),
            DetectedLang::En
        );
        assert_eq!(
            detect_language("She decided to back out of the deal."),
            DetectedLang::En
        );
        assert_eq!(detect_language("What was that red hat?"), DetectedLang::En);

        // Routing: auto DE -> zh, explicit zh -> de, preferred foreign_target_lang = "de"
        let mut settings = TranslationSettings::default();
        let de_auto = resolve_lang_pair("Ich habe das Buch nicht gelesen.", &settings, None);
        assert_eq!(de_auto.source_code, "de");
        assert_eq!(de_auto.target_code, "zh");

        let de_to_en = resolve_lang_pair("Ich habe das Buch nicht gelesen.", &settings, Some("en"));
        assert_eq!(de_to_en.source_code, "de");
        assert_eq!(de_to_en.target_code, "en");

        settings.foreign_target_lang = "de".to_owned();
        let zh_to_de = resolve_lang_pair("你好世界", &settings, None);
        assert_eq!(zh_to_de.source_code, "zh");
        assert_eq!(zh_to_de.target_code, "de");

        let en_to_de = resolve_lang_pair("Hello world!", &settings, Some("de"));
        assert_eq!(en_to_de.source_code, "en");
        assert_eq!(en_to_de.target_code, "de");

        // Cache key isolation
        let k_zh = translation_cache_key(&settings, "mymemory", "Hallo Welt!", Some("zh"));
        let k_en = translation_cache_key(&settings, "mymemory", "Hallo Welt!", Some("en"));
        assert_ne!(k_zh, k_en);
        assert!(k_zh.contains("|de->zh|"));
        assert!(k_en.contains("|de->en|"));

        // Provider mappers
        assert_eq!(lang_display_name("de"), "German (Deutsch)");
        assert_eq!(deepl_target_lang("de"), "DE");
        assert_eq!(mymemory_langpair(DetectedLang::De, "zh"), "de|zh-CN");
        assert_eq!(mymemory_langpair(DetectedLang::Zh, "de"), "zh-CN|de");
        assert_eq!(mymemory_langpair(DetectedLang::De, "en"), "de|en");
        assert_eq!(mymemory_langpair(DetectedLang::En, "de"), "en|de");
        assert_eq!(mymemory_langpair(DetectedLang::De, "de"), "Autodetect|de");
        assert_eq!(google_translate_lang_pair(DetectedLang::De, "zh"), ("de", "zh-CN"));
        assert_eq!(google_translate_lang_pair(DetectedLang::Zh, "de"), ("zh-CN", "de"));
        assert_eq!(google_translate_lang_pair(DetectedLang::De, "en"), ("de", "en"));
        assert_eq!(google_translate_lang_pair(DetectedLang::De, "de"), ("auto", "de"));
        assert_eq!(
            libretranslate_lang_pair(DetectedLang::De, "zh"),
            ("de", "zh".to_owned())
        );
        let p_de_zh = openai_translate_system_prompt(DetectedLang::De, "zh");
        assert!(p_de_zh.contains("German (Deutsch)"));
        assert!(p_de_zh.contains("Simplified Chinese"));
        let p_zh_de = openai_translate_system_prompt(DetectedLang::Zh, "de");
        assert!(p_zh_de.contains("German (Deutsch)"));
    }

    #[test]
    fn chunks_long_russian_text_and_validates_mymemory_and_google_gtx_responses() {
        let long_ru = "Привет, как дела? Я изучаю русский язык каждый день. ".repeat(15);
        assert!(long_ru.chars().count() > 500);
        let chunks = split_text_chunks(&long_ru, 420);
        assert!(chunks.len() >= 2);
        for c in &chunks {
            assert!(c.chars().count() <= 420);
            assert!(!c.is_empty());
        }

        // MyMemory HTTP-200 JSON error must be rejected, never returned as translation
        let err_403 = br#"{"responseData":{"translatedText":"QUERY LENGTH LIMIT EXCEEDED. MAX ALLOWED QUERY : 500 CHARS"},"responseStatus":"403","responseDetails":"QUERY LENGTH LIMIT EXCEEDED."}"#;
        assert!(parse_mymemory_response(err_403).is_err());

        let quota_err = br#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS"},"quotaFinished":true,"responseStatus":200}"#;
        assert!(parse_mymemory_response(quota_err).is_err());

        let ok_mm = r#"{"responseData":{"translatedText":"你好，世界！"},"quotaFinished":false,"responseStatus":200}"#.as_bytes();
        assert_eq!(parse_mymemory_response(ok_mm).unwrap(), "你好，世界！");

        // Google Translate Free (gtx) mapping & multi-segment parsing
        assert_eq!(google_translate_lang_pair(DetectedLang::Ru, "zh"), ("ru", "zh-CN"));
        assert_eq!(google_translate_lang_pair(DetectedLang::Zh, "ru"), ("zh-CN", "ru"));
        assert_eq!(google_translate_lang_pair(DetectedLang::Ru, "en"), ("ru", "en"));
        assert_eq!(google_translate_lang_pair(DetectedLang::Ru, "ru"), ("auto", "ru"));

        let gtx_body = br#"[[["\u4f60\u597d\uff0c","\u041f\u0440\u0438\u0432\u0435\u0442, ",null,null,1],["\u4e16\u754c\uff01","\u043c\u0438\u0440!",null,null,1]],null,"ru"]"#;
        assert_eq!(parse_google_gtx_response(gtx_body).unwrap(), "你好，世界！");
    }

    #[test]
    fn parses_curl_progress_lines_for_live_download_bar() {
        assert!(parse_curl_progress_line("% Total    % Received % Xferd").is_none());
        assert!(parse_curl_progress_line("curl: (28) Operation timed out").is_none());

        let line = " 37 57.3M   37 21.2M    0     0  1420k      0  0:00:41  0:00:15  0:00:26 1680k";
        let p = parse_curl_progress_line(line).expect("should parse curl progress");
        assert_eq!(p.percent, 37);
        assert_eq!(p.total, "57.3M");
        assert_eq!(p.received, "21.2M");
        assert_eq!(p.speed, "1680k");
        assert_eq!(p.eta, "0:00:26");

        let done = "100 57.3M  100 57.3M    0     0  2100k      0  0:00:28  0:00:28 --:--:-- 2400k";
        let p2 = parse_curl_progress_line(done).expect("should parse 100% line");
        assert_eq!(p2.percent, 100);
        assert_eq!(p2.eta, "");
    }
}
