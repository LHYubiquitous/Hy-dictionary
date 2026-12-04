use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_TEXT_BYTES: usize = 12288;
const TR_KEYCHAIN_SERVICE: &str = "dev.hy.dictionary.translate";
const DEEPL_KEYCHAIN_ACCOUNT: &str = "deepl_api_key";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationSettings {
    /// `"argos-local"` | `"ollama-local"` | `"custom-local"`
    #[serde(default = "default_offline_engine")]
    pub offline_engine: String,
    /// Optional local HTTP endpoint for `"ollama-local"` or `"custom-local"`.
    #[serde(default)]
    pub offline_endpoint: String,
    /// Local model ID when `offline_engine == "ollama-local"` (e.g. `qwen2.5:7b`).
    #[serde(default)]
    pub offline_model: String,
    #[serde(default)]
    pub online_enabled: bool,
    /// `"mymemory"` | `"deepl"` | `"ai-profile"` | `"custom"` (only used when `online_enabled` is true).
    #[serde(default = "default_online_provider")]
    pub online_provider: String,
    #[serde(default)]
    pub online_endpoint: String,
    /// Optional AI profile ID when `online_provider == "ai-profile"` (empty = active profile).
    #[serde(default)]
    pub online_ai_profile_id: String,
}

fn default_offline_engine() -> String {
    "argos-local".to_owned()
}

fn default_online_provider() -> String {
    "mymemory".to_owned()
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            offline_engine: default_offline_engine(),
            offline_endpoint: String::new(),
            offline_model: String::new(),
            online_enabled: false,
            online_provider: default_online_provider(),
            online_endpoint: String::new(),
            online_ai_profile_id: String::new(),
        }
    }
}

pub fn save_deepl_key(api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err("DeepL API key cannot be empty".to_owned());
    }
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                TR_KEYCHAIN_SERVICE,
                "-a",
                DEEPL_KEYCHAIN_ACCOUNT,
                "-w",
                trimmed,
            ])
            .status()
            .map_err(|e| format!("Keychain error: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Failed to save DeepL key to macOS Keychain".to_owned())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = trimmed;
        Err("Keychain storage is currently implemented for macOS only".to_owned())
    }
}

pub fn clear_deepl_key() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("security")
            .args([
                "delete-generic-password",
                "-s",
                TR_KEYCHAIN_SERVICE,
                "-a",
                DEEPL_KEYCHAIN_ACCOUNT,
            ])
            .status();
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

pub fn read_deepl_key() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                TR_KEYCHAIN_SERVICE,
                "-a",
                DEEPL_KEYCHAIN_ACCOUNT,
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

fn is_primarily_chinese(text: &str) -> bool {
    let mut cjk = 0usize;
    let mut alpha = 0usize;
    for ch in text.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
            cjk += 1;
        } else if ch.is_ascii_alphabetic() {
            alpha += 1;
        }
    }
    cjk > 0 && cjk * 2 >= alpha
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub status: &'static str,
    pub provider: &'static str,
    pub provenance: &'static str,
    pub network: &'static str,
    pub message: Option<String>,
}

pub fn translate_sentence(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
) -> TranslationResult {
    translate_sentence_with_ai(text, settings, app_data_dir, None)
}

