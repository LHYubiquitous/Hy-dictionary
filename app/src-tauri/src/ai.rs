//! Phase 4 manual-only AI supplement module (D-03 / PRD §8).
//! Supports multiple OpenAI-compatible provider profiles, cross-platform OS
//! credential storage for per-profile API keys, automatic `/models` fetching,
//! and multi-task prompts.

use serde::{Deserialize, Serialize};
use std::path::Path;

const KEYCHAIN_SERVICE: &str = "dev.hy.dictionary.ai";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiProfile {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

fn default_timeout() -> u64 {
    45
}
fn default_max_tokens() -> u32 {
    4096
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default)]
    pub active_profile_id: String,
    #[serde(default)]
    pub profiles: Vec<AiProfile>,
}

impl Default for AiConfig {
    fn default() -> Self {
        #[allow(unused_mut)]
        let mut profiles = vec![
            AiProfile {
                id: "gemini".to_owned(),
                name: "Gemini (Google AI)".to_owned(),
                base_url: "https://generativelanguage.googleapis.com/v1beta/openai".to_owned(),
                model: String::new(),
                timeout_seconds: default_timeout(),
                max_tokens: default_max_tokens(),
            },
            AiProfile {
                id: "openai".to_owned(),
                name: "OpenAI".to_owned(),
                base_url: "https://api.openai.com/v1".to_owned(),
                model: String::new(),
                timeout_seconds: default_timeout(),
                max_tokens: default_max_tokens(),
            },
            AiProfile {
                id: "deepseek".to_owned(),
                name: "DeepSeek".to_owned(),
                base_url: "https://api.deepseek.com/v1".to_owned(),
                model: String::new(),
                timeout_seconds: default_timeout(),
                max_tokens: default_max_tokens(),
            },
        ];
        #[cfg(desktop)]
        {
            profiles.push(AiProfile {
                id: "antigravity".to_owned(),
                name: "Antigravity".to_owned(),
                base_url: "http://127.0.0.1:8045/v1".to_owned(),
                model: String::new(),
                timeout_seconds: default_timeout(),
                max_tokens: default_max_tokens(),
            });
            profiles.push(AiProfile {
                id: "ollama".to_owned(),
                name: "Ollama".to_owned(),
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                model: String::new(),
                timeout_seconds: default_timeout(),
                max_tokens: default_max_tokens(),
            });
        }
        Self {
            active_profile_id: "gemini".to_owned(),
            profiles,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiProfileView {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub timeout_seconds: u64,
    pub max_tokens: u32,
    pub has_api_key: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiConfigView {
    pub active_profile_id: String,
    pub profiles: Vec<AiProfileView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSection {
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMultiOutput {
    pub sections: Vec<AiSection>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiSupplementResponse {
    pub status: &'static str,
    pub provenance: &'static str,
    pub profile_name: String,
    pub model: String,
    pub tasks: Vec<String>,
    pub output: Option<AiMultiOutput>,
    pub message: Option<String>,
    pub cached: bool,
}

pub fn load_config(path: &Path) -> AiConfig {
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AiConfig>(&text) {
            if !cfg.profiles.is_empty() {
                return cfg;
            }
        }
    }
    AiConfig::default()
}

pub fn save_config(path: &Path, cfg: &AiConfig) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    crate::platform::atomic_write(path, text.as_bytes())
}

pub fn config_view(cfg: &AiConfig) -> AiConfigView {
    AiConfigView {
        active_profile_id: cfg.active_profile_id.clone(),
        profiles: cfg
            .profiles
            .iter()
            .map(|p| AiProfileView {
                id: p.id.clone(),
                name: p.name.clone(),
                base_url: p.base_url.clone(),
                model: p.model.clone(),
                timeout_seconds: p.timeout_seconds,
                max_tokens: p.max_tokens,
                has_api_key: read_api_key(&p.id).is_some(),
            })
            .collect(),
    }
}

fn keychain_account(profile_id: &str) -> String {
    format!("profile_{profile_id}")
}

pub fn save_api_key(profile_id: &str, api_key: &str) -> Result<(), String> {
    let acct = keychain_account(profile_id);
    crate::secrets::save_secret(KEYCHAIN_SERVICE, &acct, api_key)
}

pub fn clear_api_key(profile_id: &str) -> Result<(), String> {
    let acct = keychain_account(profile_id);
    crate::secrets::clear_secret(KEYCHAIN_SERVICE, &acct)
}

pub fn read_api_key(profile_id: &str) -> Option<String> {
    let acct = keychain_account(profile_id);
    crate::secrets::read_secret(KEYCHAIN_SERVICE, &acct)
}

pub(crate) fn is_local_endpoint(url: &str) -> bool {
    crate::http::is_local_or_lan_endpoint(url)
}

fn is_gemini_openai_base(base: &str) -> bool {
    reqwest::Url::parse(base).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("generativelanguage.googleapis.com")
            && url.path().trim_end_matches('/') == "/v1beta/openai"
    })
}

fn model_ids(json: &serde_json::Value, gemini: bool) -> Vec<String> {
    let mut models = Vec::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                models.push(id.strip_prefix("models/").unwrap_or(id).to_owned());
            }
        }
    } else if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if gemini
                && !item
                    .get("supportedGenerationMethods")
                    .and_then(|v| v.as_array())
                    .is_some_and(|methods| methods.iter().any(|v| v.as_str() == Some("generateContent")))
            {
                continue;
            }
            if let Some(id) = item
                .get("name")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())
            {
                models.push(id.strip_prefix("models/").unwrap_or(id).to_owned());
            }
        }
    }
    models.sort();
    models.dedup();
    models
}

