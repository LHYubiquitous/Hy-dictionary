//! On-demand Android offline voice model manager (Silero VAD + GigaAM v2 Russian + SenseVoice ZH).
//!
//! Models are NEVER bundled in the repository or APK. Users download them on demand (with HTTP
//! `Range` resume, prompt cancellation, and pinned SHA-256 verification) or import local archives
//! (`.tar.bz2`, `.onnx`) with zero network access.

use crate::dict_packs::Sha256;
use crate::http::{download_argos_model_with_progress, DOWNLOAD_CANCELLED_ERR};
use crate::mobile_bridge::{
    AndroidVoiceInjectWavPayload, AndroidVoiceRuntimeStatus, AndroidVoiceStartPayload,
};
use crate::translate::{installed_argos_packs, ArgosInstalledPacks};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const VOICE_MODEL_VAD: &str = "silero-vad";
pub const VOICE_MODEL_ASR_RU: &str = "asr-ru";
pub const VOICE_MODEL_ASR_ZH: &str = "asr-zh";

const MAX_TAR_ENTRIES: usize = 512;
const MAX_TAR_EXTRACTED_BYTES: u64 = 600 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct VoiceModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub upstream_url: &'static str,
    pub expected_bytes: u64,
    pub sha256: &'static str,
    pub alt_sha256: Option<&'static str>,
    pub license: &'static str,
    pub license_url: &'static str,
    pub is_archive: bool,
    pub required_files: &'static [&'static str],
}

pub const VOICE_MODEL_SPECS: &[VoiceModelSpec] = &[
    VoiceModelSpec {
        id: VOICE_MODEL_VAD,
        name: "Silero VAD (Speech Detection)",
        filename: "silero_vad.onnx",
        upstream_url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        expected_bytes: 643_854,
        sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
        alt_sha256: Some("c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20"),
        license: "MIT",
        license_url: "https://github.com/snakers4/silero-vad/blob/master/LICENSE",
        is_archive: false,
        required_files: &["silero_vad.onnx"],
    },
    VoiceModelSpec {
        id: VOICE_MODEL_ASR_RU,
        name: "Russian ASR (GigaAM v2 Transducer int8)",
        filename: "sherpa-onnx-nemo-transducer-giga-am-v2-russian-2025-04-19.tar.bz2",
        upstream_url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-transducer-giga-am-v2-russian-2025-04-19.tar.bz2",
        expected_bytes: 172_422_327,
        sha256: "6c4bec4c4a70961fc4ec583bf5506089480a9a649c1816ef96b6e4fb8338cd71",
        alt_sha256: None,
        license: "MIT",
        license_url: "https://github.com/salute-developers/GigaAM/blob/main/LICENSE",
        is_archive: true,
        required_files: &["encoder.int8.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"],
    },
    VoiceModelSpec {
        id: VOICE_MODEL_ASR_ZH,
        name: "Chinese ASR (SenseVoice int8 + ITN/Punctuation)",
        filename: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2",
        upstream_url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2",
        expected_bytes: 163_002_883,
        sha256: "7d1efa2138a65b0b488df37f8b89e3d91a60676e416f515b952358d83dfd347e",
        alt_sha256: Some("7305f7905bfcf77fa0b39388a313f3da35c68d971661a65475b56fb2162c8e63"),
        license: "MIT (code) / FunASR Model License v1.1 (weights)",
        license_url: "https://github.com/modelscope/FunASR/blob/main/MODEL_LICENSE",
        is_archive: true,
        required_files: &["model.int8.onnx", "tokens.txt"],
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledVoiceMeta {
    id: String,
    sha256: String,
    source: String,
    installed_unix: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceModelItemStatus {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub installed: bool,
    pub expected_bytes: u64,
    pub installed_bytes: u64,
    pub sha256: String,
    pub installed_sha256: Option<String>,
    pub license: String,
    pub license_url: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceDirectionReadiness {
    pub direction: String,
    pub ready: bool,
    pub missing_voice_models: Vec<String>,
    pub missing_argos_packs: Vec<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceSystemStatus {
    pub supported: bool,
    pub runtime: AndroidVoiceRuntimeStatus,
    pub models: Vec<VoiceModelItemStatus>,
    pub ru_zh: VoiceDirectionReadiness,
    pub zh_ru: VoiceDirectionReadiness,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceModelProgressEvent {
    pub model_id: String,
    pub stage: String,
    pub message: String,
    pub percent: Option<f64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportedVoiceModelResult {
    pub model_id: String,
    pub sha256: String,
    pub status: VoiceSystemStatus,
}

pub fn find_spec(model_id: &str) -> Option<&'static VoiceModelSpec> {
    let norm = model_id.trim().to_ascii_lowercase();
    VOICE_MODEL_SPECS.iter().find(|s| s.id == norm)
}

pub fn voice_models_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("voice_models")
}

pub fn voice_model_dir(app_data_dir: &Path, model_id: &str) -> PathBuf {
    voice_models_root(app_data_dir).join(model_id)
}

pub fn normalize_voice_direction(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zh-ru" | "zh_ru" | "zh->ru" => "zh-ru",
        _ => "ru-zh",
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            } else if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            }
        }
    }
    total
}

pub fn is_voice_model_installed(app_data_dir: &Path, spec: &VoiceModelSpec) -> bool {
    let dir = voice_model_dir(app_data_dir, spec.id);
    if !dir.is_dir() {
        return false;
    }
    spec.required_files.iter().all(|rel| {
        let p = dir.join(rel);
        p.is_file() && p.metadata().map(|m| m.len() > 0).unwrap_or(false)
    })
}

fn read_meta(dir: &Path) -> Option<InstalledVoiceMeta> {
    let raw = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_meta(dir: &Path, id: &str, sha256: &str, source: &str) -> Result<(), String> {
    let meta = InstalledVoiceMeta {
        id: id.to_owned(),
        sha256: sha256.to_owned(),
        source: source.to_owned(),
        installed_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let json = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("Failed serializing voice model metadata: {e}"))?;
    std::fs::write(dir.join("manifest.json"), json)
        .map_err(|e| format!("Failed writing voice model metadata: {e}"))
}

fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb < 1.0 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", mb)
    }
}

