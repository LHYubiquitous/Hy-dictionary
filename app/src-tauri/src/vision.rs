//! Phase A Photo / Screenshot VLM translation module (`PD-01`).
//! Strictly manual-only (D-03): never invoked automatically on paste or image pick.
//! Reuses user-configured OpenAI-compatible AI profiles (Gemini, OpenAI, Ollama VLMs, etc.)
//! with strict data-URL validation, size ceilings, transient retry, and `<think>` stripping.

use crate::ai::{is_local_endpoint, read_api_key, AiProfile};
use serde::{Deserialize, Serialize};

/// 6 MiB encoded base64 data URL ceiling (~4.5 MiB decoded image).
pub const MAX_IMAGE_DATA_URL_BYTES: usize = 6 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoSegment {
    #[serde(default)]
    pub prefix: String,
    pub source: String,
    pub translation: String,
    #[serde(default = "default_true")]
    pub line_break: bool,
    /// `"heading"` | `"list"` | `"paragraph"` | `"caption"` | `"code"`
    #[serde(default = "default_kind")]
    pub kind: String,
}

fn default_true() -> bool {
    true
}

fn default_kind() -> String {
    "paragraph".to_owned()
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoTranslateResponse {
    pub status: &'static str,
    pub provenance: &'static str,
    pub profile_name: String,
    pub model: String,
    pub detected_lang: String,
    pub segments: Vec<PhotoSegment>,
    pub source_text: String,
    pub translation_text: String,
    pub message: Option<String>,
    pub cached: bool,
}

#[derive(Debug, Deserialize)]
struct VlmPayload {
    #[serde(default)]
    detected_lang: String,
    #[serde(default)]
    segments: Vec<PhotoSegment>,
}

pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn cache_key(profile: &AiProfile, target_lang: &str, image_data_url: &str) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        profile.id,
        profile.model.trim(),
        target_lang.trim().to_ascii_lowercase(),
        image_data_url.len(),
        fnv1a_64_hex(image_data_url.as_bytes())
    )
}

/// Validates that `data_url` is a bounded raster image data URL (JPEG, PNG, or WebP).
/// Rejects SVG, HTML, arbitrary URLs, and oversized payloads.
pub fn validate_image_data_url(data_url: &str) -> Result<(), String> {
    let trimmed = data_url.trim();
    if trimmed.is_empty() {
        return Err("No image provided.".to_owned());
    }
    if trimmed.len() > MAX_IMAGE_DATA_URL_BYTES {
        return Err(format!(
            "Image payload exceeds limit ({:.1} MiB max).",
            MAX_IMAGE_DATA_URL_BYTES as f64 / (1024.0 * 1024.0)
        ));
    }
    let allowed = [
        "data:image/jpeg;base64,",
        "data:image/png;base64,",
        "data:image/webp;base64,",
    ];
    let Some(rest) = allowed.iter().find_map(|p| trimmed.strip_prefix(p)) else {
        return Err(
            "Unsupported image format. Only JPEG, PNG, and WebP data URLs are allowed.".to_owned(),
        );
    };
    let b64_len = rest.bytes().filter(|b| !b.is_ascii_whitespace()).count();
    if b64_len < 16 {
        return Err("Image data is empty or truncated.".to_owned());
    }
    if !rest
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\n' | b'\r'))
    {
        return Err("Image data contains invalid base64 characters.".to_owned());
    }
    Ok(())
}

fn strip_think_blocks(raw: &str) -> String {
    let mut out = raw.to_owned();
    while let (Some(s), Some(e)) = (out.find("<think>"), out.find("</think>")) {
        if e > s {
            out = format!("{}{}", &out[..s], &out[e + "</think>".len()..]);
        } else {
            break;
        }
    }
    out
}

/// Parses structured JSON segments from VLM output, with clean fallback for bare arrays
/// or plain-text responses from smaller vision models.
pub fn parse_photo_output(raw: &str) -> Result<(String, Vec<PhotoSegment>), String> {
    let cleaned = strip_think_blocks(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err("Empty Vision AI response.".to_owned());
    }

    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim_start)
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    // 1. Try JSON object `{ detected_lang, segments: [...] }`
    if let (Some(start), Some(end)) = (unfenced.find('{'), unfenced.rfind('}')) {
        if end > start {
            if let Ok(parsed) = serde_json::from_str::<VlmPayload>(&unfenced[start..=end]) {
                let segs: Vec<PhotoSegment> = parsed
                    .segments
                    .into_iter()
                    .filter(|s| !s.source.trim().is_empty() || !s.translation.trim().is_empty())
                    .collect();
                if !segs.is_empty() {
                    let lang = if parsed.detected_lang.trim().is_empty() {
                        "auto".to_owned()
                    } else {
                        parsed.detected_lang.trim().to_owned()
                    };
                    return Ok((lang, segs));
                }
            }
        }
    }

    // 2. Try bare JSON array `[{ source, translation, ... }]`
    if let (Some(start), Some(end)) = (unfenced.find('['), unfenced.rfind(']')) {
        if end > start {
            if let Ok(segs) = serde_json::from_str::<Vec<PhotoSegment>>(&unfenced[start..=end]) {
                let segs: Vec<PhotoSegment> = segs
                    .into_iter()
                    .filter(|s| !s.source.trim().is_empty() || !s.translation.trim().is_empty())
                    .collect();
                if !segs.is_empty() {
                    return Ok(("auto".to_owned(), segs));
                }
            }
        }
    }

    // 3. Plain-text graceful fallback (preserve text instead of discarding)
    let lines: Vec<&str> = unfenced
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !matches!(*l, "{" | "}" | "[" | "]" | "```" | "```json"))
        .collect();
    if lines.is_empty() {
        return Err("Vision AI returned no readable text.".to_owned());
    }
    let segs = lines
        .into_iter()
        .map(|l| PhotoSegment {
            prefix: String::new(),
            source: l.to_owned(),
            translation: String::new(),
            line_break: true,
            kind: "paragraph".to_owned(),
        })
        .collect();
    Ok(("auto".to_owned(), segs))
}

