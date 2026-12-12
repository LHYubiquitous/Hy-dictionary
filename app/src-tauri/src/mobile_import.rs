//! Sandboxed mobile dictionary import (`app_data_dir/dictionaries/<slug>/`).
//!
//! On iOS (Files security-scoped URLs) and Android (Storage Access Framework `content://` URIs),
//! user-selected files only carry temporary access permissions and sibling `.mdd` files are not
//! automatically readable by path. Copying imported `.mdx` and optional companion `.mdd`/`.css`
//! files into the app's private data directory guarantees offline lookups and persistent `.aaidx`
//! indexes survive restarts.

use hy_core::catalog::{self, Catalog, ImportError, Source};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const ALLOWED_COMPANION_EXTS: &[&str] = &[
    "mdd", "css", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ttf", "otf", "woff", "woff2",
    "mp3", "m4a", "wav", "ogg", "idx", "dict", "dz", "gz", "syn",
];

fn is_supported_primary_filename(name: &str) -> bool {
    hy_core::catalog::SourceFormat::from_path(Path::new(name)).is_some()
}

fn companion_suffix(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    for compound in ["dict.dz", "idx.gz"] {
        if lower.ends_with(&format!(".{compound}")) {
            return Some(compound.to_owned());
        }
    }
    extension_lower(name)
}

/// Extracts a safe single-segment filename from a local path, `file://` URL, or Android
/// `content://` URI (percent-decoding `%2F`, `%3A`, `%20`, etc.). Rejects traversal segments.
pub fn sanitize_import_filename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip query / fragment if URL
    let no_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let decoded = crate::mobile_bridge::percent_decode_query(no_query);
    // Android SAF URIs often look like `content://.../document/primary:Download/Oxford.mdx`
    let last_segment = decoded
        .rsplit(['/', '\\', ':'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if last_segment.is_empty()
        || last_segment == "."
        || last_segment == ".."
        || last_segment.contains('\0')
    {
        return None;
    }
    let clean: String = last_segment
        .chars()
        .filter(|&c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let clean = clean.trim().trim_matches('.').to_owned();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Resolves a safe import filename, querying Android's `ContentResolver` (`DISPLAY_NAME`) first
/// for opaque `content://` URIs (e.g. MIUI File Manager `content://.../document/12345`) before
/// falling back to parsing the URI string itself.
pub fn resolve_import_filename_with<R>(raw: &str, resolve_name: &mut R) -> Option<String>
where
    R: FnMut(&str) -> Option<String>,
{
    if raw.trim().starts_with("content://") {
        if let Some(display_name) = resolve_name(raw) {
            if let Some(clean) = sanitize_import_filename(&display_name) {
                return Some(clean);
            }
        }
    }
    sanitize_import_filename(raw)
}

/// Separates a multi-select list of picked paths / `content://` URIs into `(mdx_uri, extra_uris)`
/// using real display names where available so opaque Android SAF URIs work reliably.
pub fn partition_picked_files_with<R>(
    paths: &[String],
    resolve_name: &mut R,
) -> Result<(String, Vec<String>), String>
where
    R: FnMut(&str) -> Option<String>,
{
    let mut primary_idx: Option<usize> = None;
    for (idx, p) in paths.iter().enumerate() {
        if let Some(name) = resolve_import_filename_with(p, resolve_name) {
            if is_supported_primary_filename(&name) {
                primary_idx = Some(idx);
                break;
            }
        }
    }
    let Some(found) = primary_idx else {
        return Err(
            "Please select an .mdx, StarDict .ifo (with .idx/.dict.dz), Lingvo .dsl/.dsl.dz/.dsl.gz, or .csv/.tsv/.json/.hydict glossary file."
                .to_owned(),
        );
    };
    let primary = paths[found].clone();
    let extras = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| if i == found { None } else { Some(p.clone()) })
        .collect();
    Ok((primary, extras))
}

/// Generates a filesystem-safe directory slug from a dictionary stem.
fn make_dir_slug(stem: &str) -> String {
    let mut slug = String::new();
    for ch in stem.chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
            slug.push(ch);
        } else if ch.is_whitespace() || ch == '.' {
            if !slug.ends_with('-') && !slug.is_empty() {
                slug.push('-');
            }
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        "dictionary".to_owned()
    } else {
        slug
    }
}

fn extension_lower(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn stream_copy_to_file<R: Read>(reader: R, dest: &Path) -> Result<u64, String> {
    stream_copy_to_file_cancellable(reader, dest, None)
}

fn check_import_cancel(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned())
    } else {
        Ok(())
    }
}