pub fn compute_direction_readiness(
    direction: &str,
    vad_installed: bool,
    asr_ru_installed: bool,
    asr_zh_installed: bool,
    argos: ArgosInstalledPacks,
) -> VoiceDirectionReadiness {
    let dir = normalize_voice_direction(direction);
    let mut missing_voice = Vec::new();
    let mut missing_argos = Vec::new();

    if !vad_installed {
        missing_voice.push(VOICE_MODEL_VAD.to_owned());
    }
    if dir == "ru-zh" {
        if !asr_ru_installed {
            missing_voice.push(VOICE_MODEL_ASR_RU.to_owned());
        }
        if !argos.ru_en {
            missing_argos.push("ru-en".to_owned());
        }
        if !argos.en_zh {
            missing_argos.push("en-zh".to_owned());
        }
    } else {
        if !asr_zh_installed {
            missing_voice.push(VOICE_MODEL_ASR_ZH.to_owned());
        }
        if !argos.zh_en {
            missing_argos.push("zh-en".to_owned());
        }
        if !argos.en_ru {
            missing_argos.push("en-ru".to_owned());
        }
    }

    let ready = missing_voice.is_empty() && missing_argos.is_empty();
    let detail = if ready {
        if dir == "ru-zh" {
            "Ready offline (Silero VAD + GigaAM v2 RU + Argos RU→EN→ZH)".to_owned()
        } else {
            "Ready offline (Silero VAD + SenseVoice ZH + Argos ZH→EN→RU)".to_owned()
        }
    } else {
        let mut parts = Vec::new();
        if !missing_voice.is_empty() {
            parts.push(format!("Voice packs: {}", missing_voice.join(", ")));
        }
        if !missing_argos.is_empty() {
            parts.push(format!("Argos packs: {}", missing_argos.join(", ")));
        }
        format!("Missing {}", parts.join(" · "))
    };

    VoiceDirectionReadiness {
        direction: dir.to_owned(),
        ready,
        missing_voice_models: missing_voice,
        missing_argos_packs: missing_argos,
        detail,
    }
}

pub fn voice_system_status(app_data_dir: &Path) -> VoiceSystemStatus {
    let runtime = crate::mobile_bridge::android_voice_status();
    let argos = installed_argos_packs(app_data_dir);
    let mut models = Vec::with_capacity(VOICE_MODEL_SPECS.len());

    let mut vad_ok = false;
    let mut ru_ok = false;
    let mut zh_ok = false;

    for spec in VOICE_MODEL_SPECS {
        let dir = voice_model_dir(app_data_dir, spec.id);
        let installed = is_voice_model_installed(app_data_dir, spec);
        let installed_bytes = if installed { dir_size_bytes(&dir) } else { 0 };
        let meta = if installed { read_meta(&dir) } else { None };

        match spec.id {
            VOICE_MODEL_VAD => vad_ok = installed,
            VOICE_MODEL_ASR_RU => ru_ok = installed,
            VOICE_MODEL_ASR_ZH => zh_ok = installed,
            _ => {}
        }

        let detail = if installed {
            format!("Installed locally ({}) · {}", format_mb(installed_bytes), spec.license)
        } else {
            format!("Download ~{} · {} · SHA-256 verified", format_mb(spec.expected_bytes), spec.license)
        };

        models.push(VoiceModelItemStatus {
            id: spec.id.to_owned(),
            name: spec.name.to_owned(),
            filename: spec.filename.to_owned(),
            installed,
            expected_bytes: spec.expected_bytes,
            installed_bytes,
            sha256: spec.sha256.to_owned(),
            installed_sha256: meta.map(|m| m.sha256),
            license: spec.license.to_owned(),
            license_url: spec.license_url.to_owned(),
            detail,
        });
    }

    let ru_zh = compute_direction_readiness("ru-zh", vad_ok, ru_ok, zh_ok, argos);
    let zh_ru = compute_direction_readiness("zh-ru", vad_ok, ru_ok, zh_ok, argos);

    VoiceSystemStatus {
        supported: cfg!(target_os = "android"),
        runtime,
        models,
        ru_zh,
        zh_ru,
    }
}