pub fn translate_sentence_with_ai(
    text: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&crate::ai::AiProfile>,
) -> TranslationResult {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TEXT_BYTES {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "invalid_input",
            provider: "none",
            provenance: "translation",
            network: "offline",
            message: Some("Sentence is empty or exceeds 12 KB limit.".to_owned()),
        };
    }

    // 1. Offline-first: dispatch by selected offline engine.
    match settings.offline_engine.as_str() {
        "ollama-local" => {
            let ep = if settings.offline_endpoint.trim().is_empty() {
                "http://127.0.0.1:11434/v1"
            } else {
                settings.offline_endpoint.trim()
            };
            let model = settings.offline_model.trim();
            if !model.is_empty() {
                let res = call_openai_translate(ep, model, None, trimmed, true, "ollama-local");
                if res.status == "translated" || !settings.online_enabled {
                    return res;
                }
            }
        }
        "custom-local" => {
            let ep = settings.offline_endpoint.trim();
            if ep.starts_with("http://127.0.0.1") || ep.starts_with("http://localhost") {
                let mut res = call_libretranslate_endpoint(ep, trimmed);
                if res.status == "translated" {
                    res.provider = "custom-local";
                    res.network = "offline";
                    return res;
                }
            }
        }
        _ => {
            if let Some((py, root)) = find_local_argos(app_data_dir) {
                if let Ok(out) = run_local_argos(&py, &root, trimmed) {
                    return out;
                }
            }
        }
    }

    // 2. Online translation requires explicit user opt-in (D-003).
    if !settings.online_enabled {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "offline_unavailable",
            provider: "none",
            provenance: "translation",
            network: "offline",
            message: Some(
                "Offline engine unavailable; install offline model or enable online fallback in Settings → Translation."
                    .to_owned(),
            ),
        };
    }

    match settings.online_provider.as_str() {
        "deepl" => call_deepl(trimmed),
        "ai-profile" => {
            let Some(profile) = ai_profile else {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    status: "not_configured",
                    provider: "ai-profile",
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
                    status: "not_configured",
                    provider: "ai-profile",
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
                false,
                "ai-profile",
            )
        }
        "custom" => {
            let endpoint = settings.online_endpoint.trim();
            if endpoint.is_empty()
                || (!endpoint.starts_with("https://") && !endpoint.starts_with("http://"))
            {
                return TranslationResult {
                    source: text.to_owned(),
                    translation: String::new(),
                    segments: Vec::new(),
                    status: "endpoint_not_configured",
                    provider: "online-custom",
                    provenance: "translation",
                    network: "offline",
                    message: Some(
                        "Custom online provider selected, but no valid http(s) URL is set."
                            .to_owned(),
                    ),
                };
            }
            call_libretranslate_endpoint(endpoint, trimmed)
        }
        _ => call_mymemory(trimmed),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OfflineModelStatus {
    /// `"installed_appdata"` | `"installed_dev"` | `"not_installed"`
    pub state: &'static str,
    pub path: Option<String>,
    pub detail: String,
}

fn has_argos_package(root: &Path) -> bool {
    let pkg_dir = root.join("argos-packages");
    if !pkg_dir.is_dir() {
        return false;
    }
    std::fs::read_dir(&pkg_dir)
        .ok()
        .map(|mut rd| rd.any(|e| e.is_ok()))
        .unwrap_or(false)
}

pub fn offline_model_status(app_data_dir: &Path) -> OfflineModelStatus {
    let app_py = app_data_dir.join("argos-venv/bin/python");
    if app_py.is_file() && has_argos_package(app_data_dir) {
        return OfflineModelStatus {
            state: "installed_appdata",
            path: Some(app_data_dir.display().to_string()),
            detail: "Installed in App Data (Argos EN → ZH)".to_owned(),
        };
    }
    if let Some((_, root)) = find_local_argos(app_data_dir) {
        return OfflineModelStatus {
            state: "installed_dev",
            path: Some(root.display().to_string()),
            detail: "Using workspace .tools (click Install to copy into App Data)".to_owned(),
        };
    }
    OfflineModelStatus {
        state: "not_installed",
        path: None,
        detail: "Not installed (~70 MB EN → ZH offline model)".to_owned(),
    }
}

fn find_compatible_python() -> Result<&'static str, String> {
    let candidates = [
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
    ];
    let mut found_unsupported: Option<String> = None;
    for bin in candidates {
        let Ok(out) = Command::new(bin)
            .args(["-c", "import sys; print(f'{sys.version_info[0]}.{sys.version_info[1]}')"])
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let ver = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if let Some((maj, min)) = ver.split_once('.') {
            if let (Ok(3), Ok(m)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                if (10..=12).contains(&m) {
                    return Ok(bin);
                }
                if found_unsupported.is_none() {
                    found_unsupported = Some(ver);
                }
            }
        }
    }
    match found_unsupported {
        Some(v) => Err(format!(
            "Argos offline package requires Python 3.10–3.12 (found Python {v}). Install via `brew install python@3.12`, or use Local Ollama / Online Fallback."
        )),
        None => Err(
            "Python 3.10–3.12 not found. Install via `brew install python@3.12`, or use Local Ollama / Online Fallback."
                .to_owned(),
        ),
    }
}

