//! Pure-Rust `.argosmodel` (ZIP) extractor and installed CTranslate2 package resolver.
//!
//! Uses already-locked `flate2` (`rust_backend`, zero C dependencies, zero new crates) to
//! safely unpack Argos Translate `.argosmodel` packages on Android (and desktop local imports)
//! with strict ZipSlip path-traversal protection and bounded extraction limits.

use flate2::read::DeflateDecoder;
use serde::Deserialize;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_ZIP_ENTRIES: usize = 1024;
const MAX_TOTAL_EXTRACTED_BYTES: u64 = 768 * 1024 * 1024;
const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const CD_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const LFH_SIG: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];

#[derive(Debug, Clone, Deserialize)]
pub struct ArgosPackageMetadata {
    pub from_code: String,
    pub to_code: String,
    #[serde(default)]
    pub package_version: String,
    #[serde(default)]
    pub target_prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledCt2Model {
    pub from_code: String,
    pub to_code: String,
    pub model_dir: PathBuf,
    pub spm_path: PathBuf,
    pub target_prefix: String,
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let slice = buf.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Validates a relative ZIP entry path, blocking absolute paths, drive letters, and `..` traversal.
fn sanitize_zip_rel_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.starts_with('/') {
        return Err(format!("Unsafe archive entry path: `{raw}`"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains(':') {
                    return Err(format!("Unsafe archive path component: `{raw}`"));
                }
                out.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Path traversal blocked in archive entry: `{raw}`"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("Empty archive entry path: `{raw}`"));
    }
    Ok(out)
}

fn should_skip_stanza(rel: &Path) -> bool {
    rel.components().any(|c| {
        matches!(c, Component::Normal(seg) if seg.to_string_lossy().eq_ignore_ascii_case("stanza"))
    })
}

/// Extracts a ZIP archive (`.argosmodel`) safely into `dest_dir`.
/// When `skip_stanza` is true, omits the heavy Python `stanza/` directory (unused by CTranslate2).
#[allow(dead_code)]
pub fn extract_argos_zip(
    zip_path: &Path,
    dest_dir: &Path,
    skip_stanza: bool,
) -> Result<(), String> {
    extract_argos_zip_cancellable(zip_path, dest_dir, skip_stanza, None)
}

pub fn extract_argos_zip_cancellable(
    zip_path: &Path,
    dest_dir: &Path,
    skip_stanza: bool,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    check_cancel(cancel)?;
    let mut file = std::fs::File::open(zip_path)
        .map_err(|e| format!("Failed to open model archive: {e}"))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("Failed to stat model archive: {e}"))?
        .len();
    if file_len < 22 {
        return Err("Model file is too small to be a valid .argosmodel ZIP archive.".to_owned());
    }

    // Locate End of Central Directory (EOCD) within the trailing 66 KiB
    let tail_len = file_len.min(66 * 1024) as usize;
    let tail_start = file_len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))
        .map_err(|e| format!("Archive seek failed: {e}"))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)
        .map_err(|e| format!("Archive tail read failed: {e}"))?;

    let mut eocd_pos = None;
    for i in (0..=tail_len.saturating_sub(22)).rev() {
        if tail[i..i + 4] == EOCD_SIG {
            let comment_len = read_u16_le(&tail, i + 20).unwrap_or(0) as usize;
            if i + 22 + comment_len == tail_len {
                eocd_pos = Some(i);
                break;
            }
        }
    }
    let eocd_idx =
        eocd_pos.ok_or_else(|| "Invalid .argosmodel archive (missing ZIP directory).".to_owned())?;

    let total_entries = read_u16_le(&tail, eocd_idx + 10).unwrap_or(0) as usize;
    let cd_size = read_u32_le(&tail, eocd_idx + 12).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(&tail, eocd_idx + 16).unwrap_or(0) as u64;

    if total_entries == 0 || total_entries > MAX_ZIP_ENTRIES {
        return Err(format!(
            "Invalid .argosmodel archive entry count ({total_entries})."
        ));
    }
    if cd_offset + cd_size as u64 > file_len || cd_size > 16 * 1024 * 1024 {
        return Err("Corrupt .argosmodel central directory bounds.".to_owned());
    }

    file.seek(SeekFrom::Start(cd_offset))
        .map_err(|e| format!("Archive directory seek failed: {e}"))?;
    let mut cd = vec![0u8; cd_size];
    file.read_exact(&mut cd)
        .map_err(|e| format!("Archive directory read failed: {e}"))?;

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create model extraction directory: {e}"))?;

    let mut pos = 0usize;
    let mut total_extracted: u64 = 0;

    for _ in 0..total_entries {
        check_cancel(cancel)?;
        if pos + 46 > cd.len() || cd[pos..pos + 4] != CD_SIG {
            return Err("Corrupt .argosmodel central directory entry.".to_owned());
        }
        let method = read_u16_le(&cd, pos + 10).unwrap_or(0);
        let comp_size = read_u32_le(&cd, pos + 20).unwrap_or(0) as u64;
        let uncomp_size = read_u32_le(&cd, pos + 24).unwrap_or(0) as u64;
        let name_len = read_u16_le(&cd, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(&cd, pos + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(&cd, pos + 32).unwrap_or(0) as usize;
        let ext_attr = read_u32_le(&cd, pos + 38).unwrap_or(0);
        let local_offset = read_u32_le(&cd, pos + 42).unwrap_or(0) as u64;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > cd.len() {
            return Err("Truncated .argosmodel entry filename.".to_owned());
        }
        let raw_name = std::str::from_utf8(&cd[name_start..name_end])
            .map_err(|_| "Non-UTF-8 entry name in .argosmodel archive.".to_owned())?;

        pos = name_end + extra_len + comment_len;

        // Skip UNIX symlinks (mode 0o120000 in upper 16 bits of external attributes)
        let unix_mode = (ext_attr >> 16) & 0o170000;
        if unix_mode == 0o120000 {
            continue;
        }
        if raw_name.ends_with('/') {
            continue;
        }

        let rel_path = sanitize_zip_rel_path(raw_name)?;
        if skip_stanza && should_skip_stanza(&rel_path) {
            continue;
        }

        if total_extracted.saturating_add(uncomp_size) > MAX_TOTAL_EXTRACTED_BYTES {
            return Err("Model archive exceeds 768 MiB safety ceiling.".to_owned());
        }

        // Read local file header to compute exact compressed payload offset
        if local_offset + 30 > file_len {
            return Err("Corrupt .argosmodel local header offset.".to_owned());
        }
        file.seek(SeekFrom::Start(local_offset))
            .map_err(|e| format!("Archive local seek failed: {e}"))?;
        let mut lfh = [0u8; 30];
        file.read_exact(&mut lfh)
            .map_err(|e| format!("Archive local header read failed: {e}"))?;
        if lfh[0..4] != LFH_SIG {
            return Err("Corrupt .argosmodel local header signature.".to_owned());
        }
        let lfh_name_len = read_u16_le(&lfh, 26).unwrap_or(0) as u64;
        let lfh_extra_len = read_u16_le(&lfh, 28).unwrap_or(0) as u64;
        let data_offset = local_offset + 30 + lfh_name_len + lfh_extra_len;
        if data_offset.saturating_add(comp_size) > file_len {
            return Err("Corrupt .argosmodel compressed data bounds.".to_owned());
        }

        let out_path = dest_dir.join(&rel_path);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create subdir: {e}"))?;
        }
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;

        file.seek(SeekFrom::Start(data_offset))
            .map_err(|e| format!("Archive data seek failed: {e}"))?;
        let limited = (&mut file).take(comp_size);

        let copied = match method {
            0 => copy_bounded(limited, &mut out_file, MAX_TOTAL_EXTRACTED_BYTES - total_extracted, cancel)?,
            8 => {
                let decoder = DeflateDecoder::new(limited);
                copy_bounded(decoder, &mut out_file, MAX_TOTAL_EXTRACTED_BYTES - total_extracted, cancel)?
            }
            other => {
                return Err(format!(
                    "Unsupported ZIP compression method {other} in .argosmodel."
                ));
            }
        };
        total_extracted = total_extracted.saturating_add(copied);
    }

    Ok(())
}