/// Fetches available model IDs from `{base_url}/models` (OpenAI-compatible),
/// bypassing proxies for local/LAN endpoints and falling back to Ollama `/api/tags`.
/// Gemini's OpenAI-compatible path does not expose `/models`; use its native
/// `/v1beta/models` catalog instead.
pub fn fetch_models(profile: &AiProfile) -> Result<Vec<String>, String> {
    let base = profile.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err("Base URL must start with http:// or https://".to_owned());
    }
    let local = is_local_endpoint(base);
    let key = read_api_key(&profile.id);
    if key.is_none() && !local {
        return Err("Save an API key for this profile first.".to_owned());
    }
    let timeout_secs = profile.timeout_seconds.clamp(5, 30);

    let gemini = is_gemini_openai_base(base);
    let mut urls = if gemini {
        vec!["https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000".to_owned()]
    } else {
        vec![format!("{base}/models")]
    };
    if local {
        if !base.ends_with("/v1") {
            urls.push(format!("{base}/v1/models"));
        }
        let root = base.strip_suffix("/v1").unwrap_or(base);
        urls.push(format!("{root}/api/tags"));
    }

    let auth_val = key.as_ref().map(|k| format!("Bearer {k}"));

    let mut last_err = String::new();
    let mut body: Option<Vec<u8>> = None;
    for url in &urls {
        let mut hdrs: Vec<(&str, &str)> = Vec::new();
        if gemini {
            if let Some(v) = key.as_deref() {
                hdrs.push(("x-goog-api-key", v));
            }
        } else if let Some(v) = auth_val.as_deref() {
            hdrs.push(("Authorization", v));
        }
        match crate::http::get_bytes(url, &hdrs, timeout_secs, local) {
            Ok(resp) if resp.is_success() => {
                body = Some(resp.body);
                break;
            }
            Ok(resp) => {
                let err_txt = String::from_utf8_lossy(&resp.body);
                let snippet: String = err_txt.trim().chars().take(180).collect();
                last_err = if snippet.is_empty() {
                    format!("{url}: HTTP {}", resp.status)
                } else {
                    format!("{url}: HTTP {} ({snippet})", resp.status)
                };
            }
            Err(e) => last_err = format!("{url}: {e}"),
        }
    }

    let Some(stdout) = body else {
        return Err(format!("Fetch failed ({last_err})"));
    };
    let json: serde_json::Value =
        serde_json::from_slice(&stdout).map_err(|e| format!("Invalid models JSON: {e}"))?;

    let models = model_ids(&json, gemini);
    if models.is_empty() {
        return Err("Endpoint responded, but returned 0 models.".to_owned());
    }
    Ok(models)
}