pub fn build_voice_model_urls(spec: &VoiceModelSpec, custom_mirror: &str) -> Vec<(String, String)> {
    let mut urls = Vec::new();
    let trimmed = custom_mirror.trim().trim_end_matches('/');
    if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && !trimmed.ends_with(".argosmodel")
    {
        urls.push(("custom mirror".to_owned(), format!("{trimmed}/{}", spec.filename)));
    }
    urls.push(("github.com/k2-fsa/sherpa-onnx".to_owned(), spec.upstream_url.to_owned()));
    urls
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|f| f.load(Ordering::Relaxed)) {
        Err(DOWNLOAD_CANCELLED_ERR.to_owned())
    } else {
        Ok(())
    }
}

fn sha256_matches_spec(spec: &VoiceModelSpec, digest_hex: &str) -> bool {
    let low = digest_hex.trim().to_ascii_lowercase();
    if low == spec.sha256 {
        return true;
    }
    if let Some(alt) = spec.alt_sha256 {
        if low == alt {
            return true;
        }
    }
    false
}

/// Computes streaming SHA-256 hex digest of a file on disk with cancellation checks.
pub fn compute_file_sha256_cancellable(
    path: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("Failed to open file for SHA-256: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        check_cancel(cancel)?;
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed reading file for SHA-256: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

/// Validates an archive member path, blocking traversal, absolute paths, and unsafe characters.
fn sanitize_archive_basename(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim().trim_start_matches("./");
    if trimmed.is_empty() || trimmed.ends_with('/') {
        return Ok(None);
    }
    if trimmed.contains('\0') || trimmed.contains('\\') || trimmed.starts_with('/') {
        return Err(format!("Unsafe archive entry path: `{raw}`"));
    }
    let mut last_name: Option<String> = None;
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains(':') {
                    return Err(format!("Unsafe archive path component: `{raw}`"));
                }
                last_name = Some(s.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Path traversal blocked in voice archive: `{raw}`"));
            }
        }
    }
    Ok(last_name)
}

fn parse_tar_octal(field: &[u8]) -> Result<u64, String> {
    let s = std::str::from_utf8(field)
        .map_err(|_| "Invalid UTF-8 in tar numeric header field".to_owned())?
        .trim_matches(|c: char| c == '\0' || c == ' ');
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(|_| format!("Invalid octal tar size: `{s}`"))
}

fn parse_tar_cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// Pure-Rust bounded POSIX ustar/GNU tar extractor that keeps ONLY `allowed_files`
/// (flattened into `dest_dir`), rejecting path traversal, symlinks, and oversized payloads.
pub fn extract_tar_stream_filtered<R: Read>(
    mut reader: R,
    dest_dir: &Path,
    allowed_files: &[&str],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed creating staging directory: {e}"))?;

    let mut header = [0u8; 512];
    let mut entry_count = 0usize;
    let mut total_extracted = 0u64;
    let mut extracted_names = Vec::new();
    let mut gnu_long_name: Option<String> = None;
    let mut buf = [0u8; 64 * 1024];

    loop {
        check_cancel(cancel)?;
        let mut read_hdr = 0usize;
        while read_hdr < 512 {
            let n = reader
                .read(&mut header[read_hdr..])
                .map_err(|e| format!("Failed reading tar header: {e}"))?;
            if n == 0 {
                if read_hdr == 0 {
                    return Ok(extracted_names);
                }
                return Err("Truncated tar archive header.".to_owned());
            }
            read_hdr += n;
        }

        // Two consecutive zero blocks mark end-of-archive.
        if header.iter().all(|&b| b == 0) {
            break;
        }

        entry_count += 1;
        if entry_count > MAX_TAR_ENTRIES {
            return Err("Voice model archive exceeds maximum entry limit.".to_owned());
        }

        let name_raw = parse_tar_cstr(&header[0..100]);
        let prefix_raw = parse_tar_cstr(&header[345..500]);
        let full_raw = if let Some(long_name) = gnu_long_name.take() {
            long_name
        } else if !prefix_raw.is_empty() {
            format!("{prefix_raw}/{name_raw}")
        } else {
            name_raw
        };
        let size = parse_tar_octal(&header[124..136])?;
        let typeflag = header[156];
        let pad = ((512 - (size % 512)) % 512) as usize;

        // GNU LongLink ('L') supplies the full path for the next entry.
        if typeflag == b'L' {
            if size > 16 * 1024 {
                return Err("Oversized GNU tar longname entry.".to_owned());
            }
            let mut name_bytes = vec![0u8; size as usize];
            reader
                .read_exact(&mut name_bytes)
                .map_err(|e| format!("Failed reading tar longname: {e}"))?;
            if pad > 0 {
                let mut skip = [0u8; 512];
                reader
                    .read_exact(&mut skip[..pad])
                    .map_err(|e| format!("Failed skipping tar longname padding: {e}"))?;
            }
            gnu_long_name = Some(parse_tar_cstr(&name_bytes));
            continue;
        }

        // Reject links/devices outright if they attempt traversal; skip benign PAX headers ('x'/'g').
        if matches!(typeflag, b'x' | b'g' | b'5') {
            skip_exact(&mut reader, size + pad as u64, cancel)?;
            continue;
        }
        if matches!(typeflag, b'1' | b'2') {
            // Skip symbolic/hard links safely (never follow or materialize them).
            skip_exact(&mut reader, size + pad as u64, cancel)?;
            continue;
        }

        let basename = sanitize_archive_basename(&full_raw)?;
        let is_regular = typeflag == 0 || typeflag == b'0';
        let wanted = is_regular
            && basename
                .as_deref()
                .is_some_and(|b| allowed_files.iter().any(|&req| req == b));

        if wanted {
            let file_name = basename.unwrap();
            total_extracted = total_extracted.saturating_add(size);
            if total_extracted > MAX_TAR_EXTRACTED_BYTES {
                return Err("Voice model archive exceeds 600 MB extracted size limit.".to_owned());
            }
            let out_path = dest_dir.join(&file_name);
            let mut out_file = std::fs::File::create(&out_path)
                .map_err(|e| format!("Failed creating `{file_name}`: {e}"))?;
            let mut remaining = size;
            while remaining > 0 {
                check_cancel(cancel)?;
                let want = (remaining as usize).min(buf.len());
                let n = reader
                    .read(&mut buf[..want])
                    .map_err(|e| format!("Failed decompressing `{file_name}`: {e}"))?;
                if n == 0 {
                    return Err(format!("Unexpected EOF while extracting `{file_name}`."));
                }
                out_file
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Failed writing `{file_name}`: {e}"))?;
                remaining -= n as u64;
            }
            out_file
                .flush()
                .map_err(|e| format!("Failed flushing `{file_name}`: {e}"))?;
            if pad > 0 {
                skip_exact(&mut reader, pad as u64, cancel)?;
            }
            extracted_names.push(file_name);
        } else {
            skip_exact(&mut reader, size + pad as u64, cancel)?;
        }
    }

    Ok(extracted_names)
}

