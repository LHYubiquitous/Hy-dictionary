use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;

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
    crate::secrets::save_secret(TR_KEYCHAIN_SERVICE, DEEPL_KEYCHAIN_ACCOUNT, api_key)
}

pub fn clear_deepl_key() -> Result<(), String> {
    crate::secrets::clear_secret(TR_KEYCHAIN_SERVICE, DEEPL_KEYCHAIN_ACCOUNT)
}

pub fn read_deepl_key() -> Option<String> {
    crate::secrets::read_secret(TR_KEYCHAIN_SERVICE, DEEPL_KEYCHAIN_ACCOUNT)
}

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

fn installed_argos_directions(root: &Path) -> (bool, bool) {
    let pkg_dir = root.join("argos-packages");
    if !pkg_dir.is_dir() {
        return (false, false);
    }
    let mut has_en_zh = false;
    let mut has_zh_en = false;
    if let Ok(rd) = std::fs::read_dir(&pkg_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("en_zh") {
                has_en_zh = true;
            }
            if name.contains("zh_en") {
                has_zh_en = true;
            }
        }
    }
    (has_en_zh, has_zh_en)
}

pub fn offline_model_status(app_data_dir: &Path) -> OfflineModelStatus {
    let app_py = venv_python(&app_data_dir.join("argos-venv"));
    if app_py.is_file() {
        let (en_zh, zh_en) = installed_argos_directions(app_data_dir);
        if en_zh && zh_en {
            return OfflineModelStatus {
                state: "installed_appdata",
                path: Some(app_data_dir.display().to_string()),
                detail: "Installed in App Data (Argos EN ↔ ZH bidirectional)".to_owned(),
            };
        }
        if en_zh || zh_en {
            let missing = if en_zh { "ZH → EN (~71 MB)" } else { "EN → ZH (~67 MB)" };
            return OfflineModelStatus {
                state: "installed_partial",
                path: Some(app_data_dir.display().to_string()),
                detail: format!("Partial offline package installed; click Install to add {missing}"),
            };
        }
    }
    if let Some((_, root)) = find_local_argos(app_data_dir) {
        let (en_zh, zh_en) = installed_argos_directions(&root);
        let label = if en_zh && zh_en {
            "EN ↔ ZH"
        } else if en_zh {
            "EN → ZH"
        } else {
            "ZH → EN"
        };
        return OfflineModelStatus {
            state: "installed_dev",
            path: Some(root.display().to_string()),
            detail: format!("Using workspace .tools ({label}; click Install to set up full EN ↔ ZH in App Data)"),
        };
    }
    OfflineModelStatus {
        state: "not_installed",
        path: None,
        detail: "Not installed (~138 MB EN ↔ ZH bidirectional offline models)".to_owned(),
    }
}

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

const ARGOS_STUB_PRELUDE: &str = r#"
import sys, types
sys.modules.setdefault("stanza", types.ModuleType("stanza"))
if "minisbd" not in sys.modules:
    _ms = types.ModuleType("minisbd")
    _msm = types.ModuleType("minisbd.models")
    _msm.cache_dir = ""
    _msm.list_models = lambda: ["en", "zh", "zh-hans"]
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

const PYPI_FALLBACK_MIRRORS: &[(&str, &str)] = &[
    ("Tsinghua PyPI mirror", "https://pypi.tuna.tsinghua.edu.cn/simple"),
    ("Aliyun PyPI mirror", "https://mirrors.aliyun.com/pypi/simple/"),
];

