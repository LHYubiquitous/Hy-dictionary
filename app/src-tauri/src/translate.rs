use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_TEXT_BYTES: usize = 12288;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationSettings {
    /// `"argos-local"` or `"custom-local"` (extensible offline engine selector).
    #[serde(default = "default_offline_engine")]
    pub offline_engine: String,
    /// Optional local HTTP endpoint when `offline_engine == "custom-local"`.
    #[serde(default)]
    pub offline_endpoint: String,
    #[serde(default)]
    pub online_enabled: bool,
    /// `"mymemory"` or `"custom"` (only used when `online_enabled` is true).
    #[serde(default = "default_online_provider")]
    pub online_provider: String,
    #[serde(default)]
    pub online_endpoint: String,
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
            online_enabled: false,
            online_provider: default_online_provider(),
            online_endpoint: String::new(),
        }
    }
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
    if settings.offline_engine == "custom-local" {
        let ep = settings.offline_endpoint.trim();
        if ep.starts_with("http://127.0.0.1") || ep.starts_with("http://localhost") {
            let mut res = call_libretranslate_endpoint(ep, trimmed);
            if res.status == "translated" {
                res.provider = "custom-local";
                res.network = "offline";
                return res;
            }
        }
    } else if let Some((py, root)) = find_local_argos(app_data_dir) {
        if let Ok(out) = run_local_argos(&py, &root, trimmed) {
            return out;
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
                "Offline model not installed; enable online translation in Settings → Translation."
                    .to_owned(),
            ),
        };
    }

    if settings.online_provider == "custom" {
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
                message: Some("Custom online provider selected, but no valid http(s) URL is set.".to_owned()),
            };
        }
        return call_libretranslate_endpoint(endpoint, trimmed);
    }

    call_mymemory(trimmed)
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

pub fn install_offline_model<F>(
    app_data_dir: &Path,
    mut on_progress: F,
) -> Result<OfflineModelStatus, String>
where
    F: FnMut(&str),
{
    std::fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed to create app data dir: {e}"))?;
    let target_venv = app_data_dir.join("argos-venv");
    let target_pkgs = app_data_dir.join("argos-packages");

    // Fast path: migrate existing local `.tools` Argos runtime + model into App Data
    if let Some((_, dev_root)) = find_local_argos(app_data_dir) {
        if dev_root != app_data_dir {
            on_progress("Copying local offline model into App Data…");
            let _ = std::fs::remove_dir_all(&target_pkgs);
            let _ = std::fs::remove_dir_all(&target_venv);
            let st1 = Command::new("cp")
                .args(["-R", &dev_root.join("argos-packages").to_string_lossy(), &target_pkgs.to_string_lossy()])
                .status()
                .map_err(|e| format!("Copy failed: {e}"))?;
            if !st1.success() {
                return Err("Failed to copy argos-packages into App Data.".to_owned());
            }
            on_progress("Copying lightweight Python runtime into App Data…");
            let st2 = Command::new("cp")
                .args(["-R", &dev_root.join("argos-venv").to_string_lossy(), &target_venv.to_string_lossy()])
                .status()
                .map_err(|e| format!("Copy failed: {e}"))?;
            if !st2.success() {
                return Err("Failed to copy argos-venv into App Data.".to_owned());
            }
            on_progress("Offline model ready in App Data ✓");
            return Ok(offline_model_status(app_data_dir));
        }
    }

    // Fresh download path for standalone machines
    let python = [
        "/opt/homebrew/bin/python3.12",
        "/opt/homebrew/bin/python3.11",
        "/usr/local/bin/python3.12",
        "python3.12",
        "python3.11",
        "python3",
    ]
    .iter()
    .find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
    .copied()
    .ok_or_else(|| "Python 3 not found. Install Python 3.11/3.12 first.".to_owned())?;

    if !target_venv.join("bin/python").is_file() {
        on_progress("Creating offline runtime environment…");
        let st = Command::new(python)
            .args(["-m", "venv", &target_venv.to_string_lossy()])
            .status()
            .map_err(|e| format!("Failed to create venv: {e}"))?;
        if !st.success() {
            return Err("Failed to create Python venv.".to_owned());
        }
    }

    let pip = target_venv.join("bin/pip");
    on_progress("Installing lightweight translation runtime (ctranslate2 + argostranslate)…");
    let st_deps = Command::new(&pip)
        .args([
            "install",
            "--quiet",
            "ctranslate2",
            "sentencepiece",
            "sacremoses",
        ])
        .status()
        .map_err(|e| format!("pip install failed: {e}"))?;
    if !st_deps.success() {
        return Err("Failed to install Python translation dependencies.".to_owned());
    }
    let st_argos = Command::new(&pip)
        .args(["install", "--quiet", "--no-deps", "argostranslate"])
        .status()
        .map_err(|e| format!("pip install argostranslate failed: {e}"))?;
    if !st_argos.success() {
        return Err("Failed to install argostranslate.".to_owned());
    }

    on_progress("Downloading Argos EN → ZH model (~67 MB)…");
    let model_file = app_data_dir.join("translate-en_zh-1_9.argosmodel");
    let model_url = "https://data.argosopentech.com/argospm/v1/translate-en_zh-1_9.argosmodel";
    let st_dl = Command::new("curl")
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
        .status()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !st_dl.success() {
        return Err("Failed to download Argos EN → ZH model.".to_owned());
    }

    on_progress("Unpacking offline model…");
    std::fs::create_dir_all(&target_pkgs).map_err(|e| e.to_string())?;
    let venv_py = target_venv.join("bin/python");
    let st_inst = Command::new(&venv_py)
        .args([
            "-c",
            "import sys, types; sys.modules.setdefault('stanza', types.ModuleType('stanza')); import argostranslate.package as p; p.install_from_path(sys.argv[1])",
            &model_file.to_string_lossy(),
        ])
        .env("ARGOS_PACKAGES_DIR", &target_pkgs)
        .status()
        .map_err(|e| format!("Install model failed: {e}"))?;
    let _ = std::fs::remove_file(&model_file);
    if !st_inst.success() {
        return Err("Failed to unpack Argos EN → ZH model.".to_owned());
    }

    on_progress("Offline model installed ✓");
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