fn skip_exact<R: Read>(
    reader: &mut R,
    mut bytes: u64,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    let mut discard = [0u8; 64 * 1024];
    while bytes > 0 {
        check_cancel(cancel)?;
        let want = (bytes as usize).min(discard.len());
        let n = reader
            .read(&mut discard[..want])
            .map_err(|e| format!("Failed skipping archive entry: {e}"))?;
        if n == 0 {
            return Err("Unexpected EOF while skipping tar archive entry.".to_owned());
        }
        bytes -= n as u64;
    }
    Ok(())
}

fn activate_staged_dir(staging: &Path, final_dir: &Path) -> Result<(), String> {
    let backup = final_dir.with_extension("old-backup");
    let _ = std::fs::remove_dir_all(&backup);
    if final_dir.exists() {
        std::fs::rename(final_dir, &backup)
            .map_err(|e| format!("Failed moving old voice model aside: {e}"))?;
    }
    if let Err(e) = std::fs::rename(staging, final_dir) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, final_dir);
        }
        return Err(format!("Failed activating installed voice model: {e}"));
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

fn unpack_and_activate_voice_file(
    app_data_dir: &Path,
    spec: &VoiceModelSpec,
    archive_or_onnx: &Path,
    verified_sha256: &str,
    source_label: &str,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    let root = voice_models_root(app_data_dir);
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("Failed creating voice_models dir: {e}"))?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = root.join(format!(".staging-{}-{nonce}", spec.id));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("Failed creating voice model staging dir: {e}"))?;

    let unpack_result: Result<(), String> = (|| {
        if !spec.is_archive {
            check_cancel(cancel)?;
            let target = staging.join(spec.required_files[0]);
            std::fs::copy(archive_or_onnx, &target)
                .map_err(|e| format!("Failed installing {}: {e}", spec.filename))?;
        } else {
            let file = std::fs::File::open(archive_or_onnx)
                .map_err(|e| format!("Failed opening voice archive: {e}"))?;
            let magic = {
                let mut f = std::fs::File::open(archive_or_onnx)
                    .map_err(|e| format!("Failed peeking voice archive header: {e}"))?;
                let mut m = [0u8; 4];
                let _ = f.read(&mut m);
                m
            };
            if magic[0] == b'B' && magic[1] == b'Z' && magic[2] == b'h' {
                let bz = bzip2::read::BzDecoder::new(std::io::BufReader::new(file));
                extract_tar_stream_filtered(bz, &staging, spec.required_files, cancel)?;
            } else if magic[0] == 0x1f && magic[1] == 0x8b {
                let gz = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
                extract_tar_stream_filtered(gz, &staging, spec.required_files, cancel)?;
            } else {
                return Err(
                    "Unsupported voice archive format (expected .tar.bz2 or .tar.gz).".to_owned(),
                );
            }
        }

        for req in spec.required_files {
            let p = staging.join(req);
            if !p.is_file() || p.metadata().map(|m| m.len() == 0).unwrap_or(true) {
                return Err(format!(
                    "Installed voice archive is missing required file `{req}`."
                ));
            }
        }
        write_meta(&staging, spec.id, verified_sha256, source_label)?;
        Ok(())
    })();

    if let Err(e) = unpack_result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    let final_dir = voice_model_dir(app_data_dir, spec.id);
    if let Err(e) = activate_staged_dir(&staging, &final_dir) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(())
}