fn run_pip_install<F>(
    pip: &Path,
    extra_args: &[&str],
    packages: &[&str],
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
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
            "--quiet",
            "--no-input",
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

        let out = cmd
            .output()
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

    // Fast path: migrate existing local `.tools` Argos runtime + packages into App Data
    if let Some((_, dev_root)) = find_local_argos(app_data_dir) {
        if dev_root != app_data_dir {
            on_progress("Copying local offline model into App Data…");
            if !target_pkgs.is_dir() {
                crate::platform::copy_dir_recursive(&dev_root.join("argos-packages"), &target_pkgs)
                    .map_err(|e| format!("Failed to copy argos-packages into App Data: {e}"))?;
            }
            if !venv_python(&target_venv).is_file() {
                on_progress("Copying lightweight Python runtime into App Data…");
                crate::platform::copy_dir_recursive(&dev_root.join("argos-venv"), &target_venv)
                    .map_err(|e| format!("Failed to copy argos-venv into App Data: {e}"))?;
            }
            let (has_en_zh, has_zh_en) = installed_argos_directions(app_data_dir);
            if has_en_zh && has_zh_en {
                on_progress("Bidirectional EN ↔ ZH offline models ready in App Data ✓");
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

    if !runtime_ready {
        let (python_bin, python_prefix) = find_compatible_python()?;

        let _ = std::fs::remove_dir_all(&target_venv);
        on_progress("Creating Python 3.10–3.12 offline runtime…");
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
        on_progress("Installing pinned runtime (ctranslate2, sentencepiece, sacremoses)…");
        if let Err(err) = run_pip_install(
            &pip,
            &["--prefer-binary"],
            &[
                "ctranslate2>=4.0,<5",
                "sentencepiece>=0.2,<0.3",
                "sacremoses>=0.1,<0.2",
                "packaging>=23",
            ],
            &mut on_progress,
        ) {
            let _ = std::fs::remove_dir_all(&target_venv);
            return Err(format!("Failed to install Python dependencies: {err}"));
        }

        on_progress("Installing argostranslate (lightweight, no torch/stanza/minisbd)…");
        if let Err(err) = run_pip_install(
            &pip,
            &["--no-deps"],
            &["argostranslate>=1.9,<2"],
            &mut on_progress,
        ) {
            let _ = std::fs::remove_dir_all(&target_venv);
            return Err(format!("Failed to install argostranslate: {err}"));
        }
    } else {
        on_progress("Reusing existing Python offline runtime…");
    }

    std::fs::create_dir_all(&target_pkgs).map_err(|e| e.to_string())?;
    let (has_en_zh, has_zh_en) = installed_argos_directions(app_data_dir);

    struct ArgosModelSpec {
        label: &'static str,
        filename: &'static str,
        size_hint: &'static str,
        already_installed: bool,
        smoke_text: &'static str,
        from_code: &'static str,
        to_code: &'static str,
    }

    let models = [
        ArgosModelSpec {
            label: "EN → ZH",
            filename: "translate-en_zh-1_9.argosmodel",
            size_hint: "~67 MB",
            already_installed: has_en_zh,
            smoke_text: "hello",
            from_code: "en",
            to_code: "zh",
        },
        ArgosModelSpec {
            label: "ZH → EN",
            filename: "translate-zh_en-1_9.argosmodel",
            size_hint: "~71 MB",
            already_installed: has_zh_en,
            smoke_text: "你好",
            from_code: "zh",
            to_code: "en",
        },
    ];

    for spec in models {
        if spec.already_installed {
            on_progress(&format!("Keeping existing Argos {} model…", spec.label));
            continue;
        }
        on_progress(&format!(
            "Downloading Argos {} model ({})…",
            spec.label, spec.size_hint
        ));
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
                on_progress(&format!(
                    "Primary model host failed, retrying {} via {host}…",
                    spec.label
                ));
            }
            let dl_out = crate::platform::curl_command()
                .args([
                    "-fSL",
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
                .output()
                .map_err(|e| format!("Download failed: {e}"))?;
            if dl_out.status.success() {
                downloaded = true;
                break;
            }
            let detail = String::from_utf8_lossy(&dl_out.stderr).trim().to_owned();
            if let Some(tail) = detail.lines().rev().find(|l| !l.trim().is_empty()) {
                last_dl_err = format!("{host}: {tail}");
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

        on_progress(&format!("Unpacking & verifying Argos {} model…", spec.label));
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
            let err = String::from_utf8_lossy(&inst_out.stderr).trim().to_owned();
            return Err(format!(
                "Failed to verify Argos {} model: {}",
                spec.label,
                err.lines().last().unwrap_or("unpack error")
            ));
        }
    }

    on_progress("Bidirectional EN ↔ ZH offline models installed & verified ✓");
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

fn run_local_argos(py: &Path, root: &Path, text: &str) -> Result<TranslationResult, ()> {
    let zh_to_en = is_primarily_chinese(text);
    let (has_en_zh, has_zh_en) = installed_argos_directions(root);
    if zh_to_en && !has_zh_en {
        return Err(());
    }
    if !zh_to_en && !has_en_zh {
        return Err(());
    }
    let (from_code, to_code, joiner) = if zh_to_en {
        ("zh", "en", " ")
    } else {
        ("en", "zh", "")
    };

    let body = r#"
import json, re
import argostranslate.translate

FROM_CODE = sys.argv[1]
TO_CODE = sys.argv[2]
JOINER = sys.argv[3]

ABBREVS = {
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "vs.", "etc.",
    "e.g.", "i.e.", "fig.", "no.", "inc.", "ltd.", "st.", "u.s.", "u.k.",
    "jan.", "feb.", "mar.", "apr.", "aug.", "sep.", "sept.", "oct.", "nov.", "dec."
}

def split_sentences(line):
    if FROM_CODE == "zh":
        parts = re.split(r'(?<=[。！？!?]["\'”’)\]]*)', line.strip())
        sents = [p.strip() for p in parts if p.strip()]
        return sents if sents else [line.strip()]
    # Offline, zero-latency abbreviation-aware English sentence splitter.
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
        tr = argostranslate.translate.translate(sent, FROM_CODE, TO_CODE).strip()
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
        .args(["-c", &script, from_code, to_code, joiner])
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
    let target_lang = if is_primarily_chinese(text) { "EN" } else { "ZH" };
    let payload = serde_json::json!({
        "text": [text],
        "target_lang": target_lang,
    });
    let mut child = match crate::platform::curl_command()
        .args([
            "-sS",
            "--max-time",
            "15",
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("Authorization: DeepL-Auth-Key {key}"),
            "--data-binary",
            "@-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => {
            return TranslationResult {
                source: text.to_owned(),
                translation: String::new(),
                segments: Vec::new(),
                status: "network_error",
                provider: "deepl",
                provenance: "translation",
                network: "offline",
                message: Some("DeepL request failed (curl unavailable).".to_owned()),
            };
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(payload.to_string().as_bytes());
    }
    let output = child.wait_with_output();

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

    let mut cmd = crate::platform::curl_command();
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
    let langpair = if is_primarily_chinese(text) {
        "zh-CN%7Cen"
    } else {
        "en%7Czh-CN"
    };
    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={langpair}",
        percent_encode_utf8(text)
    );
    let output = crate::platform::curl_command()
        .args(["-fsS", "--max-time", "8", &url])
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
    let (source, target) = if is_primarily_chinese(text) {
        ("zh", "en")
    } else {
        ("en", "zh")
    };
    let payload = serde_json::json!({
        "q": text,
        "source": source,
        "target": target,
        "format": "text"
    });
    let mut cmd = crate::platform::curl_command();
    cmd.args([
        "-fsS",
        "--max-time",
        "8",
        "-H",
        "Content-Type: application/json",
    ]);
    if endpoint.starts_with("http://127.0.0.1") || endpoint.starts_with("http://localhost") {
        cmd.args(["--noproxy", "*"]);
    }
    let output = cmd
        .args(["--data-binary", "@-", endpoint])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(payload.to_string().as_bytes());
            }
            child.wait_with_output()
        });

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

    #[test]
    fn percent_encodes_utf8_and_resolves_platform_venv_paths() {
        assert_eq!(percent_encode_utf8("back out"), "back%20out");
        assert_eq!(percent_encode_utf8("你好"), "%E4%BD%A0%E5%A5%BD");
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

    #[test]
    fn detects_bidirectional_argos_packages_and_partial_status() {
        let dir = std::env::temp_dir().join(format!("hy-argos-bi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let py = venv_python(&dir.join("argos-venv"));
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, b"stub").unwrap();
        let pkgs = dir.join("argos-packages");
        std::fs::create_dir_all(pkgs.join("translate-en_zh-1_9")).unwrap();

        assert_eq!(installed_argos_directions(&dir), (true, false));
        let partial = offline_model_status(&dir);
        assert_eq!(partial.state, "installed_partial");
        assert!(partial.detail.contains("ZH → EN"));

        std::fs::create_dir_all(pkgs.join("translate-zh_en-1_9")).unwrap();
        assert_eq!(installed_argos_directions(&dir), (true, true));
        let full = offline_model_status(&dir);
        assert_eq!(full.state, "installed_appdata");
        assert!(full.detail.contains("EN ↔ ZH"));

        assert!(is_primarily_chinese("她决定退出这笔交易。"));
        assert!(!is_primarily_chinese("She decided to back out of the deal."));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