fn post_json_with_retry(
    url: &str,
    api_key: Option<&str>,
    local: bool,
    timeout_secs: u64,
    payload_bytes: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    let timeout = timeout_secs.clamp(30, 120).to_string();
    let mut last_code: u16 = 0;
    let mut last_body: Vec<u8> = Vec::new();

    for attempt in 0..3u8 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1200 * u64::from(attempt)));
        }
        let mut cmd = crate::platform::curl_command();
        cmd.args([
            "-sS",
            "--max-time",
            &timeout,
            "-w",
            "\n__HY_HTTP_CODE__%{http_code}",
            "-H",
            "Content-Type: application/json",
        ]);
        if local {
            cmd.args(["--noproxy", "*"]);
        }
        if let Some(k) = api_key {
            cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
        }
        cmd.args(["--data-binary", "@-", url])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn curl: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(payload_bytes);
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("Vision request I/O error: {e}"))?;
        if !out.status.success() && out.stdout.is_empty() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Vision request failed ({url}).")
            } else {
                format!("Vision request failed: {stderr}")
            });
        }

        let marker = b"\n__HY_HTTP_CODE__";
        if let Some(pos) = out.stdout.windows(marker.len()).rposition(|w| w == marker) {
            let code_bytes = &out.stdout[pos + marker.len()..];
            last_code = String::from_utf8_lossy(code_bytes)
                .trim()
                .parse()
                .unwrap_or(0);
            last_body = out.stdout[..pos].to_vec();
        } else {
            last_code = 0;
            last_body = out.stdout;
        }

        if (200..300).contains(&last_code) || !matches!(last_code, 429 | 503) {
            break;
        }
    }

    Ok((last_code, last_body))
}

fn extract_api_error(body: &[u8]) -> String {
    let body_str = String::from_utf8_lossy(body);
    let trimmed = body_str.trim();
    serde_json::from_str::<serde_json::Value>(trimmed)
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
        .unwrap_or_else(|| trimmed.chars().take(260).collect())
}