pub fn install_offline_model<F>(
    app_data_dir: &Path,
    mut on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(&str),
{
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let target_venv = app_data_dir.join("argos-venv");
    let target_pkgs = app_data_dir.join("argos-packages");

    // Fast path: migrate existing local `.tools` Argos runtime + model into App Data
    if let Some((_, dev_root)) = find_local_argos(app_data_dir) {
        if dev_root != app_data_dir {
            on_progress("Copying local offline model into App Data…");
            let _ = std::fs::remove_dir_all(&target_pkgs);
            let _ = std::fs::remove_dir_all(&target_venv);
            let st1 = Command::new("cp")
                .args([
                    "-R",
                    &dev_root.join("argos-packages").to_string_lossy(),
                    &target_pkgs.to_string_lossy(),
                ])
                .status()
                .map_err(|e| format!("Copy failed: {e}"))?;
            if !st1.success() {
                return Err("Failed to copy argos-packages into App Data.".to_owned());
            }
            on_progress("Copying lightweight Python runtime into App Data…");
            let st2 = Command::new("cp")
                .args([
                    "-R",
                    &dev_root.join("argos-venv").to_string_lossy(),
                    &target_venv.to_string_lossy(),
                ])
                .status()
                .map_err(|e| format!("Copy failed: {e}"))?;
            if !st2.success() {
                return Err("Failed to copy argos-venv into App Data.".to_owned());
            }
            on_progress("Offline model ready in App Data ✓");
            return Ok(offline_model_status(app_data_dir));
        }
    }

    // Fresh download path for standalone machines (strict Python 3.10–3.12 + prebuilt wheels)
    let python = find_compatible_python()?;

    let _ = std::fs::remove_dir_all(&target_venv);
    on_progress("Creating Python 3.10–3.12 offline runtime…");
    let venv_out = Command::new(python)
        .args(["-m", "venv", &target_venv.to_string_lossy()])
        .output()
        .map_err(|e| format!("Failed to create venv: {e}"))?;
    if !venv_out.status.success() {
        let _ = std::fs::remove_dir_all(&target_venv);
        let err = String::from_utf8_lossy(&venv_out.stderr).trim().to_owned();
        return Err(format!("Failed to create Python venv: {err}"));
    }

    let pip = target_venv.join("bin/pip");
    on_progress("Installing pinned runtime (ctranslate2, sentencepiece, sacremoses)…");
    let deps_out = Command::new(&pip)
        .args([
            "install",
            "--quiet",
            "--disable-pip-version-check",
            "--prefer-binary",
            "ctranslate2>=4.0,<5",
            "sentencepiece>=0.2,<0.3",
            "sacremoses>=0.1,<0.2",
        ])
        .output()
        .map_err(|e| format!("pip install failed: {e}"))?;
    if !deps_out.status.success() {
        let _ = std::fs::remove_dir_all(&target_venv);
        let err = String::from_utf8_lossy(&deps_out.stderr).trim().to_owned();
        return Err(format!(
            "Failed to install Python dependencies: {}",
            err.lines().last().unwrap_or("pip error")
        ));
    }

    on_progress("Installing argostranslate (lightweight, no torch/stanza)…");
    let argos_out = Command::new(&pip)
        .args([
            "install",
            "--quiet",
            "--disable-pip-version-check",
            "--no-deps",
            "argostranslate>=1.9,<2",
        ])
        .output()
        .map_err(|e| format!("pip install argostranslate failed: {e}"))?;
    if !argos_out.status.success() {
        let _ = std::fs::remove_dir_all(&target_venv);
        let err = String::from_utf8_lossy(&argos_out.stderr).trim().to_owned();
        return Err(format!(
            "Failed to install argostranslate: {}",
            err.lines().last().unwrap_or("pip error")
        ));
    }

    on_progress("Downloading Argos EN → ZH model (~67 MB)…");
    let model_file = app_data_dir.join("translate-en_zh-1_9.argosmodel");
    let model_url = "https://data.argosopentech.com/argospm/v1/translate-en_zh-1_9.argosmodel";
    let dl_out = Command::new("curl")
        .args([
            "-fSL",
            "-C",
            "-",
            "--max-time",
            "300",
            "-o",
            &model_file.to_string_lossy(),
            model_url,
        ])
        .output()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !dl_out.status.success() {
        return Err("Failed to download Argos EN → ZH model (check network and retry; download resumes automatically).".to_owned());
    }

    on_progress("Unpacking & verifying offline model…");
    std::fs::create_dir_all(&target_pkgs).map_err(|e| e.to_string())?;
    let venv_py = target_venv.join("bin/python");
    let inst_out = Command::new(&venv_py)
        .args([
            "-c",
            "import sys, types; sys.modules.setdefault('stanza', types.ModuleType('stanza')); import argostranslate.package as p, argostranslate.translate as t; p.install_from_path(sys.argv[1]); assert t.translate('hello', 'en', 'zh')",
            &model_file.to_string_lossy(),
        ])
        .env("ARGOS_PACKAGES_DIR", &target_pkgs)
        .env("ARGOS_STANZA_AVAILABLE", "0")
        .env("ARGOS_DEVICE_TYPE", "cpu")
        .output()
        .map_err(|e| format!("Install model failed: {e}"))?;
    let _ = std::fs::remove_file(&model_file);
    if !inst_out.status.success() {
        let err = String::from_utf8_lossy(&inst_out.stderr).trim().to_owned();
        return Err(format!(
            "Failed to verify Argos model: {}",
            err.lines().last().unwrap_or("unpack error")
        ));
    }

    on_progress("Offline model installed & verified ✓");
    Ok(offline_model_status(app_data_dir))
}

pub fn remove_offline_model(app_data_dir: &Path) -> Result<OfflineModelStatus, String> {
    let _ = std::fs::remove_dir_all(app_data_dir.join("argos-packages"));
    let _ = std::fs::remove_dir_all(app_data_dir.join("argos-venv"));
    Ok(offline_model_status(app_data_dir))
}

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
    let app_py = app_data_dir.join("argos-venv/bin/python");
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
            if tools.join("argos-venv/bin/python").is_file() {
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
        let py = root.join("argos-venv/bin/python");
        if py.is_file() && root.join("argos-packages").is_dir() {
            return Some((py, root));
        }
    }
    None
}

