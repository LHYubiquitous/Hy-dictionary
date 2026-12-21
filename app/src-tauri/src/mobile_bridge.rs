//! Native mobile bridge plugin (`hy-mobile`) for Android Keystore secrets and
//! system quick-lookup handoff (`ACTION_PROCESS_TEXT` on Android, `hydict://` URL scheme on iOS/Android).

use std::sync::Mutex;

#[cfg(target_os = "android")]
use std::sync::OnceLock;
#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

static PENDING_LOOKUP: Mutex<Option<String>> = Mutex::new(None);

#[cfg(target_os = "android")]
static ANDROID_HANDLE: OnceLock<PluginHandle<tauri::Wry>> = OnceLock::new();

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct SecretPayload<'a> {
    service: &'a str,
    account: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    secret: Option<&'a str>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct SecretReadResponse {
    value: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct LookupResponse {
    query: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct OkResponse {
    #[allow(dead_code)]
    ok: Option<bool>,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct DisplayNamePayload<'a> {
    uri: &'a str,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct DisplayNameResponse {
    name: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct ShareExportPayload<'a> {
    filename: &'a str,
    content: &'a str,
    mime: &'a str,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct Ct2StatusResponse {
    available: bool,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Ct2TranslatePayload<'a> {
    model_dir: &'a str,
    spm_path: &'a str,
    target_prefix: &'a str,
    sentences: &'a [String],
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct Ct2TranslateResponse {
    translations: Vec<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct KeepScreenOnPayload {
    enabled: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceRuntimeStatus {
    pub sherpa_available: bool,
    pub listening: bool,
    pub active_model_lang: Option<String>,
    pub direction: String,
    pub mic_permission_granted: bool,
    pub debug_wav_injection_allowed: bool,
}

impl Default for AndroidVoiceRuntimeStatus {
    fn default() -> Self {
        Self {
            sherpa_available: false,
            listening: false,
            active_model_lang: None,
            direction: "ru-zh".to_owned(),
            mic_permission_granted: false,
            debug_wav_injection_allowed: false,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoicePermissionStatus {
    pub granted: bool,
    pub should_show_rationale: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceStartPayload {
    pub direction: String,
    pub asr_lang: String,
    pub model_kind: String,
    pub vad_model_path: String,
    pub encoder_path: String,
    pub decoder_path: String,
    pub joiner_path: String,
    pub model_path: String,
    pub tokens_path: String,
    pub min_silence_duration: f32,
    pub min_speech_duration: f32,
    pub max_speech_duration: f32,
    pub threshold: f32,
    pub num_threads: u32,
    pub enable_preview: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceInjectWavPayload {
    pub wav_path: String,
    pub direction: String,
    pub asr_lang: String,
    pub model_kind: String,
    pub vad_model_path: String,
    pub encoder_path: String,
    pub decoder_path: String,
    pub joiner_path: String,
    pub model_path: String,
    pub tokens_path: String,
    pub min_silence_duration: f32,
    pub min_speech_duration: f32,
    pub max_speech_duration: f32,
    pub threshold: f32,
    pub num_threads: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceSegmentDto {
    pub utterance_id: u64,
    pub direction: String,
    pub asr_lang: String,
    pub text: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceInjectWavResponse {
    pub ok: bool,
    pub direction: String,
    pub asr_lang: String,
    pub active_model_lang: Option<String>,
    pub segments: Vec<AndroidVoiceSegmentDto>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceEventDto {
    #[serde(rename = "type")]
    pub event_type: String,
    pub direction: String,
    pub asr_lang: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utterance_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceDrainResponse {
    #[serde(default)]
    events: Vec<AndroidVoiceEventDto>,
    #[serde(default)]
    listening: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidVoiceTtsOutcome {
    pub ok: bool,
    #[serde(default)]
    pub unavailable: bool,
    pub message: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct VoiceSpeakPayload<'a> {
    text: &'a str,
    lang: &'a str,
}

/// Initializes the `hy-mobile` Tauri plugin.
/// On Android, attaches to Kotlin `dev.hy.dictionary.HyMobilePlugin`.
pub fn init() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("hy-mobile")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                let handle = _api.register_android_plugin("dev.hy.dictionary", "HyMobilePlugin")?;
                let _ = ANDROID_HANDLE.set(handle);
            }
            Ok(())
        })
        .build()
}

/// Stores a pending lookup query received from an OS share/deep-link trigger.
pub fn set_pending_lookup(query: String) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut guard) = PENDING_LOOKUP.lock() {
        *guard = Some(trimmed.to_owned());
    }
}

/// Returns and clears any pending quick-lookup query (from `ACTION_PROCESS_TEXT` or `hydict://`).
pub fn take_pending_lookup() -> Option<String> {
    if let Ok(mut guard) = PENDING_LOOKUP.lock() {
        if let Some(q) = guard.take() {
            return Some(q);
        }
    }
    #[cfg(target_os = "android")]
    {
        if let Some(handle) = ANDROID_HANDLE.get() {
            if let Ok(resp) = handle.run_mobile_plugin::<LookupResponse>(
                "takePendingLookup",
                serde_json::json!({}),
            ) {
                return resp
                    .query
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
            }
        }
    }
    None
}

#[cfg(target_os = "android")]
pub fn android_save_secret(service: &str, account: &str, secret: &str) -> Result<(), String> {
    let handle = ANDROID_HANDLE
        .get()
        .ok_or_else(|| "Android Keystore bridge is not initialized".to_owned())?;
    handle
        .run_mobile_plugin::<OkResponse>(
            "saveSecret",
            SecretPayload {
                service,
                account,
                secret: Some(secret),
            },
        )
        .map(|_| ())
        .map_err(|e| format!("Android Keystore save failed: {e}"))
}

#[cfg(target_os = "android")]
pub fn android_read_secret(service: &str, account: &str) -> Option<String> {
    let handle = ANDROID_HANDLE.get()?;
    let resp = handle
        .run_mobile_plugin::<SecretReadResponse>(
            "readSecret",
            SecretPayload {
                service,
                account,
                secret: None,
            },
        )
        .ok()?;
    resp.value
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "android")]
pub fn android_clear_secret(service: &str, account: &str) -> Result<(), String> {
    let handle = ANDROID_HANDLE
        .get()
        .ok_or_else(|| "Android Keystore bridge is not initialized".to_owned())?;
    handle
        .run_mobile_plugin::<OkResponse>(
            "clearSecret",
            SecretPayload {
                service,
                account,
                secret: None,
            },
        )
        .map(|_| ())
        .map_err(|e| format!("Android Keystore clear failed: {e}"))
}

/// Resolves the human-readable `OpenableColumns.DISPLAY_NAME` for an Android SAF `content://` URI.
/// Returns `None` on non-Android targets or when the query is unavailable.
pub fn resolve_display_name(uri: &str) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        if !uri.trim().starts_with("content://") {
            return None;
        }
        let handle = ANDROID_HANDLE.get()?;
        let resp = handle
            .run_mobile_plugin::<DisplayNameResponse>(
                "resolveDisplayName",
                DisplayNamePayload { uri: uri.trim() },
            )
            .ok()?;
        return resp
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = uri;
        None
    }
}

/// Shares an exported bilingual `.md`/`.html` file via Android's native `FileProvider` Share Sheet.
/// Returns `Ok(true)` when handled natively on Android, or `Ok(false)` on other platforms.
pub fn share_export_file(filename: &str, content: &str, mime: &str) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android share bridge is not initialized".to_owned())?;
        handle
            .run_mobile_plugin::<OkResponse>(
                "shareExportFile",
                ShareExportPayload {
                    filename,
                    content,
                    mime,
                },
            )
            .map(|_| true)
            .map_err(|e| format!("Android file share failed: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (filename, content, mime);
        Ok(false)
    }
}

/// Returns true when the native Android CTranslate2 + SentencePiece library (`libhy_ct2.so`) is loaded.
pub fn android_ct2_available() -> bool {
    #[cfg(target_os = "android")]
    {
        let Some(handle) = ANDROID_HANDLE.get() else {
            return false;
        };
        handle
            .run_mobile_plugin::<Ct2StatusResponse>("ct2Status", serde_json::json!({}))
            .map(|r| r.available)
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Runs batched on-device CTranslate2 + SentencePiece translation on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_ct2_translate_batch(
    model_dir: &str,
    spm_path: &str,
    target_prefix: &str,
    sentences: &[String],
) -> Result<Vec<String>, String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android CTranslate2 bridge is not initialized".to_owned())?;
        let resp = handle
            .run_mobile_plugin::<Ct2TranslateResponse>(
                "ct2TranslateBatch",
                Ct2TranslatePayload {
                    model_dir,
                    spm_path,
                    target_prefix,
                    sentences,
                },
            )
            .map_err(|e| format!("Android CTranslate2 failed: {e}"))?;
        Ok(resp.translations)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (model_dir, spm_path, target_prefix, sentences);
        Err("Native Android CTranslate2 engine is only available on Android.".to_owned())
    }
}

/// Releases cached native CTranslate2 translators on Android (e.g. after removing an offline pack).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_ct2_clear_cache() {
    #[cfg(target_os = "android")]
    {
        if let Some(handle) = ANDROID_HANDLE.get() {
            let _ = handle.run_mobile_plugin::<OkResponse>("ct2ClearCache", serde_json::json!({}));
        }
    }
}

/// Returns live status of the Android Sherpa-ONNX offline voice engine (safe default on other platforms).
pub fn android_voice_status() -> AndroidVoiceRuntimeStatus {
    #[cfg(target_os = "android")]
    {
        let Some(handle) = ANDROID_HANDLE.get() else {
            return AndroidVoiceRuntimeStatus::default();
        };
        handle
            .run_mobile_plugin::<AndroidVoiceRuntimeStatus>("voiceStatus", serde_json::json!({}))
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "android"))]
    {
        AndroidVoiceRuntimeStatus::default()
    }
}

pub fn android_voice_permission_status() -> AndroidVoicePermissionStatus {
    #[cfg(target_os = "android")]
    {
        let Some(handle) = ANDROID_HANDLE.get() else {
            return AndroidVoicePermissionStatus {
                granted: false,
                should_show_rationale: false,
            };
        };
        handle
            .run_mobile_plugin::<AndroidVoicePermissionStatus>(
                "voicePermissionStatus",
                serde_json::json!({}),
            )
            .unwrap_or(AndroidVoicePermissionStatus {
                granted: false,
                should_show_rationale: false,
            })
    }
    #[cfg(not(target_os = "android"))]
    {
        AndroidVoicePermissionStatus {
            granted: false,
            should_show_rationale: false,
        }
    }
}

pub fn android_request_voice_permission() -> Result<AndroidVoicePermissionStatus, String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android voice bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<AndroidVoicePermissionStatus>(
                "requestVoicePermission",
                serde_json::json!({}),
            )
            .map_err(|e| format!("Failed requesting microphone permission: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Offline Android voice permissions are only available on Android.".to_owned())
    }
}

pub fn android_open_app_settings() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<OkResponse>("openAppSettings", serde_json::json!({}))
            .map(|_| ())
            .map_err(|e| format!("Failed opening Android app settings: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("App settings shortcut is only available on Android.".to_owned())
    }
}

pub fn android_voice_start_listening(payload: AndroidVoiceStartPayload) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android voice bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<OkResponse>("voiceStartListening", payload)
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = payload;
        Err("Offline Android voice translation is only available on Android.".to_owned())
    }
}

