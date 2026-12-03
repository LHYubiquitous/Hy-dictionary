//! Phase 4 manual-only AI supplement module (D-03 / PRD §8).
//! - Never invoked automatically during lookup.
//! - API key stored in macOS Keychain (`security` CLI), never in plaintext JSON.
//! - OpenAI-compatible chat completions with strict JSON response validation.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

const KEYCHAIN_SERVICE: &str = "dev.hy.dictionary.ai";
const KEYCHAIN_ACCOUNT: &str = "openai_compatible_api_key";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettings {
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
}

fn default_base_url() -> String {
    "https://api.openai.com/v1".to_owned()
}
fn default_timeout() -> u64 {
    20
}
fn default_max_tokens() -> u32 {
    600
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            base_url: default_base_url(),
            model: String::new(),
            timeout_seconds: default_timeout(),
            max_tokens: default_max_tokens(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiSettingsView {
    pub base_url: String,
    pub model: String,
    pub timeout_seconds: u64,
    pub max_tokens: u32,
    pub has_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiStructuredOutput {
    pub summary: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiSupplementResponse {
    pub status: &'static str,
    pub provenance: &'static str,
    pub task: String,
    pub model: String,
    pub output: Option<AiStructuredOutput>,
    pub message: Option<String>,
    pub cached: bool,
}

pub fn load_settings(path: &Path) -> AiSettings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &AiSettings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn save_api_key(api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_owned());
    }
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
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
        let _ = trimmed;
        Err("Keychain storage is currently implemented for macOS only".to_owned())
    }
}

pub fn clear_api_key() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("security")
            .args([
                "delete-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
            ])
            .status();
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

pub fn read_api_key() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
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
        None
    }
}

pub fn task_instruction(task: &str) -> (&'static str, &'static str) {
    match task {
        "context" => (
            "context",
            "Explain the exact meaning of the target word/phrase in the given sentence context without deleting or contradicting standard dictionary senses.",
        ),
        "synonyms" => (
            "synonyms",
            "Suggest natural context-appropriate synonyms or replacements, noting register, collocation, and nuance differences.",
        ),
        "etymology" => (
            "etymology",
            "Explain word formation (roots/affixes) and historical etymology concisely. Do not speculate or invent etymologies.",
        ),
        "sentence" => (
            "sentence",
            "Provide an accurate, natural Chinese translation and break down key grammar/idiom points.",
        ),
        "slang" => (
            "slang",
            "Explain the modern slang, acronym, or emerging term concisely with register and usage notes.",
        ),
        _ => (
            "term",
            "Explain this technical term or missing dictionary entry concisely in Chinese and English.",
        ),
    }
}

/// Validates and parses JSON output from the model (strips optional ```json fences).
pub fn parse_structured_output(raw: &str) -> Result<AiStructuredOutput, String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_start())
        .and_then(|s| s.strip_suffix("```"))
        .map(|s| s.trim())
        .unwrap_or(trimmed);

    let parsed: AiStructuredOutput =
        serde_json::from_str(stripped).map_err(|e| format!("Invalid AI JSON output: {e}"))?;
    if parsed.summary.trim().is_empty() {
        return Err("AI JSON output has empty summary".to_owned());
    }
    Ok(parsed)
}

fn is_local_endpoint(url: &str) -> bool {
    url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]")
}

pub fn test_connection(settings: &AiSettings) -> Result<String, String> {
    let base = settings.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err("Base URL must start with http:// or https://".to_owned());
    }
    let key = read_api_key();
    if key.is_none() && !is_local_endpoint(base) {
        return Err("No API key saved in Keychain (required for remote endpoints).".to_owned());
    }
    let url = format!("{base}/models");
    let timeout = settings.timeout_seconds.clamp(3, 60).to_string();
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "--max-time", &timeout]);
    if let Some(k) = &key {
        cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
    }
    cmd.arg(&url);
    let out = cmd.output().map_err(|e| format!("curl failed: {e}"))?;
    if out.status.success() {
        Ok("Connection OK".to_owned())
    } else {
        Err("Connection failed (check Base URL, network, or API key).".to_owned())
    }
}

pub fn run_supplement(
    task: &str,
    query: &str,
    context: Option<&str>,
    settings: &AiSettings,
) -> AiSupplementResponse {
    let (task_id, instruction) = task_instruction(task);
    let model = settings.model.trim().to_owned();
    let fail = |status: &'static str, msg: String| AiSupplementResponse {
        status,
        provenance: "ai-supplement",
        task: task_id.to_owned(),
        model: model.clone(),
        output: None,
        message: Some(msg),
        cached: false,
    };

    if query.trim().is_empty() {
        return fail("invalid_input", "Query is empty.".to_owned());
    }
    let base = settings.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return fail("not_configured", "Invalid AI Base URL.".to_owned());
    }
    if model.is_empty() {
        return fail(
            "not_configured",
            "No AI model configured. Set Model ID in AI Settings.".to_owned(),
        );
    }
    let key = read_api_key();
    if key.is_none() && !is_local_endpoint(base) {
        return fail(
            "not_configured",
            "No API key stored in macOS Keychain. Save your key in AI Settings.".to_owned(),
        );
    }

    let system_prompt = format!(
        "You are a concise dictionary assistant. {instruction} \
         Rules: be minimal, accurate, no greetings, do not fabricate dictionary sources. \
         Respond ONLY with valid JSON matching: \
         {{\"summary\": \"short Chinese/English summary\", \"items\": [\"bullet 1\", \"bullet 2\"], \"notes\": \"optional nuance or caveats\"}}."
    );
    let user_prompt = match context.map(str::trim).filter(|c| !c.is_empty()) {
        Some(ctx) => format!("Target: {}\nSentence context: {}", query.trim(), ctx),
        None => format!("Target: {}", query.trim()),
    };

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "max_tokens": settings.max_tokens.clamp(64, 2048),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let url = format!("{base}/chat/completions");
    let timeout = settings.timeout_seconds.clamp(5, 60).to_string();
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsS",
        "--max-time",
        &timeout,
        "-H",
        "Content-Type: application/json",
    ]);
    if let Some(k) = &key {
        cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
    }
    cmd.args(["-d", &payload.to_string(), &url]);

    let out = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => {
            return fail(
                "network_error",
                "AI request failed (offline, timeout, or API error). Local dictionaries still work."
                    .to_owned(),
            );
        }
    };

    let content = serde_json::from_slice::<serde_json::Value>(&out.stdout)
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

    match parse_structured_output(&content) {
        Ok(output) => AiSupplementResponse {
            status: "ok",
            provenance: "ai-supplement",
            task: task_id.to_owned(),
            model,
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
    fn parses_clean_and_fenced_json_and_rejects_bad_output() {
        let ok = parse_structured_output(
            r#"```json
{"summary":"退出交易","items":["back out of = withdraw from"],"notes":"informal"}
```"#,
        )
        .unwrap();
        assert_eq!(ok.summary, "退出交易");
        assert_eq!(ok.items.len(), 1);
        assert!(parse_structured_output("not json at all").is_err());
        assert!(parse_structured_output(r#"{"summary":"   "}"#).is_err());
    }

    #[test]
    fn unconfigured_model_never_hits_network() {
        let res = run_supplement("term", "quasar", None, &AiSettings::default());
        assert_eq!(res.status, "not_configured");
        assert_eq!(res.provenance, "ai-supplement");
    }
}