fn run_local_argos(py: &Path, root: &Path, text: &str) -> Result<TranslationResult, ()> {
    let script = r#"
import json, re, sys, types
sys.modules.setdefault("stanza", types.ModuleType("stanza"))
import argostranslate.translate

ABBREVS = {
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "vs.", "etc.",
    "e.g.", "i.e.", "fig.", "no.", "inc.", "ltd.", "st.", "u.s.", "u.k.",
    "jan.", "feb.", "mar.", "apr.", "aug.", "sep.", "sept.", "oct.", "nov.", "dec."
}

def split_sentences(line):
    # Offline, zero-latency abbreviation-aware sentence splitter.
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
        low = stripped.rstrip('"\'”’)]').lower()
        if low in ABBREVS:
            continue
        # Ignore single-letter initials (e.g. "J. K.") and decimals/filenames ("v1.2", "Node.js")
        if re.match(r'^[a-z]\.$', low):
            continue
        if re.search(r'[.!?。！？]["\'”’)\]]*$', stripped) and not re.search(r'\d\.\d', stripped):
            sent = "".join(buf).strip()
            if sent:
                sents.append(sent)
            buf = []
    tail = "".join(buf).strip()
    if tail:
        sents.append(tail)
    return sents if sents else [line.strip()]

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
        tr = argostranslate.translate.translate(sent, "en", "zh").strip()
        segments.append({
            "prefix": prefix if idx == 0 else "",
            "source": sent,
            "translation": tr,
            "line_break": idx == 0,
        })
        tr_parts.append(tr)
    formatted_lines.append(prefix + "".join(tr_parts))

full_tr = "\n".join(formatted_lines).strip()
print(json.dumps({"translation": full_tr, "segments": segments}, ensure_ascii=True))
"#;
    let mut child = Command::new(py)
        .args(["-c", script])
        .env("XDG_DATA_HOME", root.join("argos-data"))
        .env("XDG_CONFIG_HOME", root.join("argos-config"))
        .env("XDG_CACHE_HOME", root.join("argos-cache"))
        .env("ARGOS_PACKAGES_DIR", root.join("argos-packages"))
        .env("ARGOS_CHUNK_TYPE", "MINISBD")
        .env("ARGOS_STANZA_AVAILABLE", "0")
        .env("ARGOS_DEVICE_TYPE", "cpu")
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
        status: "translated",
        provider: "argos-local",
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

fn call_deepl(text: &str) -> TranslationResult {
    let Some(key) = read_deepl_key() else {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "not_configured",
            provider: "deepl",
            provenance: "translation",
            network: "offline",
            message: Some("No DeepL API key saved in macOS Keychain.".to_owned()),
        };
    };
    let url = if key.ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    };
    let target_lang = if is_primarily_chinese(text) { "EN" } else { "ZH" };
    let payload = serde_json::json!({
        "text": [text],
        "target_lang": target_lang,
    });
    let output = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "15",
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("Authorization: DeepL-Auth-Key {key}"),
            "--data-binary",
            &payload.to_string(),
            url,
        ])
        .output();

    match output {
        Ok(res) if res.status.success() => {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&res.stdout) {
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
                        status: "translated",
                        provider: "deepl",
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
                        status: "provider_error",
                        provider: "deepl",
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
                status: "provider_error",
                provider: "deepl",
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response from DeepL API.".to_owned()),
            }
        }
        _ => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "network_error",
            provider: "deepl",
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
    is_local: bool,
    provider: &'static str,
) -> TranslationResult {
    let base = base_url.trim().trim_end_matches('/');
    let url = if is_local && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };
    let direction = if is_primarily_chinese(text) {
        "Simplified Chinese to natural English"
    } else {
        "English to natural Simplified Chinese"
    };
    let sys = format!(
        "You are a precise translator. Translate from {direction}. \
         Preserve all line breaks and list markers exactly. Output ONLY the translation, nothing else."
    );
    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "max_tokens": 2048,
        "messages": [
            { "role": "system", "content": sys },
            { "role": "user", "content": text }
        ]
    });

    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        "45",
        "-H",
        "Content-Type: application/json",
    ]);
    if is_local {
        cmd.args(["--noproxy", "*"]);
    }
    if let Some(k) = api_key {
        cmd.args(["-H", &format!("Authorization: Bearer {k}")]);
    }
    cmd.args(["--data-binary", "@-", &url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                status: "network_error",
                provider,
                provenance: "translation",
                network: if is_local { "offline" } else { "online" },
                message: Some(format!("Failed to invoke curl: {e}")),
            }
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(payload.to_string().as_bytes());
    }
    let Ok(out) = child.wait_with_output() else {
        return TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "network_error",
            provider,
            provenance: "translation",
            network: if is_local { "offline" } else { "online" },
            message: Some("Translation request I/O error.".to_owned()),
        };
    };

    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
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
                    status: "translated",
                    provider,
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
        status: "provider_error",
        provider,
        provenance: "translation",
        network: if is_local { "offline" } else { "online" },
        message: Some(format!("Translation failed via {provider} ({model}).")),
    }
}