pub fn run_photo_translate(
    image_data_url: &str,
    target_lang: &str,
    profile: &AiProfile,
) -> PhotoTranslateResponse {
    let model = profile.model.trim().to_owned();
    let fail = |status: &'static str, msg: String| PhotoTranslateResponse {
        status,
        provenance: "ai-vision",
        profile_name: profile.name.clone(),
        model: model.clone(),
        detected_lang: String::new(),
        segments: Vec::new(),
        source_text: String::new(),
        translation_text: String::new(),
        message: Some(msg),
        cached: false,
    };

    if let Err(e) = validate_image_data_url(image_data_url) {
        return fail("invalid_input", e);
    }

    let base = profile.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return fail("not_configured", "Invalid AI Base URL.".to_owned());
    }
    if model.is_empty() {
        return fail(
            "not_configured",
            "No AI model selected. Open ⚙ Settings → AI Providers to select a Vision-capable model (e.g. Gemini 2.5 Flash / GPT-4o / Qwen2.5-VL)."
                .to_owned(),
        );
    }
    let local = is_local_endpoint(base);
    let key = read_api_key(&profile.id);
    if key.is_none() && !local {
        return fail(
            "not_configured",
            format!(
                "No API key saved in {} for this AI profile.",
                crate::secrets::storage_label()
            ),
        );
    }

    let target_instruction = match target_lang.trim().to_ascii_lowercase().as_str() {
        "zh" => "Translate all extracted text into natural Simplified Chinese.",
        "en" => "Translate all extracted text into natural English.",
        _ => "If the image text is primarily Chinese, translate into natural English; otherwise translate into natural Simplified Chinese.",
    };

    let system_prompt = format!(
        "You are an accurate OCR and bilingual translator. Read all text from the image in natural reading order \
         (respecting columns, headings, lists, captions, and paragraph breaks). {target_instruction}\n\
         Split paragraphs into sentence-level bilingual pairs. Keep code blocks or raw equations intact in `source` (set `kind` to `code`).\n\
         Return ONLY valid JSON with this exact schema (no markdown fences, no commentary):\n\
         {{\"detected_lang\":\"en|zh|other\",\"segments\":[{{\"prefix\":\"\",\"source\":\"original sentence\",\"translation\":\"translated sentence\",\"line_break\":true,\"kind\":\"heading|list|paragraph|caption|code\"}}]}}\n\
         If no readable text exists in the image, return {{\"detected_lang\":\"none\",\"segments\":[]}}."
    );

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "max_tokens": profile.max_tokens.clamp(2048, 8192),
        "messages": [
            { "role": "system", "content": system_prompt },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": "Extract and translate all readable text from this image sentence by sentence." },
                    { "type": "image_url", "image_url": { "url": image_data_url.trim() } }
                ]
            }
        ]
    });

    let url = if local && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };

    let payload_bytes = payload.to_string().into_bytes();
    let (code, body) = match post_json_with_retry(
        &url,
        key.as_deref(),
        local,
        profile.timeout_seconds.max(60),
        &payload_bytes,
    ) {
        Ok(res) => res,
        Err(e) => return fail("network_error", e),
    };

    if !(200..300).contains(&code) {
        let api_msg = extract_api_error(&body);
        let hint = if code == 400 {
            " (Ensure the selected model supports image/vision input.)"
        } else if code == 503 {
            " (Provider busy — retry shortly.)"
        } else {
            ""
        };
        return fail("provider_error", format!("HTTP {code}: {api_msg}{hint}"));
    }

    let Some(content) = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()
                .map(str::to_owned)
        })
    else {
        return fail(
            "provider_error",
            "Vision AI response did not contain message content.".to_owned(),
        );
    };

    match parse_photo_output(&content) {
        Ok((detected_lang, segments)) => {
            if segments.is_empty() {
                return fail("empty", "No readable text detected in the image.".to_owned());
            }
            let source_text = segments
                .iter()
                .map(|s| format!("{}{}", s.prefix, s.source))
                .collect::<Vec<_>>()
                .join("\n");
            let translation_text = segments
                .iter()
                .map(|s| {
                    let tr = if s.translation.trim().is_empty() {
                        s.source.as_str()
                    } else {
                        s.translation.as_str()
                    };
                    format!("{}{}", s.prefix, tr)
                })
                .collect::<Vec<_>>()
                .join("\n");
            PhotoTranslateResponse {
                status: "ok",
                provenance: "ai-vision",
                profile_name: profile.name.clone(),
                model,
                detected_lang,
                segments,
                source_text,
                translation_text,
                message: None,
                cached: false,
            }
        }
        Err(e) => fail("invalid_format", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;

    #[test]
    fn validates_data_url_mime_and_size_bounds() {
        assert!(validate_image_data_url("data:image/jpeg;base64,AAAA1234BBBB5678==").is_ok());
        assert!(validate_image_data_url("data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==").is_ok());
        assert!(validate_image_data_url("data:image/webp;base64,UklGRh4AAABXRUJQVlA4==").is_ok());
        // Reject SVG, HTML, file URLs, empty, oversized
        assert!(validate_image_data_url("data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=").is_err());
        assert!(validate_image_data_url("https://example.com/a.jpg").is_err());
        assert!(validate_image_data_url("data:image/jpeg;base64,short").is_err());
        assert!(validate_image_data_url("data:image/jpeg;base64,AAAA$$$invalid$$$$").is_err());
        let huge = format!(
            "data:image/jpeg;base64,{}",
            "A".repeat(MAX_IMAGE_DATA_URL_BYTES + 32)
        );
        assert!(validate_image_data_url(&huge).is_err());
    }

    #[test]
    fn parses_fenced_think_and_array_vlm_outputs() {
        let fenced = r#"<think>Reading the photo...</think>
```json
{"detected_lang":"en","segments":[
  {"prefix":"","source":"Chapter 1","translation":"第一章","line_break":true,"kind":"heading"},
  {"prefix":"- ","source":"Keep it simple.","translation":"保持简洁。","line_break":true,"kind":"list"}
]}
```"#;
        let (lang, segs) = parse_photo_output(fenced).unwrap();
        assert_eq!(lang, "en");
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].kind, "heading");
        assert_eq!(segs[1].prefix, "- ");
        assert_eq!(segs[1].translation, "保持简洁。");

        let bare = r#"[{"source":"Hello world.","translation":"你好，世界。"}]"#;
        let (_, segs2) = parse_photo_output(bare).unwrap();
        assert_eq!(segs2.len(), 1);
        assert_eq!(segs2[0].translation, "你好，世界。");

        let fallback = parse_photo_output("Line one\nLine two").unwrap();
        assert_eq!(fallback.1.len(), 2);
        assert_eq!(fallback.1[0].source, "Line one");
    }

    #[test]
    fn unconfigured_profile_never_hits_network() {
        let cfg = AiConfig::default();
        let res = run_photo_translate(
            "data:image/jpeg;base64,AAAA1234BBBB5678==",
            "auto",
            &cfg.profiles[0],
        );
        assert_eq!(res.status, "not_configured");
        assert_eq!(res.provenance, "ai-vision");
    }
}