fn stream_copy_to_file_cancellable<R: Read>(reader: R, dest: &Path, cancel: Option<&AtomicBool>) -> Result<u64, String> {
    check_import_cancel(cancel)?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    let mut buf_r = BufReader::with_capacity(128 * 1024, reader);
    let out = std::fs::File::create(dest).map_err(|e| format!("Failed to create {}: {e}", dest.display()))?;
    let mut buf_w = BufWriter::with_capacity(128 * 1024, out);
    let mut bytes = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        check_import_cancel(cancel)?;
        let count = buf_r.read(&mut buf).map_err(|e| format!("Failed to read dictionary data: {e}"))?;
        if count == 0 { break; }
        buf_w.write_all(&buf[..count]).map_err(|e| format!("Failed to copy dictionary data: {e}"))?;
        bytes += count as u64;
    }
    buf_w.flush().map_err(|e| format!("Failed to flush dictionary data: {e}"))?;
    check_import_cancel(cancel)?;
    Ok(bytes)
}

/// Opens a picked file (local path, `file://` URL, or Android `content://` URI) read-only via
/// `tauri-plugin-fs` so iOS security-scoped bookmarks and Android ContentResolver URIs both work.
pub fn open_picked_file(app: &tauri::AppHandle, raw_uri_or_path: &str) -> Result<std::fs::File, String> {
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    let fp = if raw_uri_or_path.starts_with("content://") || raw_uri_or_path.starts_with("file://") {
        let url = tauri::Url::parse(raw_uri_or_path)
            .map_err(|e| format!("Invalid file URI `{raw_uri_or_path}`: {e}"))?;
        FilePath::Url(url)
    } else {
        FilePath::Path(PathBuf::from(raw_uri_or_path))
    };
    let mut opts = OpenOptions::new();
    opts.read(true);
    app.fs()
        .open(fp, opts)
        .map_err(|e| format!("Cannot open selected file: {e}"))
}