fn call_mymemory(text: &str) -> TranslationResult {
    let output = Command::new("curl")
        .args([
            "-fsS",
            "--max-time",
            "8",
            "-G",
            "https://api.mymemory.translated.net/get",
            "--data-urlencode",
            &format!("q={text}"),
            "--data-urlencode",
            "langpair=en|zh-CN",
        ])
        .output();

    match output {
        Ok(res) if res.status.success() => {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&res.stdout) {
                if let Some(tr) = json
                    .get("responseData")
                    .and_then(|d| d.get("translatedText"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: tr.to_owned(),
                        segments: Vec::new(),
                        status: "translated",
                        provider: "mymemory",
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
                status: "provider_error",
                provider: "mymemory",
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response from MyMemory translation service.".to_owned()),
            }
        }
        _ => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "network_error",
            provider: "mymemory",
            provenance: "translation",
            network: "offline",
            message: Some(
                "Online translation failed (offline or unreachable). Local dictionaries still work."
                    .to_owned(),
            ),
        },
    }
}

fn call_libretranslate_endpoint(endpoint: &str, text: &str) -> TranslationResult {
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
            "8",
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
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return TranslationResult {
                        source: text.to_owned(),
                        translation: tr.to_owned(),
                        segments: Vec::new(),
                        status: "translated",
                        provider: "online-custom",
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
                status: "provider_error",
                provider: "online-custom",
                provenance: "translation",
                network: "online",
                message: Some("Unexpected response format from translation endpoint.".to_owned()),
            }
        }
        _ => TranslationResult {
            source: text.to_owned(),
            translation: String::new(),
            segments: Vec::new(),
            status: "network_error",
            provider: "online-custom",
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
    fn disabled_online_never_calls_network_when_no_local_model() {
        let empty_dir = std::env::temp_dir().join("hy-no-argos-test");
        let res = translate_sentence(
            "She decided to back out of the deal.",
            &TranslationSettings::default(),
            &empty_dir,
        );
        // Either local argos was found in dev `.tools` (offline) or offline_unavailable (offline).
        assert_eq!(res.network, "offline");
        assert_eq!(res.provenance, "translation");
    }

    #[test]
    fn custom_provider_rejects_empty_endpoint() {
        let empty_dir = std::env::temp_dir().join("hy-no-argos-test");
        let res = translate_sentence(
            "Hello world.",
            &TranslationSettings {
                online_enabled: true,
                online_provider: "custom".to_owned(),
                online_endpoint: String::new(),
                ..TranslationSettings::default()
            },
            &empty_dir,
        );
        assert!(matches!(
            res.status,
            "endpoint_not_configured" | "translated"
        ));
    }
}