pub fn task_meta(task: &str) -> (&'static str, &'static str, &'static str) {
    match task {
        "context" => (
            "context",
            "Context 语境义项",
            "Explain the exact meaning of the target word/phrase in the given sentence context without contradicting standard dictionary senses.",
        ),
        "synonyms" => (
            "synonyms",
            "Synonyms 同义替换",
            "Suggest 3-5 natural context-appropriate synonyms or replacements with register, collocation, and nuance differences in Chinese/English.",
        ),
        "etymology" => (
            "etymology",
            "Etymology 词源构词",
            "Explain word formation (roots/affixes) and historical etymology concisely in Chinese/English. Never fabricate etymologies.",
        ),
        "sentence" => (
            "sentence",
            "Sentence 句子拆解",
            "Provide a natural Chinese translation and break down key grammar, idioms, and phrasing.",
        ),
        "slang" => (
            "slang",
            "Slang 俚语缩写",
            "Explain modern slang, acronym, or emerging usage concisely with register and tone.",
        ),
        _ => (
            "term",
            "Term 术语补全",
            "Explain this technical term or missing dictionary entry concisely in Chinese and English.",
        ),
    }
}

fn strip_think_blocks(raw: &str) -> String {
    if let (Some(s), Some(e)) = (raw.find("<think>"), raw.find("</think>")) {
        if e > s {
            return format!("{}{}", &raw[..s], &raw[e + "</think>".len()..]);
        }
    }
    raw.to_owned()
}

pub fn parse_multi_output(raw: &str, fallback_task: &str) -> Result<AiMultiOutput, String> {
    let no_think = strip_think_blocks(raw);

    let trimmed = no_think.trim();
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_start())
        .and_then(|s| s.strip_suffix("```"))
        .map(|s| s.trim())
        .unwrap_or(trimmed);

    // Extract outermost `{ ... }` if surrounded by extra prose
    let candidate = match (unfenced.find('{'), unfenced.rfind('}')) {
        (Some(start), Some(end)) if end > start => &unfenced[start..=end],
        _ => unfenced,
    };

    if let Ok(multi) = serde_json::from_str::<AiMultiOutput>(candidate) {
        if !multi.sections.is_empty() {
            return Ok(multi);
        }
    }
    if let Ok(single) = serde_json::from_str::<AiSection>(candidate) {
        if !single.summary.trim().is_empty() {
            let (_, default_title, _) = task_meta(fallback_task);
            return Ok(AiMultiOutput {
                sections: vec![AiSection {
                    task: if single.task.is_empty() {
                        fallback_task.to_owned()
                    } else {
                        single.task
                    },
                    title: if single.title.is_empty() {
                        default_title.to_owned()
                    } else {
                        single.title
                    },
                    summary: single.summary,
                    items: single.items,
                    notes: single.notes,
                }],
            });
        }
    }

    // If non-empty plain text / truncated JSON was returned, show it cleanly
    // instead of discarding the response.
    if !trimmed.is_empty() {
        let (_, default_title, _) = task_meta(fallback_task);
        let lines: Vec<String> = trimmed
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !matches!(*l, "{" | "}" | "[" | "]" | "```" | "```json"))
            .map(str::to_owned)
            .collect();
        if !lines.is_empty() {
            return Ok(AiMultiOutput {
                sections: vec![AiSection {
                    task: fallback_task.to_owned(),
                    title: default_title.to_owned(),
                    summary: lines[0].clone(),
                    items: lines.into_iter().skip(1).collect(),
                    notes: "Unstructured AI output fallback".to_owned(),
                }],
            });
        }
    }

    Err("Empty AI response".to_owned())
}