fn voice_partial_origin_path(dl_path: &Path) -> PathBuf {
    let mut os = dl_path.as_os_str().to_os_string();
    os.push(".origin");
    PathBuf::from(os)
}

/// Ensures a resumable `.dl-<filename>` voice model partial is only resumed against
/// the exact URL that originally wrote it, resetting stale bytes on host/mirror switch.
fn prepare_voice_model_partial(dl_path: &Path, model_url: &str) -> Result<PathBuf, String> {
    let origin_file = voice_partial_origin_path(dl_path);
    let mut hash = Sha256::new();
    hash.update(model_url.as_bytes());
    let origin = hash.finalize_hex();
    if dl_path.exists()
        && std::fs::read_to_string(&origin_file).ok().as_deref() != Some(origin.as_str())
    {
        std::fs::remove_file(dl_path)
            .map_err(|e| format!("Failed resetting voice model partial from another host: {e}"))?;
    }
    std::fs::write(&origin_file, origin)
        .map_err(|e| format!("Failed recording voice model download host: {e}"))?;
    Ok(origin_file)
}

/// Downloads, SHA-256 verifies, extracts, and atomically installs a voice model pack.
pub fn install_voice_model_cancellable<F>(
    app_data_dir: &Path,
    model_id: &str,
    custom_mirror: &str,
    cancel: Option<Arc<AtomicBool>>,
    mut on_progress: F,
) -> Result<VoiceSystemStatus, String>
where
    F: FnMut(VoiceModelProgressEvent),
{
    let spec = find_spec(model_id)
        .ok_or_else(|| format!("Unknown voice model ID: `{model_id}`."))?;
    check_cancel(cancel.as_deref())?;

    let root = voice_models_root(app_data_dir);
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("Failed creating voice_models directory: {e}"))?;
    let dl_path = root.join(format!(".dl-{}", spec.filename));
    let origin_file = voice_partial_origin_path(&dl_path);
    let urls = build_voice_model_urls(spec, custom_mirror);
    let max_bytes = spec.expected_bytes.saturating_add(64 * 1024 * 1024);

    let mut last_errors = Vec::new();
    let mut downloaded_sha = None;

    for (host, url) in &urls {
        check_cancel(cancel.as_deref())?;
        prepare_voice_model_partial(&dl_path, url)?;
        on_progress(VoiceModelProgressEvent {
            model_id: spec.id.to_owned(),
            stage: "downloading".to_owned(),
            message: format!("Downloading {} from {host}…", spec.name),
            percent: Some(0.0),
            downloaded_bytes: 0,
            total_bytes: Some(spec.expected_bytes),
        });

        let mut last_emit_bytes = 0u64;
        match download_argos_model_with_progress(
            url,
            &dl_path,
            max_bytes,
            cancel.clone(),
            |done, total| {
                let effective_total = total.or(Some(spec.expected_bytes));
                if done == 0
                    || done.saturating_sub(last_emit_bytes) >= 256 * 1024
                    || effective_total.is_some_and(|t| done >= t)
                {
                    last_emit_bytes = done;
                    let pct = effective_total.map(|t| {
                        if t == 0 {
                            0.0
                        } else {
                            ((done as f64 / t as f64) * 90.0).min(90.0)
                        }
                    });
                    on_progress(VoiceModelProgressEvent {
                        model_id: spec.id.to_owned(),
                        stage: "downloading".to_owned(),
                        message: format!(
                            "Downloading {} ({} / {})…",
                            spec.name,
                            format_mb(done),
                            format_mb(effective_total.unwrap_or(spec.expected_bytes))
                        ),
                        percent: pct,
                        downloaded_bytes: done,
                        total_bytes: effective_total,
                    });
                }
            },
        ) {
            Ok((_bytes, sha)) => {
                downloaded_sha = Some((host.clone(), sha));
                break;
            }
            Err(err) => {
                if err == DOWNLOAD_CANCELLED_ERR {
                    let _ = std::fs::remove_file(&dl_path);
                    let _ = std::fs::remove_file(&origin_file);
                    return Err(err);
                }
                last_errors.push(format!("{host}: {err}"));
            }
        }
    }

    let (source_host, actual_sha) = match downloaded_sha {
        Some(v) => v,
        None => return Err(format!("Download failed: {}", last_errors.join("; "))),
    };

    on_progress(VoiceModelProgressEvent {
        model_id: spec.id.to_owned(),
        stage: "verifying".to_owned(),
        message: format!("Verifying SHA-256 for {}…", spec.name),
        percent: Some(92.0),
        downloaded_bytes: spec.expected_bytes,
        total_bytes: Some(spec.expected_bytes),
    });

    if !sha256_matches_spec(spec, &actual_sha) {
        let _ = std::fs::remove_file(&dl_path);
        let _ = std::fs::remove_file(&origin_file);
        return Err(format!(
            "SHA-256 verification failed for {} (expected {}, got {}).",
            spec.filename, spec.sha256, actual_sha
        ));
    }

    on_progress(VoiceModelProgressEvent {
        model_id: spec.id.to_owned(),
        stage: "extracting".to_owned(),
        message: format!("Extracting {}…", spec.name),
        percent: Some(95.0),
        downloaded_bytes: spec.expected_bytes,
        total_bytes: Some(spec.expected_bytes),
    });

    let install_res = unpack_and_activate_voice_file(
        app_data_dir,
        spec,
        &dl_path,
        &actual_sha,
        &format!("download:{source_host}"),
        cancel.as_deref(),
    );
    let _ = std::fs::remove_file(&dl_path);
    let _ = std::fs::remove_file(&origin_file);
    install_res?;

    on_progress(VoiceModelProgressEvent {
        model_id: spec.id.to_owned(),
        stage: "done".to_owned(),
        message: format!("{} installed ✓", spec.name),
        percent: Some(100.0),
        downloaded_bytes: spec.expected_bytes,
        total_bytes: Some(spec.expected_bytes),
    });

    Ok(voice_system_status(app_data_dir))
}