pub fn android_voice_stop_listening() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android voice bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<OkResponse>("voiceStopListening", serde_json::json!({}))
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(())
    }
}

pub fn android_voice_release_resources() {
    #[cfg(target_os = "android")]
    {
        if let Some(handle) = ANDROID_HANDLE.get() {
            let _ = handle.run_mobile_plugin::<OkResponse>(
                "voiceReleaseResources",
                serde_json::json!({}),
            );
        }
    }
}

/// Drains queued Kotlin voice events so Rust can emit them via `app.emit("hy-voice-event", ...)`.
pub fn android_voice_drain_events() -> (Vec<AndroidVoiceEventDto>, bool) {
    #[cfg(target_os = "android")]
    {
        let Some(handle) = ANDROID_HANDLE.get() else {
            return (Vec::new(), false);
        };
        match handle.run_mobile_plugin::<VoiceDrainResponse>(
            "voiceDrainEvents",
            serde_json::json!({}),
        ) {
            Ok(resp) => (resp.events, resp.listening),
            Err(_) => (Vec::new(), false),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        (Vec::new(), false)
    }
}

pub fn android_voice_inject_wav(
    payload: AndroidVoiceInjectWavPayload,
) -> Result<AndroidVoiceInjectWavResponse, String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android voice bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<AndroidVoiceInjectWavResponse>("voiceInjectWav", payload)
            .map_err(|e| format!("{e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = payload;
        Err("Android debug WAV injection is only available on Android debug builds.".to_owned())
    }
}

pub fn android_voice_speak_text(text: &str, lang: &str) -> Result<AndroidVoiceTtsOutcome, String> {
    #[cfg(target_os = "android")]
    {
        let handle = ANDROID_HANDLE
            .get()
            .ok_or_else(|| "Android voice bridge is not initialized.".to_owned())?;
        handle
            .run_mobile_plugin::<AndroidVoiceTtsOutcome>(
                "voiceSpeakText",
                VoiceSpeakPayload { text, lang },
            )
            .map_err(|e| format!("Android TTS failed: {e}"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (text, lang);
        Ok(AndroidVoiceTtsOutcome {
            ok: false,
            unavailable: true,
            message: Some("Android native TextToSpeech is only available on Android.".to_owned()),
        })
    }
}

pub fn android_voice_stop_speaking() {
    #[cfg(target_os = "android")]
    {
        if let Some(handle) = ANDROID_HANDLE.get() {
            let _ =
                handle.run_mobile_plugin::<OkResponse>("voiceStopSpeaking", serde_json::json!({}));
        }
    }
}

/// Toggles the reference-counted Android `FLAG_KEEP_SCREEN_ON` window flag while active
/// downloads run. Safe no-op on desktop and iOS.
pub fn set_keep_screen_on(enabled: bool) {
    #[cfg(target_os = "android")]
    {
        if let Some(handle) = ANDROID_HANDLE.get() {
            let _ = handle.run_mobile_plugin::<OkResponse>(
                "setKeepScreenOn",
                KeepScreenOnPayload { enabled },
            );
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = enabled;
    }
}

/// RAII guard that keeps the Android screen awake during an active offline model or dictionary
/// pack download and always releases its reference count on drop (success, error, cancel, or unwind).
/// Safe no-op on desktop and iOS.
pub struct KeepScreenOnGuard {
    active: bool,
}

impl KeepScreenOnGuard {
    pub fn acquire() -> Self {
        set_keep_screen_on(true);
        Self { active: true }
    }
}

impl Drop for KeepScreenOnGuard {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            set_keep_screen_on(false);
        }
    }
}

/// Decodes percent-encoded UTF-8 query values (e.g. `back%20out%20of` or `back+out+of`).
pub fn percent_decode_query(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| -> Option<u8> {
                    match b {
                        b'0'..=b'9' => Some(b - b'0'),
                        b'a'..=b'f' => Some(b - b'a' + 10),
                        b'A'..=b'F' => Some(b - b'A' + 10),
                        _ => None,
                    }
                };
                if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extracts a lookup query from `hydict://lookup?q=...` or `hydict://search?text=...`.
pub fn parse_lookup_deep_link(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("hydict://") {
        return None;
    }
    let after_scheme = &trimmed["hydict://".len()..];
    let (host_path, query_str) = match after_scheme.split_once('?') {
        Some((hp, qs)) => (hp, Some(qs)),
        None => (after_scheme, None),
    };
    let action = host_path.trim_matches('/').to_ascii_lowercase();
    if let Some(qs) = query_str {
        for pair in qs.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if matches!(k.to_ascii_lowercase().as_str(), "q" | "query" | "text") {
                    let decoded = percent_decode_query(v).trim().to_owned();
                    if !decoded.is_empty() {
                        return Some(decoded);
                    }
                }
            }
        }
    }
    // Support `hydict://lookup/<word>` shorthand as well.
    if let Some(rest) = action.strip_prefix("lookup/") {
        let raw_rest = &host_path[host_path.len() - rest.len()..];
        let decoded = percent_decode_query(raw_rest).trim().to_owned();
        if !decoded.is_empty() {
            return Some(decoded);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hydict_deep_links() {
        assert_eq!(
            parse_lookup_deep_link("hydict://lookup?q=back%20out%20of"),
            Some("back out of".to_owned())
        );
        assert_eq!(
            parse_lookup_deep_link("hydict://lookup?q=hello+world&mode=auto"),
            Some("hello world".to_owned())
        );
        assert_eq!(
            parse_lookup_deep_link("hydict://search?text=%E4%BD%A0%E5%A5%BD"),
            Some("你好".to_owned())
        );
        assert_eq!(
            parse_lookup_deep_link("hydict://lookup/serendipity"),
            Some("serendipity".to_owned())
        );
        assert_eq!(parse_lookup_deep_link("https://example.com/?q=test"), None);
        assert_eq!(parse_lookup_deep_link("hydict://lookup?q=%20%20"), None);
    }

    #[test]
    fn pending_lookup_roundtrips_once() {
        set_pending_lookup("  ephemeral  ".to_owned());
        assert_eq!(take_pending_lookup(), Some("ephemeral".to_owned()));
        assert_eq!(take_pending_lookup(), None);
    }

    #[test]
    fn keep_screen_on_guard_is_safe_noop_on_non_android() {
        let g1 = KeepScreenOnGuard::acquire();
        let g2 = KeepScreenOnGuard::acquire();
        drop(g1);
        drop(g2);
        set_keep_screen_on(false);
    }
}
