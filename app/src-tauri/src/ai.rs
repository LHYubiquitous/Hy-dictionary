//! Phase 4 manual-only AI supplement module (D-03 / PRD §8).
//! Supports multiple OpenAI-compatible provider profiles, macOS Keychain
//! per-profile API keys, automatic `/models` fetching, and multi-task prompts.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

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
        Self {
            active_profile_id: "gemini".to_owned(),
            profiles: vec![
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
                AiProfile {
                    id: "antigravity".to_owned(),
                    name: "Antigravity".to_owned(),
                    base_url: "http://127.0.0.1:8045/v1".to_owned(),
                    model: String::new(),
                    timeout_seconds: default_timeout(),
                    max_tokens: default_max_tokens(),
                },
                AiProfile {
                    id: "ollama".to_owned(),
                    name: "Ollama".to_owned(),
                    base_url: "http://127.0.0.1:11434/v1".to_owned(),
                    model: String::new(),
                    timeout_seconds: default_timeout(),
                    max_tokens: default_max_tokens(),
                },
            ],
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
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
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
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_owned());
    }
    #[cfg(target_os = "macos")]
    {
        let acct = keychain_account(profile_id);
        let status = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                &acct,
                "-w",
                trimmed,
            ])
            .status()
            .map_err(|e| format!("Keychain error: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Failed to save API key to macOS Keychain".to_owned())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (profile_id, trimmed);
        Err("Keychain storage is currently implemented for macOS only".to_owned())
    }
}

pub fn clear_api_key(profile_id: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let acct = keychain_account(profile_id);
        let _ = Command::new("security")
            .args([
                "delete-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                &acct,
            ])
            .status();
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = profile_id;
        Ok(())
    }
}

pub fn read_api_key(profile_id: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let acct = keychain_account(profile_id);
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                &acct,
                "-w",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let key = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        (!key.is_empty()).then_some(key)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = profile_id;
        None
    }
}

fn is_local_endpoint(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("http://127.0.0.1")
        || low.starts_with("http://localhost")
        || low.starts_with("http://[::1]")
        || low.starts_with("http://0.0.0.0")
        || low.starts_with("http://192.168.")
        || low.starts_with("http://10.")
        || low.starts_with("http://host.docker.internal")
}