pub fn parse_markdown_sections(raw: &str, fallback_task: &str) -> Result<AiMultiOutput, String> {
    let cleaned = strip_think_blocks(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err("Empty AI response".to_owned());
    }
    // If model returned JSON anyway, reuse JSON parser.
    if trimmed.starts_with('{') || trimmed.starts_with("```json") {
        if let Ok(parsed) = parse_multi_output(trimmed, fallback_task) {
            return Ok(parsed);
        }
    }

    let (_, default_title, _) = task_meta(fallback_task);
    let mut sections: Vec<AiSection> = Vec::new();
    let mut cur_title = String::new();
    let mut cur_summary = String::new();
    let mut cur_items: Vec<String> = Vec::new();

    let flush = |sections: &mut Vec<AiSection>,
                 title: &mut String,
                 summary: &mut String,
                 items: &mut Vec<String>| {
        if !summary.is_empty() || !items.is_empty() {
            sections.push(AiSection {
                task: fallback_task.to_owned(),
                title: if title.is_empty() {
                    default_title.to_owned()
                } else {
                    title.clone()
                },
                summary: std::mem::take(summary),
                items: std::mem::take(items),
                notes: String::new(),
            });
        }
        title.clear();
    };

    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() || l == "---" {
            continue;
        }
        if let Some(heading) = l
            .strip_prefix("### ")
            .or_else(|| l.strip_prefix("## "))
            .or_else(|| l.strip_prefix("# "))
        {
            flush(&mut sections, &mut cur_title, &mut cur_summary, &mut cur_items);
            cur_title = heading.trim().trim_matches('*').to_owned();
            continue;
        }
        if let Some(bullet) = l
            .strip_prefix("- ")
            .or_else(|| l.strip_prefix("* "))
            .or_else(|| l.strip_prefix("• "))
        {
            let clean = bullet.trim().replace("**", "");
            if !clean.is_empty() {
                cur_items.push(clean);
            }
            continue;
        }
        let clean = l.replace("**", "");
        if cur_summary.is_empty() {
            cur_summary = clean;
        } else {
            cur_items.push(clean);
        }
    }
    flush(&mut sections, &mut cur_title, &mut cur_summary, &mut cur_items);

    if sections.is_empty() {
        return Err("Empty AI response".to_owned());
    }
    Ok(AiMultiOutput { sections })
}

pub fn build_supplement_system_prompt(query: &str, active_tasks: &[String]) -> String {
    let task_specs: Vec<String> = active_tasks
        .iter()
        .map(|t| {
            let (_, title, desc) = task_meta(t);
            format!("- ## {title}: {desc}")
        })
        .collect();
    let has_cyrillic = query
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let is_german = !has_cyrillic
        && crate::translate::detect_language(query) == crate::translate::DetectedLang::De;
    let lang_guidance = if has_cyrillic {
        "Concise multilingual (Russian + Simplified Chinese) dictionary assistant. No greetings or filler.\n\
         For Russian words/phrases, include stress mark (́), part of speech, noun gender or verb aspect (сов./несов.), \
         key declension/conjugation forms (if helpful), and accurate Simplified Chinese explanations.\n"
    } else if is_german {
        "Concise multilingual (German + Simplified Chinese) dictionary assistant. No greetings or filler.\n\
         For German words/phrases, include noun article/gender (der/die/das) & plural, or verb separable prefix / Partizip II / Präteritum (if helpful), \
         and accurate Simplified Chinese explanations.\n"
    } else {
        "Concise bilingual (Chinese + English) dictionary assistant. No greetings or filler.\n"
    };
    format!(
        "{lang_guidance}Output ONLY clean Markdown sections using `## Title`, a 1-line summary, and 2-4 short `- ` bullets:\n{}",
        task_specs.join("\n")
    )
}

pub fn run_supplement(
    tasks: &[String],
    query: &str,
    context: Option<&str>,
    profile: &AiProfile,
) -> AiSupplementResponse {
    run_supplement_stream(tasks, query, context, profile, |_| {})
}