/// Identifies a local voice model file by exact SHA-256 digest and installs it offline.
pub fn import_voice_model_from_file_cancellable(
    app_data_dir: &Path,
    file_path: &Path,
    expected_model_id: Option<&str>,
    cancel: Option<&AtomicBool>,
) -> Result<ImportedVoiceModelResult, String> {
    check_cancel(cancel)?;
    if !file_path.is_file() {
        return Err("Selected voice model file does not exist.".to_owned());
    }
    let sha = compute_file_sha256_cancellable(file_path, cancel)?;

    let spec = if let Some(id) = expected_model_id.map(str::trim).filter(|s| !s.is_empty()) {
        let s = find_spec(id).ok_or_else(|| format!("Unknown voice model ID: `{id}`."))?;
        if !sha256_matches_spec(s, &sha) {
            return Err(format!(
                "SHA-256 mismatch for {} (expected {}, got {}). Please select the official release archive.",
                s.filename, s.sha256, sha
            ));
        }
        s
    } else {
        VOICE_MODEL_SPECS
            .iter()
            .find(|s| sha256_matches_spec(s, &sha))
            .ok_or_else(|| {
                format!(
                    "Unrecognized voice model file (SHA-256: {sha}). Expected official silero_vad.onnx, GigaAM v2 Russian .tar.bz2, or SenseVoice ZH int8 .tar.bz2."
                )
            })?
    };

    unpack_and_activate_voice_file(app_data_dir, spec, file_path, &sha, "local-import", cancel)?;
    Ok(ImportedVoiceModelResult {
        model_id: spec.id.to_owned(),
        sha256: sha,
        status: voice_system_status(app_data_dir),
    })
}

pub fn remove_voice_model(app_data_dir: &Path, model_id: &str) -> Result<VoiceSystemStatus, String> {
    let spec = find_spec(model_id)
        .ok_or_else(|| format!("Unknown voice model ID: `{model_id}`."))?;
    crate::mobile_bridge::android_voice_release_resources();
    let dir = voice_model_dir(app_data_dir, spec.id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed removing voice model `{}`: {e}", spec.id))?;
    }
    let partial = voice_models_root(app_data_dir).join(format!(".dl-{}", spec.filename));
    let _ = std::fs::remove_file(&partial);
    let _ = std::fs::remove_file(voice_partial_origin_path(&partial));
    Ok(voice_system_status(app_data_dir))
}