fn copy_bounded<R: Read, W: Write>(
    mut reader: R,
    writer: &mut W,
    max_bytes: u64,
    cancel: Option<&AtomicBool>,
) -> Result<u64, String> {
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        check_cancel(cancel)?;
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Archive decompression failed: {e}"))?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written > max_bytes {
            return Err("Model archive exceeds extraction size ceiling.".to_owned());
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("Failed writing extracted model file: {e}"))?;
    }
    Ok(written)
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned())
    } else {
        Ok(())
    }
}

fn find_package_root(extracted_dir: &Path) -> Option<PathBuf> {
    if extracted_dir.join("metadata.json").is_file() {
        return Some(extracted_dir.to_path_buf());
    }
    let rd = std::fs::read_dir(extracted_dir).ok()?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("metadata.json").is_file() {
            return Some(p);
        }
    }
    None
}

fn find_spm_file(pkg_root: &Path) -> Option<PathBuf> {
    for candidate in ["sentencepiece.model", "bpe.model"] {
        let p = pkg_root.join(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Validates and atomically installs an `.argosmodel` ZIP into `app_data_dir/argos-packages/`.
pub fn install_argosmodel_archive(
    app_data_dir: &Path,
    archive_path: &Path,
    skip_stanza: bool,
) -> Result<ArgosPackageMetadata, String> {
    install_argosmodel_archive_cancellable(app_data_dir, archive_path, skip_stanza, None)
}

pub fn install_argosmodel_archive_cancellable(
    app_data_dir: &Path,
    archive_path: &Path,
    skip_stanza: bool,
    cancel: Option<&AtomicBool>,
) -> Result<ArgosPackageMetadata, String> {
    check_cancel(cancel)?;
    let pkg_root_parent = app_data_dir.join("argos-packages");
    std::fs::create_dir_all(&pkg_root_parent)
        .map_err(|e| format!("Failed to create argos-packages dir: {e}"))?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = pkg_root_parent.join(format!(".staging-{nonce}"));

    let cleanup = |p: &Path| {
        let _ = std::fs::remove_dir_all(p);
    };

    if let Err(e) = extract_argos_zip_cancellable(archive_path, &staging, skip_stanza, cancel) {
        cleanup(&staging);
        return Err(e);
    }

    let Some(extracted_pkg) = find_package_root(&staging) else {
        cleanup(&staging);
        return Err("Archive is missing Argos metadata.json.".to_owned());
    };

    let meta_raw = std::fs::read_to_string(extracted_pkg.join("metadata.json")).map_err(|e| {
        cleanup(&staging);
        format!("Failed to read metadata.json: {e}")
    })?;
    let meta: ArgosPackageMetadata = serde_json::from_str(&meta_raw).map_err(|e| {
        cleanup(&staging);
        format!("Invalid Argos metadata.json: {e}")
    })?;

    let from = meta.from_code.trim().to_ascii_lowercase();
    let to = meta.to_code.trim().to_ascii_lowercase();
    if from.is_empty() || to.is_empty() {
        cleanup(&staging);
        return Err("Argos metadata.json missing from_code or to_code.".to_owned());
    }

    let model_bin = extracted_pkg.join("model").join("model.bin");
    if !model_bin.is_file() {
        cleanup(&staging);
        return Err("Invalid .argosmodel archive: missing model/model.bin.".to_owned());
    }
    if find_spm_file(&extracted_pkg).is_none() {
        cleanup(&staging);
        return Err(
            "Invalid .argosmodel archive: missing sentencepiece.model / bpe.model.".to_owned(),
        );
    }

    let ver_clean: String = if meta.package_version.trim().is_empty() {
        "1_9".to_owned()
    } else {
        meta.package_version
            .trim()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect()
    };
    let final_name = format!("translate-{from}_{to}-{ver_clean}");
    let final_dir = pkg_root_parent.join(&final_name);

    if let Err(e) = check_cancel(cancel) {
        cleanup(&staging);
        return Err(e);
    }

    // Remove any previous version for this exact direction before moving in the new pack
    if let Ok(rd) = std::fs::read_dir(&pkg_root_parent) {
        let dir_needle = format!("{from}_{to}");
        for entry in rd.flatten() {
            let p = entry.path();
            if p == staging {
                continue;
            }
            let n = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if n.contains(&dir_needle) && p.is_dir() {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }

    if let Err(e) = std::fs::rename(&extracted_pkg, &final_dir) {
        cleanup(&staging);
        return Err(format!("Failed to finalize installed offline model: {e}"));
    }
    cleanup(&staging);

    Ok(meta)
}

/// Locates an installed CTranslate2 model directory + SentencePiece model for `(from_code, to_code)`.
pub fn find_installed_ct2_model(
    app_data_dir: &Path,
    from_code: &str,
    to_code: &str,
) -> Option<InstalledCt2Model> {
    let pkg_dir = app_data_dir.join("argos-packages");
    let rd = std::fs::read_dir(&pkg_dir).ok()?;
    let target_from = from_code.trim().to_ascii_lowercase();
    let target_to = to_code.trim().to_ascii_lowercase();

    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let meta_path = dir.join("metadata.json");
        let Ok(raw) = std::fs::read_to_string(&meta_path) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<ArgosPackageMetadata>(&raw) else {
            continue;
        };
        if meta.from_code.trim().eq_ignore_ascii_case(&target_from)
            && meta.to_code.trim().eq_ignore_ascii_case(&target_to)
        {
            let model_dir = dir.join("model");
            let spm_path = find_spm_file(&dir)?;
            if model_dir.join("model.bin").is_file() {
                return Some(InstalledCt2Model {
                    from_code: target_from,
                    to_code: target_to,
                    model_dir,
                    spm_path,
                    target_prefix: meta.target_prefix,
                });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;

    #[test]
    fn extraction_cancel_stops_between_chunks_and_prevents_install() {
        let cancel = AtomicBool::new(true);
        let root = std::env::temp_dir().join(format!("hy-argos-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let err = install_argosmodel_archive_cancellable(
            &root, &root.join("missing.argosmodel"), true, Some(&cancel),
        ).unwrap_err();
        assert_eq!(err, crate::http::DOWNLOAD_CANCELLED_ERR);
        assert!(!root.exists());

        cancel.store(false, Ordering::Relaxed);
        struct StopAfterFirstWrite<'a>(&'a AtomicBool, Vec<u8>);
        impl Write for StopAfterFirstWrite<'_> {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.1.extend_from_slice(bytes);
                self.0.store(true, Ordering::Relaxed);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let mut writer = StopAfterFirstWrite(&cancel, Vec::new());
        let bytes = vec![7u8; 128 * 1024];
        let err = copy_bounded(bytes.as_slice(), &mut writer, bytes.len() as u64, Some(&cancel)).unwrap_err();
        assert_eq!(err, crate::http::DOWNLOAD_CANCELLED_ERR);
        assert_eq!(writer.1.len(), 64 * 1024);
    }

    /// Builds a valid minimal ZIP archive in memory supporting both STORED (0) and DEFLATE (8).
    fn build_test_zip(entries: &[(&str, &[u8], u16)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();

        for &(name, data, method) in entries {
            let offset = out.len() as u32;
            let payload = if method == 8 {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data).unwrap();
                enc.finish().unwrap()
            } else {
                data.to_vec()
            };
            let name_bytes = name.as_bytes();

            // Local file header
            out.extend_from_slice(&LFH_SIG);
            out.extend_from_slice(&20u16.to_le_bytes()); // version
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unused by reader)
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&payload);

            // Central directory header
            cd.extend_from_slice(&CD_SIG);
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes()); // extra
            cd.extend_from_slice(&0u16.to_le_bytes()); // comment
            cd.extend_from_slice(&0u16.to_le_bytes()); // disk
            cd.extend_from_slice(&0u16.to_le_bytes()); // int attr
            cd.extend_from_slice(&0u32.to_le_bytes()); // ext attr
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(name_bytes);
        }

        let cd_offset = out.len() as u32;
        out.extend_from_slice(&cd);

        // EOCD
        out.extend_from_slice(&EOCD_SIG);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn installs_deflate_and_stored_argosmodel_skipping_stanza_and_resolves_paths() {
        let root = std::env::temp_dir().join(format!("hy-argos-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let zip_bytes = build_test_zip(&[
            (
                "translate-ru_en-1_9/metadata.json",
                br#"{"from_code":"ru","to_code":"en","package_version":"1.9"}"#,
                8,
            ),
            ("translate-ru_en-1_9/sentencepiece.model", b"spm-stub", 0),
            ("translate-ru_en-1_9/model/model.bin", b"ct2-weights-stub", 8),
            ("translate-ru_en-1_9/stanza/ru/tokenize.pt", b"heavy-python-stanza", 0),
        ]);
        let zip_path = root.join("translate-ru_en-1_9.argosmodel");
        std::fs::write(&zip_path, &zip_bytes).unwrap();

        let meta = install_argosmodel_archive(&root, &zip_path, true).unwrap();
        assert_eq!(meta.from_code, "ru");
        assert_eq!(meta.to_code, "en");

        let found = find_installed_ct2_model(&root, "ru", "en").expect("model should resolve");
        assert!(found.model_dir.join("model.bin").is_file());
        assert!(found.spm_path.is_file());
        // Heavy stanza/ directory must be skipped when skip_stanza == true
        assert!(!found.model_dir.parent().unwrap().join("stanza").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn blocks_zipslip_traversal_and_cleans_staging() {
        let root = std::env::temp_dir().join(format!("hy-argos-slip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let evil_zip = build_test_zip(&[("../../evil.txt", b"pwned", 0)]);
        let zip_path = root.join("evil.argosmodel");
        std::fs::write(&zip_path, &evil_zip).unwrap();

        let err = install_argosmodel_archive(&root, &zip_path, true).unwrap_err();
        assert!(err.contains("traversal"), "got: {err}");
        let remaining: Vec<_> = std::fs::read_dir(root.join("argos-packages"))
            .unwrap()
            .flatten()
            .collect();
        assert!(remaining.is_empty(), "staging must be cleaned on failure");

        let _ = std::fs::remove_dir_all(&root);
    }
}