/// Fetches available model IDs from `{base_url}/models` (OpenAI-compatible),
/// with automatic `--noproxy '*'` for local endpoints and Ollama `/api/tags` fallback.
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
    let timeout = profile.timeout_seconds.clamp(5, 30).to_string();

    let mut urls = vec![format!("{base}/models")];
    if local {
        if !base.ends_with("/v1") {
            urls.push(format!("{base}/v1/models"));
        }
        let root = base.strip_suffix("/v1").unwrap_or(base);
        urls.push(format!("{root}/api/tags"));
    }

    let mut last_err = String::new();
    let mut body: Option<Vec<u8>> = None;
    for url in &urls {
        let mut cmd = Command::new("curl");
        cmd.args(["-fsS", "--max-time", &timeout]);
        if local {
            cmd.args(["--noproxy", "*"]);
        }
        if let Some(k) = &key {
            cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
        }
        cmd.arg(url);
        match cmd.output() {
            Ok(out) if out.status.success() => {
                body = Some(out.stdout);
                break;
            }
            Ok(out) => {
                let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                last_err = if err_txt.is_empty() {
                    format!("{url} failed")
                } else {
                    format!("{url}: {err_txt}")
                };
            }
            Err(e) => last_err = format!("curl failed: {e}"),
        }
    }

    let Some(stdout) = body else {
        return Err(format!("Fetch failed ({last_err})"));
    };
    let json: serde_json::Value =
        serde_json::from_slice(&stdout).map_err(|e| format!("Invalid models JSON: {e}"))?;

    let mut models = Vec::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                models.push(id.strip_prefix("models/").unwrap_or(id).to_owned());
            }
        }
    } else if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
        for item in arr {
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

pub fn parse_multi_output(raw: &str, fallback_task: &str) -> Result<AiMultiOutput, String> {
    // Strip optional `<think>...</think>` blocks from reasoning models
    let no_think = if let (Some(s), Some(e)) = (raw.find("<think>"), raw.find("</think>")) {
        if e > s {
            format!("{}{}", &raw[..s], &raw[e + "</think>".len()..])
        } else {
            raw.to_owned()
        }
    } else {
        raw.to_owned()
    };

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

pub fn run_supplement(
    tasks: &[String],
    query: &str,
    context: Option<&str>,
    profile: &AiProfile,
) -> AiSupplementResponse {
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
            "No model selected. Open ⚙ Settings → AI Supplement → Fetch Models to pick one."
                .to_owned(),
        );
    }
    let key = read_api_key(&profile.id);
    if key.is_none() && !is_local_endpoint(base) {
        return fail(
            "not_configured",
            "No API key saved in macOS Keychain for this profile.".to_owned(),
        );
    }

    let task_specs: Vec<String> = active_tasks
        .iter()
        .map(|t| {
            let (id, title, desc) = task_meta(t);
            format!("- task=\"{id}\" (title=\"{title}\"): {desc}")
        })
        .collect();

    let system_prompt = format!(
        "You are a concise, authoritative bilingual (Chinese + English) dictionary assistant.\n\
         Complete ALL requested sections below:\n{}\n\
         Rules: be minimal, accurate, no greetings, do not fabricate dictionary sources.\n\
         Respond ONLY with valid JSON matching:\n\
         {{\"sections\": [{{\"task\": \"...\", \"title\": \"...\", \"summary\": \"concise bilingual summary\", \"items\": [\"bullet 1\", \"bullet 2\"], \"notes\": \"optional caveats\"}}]}}",
        task_specs.join("\n")
    );
    let user_prompt = match context.map(str::trim).filter(|c| !c.is_empty()) {
        Some(ctx) => format!("Target: {}\nSentence context: {}", query.trim(), ctx),
        None => format!("Target: {}", query.trim()),
    };

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "max_tokens": profile.max_tokens.max(2048).min(8192),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let url = if is_local_endpoint(base) && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };
    let timeout = profile.timeout_seconds.max(60).min(120).to_string();
    let payload_bytes = payload.to_string().into_bytes();

    // Retry transient 503 / 429 capacity spikes up to 2 times with short backoff.
    let mut last_body = String::new();
    let mut last_code: u16 = 0;
    for attempt in 0..3u8 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1500 * u64::from(attempt)));
        }
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "--max-time",
            &timeout,
            "-w",
            "\n%{http_code}",
            "-H",
            "Content-Type: application/json",
        ]);
        if is_local_endpoint(base) {
            cmd.args(["--noproxy", "*"]);
        }
        if let Some(k) = &key {
            cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
        }
        cmd.args(["--data-binary", "@-", &url])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return fail("network_error", format!("Failed to spawn curl: {e}")),
        };
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(&payload_bytes);
        }
        let out = match child.wait_with_output() {
            Ok(o) => o,
            Err(e) => return fail("network_error", format!("AI request I/O error: {e}")),
        };
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return fail(
                "network_error",
                if stderr.is_empty() {
                    format!("AI request failed ({url}).")
                } else {
                    format!("AI request failed: {stderr}")
                },
            );
        }

        let raw_stdout = String::from_utf8_lossy(&out.stdout);
        let (body_str, code_str) = raw_stdout
            .rsplit_once('\n')
            .unwrap_or((raw_stdout.as_ref(), "0"));
        last_code = code_str.trim().parse().unwrap_or(0);
        last_body = body_str.to_owned();

        if (200..300).contains(&last_code) || !matches!(last_code, 429 | 503) {
            break;
        }
    }

    let body_str = last_body.as_str();
    if !(200..300).contains(&last_code) {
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
            " (Provider server busy — retry shortly or switch to another model.)"
        } else {
            ""
        };
        return fail(
            "provider_error",
            format!("HTTP {last_code}: {api_msg}{hint}"),
        );
    }

    let content = serde_json::from_str::<serde_json::Value>(body_str)
        .ok()
        .and_then(|v| {
            v.get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()
                .map(str::to_owned)
        });

    let Some(content) = content else {
        return fail(
            "provider_error",
            "AI response did not contain choices[0].message.content.".to_owned(),
        );
    };

    match parse_multi_output(&content, &active_tasks[0]) {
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
}