/// Resolves validated on-disk paths for starting live Android offline voice capture.
pub fn resolve_start_payload(
    app_data_dir: &Path,
    direction: &str,
    enable_preview: bool,
) -> Result<AndroidVoiceStartPayload, String> {
    let dir = normalize_voice_direction(direction);
    let vad_spec = find_spec(VOICE_MODEL_VAD).unwrap();
    if !is_voice_model_installed(app_data_dir, vad_spec) {
        return Err("Silero VAD model is not installed. Download or import it in Settings -> Translation.".to_owned());
    }
    let vad_path = voice_model_dir(app_data_dir, VOICE_MODEL_VAD).join("silero_vad.onnx");

    if dir == "ru-zh" {
        let ru_spec = find_spec(VOICE_MODEL_ASR_RU).unwrap();
        if !is_voice_model_installed(app_data_dir, ru_spec) {
            return Err("Russian ASR model (GigaAM v2) is not installed. Download or import it in Settings -> Translation.".to_owned());
        }
        let ru_dir = voice_model_dir(app_data_dir, VOICE_MODEL_ASR_RU);
        Ok(AndroidVoiceStartPayload {
            direction: "ru-zh".to_owned(),
            asr_lang: "ru".to_owned(),
            model_kind: "giga-am-v2-ru".to_owned(),
            vad_model_path: vad_path.to_string_lossy().into_owned(),
            encoder_path: ru_dir.join("encoder.int8.onnx").to_string_lossy().into_owned(),
            decoder_path: ru_dir.join("decoder.onnx").to_string_lossy().into_owned(),
            joiner_path: ru_dir.join("joiner.onnx").to_string_lossy().into_owned(),
            model_path: String::new(),
            tokens_path: ru_dir.join("tokens.txt").to_string_lossy().into_owned(),
            min_silence_duration: 0.65,
            min_speech_duration: 0.18,
            max_speech_duration: 15.0,
            threshold: 0.35,
            num_threads: 2,
            enable_preview,
        })
    } else {
        let zh_spec = find_spec(VOICE_MODEL_ASR_ZH).unwrap();
        if !is_voice_model_installed(app_data_dir, zh_spec) {
            return Err("Chinese ASR model (SenseVoice int8) is not installed. Download or import it in Settings -> Translation.".to_owned());
        }
        let zh_dir = voice_model_dir(app_data_dir, VOICE_MODEL_ASR_ZH);
        Ok(AndroidVoiceStartPayload {
            direction: "zh-ru".to_owned(),
            asr_lang: "zh".to_owned(),
            model_kind: "sense-voice-zh".to_owned(),
            vad_model_path: vad_path.to_string_lossy().into_owned(),
            encoder_path: String::new(),
            decoder_path: String::new(),
            joiner_path: String::new(),
            model_path: zh_dir.join("model.int8.onnx").to_string_lossy().into_owned(),
            tokens_path: zh_dir.join("tokens.txt").to_string_lossy().into_owned(),
            min_silence_duration: 0.65,
            min_speech_duration: 0.18,
            max_speech_duration: 15.0,
            threshold: 0.35,
            num_threads: 2,
            enable_preview,
        })
    }
}

