use serde::{Deserialize, Serialize};
use std::process::Command;

const MAX_TEXT_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TranslationSettings {
    #[serde(default)]
    pub online_enabled: bool,
    #[serde(default)]
    pub online_endpoint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslationResult {
    pub source: String,
    pub translation: String,
    pub status: &'static str,
    pub provider: &'static str,
    pub provenance: &'static str,
    pub network: &'static str,
    pub message: Option<String>,
}

pub fn translate_sentence(text: &str, settings: &TranslationSettings) -> TranslationResult {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TEXT_BYTES {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            status: "invalid_input",
            provider: "none",
            provenance: "translation",
            network: "offline",
            message: Some("Sentence is empty or exceeds 4 KB limit.".to_owned()),
        };
    }

    // 1. Check optional local offline Argos model if configured via env vars.
    if let (Some(py), Some(root)) = (
        std::env::var_os("HY_ARGOS_PYTHON"),
        std::env::var_os("HY_ARGOS_MODEL_ROOT"),
    ) {
        if let Ok(out) = run_local_argos(&py, &root, trimmed) {
            return out;
        }
    }

    // 2. Online translation requires explicit user opt-in and endpoint (D-003).
    if !settings.online_enabled {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            status: "offline_unavailable",
            provider: "none",
            provenance: "translation",
            network: "offline",
            message: Some(
                "Offline model not installed; online translation is disabled (opt-in in Settings)."
                    .to_owned(),
            ),
        };
    }

    let endpoint = settings.online_endpoint.trim();
    if endpoint.is_empty()
        || (!endpoint.starts_with("https://") && !endpoint.starts_with("http://"))
    {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            status: "endpoint_not_configured",
            provider: "online-libretranslate",
            provenance: "translation",
            network: "offline",
            message: Some("Online translation enabled, but no valid http(s) endpoint URL is set.".to_owned()),
        };
    }

    call_online_endpoint(endpoint, trimmed)
}

fn run_local_argos(
    py: &std::ffi::OsStr,
    root: &std::ffi::OsStr,
    text: &str,
) -> Result<TranslationResult, ()> {
    let probe = std::path::Path::new("probes/translation_provider.py");
    if !probe.is_file() {
        return Err(());
    }
    let mut child = Command::new(py)
        .arg(probe)
        .arg("--enable")
        .arg("--model-root")
        .arg(root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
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
    if parsed.get("status").and_then(|v| v.as_str()) == Some("translated") {
        if let Some(tr) = parsed.get("translation").and_then(|v| v.as_str()) {
            return Ok(TranslationResult {
                source: text.to_owned(),
                translation: tr.to_owned(),
                status: "translated",
                provider: "argos-local",
                provenance: "translation",
                network: "offline",
                message: None,
            });
        }
    }
    Err(())
}

fn call_online_endpoint(endpoint: &str, text: &str) -> TranslationResult {
    let payload = serde_json::json!({
        "q": text,
        "source": "en",
        "target": "zh",
        "format": "text"
    });
    let output = Command::new("curl")
        .args([
            "-fsS",
            "--max-time",
            "6",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload.to_string(),
            endpoint,
        ])
        .output();

    match output {
        Ok(res) if res.status.success() => {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&res.stdout) {
                if let Some(tr) = json
                    .get("translatedText")
                    .or_else(|| json.get("translation"))
                    .and_then(|v| v.as_str())
                {
                    if !tr.trim().is_empty() {
                        return TranslationResult {
                            source: text.to_owned(),
                            translation: tr.to_owned(),
                            status: "translated",
                            provider: "online-endpoint",
                            provenance: "translation",
                            network: "online",
                            message: None,
                        };
                    }
                }
            }
            TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                status: "provider_error",
                provider: "online-endpoint",
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response format from translation endpoint.".to_owned()),
            }
        }
        _ => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            status: "network_error",
            provider: "online-endpoint",
            provenance: "translation",
            network: "offline",
            message: Some(
                "Translation request failed (offline or endpoint unreachable). Local dictionaries still work."
                    .to_owned(),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_and_never_calls_network() {
        let res = translate_sentence(
            "She decided to back out of the deal.",
            &TranslationSettings::default(),
        );
        assert_eq!(res.status, "offline_unavailable");
        assert_eq!(res.network, "offline");
        assert_eq!(res.provenance, "translation");
    }

    #[test]
    fn rejects_empty_endpoint_when_enabled() {
        let res = translate_sentence(
            "Hello world.",
            &TranslationSettings {
                online_enabled: true,
                online_endpoint: String::new(),
            },
        );
        assert_eq!(res.status, "endpoint_not_configured");
    }
}