/// Copies an `.mdx` and optional companion `.mdd`/`.css`/asset files into a validated,
/// persistent directory inside `app_data_dir/dictionaries/<slug>/`.
///
/// The `open_fn` abstraction allows both live Tauri `FsExt` imports and unit tests with local files.
pub fn stage_and_install_managed<F>(
    app_data_dir: &Path,
    existing_catalog: &Catalog,
    mdx_uri_or_path: &str,
    extra_uris_or_paths: &[String],
    open_fn: F,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
{
    stage_and_install_managed_with_resolver(
        app_data_dir,
        existing_catalog,
        mdx_uri_or_path,
        extra_uris_or_paths,
        open_fn,
        |u| crate::mobile_bridge::resolve_display_name(u),
    )
}

pub fn stage_and_install_managed_cancellable<F>(
    app_data_dir: &Path,
    existing_catalog: &Catalog,
    mdx_uri_or_path: &str,
    extra_uris_or_paths: &[String],
    cancel: Option<&AtomicBool>,
    open_fn: F,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
{
    stage_and_install_managed_with_resolver_cancellable(
        app_data_dir, existing_catalog, mdx_uri_or_path, extra_uris_or_paths,
        cancel, open_fn, |u| crate::mobile_bridge::resolve_display_name(u),
    )
}

pub fn stage_and_install_managed_with_resolver<F, R>(
    app_data_dir: &Path,
    existing_catalog: &Catalog,
    mdx_uri_or_path: &str,
    extra_uris_or_paths: &[String],
    open_fn: F,
    resolve_name: R,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
    R: FnMut(&str) -> Option<String>,
{
    stage_and_install_managed_with_resolver_cancellable(
        app_data_dir, existing_catalog, mdx_uri_or_path, extra_uris_or_paths,
        None, open_fn, resolve_name,
    )
}

pub fn stage_and_install_managed_with_resolver_cancellable<F, R>(
    app_data_dir: &Path,
    existing_catalog: &Catalog,
    mdx_uri_or_path: &str,
    extra_uris_or_paths: &[String],
    cancel: Option<&AtomicBool>,
    mut open_fn: F,
    mut resolve_name: R,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
    R: FnMut(&str) -> Option<String>,
{
    check_import_cancel(cancel)?;
    let raw_name = resolve_import_filename_with(mdx_uri_or_path, &mut resolve_name)
        .ok_or_else(|| "Selected file has an invalid filename.".to_owned())?;
    if !is_supported_primary_filename(&raw_name) {
        return Err(ImportError::NotMdx.to_string());
    }
    let primary_fmt = hy_core::catalog::SourceFormat::from_path(Path::new(&raw_name));
    let stem = Path::new(&raw_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dictionary")
        .to_owned();

    let dicts_root = app_data_dir.join("dictionaries");
    std::fs::create_dir_all(&dicts_root)
        .map_err(|e| format!("Failed to prepare dictionaries directory: {e}"))?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_dir = dicts_root.join(format!(".staging-{nonce}"));
    std::fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Failed to create staging directory: {e}"))?;

    let cleanup = |dir: &Path| {
        let _ = std::fs::remove_dir_all(dir);
    };

    let staged_mdx = staging_dir.join(&raw_name);
    let mdx_file = match open_fn(mdx_uri_or_path) {
        Ok(f) => f,
        Err(e) => {
            cleanup(&staging_dir);
            return Err(e);
        }
    };
    let mdx_bytes = match stream_copy_to_file_cancellable(mdx_file, &staged_mdx, cancel) {
        Ok(n) => n,
        Err(e) => {
            cleanup(&staging_dir);
            return Err(e);
        }
    };

    // Copy any user-selected companion files (.mdd, .css, images, fonts, or StarDict .idx/.dict.dz).
    for extra in extra_uris_or_paths {
        if let Err(e) = check_import_cancel(cancel) {
            cleanup(&staging_dir);
            return Err(e);
        }
        let Some(fname) = resolve_import_filename_with(extra, &mut resolve_name) else {
            continue;
        };
        let Some(ext) = extension_lower(&fname) else {
            continue;
        };
        if !ALLOWED_COMPANION_EXTS.contains(&ext.as_str()) {
            continue;
        }
        // Align companion stems so `hy_core::catalog::inspect` pairs `.mdd` or StarDict siblings automatically.
        let target_name = if ext == "mdd" {
            format!("{stem}.mdd")
        } else if primary_fmt == Some(hy_core::catalog::SourceFormat::StarDict) {
            match companion_suffix(&fname).as_deref() {
                Some(suf @ ("idx" | "idx.gz" | "dict" | "dict.dz" | "syn")) => {
                    format!("{stem}.{suf}")
                }
                _ => fname,
            }
        } else {
            fname
        };
        if let Ok(f) = open_fn(extra) {
            if let Err(e) = stream_copy_to_file_cancellable(f, &staging_dir.join(&target_name), cancel) {
                cleanup(&staging_dir);
                return Err(e);
            }
        }
    }

    // Validate MDX (and paired MDD if copied) before committing into the managed folder.
    let inspected = match catalog::inspect(&staged_mdx) {
        Ok(src) => src,
        Err(e) => {
            cleanup(&staging_dir);
            return Err(e.to_string());
        }
    };
    if let Err(e) = check_import_cancel(cancel) {
        cleanup(&staging_dir);
        return Err(e);
    }

    // Detect duplicate imports in managed storage (same dictionary name + entry count + file size).
    let already_exists = existing_catalog.sources().iter().any(|s| {
        s.name.eq_ignore_ascii_case(&inspected.name)
            && s.entry_count == inspected.entry_count
            && std::fs::metadata(&s.mdx).is_ok_and(|m| m.len() == mdx_bytes)
    });
    if already_exists {
        cleanup(&staging_dir);
        return Err(ImportError::AlreadyImported.to_string());
    }

    // Pick a unique final directory name under `app_data_dir/dictionaries/`.
    let base_slug = make_dir_slug(&stem);
    let mut final_dir = dicts_root.join(&base_slug);
    let mut suffix = 2u32;
    while final_dir.exists() {
        final_dir = dicts_root.join(format!("{base_slug}-{suffix}"));
        suffix += 1;
    }

    if let Err(e) = check_import_cancel(cancel) {
        cleanup(&staging_dir);
        return Err(e);
    }

    if let Err(e) = std::fs::rename(&staging_dir, &final_dir) {
        cleanup(&staging_dir);
        return Err(format!("Failed to finalize dictionary storage: {e}"));
    }

    let final_mdx = final_dir.join(&raw_name);
    let source = catalog::inspect(&final_mdx).map_err(|e| {
        cleanup(&final_dir);
        e.to_string()
    })?;
    if let Err(e) = check_import_cancel(cancel) {
        cleanup(&final_dir);
        return Err(e);
    }
    Ok(source)
}

/// Copies companion `.mdd` or `.css`/font files into an existing source's directory
/// (primarily for mobile where users may pick `.mdd` in a second step) and re-inspects it.
pub fn attach_companions_to_dir<F>(
    source_mdx: &Path,
    extra_uris_or_paths: &[String],
    open_fn: F,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
{
    attach_companions_to_dir_with_resolver(source_mdx, extra_uris_or_paths, open_fn, |u| {
        crate::mobile_bridge::resolve_display_name(u)
    })
}

pub fn attach_companions_to_dir_with_resolver<F, R>(
    source_mdx: &Path,
    extra_uris_or_paths: &[String],
    mut open_fn: F,
    mut resolve_name: R,
) -> Result<Source, String>
where
    F: FnMut(&str) -> Result<std::fs::File, String>,
    R: FnMut(&str) -> Option<String>,
{
    let dir = source_mdx
        .parent()
        .ok_or_else(|| "Source has no parent directory".to_owned())?;
    let stem = source_mdx
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dictionary");

    let mut copied_any = false;
    let mut copied_mdd: Option<PathBuf> = None;
    for extra in extra_uris_or_paths {
        let Some(fname) = resolve_import_filename_with(extra, &mut resolve_name) else {
            continue;
        };
        let Some(ext) = extension_lower(&fname) else {
            continue;
        };
        if !ALLOWED_COMPANION_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let dest_name = if ext == "mdd" {
            format!("{stem}.mdd")
        } else {
            fname
        };
        let dest = dir.join(&dest_name);
        let file = open_fn(extra)?;
        stream_copy_to_file(file, &dest)?;
        if ext == "mdd" {
            copied_mdd = Some(dest);
        }
        copied_any = true;
    }

    if !copied_any {
        return Err("No supported companion files selected (.mdd, .css, images, or fonts).".to_owned());
    }

    match catalog::inspect(source_mdx) {
        Ok(src) => Ok(src),
        Err(e) => {
            // Roll back a corrupt newly-copied .mdd so the working .mdx stays intact.
            if let Some(bad_mdd) = copied_mdd {
                let _ = std::fs::remove_file(bad_mdd);
            }
            Err(e.to_string())
        }
    }
}

/// Removes private managed dictionary files when a source lives inside `app_data_dir/dictionaries/`.
/// Never deletes user-owned files outside the app sandbox (e.g. desktop path references).
pub fn cleanup_managed_source_files(app_data_dir: &Path, mdx_path: &Path) {
    let managed_root = app_data_dir.join("dictionaries");
    let Ok(canon_root) = std::fs::canonicalize(&managed_root) else {
        return;
    };
    let Some(parent) = mdx_path.parent() else {
        return;
    };
    let Ok(canon_parent) = std::fs::canonicalize(parent) else {
        return;
    };
    if canon_parent.starts_with(&canon_root) && canon_parent != canon_root {
        let _ = std::fs::remove_dir_all(&canon_parent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_copy_cancel_stops_between_chunks() {
        struct StopReader<'a> {
            inner: std::io::Cursor<Vec<u8>>,
            flag: &'a AtomicBool,
            reads: usize,
        }
        impl Read for StopReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let count = self.inner.read(buf)?;
                self.reads += 1;
                if self.reads == 1 { self.flag.store(true, Ordering::Relaxed); }
                Ok(count)
            }
        }
        let root = std::env::temp_dir().join(format!("hy-import-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let flag = AtomicBool::new(false);
        let reader = StopReader { inner: std::io::Cursor::new(vec![1; 256 * 1024]), flag: &flag, reads: 0 };
        let err = stream_copy_to_file_cancellable(reader, &root.join("partial.bin"), Some(&flag)).unwrap_err();
        assert_eq!(err, crate::http::DOWNLOAD_CANCELLED_ERR);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extracts_safe_filenames_from_android_and_ios_uris() {
        assert_eq!(
            sanitize_import_filename(
                "content://com.android.externalstorage.documents/document/primary%3ADownload%2FMy%20Dict.mdx"
            ),
            Some("My Dict.mdx".to_owned())
        );
        assert_eq!(
            sanitize_import_filename("file:///private/var/mobile/Containers/Oxford9.mdd"),
            Some("Oxford9.mdd".to_owned())
        );
        assert_eq!(sanitize_import_filename("../.."), None);
        assert_eq!(sanitize_import_filename("   "), None);
    }

    #[test]
    fn rejects_non_mdx_and_cleans_up_corrupt_staging() {
        let root = std::env::temp_dir().join(format!("hy-mob-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("picked");
        let app_dir = root.join("appdata");
        std::fs::create_dir_all(&src_dir).unwrap();
        let bad_mdx = src_dir.join("broken.mdx");
        std::fs::write(&bad_mdx, b"not a valid mdx").unwrap();

        let catalog = Catalog::default();
        let err = stage_and_install_managed(
            &app_dir,
            &catalog,
            bad_mdx.to_str().unwrap(),
            &[],
            |p| std::fs::File::open(p).map_err(|e| e.to_string()),
        )
        .unwrap_err();
        assert!(err.contains("damaged or unsupported"), "got: {err}");

        // Staging folder must be cleaned up after failure.
        let remaining: Vec<_> = std::fs::read_dir(app_dir.join("dictionaries"))
            .unwrap()
            .flatten()
            .collect();
        assert!(remaining.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_deletes_managed_dir_but_never_user_desktop_files() {
        let root = std::env::temp_dir().join(format!("hy-mob-clean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app_dir = root.join("appdata");
        let managed_dir = app_dir.join("dictionaries").join("oxford");
        let external_dir = root.join("desktop_docs");
        std::fs::create_dir_all(&managed_dir).unwrap();
        std::fs::create_dir_all(&external_dir).unwrap();

        let managed_mdx = managed_dir.join("oxford.mdx");
        let external_mdx = external_dir.join("oxford.mdx");
        std::fs::write(&managed_mdx, b"stub").unwrap();
        std::fs::write(&external_mdx, b"stub").unwrap();

        cleanup_managed_source_files(&app_dir, &managed_mdx);
        assert!(!managed_dir.exists(), "managed copy must be removed");

        cleanup_managed_source_files(&app_dir, &external_mdx);
        assert!(external_mdx.exists(), "external user file must never be deleted");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolves_opaque_android_saf_numeric_uris_via_content_resolver() {
        let uris = vec![
            "content://com.android.providers.downloads.documents/document/1002".to_owned(),
            "content://com.android.providers.downloads.documents/document/1001".to_owned(),
            "content://com.android.providers.downloads.documents/document/1003".to_owned(),
        ];
        let mut resolver = |u: &str| match u {
            "content://com.android.providers.downloads.documents/document/1001" => {
                Some("Oxford9.mdx".to_owned())
            }
            "content://com.android.providers.downloads.documents/document/1002" => {
                Some("Oxford9.mdd".to_owned())
            }
            "content://com.android.providers.downloads.documents/document/1003" => {
                Some("oalecd9.css".to_owned())
            }
            _ => None,
        };
        let (mdx, extras) = partition_picked_files_with(&uris, &mut resolver).unwrap();
        assert_eq!(
            mdx,
            "content://com.android.providers.downloads.documents/document/1001"
        );
        assert_eq!(extras.len(), 2);
    }

    #[test]
    fn imports_dsl_and_dsl_dz_via_managed_storage_and_saf_uris() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;

        let uris = vec![
            "content://com.android.providers.downloads.documents/document/2002".to_owned(),
            "content://com.android.providers.downloads.documents/document/2001".to_owned(),
        ];
        let mut resolver = |u: &str| match u {
            "content://com.android.providers.downloads.documents/document/2001" => {
                Some("RussianChinese.dsl.dz".to_owned())
            }
            "content://com.android.providers.downloads.documents/document/2002" => {
                Some("notes.txt".to_owned())
            }
            _ => None,
        };
        let (primary, extras) = partition_picked_files_with(&uris, &mut resolver).unwrap();
        assert_eq!(
            primary,
            "content://com.android.providers.downloads.documents/document/2001"
        );
        assert_eq!(extras.len(), 1);

        let root = std::env::temp_dir().join(format!("hy-mob-dsl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src_dir = root.join("picked");
        let app_dir = root.join("appdata");
        std::fs::create_dir_all(&src_dir).unwrap();

        let dsl_body = "#NAME \"RU-ZH Mobile DSL\"\nприве́т\n\t[m1][p]сущ.[/p] [trn]你好[/trn][/m]\n";
        let dsl_gz = src_dir.join("ru-zh.dsl.dz");
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(dsl_body.as_bytes()).unwrap();
        std::fs::write(&dsl_gz, enc.finish().unwrap()).unwrap();

        let mut catalog = Catalog::default();
        let installed = stage_and_install_managed(
            &app_dir,
            &catalog,
            dsl_gz.to_str().unwrap(),
            &[],
            |p| std::fs::File::open(p).map_err(|e| e.to_string()),
        )
        .unwrap();
        assert_eq!(installed.format, hy_core::catalog::SourceFormat::Dsl);
        assert_eq!(installed.name, "RU-ZH Mobile DSL");
        assert_eq!(installed.entry_count, 1);

        let dict = hy_core::Dictionary::open(&installed.mdx).unwrap();
        assert_eq!(dict.lookup("Привет").unwrap()[0].headword, "приве́т");

        catalog.add(installed).unwrap();

        // Duplicate managed import must be rejected.
        let dup_err = stage_and_install_managed(
            &app_dir,
            &catalog,
            dsl_gz.to_str().unwrap(),
            &[],
            |p| std::fs::File::open(p).map_err(|e| e.to_string()),
        )
        .unwrap_err();
        assert!(dup_err.contains("already imported"), "got: {dup_err}");

        // Corrupt `.dsl.gz` must fail and leave no staging folder behind.
        let bad_gz = src_dir.join("broken.dsl.gz");
        std::fs::write(&bad_gz, b"\x1f\x8b\x08\x00corrupt").unwrap();
        let bad_err = stage_and_install_managed(
            &app_dir,
            &catalog,
            bad_gz.to_str().unwrap(),
            &[],
            |p| std::fs::File::open(p).map_err(|e| e.to_string()),
        )
        .unwrap_err();
        assert!(bad_err.contains("damaged or unsupported"), "got: {bad_err}");

        let staging_left: Vec<_> = std::fs::read_dir(app_dir.join("dictionaries"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".staging-"))
            .collect();
        assert!(staging_left.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }
}