pub fn resolve_inject_wav_payload(
    app_data_dir: &Path,
    direction: &str,
    wav_path: &str,
) -> Result<AndroidVoiceInjectWavPayload, String> {
    let start = resolve_start_payload(app_data_dir, direction, false)?;
    Ok(AndroidVoiceInjectWavPayload {
        wav_path: wav_path.trim().to_owned(),
        direction: start.direction,
        asr_lang: start.asr_lang,
        model_kind: start.model_kind,
        vad_model_path: start.vad_model_path,
        encoder_path: start.encoder_path,
        decoder_path: start.decoder_path,
        joiner_path: start.joiner_path,
        model_path: start.model_path,
        tokens_path: start.tokens_path,
        min_silence_duration: start.min_silence_duration,
        min_speech_duration: start.min_speech_duration,
        max_speech_duration: start.max_speech_duration,
        threshold: start.threshold,
        num_threads: start.num_threads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_tar_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in entries {
            let mut hdr = [0u8; 512];
            let nb = name.as_bytes();
            hdr[..nb.len()].copy_from_slice(nb);
            hdr[100..107].copy_from_slice(b"0000644");
            let size_oct = format!("{:011o}", data.len());
            hdr[124..135].copy_from_slice(size_oct.as_bytes());
            hdr[156] = b'0';
            hdr[257..263].copy_from_slice(b"ustar\0");
            // Checksum
            for b in &mut hdr[148..156] {
                *b = b' ';
            }
            let sum: u32 = hdr.iter().map(|&b| b as u32).sum();
            let sum_str = format!("{sum:06o}\0 ");
            hdr[148..156].copy_from_slice(sum_str.as_bytes());
            out.extend_from_slice(&hdr);
            out.extend_from_slice(data);
            let pad = (512 - (data.len() % 512)) % 512;
            out.extend(std::iter::repeat(0u8).take(pad));
        }
        out.extend(std::iter::repeat(0u8).take(1024));
        out
    }

    #[test]
    fn tar_bz2_extraction_filters_files_and_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!("hy-voice-tar-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let tar = build_tar_bytes(&[
            ("sherpa-model/model.int8.onnx", b"FAKE_ONNX_BYTES"),
            ("sherpa-model/tokens.txt", b"0 <blk>\n1 a\n"),
            ("sherpa-model/test_wavs/zh.wav", b"IGNORED_WAV"),
        ]);
        let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        encoder.write_all(&tar).unwrap();
        let bz2_bytes = encoder.finish().unwrap();

        let dec = bzip2::read::BzDecoder::new(&bz2_bytes[..]);
        let extracted =
            extract_tar_stream_filtered(dec, &dir, &["model.int8.onnx", "tokens.txt"], None)
                .unwrap();
        assert_eq!(extracted.len(), 2);
        assert_eq!(
            std::fs::read(dir.join("model.int8.onnx")).unwrap(),
            b"FAKE_ONNX_BYTES"
        );
        assert!(dir.join("tokens.txt").is_file());
        assert!(!dir.join("zh.wav").exists());

        // Path traversal must be rejected.
        let evil_tar = build_tar_bytes(&[("../evil.onnx", b"bad")]);
        let err = extract_tar_stream_filtered(&evil_tar[..], &dir, &["evil.onnx"], None)
            .expect_err("traversal must fail");
        assert!(err.contains("Path traversal blocked"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_mismatched_sha256_cleanly() {
        let dir = std::env::temp_dir().join(format!("hy-voice-sha-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("silero_vad.onnx");
        std::fs::write(&fake, b"not-a-valid-silero-model").unwrap();

        let err = import_voice_model_from_file_cancellable(&dir, &fake, Some(VOICE_MODEL_VAD), None)
            .expect_err("wrong sha256 must fail");
        assert!(err.contains("SHA-256 mismatch"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn readiness_reports_exact_missing_voice_and_argos_packs() {
        let empty_argos = ArgosInstalledPacks::default();
        let r1 = compute_direction_readiness("ru-zh", false, false, false, empty_argos);
        assert!(!r1.ready);
        assert_eq!(r1.missing_voice_models, vec!["silero-vad", "asr-ru"]);
        assert_eq!(r1.missing_argos_packs, vec!["ru-en", "en-zh"]);

        let full_argos = ArgosInstalledPacks {
            en_zh: true,
            zh_en: true,
            ru_en: true,
            en_ru: true,
            de_en: false,
            en_de: false,
        };
        let r2 = compute_direction_readiness("ru-zh", true, true, false, full_argos);
        assert!(r2.ready);
        assert!(r2.missing_voice_models.is_empty());
        assert!(r2.missing_argos_packs.is_empty());

        let r3 = compute_direction_readiness("zh-ru", true, true, false, full_argos);
        assert!(!r3.ready);
        assert_eq!(r3.missing_voice_models, vec!["asr-zh"]);

        let r4 = compute_direction_readiness("zh-ru", true, false, true, full_argos);
        assert!(r4.ready);
    }

    #[test]
    fn resolve_start_payload_returns_validated_paths_when_installed() {
        let dir = std::env::temp_dir().join(format!("hy-voice-paths-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vad_dir = voice_model_dir(&dir, VOICE_MODEL_VAD);
        let ru_dir = voice_model_dir(&dir, VOICE_MODEL_ASR_RU);
        let zh_dir = voice_model_dir(&dir, VOICE_MODEL_ASR_ZH);
        std::fs::create_dir_all(&vad_dir).unwrap();
        std::fs::create_dir_all(&ru_dir).unwrap();
        std::fs::create_dir_all(&zh_dir).unwrap();
        std::fs::write(vad_dir.join("silero_vad.onnx"), b"v").unwrap();
        std::fs::write(ru_dir.join("encoder.int8.onnx"), b"e").unwrap();
        std::fs::write(ru_dir.join("decoder.onnx"), b"d").unwrap();
        std::fs::write(ru_dir.join("joiner.onnx"), b"j").unwrap();
        std::fs::write(ru_dir.join("tokens.txt"), b"t").unwrap();
        std::fs::write(zh_dir.join("model.int8.onnx"), b"m").unwrap();
        std::fs::write(zh_dir.join("tokens.txt"), b"t").unwrap();

        let ru = resolve_start_payload(&dir, "ru-zh", true).unwrap();
        assert_eq!(ru.asr_lang, "ru");
        assert_eq!(ru.model_kind, "giga-am-v2-ru");
        assert!(ru.encoder_path.ends_with("encoder.int8.onnx"));

        let zh = resolve_start_payload(&dir, "zh-ru", false).unwrap();
        assert_eq!(zh.asr_lang, "zh");
        assert_eq!(zh.model_kind, "sense-voice-zh");
        assert!(zh.model_path.ends_with("model.int8.onnx"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_model_partial_resumes_only_from_its_original_host() {
        let dir = std::env::temp_dir().join(format!(
            "hy-voice-origin-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dl = dir.join(".dl-silero_vad.onnx");
        let origin = prepare_voice_model_partial(
            &dl,
            "https://mirror.example/secret-token/silero_vad.onnx",
        )
        .unwrap();
        std::fs::write(&dl, b"partial-voice-bytes").unwrap();
        // Same host keeps partial bytes for Range resume
        prepare_voice_model_partial(
            &dl,
            "https://mirror.example/secret-token/silero_vad.onnx",
        )
        .unwrap();
        assert_eq!(std::fs::read(&dl).unwrap(), b"partial-voice-bytes");
        // Switching to official GitHub host resets stale partial bytes and hashes URL
        prepare_voice_model_partial(
            &dl,
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        )
        .unwrap();
        assert!(!dl.exists());
        let recorded = std::fs::read_to_string(&origin).unwrap();
        assert_eq!(recorded.len(), 64);
        assert!(!recorded.contains("mirror.example"));
        assert!(!recorded.contains("github.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