pub fn run_supplement_stream<F>(
    tasks: &[String],
    query: &str,
    context: Option<&str>,
    profile: &AiProfile,
    mut on_delta: F,
) -> AiSupplementResponse
where
    F: FnMut(&str),
{
    let active_tasks: Vec<String> = if tasks.is_empty() {
        vec!["term".to_owned()]
    } else {
        tasks.to_vec()
    };
    let model = profile.model.trim().to_owned();
    let fail = |status: &'static str, msg: String| AiSupplementResponse {
        status,
        provenance: "ai-supplement",
        profile_name: profile.name.clone(),
        model: model.clone(),
        tasks: active_tasks.clone(),
        output: None,
        message: Some(msg),
        cached: false,
    };

    if query.trim().is_empty() {
        return fail("invalid_input", "Query is empty.".to_owned());
    }
    let base = profile.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return fail("not_configured", "Invalid AI Base URL.".to_owned());
    }
    if model.is_empty() {
        return fail(
            "not_configured",
            "No model selected. Open ⚙ Settings → AI Providers → Fetch to pick one.".to_owned(),
        );
    }
    let key = read_api_key(&profile.id);
    if key.is_none() && !is_local_endpoint(base) {
        return fail(
            "not_configured",
            format!(
                "No API key saved in {} for this profile.",
                crate::secrets::storage_label()
            ),
        );
    }

    // Concise streaming Markdown prompt (much lower TTFT and fewer wasted tokens than strict JSON).
    let system_prompt = build_supplement_system_prompt(query, &active_tasks);
    let user_prompt = match context.map(str::trim).filter(|c| !c.is_empty()) {
        Some(ctx) => format!("Target: {}\nContext: {}", query.trim(), ctx),
        None => format!("Target: {}", query.trim()),
    };

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "max_tokens": profile.max_tokens.max(1024).min(4096),
        "stream": true,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let local = is_local_endpoint(base);
    let url = if local && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };
    let timeout_secs = profile.timeout_seconds.max(60).min(120);
    let payload_bytes = payload.to_string().into_bytes();
    let auth_val = key.as_ref().map(|k| format!("Bearer {k}"));

    // Retry transient 503 / 429 capacity spikes up to 2 times (when nothing streamed yet).
    let mut last_non_sse = String::new();
    let mut last_code: u16 = 0;
    let mut streamed_text = String::new();

    for attempt in 0..3u8 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1200 * u64::from(attempt)));
        }
        streamed_text.clear();
        last_non_sse.clear();
        last_code = 0;

        let mut hdrs: Vec<(&str, &str)> = Vec::new();
        if let Some(v) = auth_val.as_deref() {
            hdrs.push(("Authorization", v));
        }

        let mut in_think = false;
        let stream_res = crate::http::post_sse_lines(
            &url,
            &hdrs,
            &payload_bytes,
            timeout_secs,
            local,
            |line| {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with(':') {
                    return;
                }
                if let Some(data) = trimmed.strip_prefix("data:") {
                    let data = data.trim();
                    if data == "[DONE]" {
                        return;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta) = v
                            .get("choices")
                            .and_then(|c| c.get(0))
                            .and_then(|c0| c0.get("delta").or_else(|| c0.get("message")))
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_str())
                        {
                            streamed_text.push_str(delta);
                            if delta.contains("<think>") {
                                in_think = true;
                            }
                            if !in_think && !delta.is_empty() {
                                on_delta(delta);
                            }
                            if delta.contains("</think>") {
                                in_think = false;
                                if let Some((_, after)) = delta.split_once("</think>") {
                                    if !after.is_empty() {
                                        on_delta(after);
                                    }
                                }
                            }
                        }
                    }
                } else {
                    last_non_sse.push_str(trimmed);
                    last_non_sse.push('\n');
                }
            },
        );

        match stream_res {
            Ok(code) => last_code = code,
            Err(e) if streamed_text.is_empty() => {
                return fail("network_error", format!("AI request failed: {e}"));
            }
            Err(_) => {}
        }

        if (200..300).contains(&last_code)
            || !streamed_text.is_empty()
            || !matches!(last_code, 429 | 503)
        {
            break;
        }
    }

    if !(200..300).contains(&last_code) && streamed_text.is_empty() {
        let body_str = last_non_sse.trim();
        let api_msg = serde_json::from_str::<serde_json::Value>(body_str)
            .ok()
            .and_then(|v| {
                let err_obj = v
                    .get("error")
                    .or_else(|| v.get(0).and_then(|item| item.get("error")))?;
                err_obj
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(str::to_owned)
                    .or_else(|| Some(err_obj.to_string()))
            })
            .unwrap_or_else(|| body_str.chars().take(240).collect());
        let hint = if last_code == 503 {
            " (Provider server busy — retry shortly or switch to a faster model.)"
        } else {
            ""
        };
        return fail(
            "provider_error",
            format!("HTTP {last_code}: {api_msg}{hint}"),
        );
    }

    // Fallback if server ignored `stream: true` and returned a normal completion JSON
    let final_text = if !streamed_text.trim().is_empty() {
        streamed_text
    } else if let Some(non_stream) = serde_json::from_str::<serde_json::Value>(last_non_sse.trim())
        .ok()
        .and_then(|v| {
            v.get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()
                .map(str::to_owned)
        })
    {
        non_stream
    } else {
        return fail("provider_error", "Empty AI response.".to_owned());
    };

    match parse_markdown_sections(&final_text, &active_tasks[0]) {
        Ok(output) => AiSupplementResponse {
            status: "ok",
            provenance: "ai-supplement",
            profile_name: profile.name.clone(),
            model,
            tasks: active_tasks,
            output: Some(output),
            message: None,
            cached: false,
        },
        Err(e) => fail("invalid_format", format!("{e} (retry safe)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_catalog_uses_native_path_and_excludes_non_generation_models() {
        assert!(is_gemini_openai_base(
            "https://generativelanguage.googleapis.com/v1beta/openai/"
        ));
        assert!(!is_gemini_openai_base("https://example.com/v1beta/openai"));
        let body = serde_json::json!({
            "models": [
                {"name":"models/gemini-2.5-flash", "supportedGenerationMethods":["generateContent", "countTokens"]},
                {"name":"models/text-embedding-004", "supportedGenerationMethods":["embedContent"]},
                {"name":"models/gemini-2.5-flash", "supportedGenerationMethods":["generateContent"]}
            ]
        });
        assert_eq!(model_ids(&body, true), vec!["gemini-2.5-flash"]);
        assert_eq!(
            model_ids(&serde_json::json!({"data":[{"id":"gpt-4o"}]}), false),
            vec!["gpt-4o"]
        );
    }

    #[test]
    fn parses_multi_and_single_fenced_json() {
        let multi = parse_multi_output(
            r#"```json
{"sections":[{"task":"context","title":"Context 语境义项","summary":"退出交易","items":["withdraw from"],"notes":""}]}
```"#,
            "context",
        )
        .unwrap();
        assert_eq!(multi.sections.len(), 1);
        assert_eq!(multi.sections[0].summary, "退出交易");

        let single =
            parse_multi_output(r#"{"summary":"ok","items":["a"],"notes":""}"#, "term").unwrap();
        assert_eq!(single.sections[0].task, "term");
        let fallback = parse_multi_output("plain answer line", "term").unwrap();
        assert_eq!(fallback.sections[0].summary, "plain answer line");
        assert!(parse_multi_output("   ", "term").is_err());
    }

    #[test]
    fn unconfigured_profile_never_hits_network() {
        let cfg = AiConfig::default();
        let res = run_supplement(&["term".into(), "etymology".into()], "quasar", None, &cfg.profiles[0]);
        assert_eq!(res.status, "not_configured");
        assert_eq!(res.tasks.len(), 2);
    }

    #[test]
    fn enriches_prompt_with_russian_morphology_for_cyrillic_queries() {
        let ru_prompt = build_supplement_system_prompt("книгу", &["term".into()]);
        assert!(ru_prompt.contains("Russian + Simplified Chinese"));
        assert!(ru_prompt.contains("сов./несов."));
        let en_prompt = build_supplement_system_prompt("quasar", &["term".into()]);
        assert!(en_prompt.contains("Chinese + English"));
        let de_prompt = build_supplement_system_prompt("Straße", &["term".into()]);
        assert!(de_prompt.contains("German + Simplified Chinese"));
        assert!(de_prompt.contains("der/die/das"));
    }
}
