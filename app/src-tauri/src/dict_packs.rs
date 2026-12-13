//! Open-Source & Domain Dictionary Pack Center (`OD-02` / `OD-03`).
//!
//! Manages:
//! - Auto-registration of the bundled MIT starter dictionary (`Hy-Core Open English-Chinese · MIT`)
//!   on first launch at lowest default priority so user-imported MDX dictionaries rank higher.
//! - Curated Open Dictionary Pack manifest (embedded fallback + optional remote refresh).
//! - Streaming downloads with progress reporting, pinned SHA-256 or constrained upstream validation, atomic staging
//!   under `app_data_dir/dictionaries/packs/<id>/`, clean rollback on error, and clean uninstall.

use hy_core::catalog::{self, Catalog, Source};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const STARTER_PACK_ID: &str = "hy-starter-en-zh";
const MAX_PACK_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const CEDICT_URL: &str =
    "https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz";
const EMBEDDED_MANIFEST_JSON: &str = include_str!("../resources/open_packs_manifest.json");

// Android bundle resources live inside the APK. They are not filesystem paths, and
// the Android asset packager expands .gz assets, so preserve the original bytes in
// the native library and materialize them once in the app's private data directory.
#[cfg(target_os = "android")]
pub fn materialize_android_bundled_resources(app_data_dir: &Path) -> Result<PathBuf, String> {
    const PACKS: &[(&str, &[u8])] = &[
        ("starter-en-zh.hydict.tsv.gz", include_bytes!("../resources/starter-en-zh.hydict.tsv.gz")),
        ("packs/cs-terms.hydict.tsv.gz", include_bytes!("../resources/packs/cs-terms.hydict.tsv.gz")),
        ("packs/de-zh-core.hydict.tsv.gz", include_bytes!("../resources/packs/de-zh-core.hydict.tsv.gz")),
        ("packs/de-zh-full.hydict.tsv.gz", include_bytes!("../resources/packs/de-zh-full.hydict.tsv.gz")),
        ("packs/finance-core.hydict.tsv.gz", include_bytes!("../resources/packs/finance-core.hydict.tsv.gz")),
        ("packs/handedict.u8", include_bytes!("../resources/packs/handedict.u8")),
        ("packs/law-core.hydict.tsv.gz", include_bytes!("../resources/packs/law-core.hydict.tsv.gz")),
        ("packs/math-stats.hydict.tsv.gz", include_bytes!("../resources/packs/math-stats.hydict.tsv.gz")),
        ("packs/medicine-core.hydict.tsv.gz", include_bytes!("../resources/packs/medicine-core.hydict.tsv.gz")),
        ("packs/ml-ai.hydict.tsv.gz", include_bytes!("../resources/packs/ml-ai.hydict.tsv.gz")),
        ("packs/ru-zh-core.hydict.tsv.gz", include_bytes!("../resources/packs/ru-zh-core.hydict.tsv.gz")),
    ];
    let root = app_data_dir.join("bundled-resources");
    for (name, bytes) in PACKS {
        let path = root.join("resources").join(name);
        if std::fs::read(&path).ok().as_deref() != Some(*bytes) {
            crate::platform::atomic_write(&path, bytes)?;
        }
    }
    Ok(root)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub catalog_revision: u64,
    #[serde(default)]
    pub remote_manifest_url: Option<String>,
    #[serde(default)]
    pub packs: Vec<PackSpec>,
}

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub domain: String,
    pub format: String,
    pub filename: String,
    #[serde(default)]
    pub bundled_resource: Option<String>,
    pub entry_count: u64,
    pub size_bytes: u64,
    pub license: String,
    pub attribution_url: String,
    pub download_url: String,
    pub sha256: String,
}

// Only the official, mutable MDBG export may use structural validation instead of a
// byte pin. A remote manifest cannot grant this exception to another URL or pack.
fn is_mutable_cedict(pack: &PackSpec) -> bool {
    pack.id == "cc-cedict"
        && pack.download_url == CEDICT_URL
        && pack.format == "cedict"
        && pack.filename == "cedict_ts.u8.gz"
        && pack.license == "CC BY-SA 4.0"
        && pack.bundled_resource.is_none()
}

fn verify_pack_digest(pack: &PackSpec, actual_sha: &str) -> Result<(), String> {
    if is_mutable_cedict(pack) {
        // The official export is checked structurally below, including gzip integrity.
        return Ok(());
    }
    let expected_sha = pack.sha256.trim().to_ascii_lowercase();
    if !is_valid_sha256_hex(&expected_sha) {
        return Err("Pack manifest is missing a valid SHA-256 checksum".to_owned());
    }
    if actual_sha != expected_sha {
        return Err(format!(
            "SHA-256 verification failed for `{}` (expected {expected_sha}, got {actual_sha})",
            pack.id
        ));
    }
    Ok(())
}

fn validate_mutable_cedict(path: &Path) -> Result<u64, String> {
    use std::io::Read;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if !(3_000_000..=8_000_000).contains(&size) {
        return Err(format!("CC-CEDICT compressed size outside expected range: {size}"));
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .take(96 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("CC-CEDICT gzip or UTF-8 validation failed: {e}"))?;
    if text.len() > 96 * 1024 * 1024 {
        return Err("CC-CEDICT uncompressed size exceeds 96 MiB".to_owned());
    }
    validate_mutable_cedict_text(&text)
}

fn validate_mutable_cedict_text(text: &str) -> Result<u64, String> {
    let header = text.lines().take(32).collect::<Vec<_>>().join("\n");
    if !header.contains("# CC-CEDICT")
        || !header.contains("Published by MDBG")
        || !header.contains("Creative Commons Attribution-ShareAlike 4.0")
    {
        return Err("CC-CEDICT source or license header is missing".to_owned());
    }
    let mut count = 0u64;
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        let (heads, rest) = line.split_once(" [").ok_or("Invalid CC-CEDICT entry head")?;
        let mut words = heads.split_whitespace();
        if words.next().is_none() || words.next().is_none() || words.next().is_some() {
            return Err("Invalid CC-CEDICT traditional/simplified headwords".to_owned());
        }
        let (pinyin, definition) = rest
            .split_once("] /")
            .ok_or("Invalid CC-CEDICT entry syntax")?;
        if pinyin.is_empty() || !definition.ends_with('/') || definition.len() < 2 {
            return Err("Invalid CC-CEDICT pinyin or definition".to_owned());
        }
        count += 1;
    }
    if !(120_000..=160_000).contains(&count) {
        return Err(format!("CC-CEDICT entry count outside expected range: {count}"));
    }
    Ok(count)
}

#[derive(Debug, Clone, Serialize)]
pub struct PackStatusDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub domain: String,
    pub format: String,
    pub entry_count: u64,
    pub size_bytes: u64,
    pub license: String,
    pub attribution_url: String,
    pub download_url: String,
    pub sha256: String,
    pub installed: bool,
    pub source_id: Option<u32>,
    pub bundled_available: bool,
    pub installable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackProgressEvent {
    pub pack_id: String,
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub message: String,
}

/// Pure-Rust FIPS 180-4 SHA-256 implementation (zero extra crate dependencies).
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const H0: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    pub fn new() -> Self {
        Self {
            state: Self::H0,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bits: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) << 3);
        if self.buffer_len > 0 {
            let need = 64 - self.buffer_len;
            if data.len() < need {
                self.buffer[self.buffer_len..self.buffer_len + data.len()].copy_from_slice(data);
                self.buffer_len += data.len();
                return;
            }
            self.buffer[self.buffer_len..64].copy_from_slice(&data[..need]);
            let block = self.buffer;
            self.compress(&block);
            self.buffer_len = 0;
            data = &data[need..];
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    pub fn finalize_hex(mut self) -> String {
        let mut pad = [0u8; 64];
        pad[0] = 0x80;
        let pad_len = if self.buffer_len < 56 {
            56 - self.buffer_len
        } else {
            120 - self.buffer_len
        };
        let total_bits = self.total_bits;
        if pad_len <= 64 {
            self.update(&pad[..pad_len]);
        } else {
            self.update(&pad[..64]);
            self.update(&[0u8; 64][..pad_len - 64]);
        }
        self.update(&total_bits.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }

    #[cfg(test)]
    pub fn hash_bytes(bytes: &[u8]) -> String {
        let mut h = Self::new();
        h.update(bytes);
        h.finalize_hex()
    }

    pub fn hash_file(path: &Path) -> Result<String, String> {
        let mut f = std::fs::File::open(path).map_err(|e| format!("open for sha256 failed: {e}"))?;
        let mut h = Self::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("read for sha256 failed: {e}"))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(h.finalize_hex())
    }
}

pub fn is_valid_pack_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn embedded_manifest() -> PackManifest {
    serde_json::from_str(EMBEDDED_MANIFEST_JSON).unwrap_or(PackManifest {
        schema_version: 1,
        catalog_revision: 0,
        remote_manifest_url: None,
        packs: Vec::new(),
    })
}

fn manifest_cache_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("open_packs_manifest_cache.json")
}

/// Loads cached remote manifest if valid, merging with embedded fallback so bundled packs remain available.
pub fn load_manifest(app_data_dir: &Path) -> PackManifest {
    let embedded = embedded_manifest();
    let cache_path = manifest_cache_path(app_data_dir);
    let Ok(text) = std::fs::read_to_string(&cache_path) else {
        return embedded;
    };
    let Ok(cached) = serde_json::from_str::<PackManifest>(&text) else {
        return embedded;
    };
    if cached.packs.is_empty() {
        return embedded;
    }
    if cached.catalog_revision < embedded.catalog_revision {
        return embedded;
    }
    // Preserve bundled_resource pointers from embedded manifest when IDs match.
    let mut merged = cached;
    for pack in &mut merged.packs {
        if pack.bundled_resource.is_none() {
            if let Some(emb) = embedded.packs.iter().find(|e| e.id == pack.id) {
                pack.bundled_resource = emb.bundled_resource.clone();
            }
        }
    }
    for emb in embedded.packs {
        if !merged.packs.iter().any(|p| p.id == emb.id) {
            merged.packs.push(emb);
        }
    }
    merged
}

/// Refreshes the open-source pack catalog manifest from GitHub Releases (or override URL).
pub fn refresh_manifest(
    app_data_dir: &Path,
    url_override: Option<&str>,
) -> Result<PackManifest, String> {
    let base = embedded_manifest();
    let url = url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(base.remote_manifest_url.as_deref())
        .ok_or_else(|| "No remote pack manifest URL configured".to_owned())?;
    let no_proxy = crate::http::is_local_or_lan_endpoint(url);
    let resp = crate::http::get_bytes(url, &[("Accept", "application/json")], 15, no_proxy)?;
    if !resp.is_success() {
        return Err(format!("Manifest refresh failed with HTTP {}", resp.status));
    }
    let parsed: PackManifest = serde_json::from_slice(&resp.body)
        .map_err(|e| format!("Invalid remote pack manifest JSON: {e}"))?;
    if parsed.packs.is_empty() {
        return Err("Remote pack manifest contains no packs".to_owned());
    }
    for p in &parsed.packs {
        if !is_valid_pack_id(&p.id) || p.license.trim().is_empty() {
            return Err(format!("Remote manifest has invalid pack entry `{}`", p.id));
        }
    }
    let serialized = serde_json::to_string_pretty(&parsed).map_err(|e| e.to_string())?;
    crate::platform::atomic_write(&manifest_cache_path(app_data_dir), serialized.as_bytes())?;
    Ok(load_manifest(app_data_dir))
}

/// Resolves a bundled resource file across macOS/Windows/Linux/iOS/Android runtime layouts
/// and local `cargo test` / dev runs.
pub fn resolve_bundled_resource(resource_dir: Option<&Path>, rel_path: &str) -> Option<PathBuf> {
    if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.starts_with('\\') {
        return None;
    }
    if let Some(rdir) = resource_dir {
        let p1 = rdir.join("resources").join(rel_path);
        if p1.is_file() {
            return Some(p1);
        }
        let p2 = rdir.join(rel_path);
        if p2.is_file() {
            return Some(p2);
        }
    }
    let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join(rel_path);
    if dev.is_file() {
        return Some(dev);
    }
    None
}

pub fn list_pack_statuses(
    app_data_dir: &Path,
    resource_dir: Option<&Path>,
    catalog: &Catalog,
) -> Vec<PackStatusDto> {
    let manifest = load_manifest(app_data_dir);
    manifest
        .packs
        .into_iter()
        .map(|p| {
            let installed_src = catalog.find_by_pack_id(&p.id);
            let bundled_available = p
                .bundled_resource
                .as_deref()
                .and_then(|rel| resolve_bundled_resource(resource_dir, rel))
                .is_some();
            let has_verified_remote = !p.download_url.trim().is_empty()
                && (is_valid_sha256_hex(p.sha256.trim()) || is_mutable_cedict(&p));
            PackStatusDto {
                id: p.id,
                name: p.name,
                description: p.description,
                domain: p.domain,
                format: p.format,
                entry_count: p.entry_count,
                size_bytes: p.size_bytes,
                license: p.license,
                attribution_url: p.attribution_url,
                download_url: p.download_url,
                sha256: p.sha256,
                installed: installed_src.is_some(),
                source_id: installed_src.map(|s| s.id),
                bundled_available,
                installable: bundled_available || has_verified_remote,
            }
        })
        .collect()
}

/// Atomically installs a pack (from bundled resource when available, or via verified HTTPS download)
/// into `app_data_dir/dictionaries/packs/<pack.id>/`, verifies pinned SHA-256 or the
/// constrained mutable CC-CEDICT source, then dictionary integrity,
/// and returns a validated `Source` ready to add to the catalog.
pub fn install_pack_to_storage<F>(
    app_data_dir: &Path,
    resource_dir: Option<&Path>,
    pack: &PackSpec,
    on_progress: F,
) -> Result<Source, String>
where
    F: FnMut(PackProgressEvent),
{
    install_pack_to_storage_cancellable(app_data_dir, resource_dir, pack, None, on_progress)
}

/// Cancellable variant of `install_pack_to_storage`. When `cancel` flips to `true`,
/// aborts streaming download/validation cleanly, removes staging files, emits a `"cancelled"`
/// progress event, and returns `crate::http::DOWNLOAD_CANCELLED_ERR`.
pub fn install_pack_to_storage_cancellable<F>(
    app_data_dir: &Path,
    resource_dir: Option<&Path>,
    pack: &PackSpec,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    mut on_progress: F,
) -> Result<Source, String>
where
    F: FnMut(PackProgressEvent),
{
    use std::sync::atomic::Ordering;

    let is_cancelled = || cancel.as_deref().is_some_and(|f| f.load(Ordering::Relaxed));

    if !is_valid_pack_id(&pack.id) {
        return Err(format!("Invalid pack id `{}`", pack.id));
    }
    if is_cancelled() {
        on_progress(PackProgressEvent {
            pack_id: pack.id.clone(),
            phase: "cancelled".to_owned(),
            downloaded_bytes: 0,
            total_bytes: (pack.size_bytes > 0).then_some(pack.size_bytes),
            percent: None,
            message: "Cancelled".to_owned(),
        });
        return Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }
    let clean_filename = crate::mobile_import::sanitize_import_filename(&pack.filename)
        .ok_or_else(|| "Invalid pack filename in manifest".to_owned())?;

    let packs_root = app_data_dir.join("dictionaries").join("packs");
    std::fs::create_dir_all(&packs_root)
        .map_err(|e| format!("Failed to create packs directory: {e}"))?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_dir = packs_root.join(format!(".staging-{}-{nonce}", pack.id));
    std::fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Failed to create staging dir: {e}"))?;

    let cleanup = |dir: &Path| {
        let _ = std::fs::remove_dir_all(dir);
    };

    let staged_file = staging_dir.join(&clean_filename);
    let expected_sha = pack.sha256.trim().to_ascii_lowercase();

    let bundled_path = pack
        .bundled_resource
        .as_deref()
        .and_then(|rel| resolve_bundled_resource(resource_dir, rel));

    let actual_sha = if let Some(src_path) = bundled_path {
        on_progress(PackProgressEvent {
            pack_id: pack.id.clone(),
            phase: "downloading".to_owned(),
            downloaded_bytes: 0,
            total_bytes: Some(pack.size_bytes),
            percent: Some(25),
            message: "Copying bundled open-source pack…".to_owned(),
        });
        if let Err(e) = std::fs::copy(&src_path, &staged_file) {
            cleanup(&staging_dir);
            return Err(format!("Failed to copy bundled pack: {e}"));
        }
        if is_cancelled() {
            cleanup(&staging_dir);
            on_progress(PackProgressEvent {
                pack_id: pack.id.clone(),
                phase: "cancelled".to_owned(),
                downloaded_bytes: 0,
                total_bytes: Some(pack.size_bytes),
                percent: None,
                message: "Cancelled".to_owned(),
            });
            return Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        on_progress(PackProgressEvent {
            pack_id: pack.id.clone(),
            phase: "verifying".to_owned(),
            downloaded_bytes: pack.size_bytes,
            total_bytes: Some(pack.size_bytes),
            percent: Some(75),
            message: "Verifying SHA-256 checksum…".to_owned(),
        });
        match Sha256::hash_file(&staged_file) {
            Ok(h) => h,
            Err(e) => {
                cleanup(&staging_dir);
                return Err(e);
            }
        }
    } else {
        let url = pack.download_url.trim();
        if url.is_empty() {
            cleanup(&staging_dir);
            return Err("Pack has no download URL".to_owned());
        }
        if !is_valid_sha256_hex(&expected_sha) && !is_mutable_cedict(pack) {
            cleanup(&staging_dir);
            return Err("Pack manifest is missing a valid SHA-256 checksum; refusing unverified download.".to_owned());
        }
        let no_proxy = crate::http::is_local_or_lan_endpoint(url);
        let pid = pack.id.clone();
        let fallback_total = (pack.size_bytes > 0).then_some(pack.size_bytes);
        let mut last_pct: Option<u8> = None;
        let dl_res = crate::http::download_to_file_with_progress(
            url,
            &staged_file,
            45,
            MAX_PACK_DOWNLOAD_BYTES,
            no_proxy,
            is_mutable_cedict(pack).then_some(CEDICT_URL),
            cancel.clone(),
            |downloaded, total| {
                let eff_total = total.or(fallback_total);
                let pct = eff_total
                    .filter(|&t| t > 0)
                    .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8);
                if pct != last_pct || downloaded == 0 {
                    last_pct = pct;
                    let mb_msg = match eff_total {
                        Some(t) if t >= 1024 * 1024 => format!(
                            "Downloading… {}% ({:.1} / {:.1} MB)",
                            pct.unwrap_or(0),
                            downloaded as f64 / (1024.0 * 1024.0),
                            t as f64 / (1024.0 * 1024.0)
                        ),
                        _ => match pct {
                            Some(p) => format!("Downloading… {p}%"),
                            None => format!("Downloading… {} KB", downloaded / 1024),
                        },
                    };
                    on_progress(PackProgressEvent {
                        pack_id: pid.clone(),
                        phase: "downloading".to_owned(),
                        downloaded_bytes: downloaded,
                        total_bytes: eff_total,
                        percent: pct,
                        message: mb_msg,
                    });
                }
            },
        );
        match dl_res {
            Ok((_bytes, hash)) => {
                on_progress(PackProgressEvent {
                    pack_id: pack.id.clone(),
                    phase: "verifying".to_owned(),
                    downloaded_bytes: pack.size_bytes,
                    total_bytes: Some(pack.size_bytes),
                    percent: Some(95),
                    message: if is_mutable_cedict(pack) {
                        "Verifying official CC-CEDICT export…".to_owned()
                    } else {
                        "Verifying SHA-256 checksum…".to_owned()
                    },
                });
                hash
            }
            Err(e) => {
                cleanup(&staging_dir);
                if e == crate::http::DOWNLOAD_CANCELLED_ERR {
                    on_progress(PackProgressEvent {
                        pack_id: pack.id.clone(),
                        phase: "cancelled".to_owned(),
                        downloaded_bytes: 0,
                        total_bytes: fallback_total,
                        percent: None,
                        message: "Cancelled".to_owned(),
                    });
                }
                return Err(e);
            }
        }
    };

    if is_cancelled() {
        cleanup(&staging_dir);
        on_progress(PackProgressEvent {
            pack_id: pack.id.clone(),
            phase: "cancelled".to_owned(),
            downloaded_bytes: 0,
            total_bytes: (pack.size_bytes > 0).then_some(pack.size_bytes),
            percent: None,
            message: "Cancelled".to_owned(),
        });
        return Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }

    if let Err(e) = verify_pack_digest(pack, &actual_sha) {
        cleanup(&staging_dir);
        return Err(e);
    }

    let validated_cedict_count = if is_mutable_cedict(pack) {
        match validate_mutable_cedict(&staged_file) {
            Ok(count) => Some(count),
            Err(e) => {
                cleanup(&staging_dir);
                return Err(format!("CC-CEDICT validation failed: {e}"));
            }
        }
    } else {
        None
    };

    on_progress(PackProgressEvent {
        pack_id: pack.id.clone(),
        phase: "indexing".to_owned(),
        downloaded_bytes: pack.size_bytes,
        total_bytes: Some(pack.size_bytes),
        percent: Some(98),
        message: "Validating dictionary structure…".to_owned(),
    });

    match catalog::inspect(&staged_file) {
        Ok(source) if validated_cedict_count.is_none_or(|count| count == source.entry_count) => {}
        Ok(_) => {
            cleanup(&staging_dir);
            return Err("CC-CEDICT parser entry count does not match validated source".to_owned());
        }
        Err(e) => {
            cleanup(&staging_dir);
            return Err(format!("Pack validation failed: {e}"));
        }
    }

    if is_cancelled() {
        cleanup(&staging_dir);
        on_progress(PackProgressEvent {
            pack_id: pack.id.clone(),
            phase: "cancelled".to_owned(),
            downloaded_bytes: 0,
            total_bytes: (pack.size_bytes > 0).then_some(pack.size_bytes),
            percent: None,
            message: "Cancelled".to_owned(),
        });
        return Err(crate::http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }

    let final_dir = packs_root.join(&pack.id);
    let backup_dir = packs_root.join(format!(".old-{}-{nonce}", pack.id));
    let had_existing = final_dir.exists();
    if had_existing {
        if let Err(e) = std::fs::rename(&final_dir, &backup_dir) {
            cleanup(&staging_dir);
            return Err(format!("Failed preparing pack replacement: {e}"));
        }
    }
    if let Err(e) = std::fs::rename(&staging_dir, &final_dir) {
        cleanup(&staging_dir);
        if had_existing {
            let _ = std::fs::rename(&backup_dir, &final_dir);
        }
        return Err(format!("Failed activating pack directory: {e}"));
    }
    if had_existing {
        cleanup(&backup_dir);
    }

    let final_file = final_dir.join(&clean_filename);
    let mut source = catalog::inspect(&final_file).map_err(|e| {
        cleanup(&final_dir);
        format!("Failed inspecting activated pack: {e}")
    })?;
    source.name = pack.name.clone();
    source.pack_id = Some(pack.id.clone());
    source.license = Some(pack.license.clone());
    source.attribution_url = Some(pack.attribution_url.clone());
    source.is_builtin = pack.id == STARTER_PACK_ID;

    on_progress(PackProgressEvent {
        pack_id: pack.id.clone(),
        phase: "done".to_owned(),
        downloaded_bytes: pack.size_bytes,
        total_bytes: Some(pack.size_bytes),
        percent: Some(100),
        message: "Installed".to_owned(),
    });

    Ok(source)
}

/// Auto-registers the built-in MIT starter dictionary on first launch (only when
/// `catalog.starter_initialized == false`), and upgrades any already-installed
/// bundled open dictionary pack (starter or domain pack) in place when a newer
/// bundled version ships with an app update, preserving user priority/alias/toggles.
/// Returns `true` if `catalog` was modified and should be saved.
pub fn ensure_starter_dictionary(
    app_data_dir: &Path,
    resource_dir: Option<&Path>,
    catalog: &mut Catalog,
) -> Option<u32> {
    let manifest = embedded_manifest();
    let mut changed_id: Option<u32> = None;
    let packs_root = app_data_dir.join("dictionaries").join("packs");

    // 0a. Clean up any leftover `.staging-*` directories from interrupted runs.
    if let Ok(entries) = std::fs::read_dir(&packs_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(".staging-"))
            {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }

    // 0b. Self-heal catalog entries whose `pack_id` was stripped by an older build while
    // keeping `dictionaries/packs/<pack_id>/<filename>` paths.
    let legacy_candidates: Vec<(u32, PathBuf)> = catalog
        .sources()
        .iter()
        .filter(|s| s.pack_id.is_none())
        .map(|s| (s.id, s.mdx.clone()))
        .collect();
    for (src_id, mdx_path) in legacy_candidates {
        let Ok(rel) = mdx_path.strip_prefix(&packs_root) else {
            continue;
        };
        let Some(std::path::Component::Normal(dir_os)) = rel.components().next() else {
            continue;
        };
        let Some(dir_name) = dir_os.to_str() else {
            continue;
        };
        let Some(spec) = manifest.packs.iter().find(|p| p.id == dir_name) else {
            continue;
        };
        if catalog.repair_pack_metadata(
            src_id,
            spec.id.clone(),
            Some(spec.license.clone()),
            Some(spec.attribution_url.clone()),
            spec.id == STARTER_PACK_ID,
        ) {
            changed_id = Some(src_id);
        }
    }

    // 1. Upgrade any already-installed bundled pack whose on-disk SHA-256 differs from the new bundle.
    let installed_bundled: Vec<(u32, String, PathBuf)> = catalog
        .sources()
        .iter()
        .filter_map(|s| Some((s.id, s.pack_id.clone()?, s.mdx.clone())))
        .collect();
    for (src_id, pid, existing_path) in installed_bundled {
        let Some(spec) = manifest
            .packs
            .iter()
            .find(|p| p.id == pid && p.bundled_resource.is_some())
        else {
            continue;
        };
        let expected_sha = spec.sha256.trim().to_ascii_lowercase();
        if !is_valid_sha256_hex(&expected_sha) {
            continue;
        }
        let current_sha = Sha256::hash_file(&existing_path).ok();
        if current_sha.as_deref() != Some(expected_sha.as_str()) {
            if let Ok(upgraded) = install_pack_to_storage(app_data_dir, resource_dir, spec, |_| {}) {
                catalog.update_source_paths(src_id, upgraded.mdx.clone(), upgraded.mdd.clone());
                catalog.update_entry_count(src_id, upgraded.entry_count);
                changed_id = Some(src_id);
            }
        }
    }

    if catalog.find_by_pack_id(STARTER_PACK_ID).is_some() {
        if !catalog.starter_initialized {
            catalog.starter_initialized = true;
            return changed_id.or_else(|| catalog.find_by_pack_id(STARTER_PACK_ID).map(|s| s.id));
        }
        return changed_id;
    }

    if catalog.starter_initialized {
        return changed_id;
    }

    let starter_spec = manifest.packs.iter().find(|p| p.id == STARTER_PACK_ID)?;
    let source = match install_pack_to_storage(app_data_dir, resource_dir, starter_spec, |_| {}) {
        Ok(src) => src,
        Err(e) => {
            eprintln!("starter dictionary init skipped: {e}");
            return changed_id;
        }
    };
    match catalog.add(source) {
        Ok(id) => {
            catalog.starter_initialized = true;
            Some(id)
        }
        Err(e) => {
            eprintln!("starter dictionary catalog add failed: {e}");
            changed_id
        }
    }
}

/// Removes an installed pack's directory under `app_data_dir/dictionaries/packs/<pack_id>/`.
pub fn uninstall_pack_files(app_data_dir: &Path, pack_id: &str) {
    if !is_valid_pack_id(pack_id) {
        return;
    }
    let dir = app_data_dir.join("dictionaries").join("packs").join(pack_id);
    if dir.is_dir() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hy_core::glossary::{write_hydict_tsv_gz, GlossaryEntry, GlossaryMetadata};
    use hy_core::structured::{self, StructuredStatus};
    use hy_core::Dictionary;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn mutable_cedict_accepts_valid_new_revision_but_rejects_wrong_source_and_structure() {
        let spec = embedded_manifest()
            .packs
            .into_iter()
            .find(|p| p.id == "cc-cedict")
            .unwrap();
        assert!(spec.sha256.is_empty());
        assert!(is_mutable_cedict(&spec));
        let mut wrong_url = spec.clone();
        wrong_url.download_url = "https://example.org/cedict.gz".into();
        assert!(!is_mutable_cedict(&wrong_url));
        let mut wrong_pack = spec.clone();
        wrong_pack.id = "other-pack".into();
        assert!(!is_mutable_cedict(&wrong_pack));

        let header = "# CC-CEDICT\n# Published by MDBG\n# Creative Commons Attribution-ShareAlike 4.0 International License\n";
        let mut first = String::from(header);
        for _ in 0..125_575 {
            first.push_str("傳 传 [chuan2] /to pass on/\n");
        }
        let mut revised = first.clone();
        revised.push_str("新 新 [xin1] /new/\n");
        assert_ne!(
            Sha256::hash_bytes(first.as_bytes()),
            Sha256::hash_bytes(revised.as_bytes())
        );
        let mut stale_pin = spec.clone();
        stale_pin.sha256 = "9ae19d23c0e0012c3657218236d2cad0486a46f5a4b76b23934b0a8cf4402755".into();
        let current_digest = "70c9e123cfe25a98d64971d780d65d2a7221f3f2b818282465bc75eefb61081d";
        assert!(verify_pack_digest(&stale_pin, current_digest).is_ok());
        assert!(verify_pack_digest(&wrong_url, current_digest).is_err());
        assert_eq!(validate_mutable_cedict_text(&first).unwrap(), 125_575);
        assert_eq!(validate_mutable_cedict_text(&revised).unwrap(), 125_576);
        revised.push_str("malformed entry\n");
        assert!(validate_mutable_cedict_text(&revised).is_err());
        assert!(validate_mutable_cedict_text("# CC-CEDICT\n傳 传 [chuan2] /to pass on/\n").is_err());
        if let Ok(path) = std::env::var("HY_CEDICT_VERIFY_FILE") {
            assert!(
                (120_000..=160_000).contains(&validate_mutable_cedict(Path::new(&path)).unwrap())
            );
        }
    }

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            Sha256::hash_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            Sha256::hash_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            Sha256::hash_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn pack_download_sha256_verification_rollback_and_uninstall() {
        let root = std::env::temp_dir().join(format!("hy-packs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let pack_src = root.join("sample.hydict.tsv.gz");
        write_hydict_tsv_gz(
            &pack_src,
            &GlossaryMetadata {
                name: Some("Sample Open Pack".into()),
                license: Some("MIT".into()),
                attribution_url: Some("https://example.org".into()),
                domain: Some("Computer Science".into()),
            },
            &[GlossaryEntry {
                headword: "algorithm".into(),
                phonetic: Some("ˈælɡərɪðəm".into()),
                pos: Some("noun".into()),
                definition: Some("A step-by-step computational procedure".into()),
                translation: Some("算法".into()),
                domain_or_note: Some("Computer Science".into()),
                examples: vec![],
            }],
        )
        .unwrap();
        let pack_bytes = std::fs::read(&pack_src).unwrap();
        let valid_sha = Sha256::hash_bytes(&pack_bytes);

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        let bytes_for_srv = pack_bytes.clone();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let _ = sock.read(&mut req);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes_for_srv.len()
                );
                sock.write_all(head.as_bytes()).unwrap();
                sock.write_all(&bytes_for_srv).unwrap();
                sock.flush().unwrap();
            }
        });

        let app_dir = root.join("appdata");
        let base_spec = PackSpec {
            id: "test-cs-pack".into(),
            name: "Test CS Pack".into(),
            description: "Test".into(),
            domain: "Computer Science".into(),
            format: "hydict".into(),
            filename: "test-cs.hydict.tsv.gz".into(),
            bundled_resource: None,
            entry_count: 1,
            size_bytes: pack_bytes.len() as u64,
            license: "MIT".into(),
            attribution_url: "https://example.org".into(),
            download_url: format!("http://{addr}/test-cs.hydict.tsv.gz"),
            sha256: "0".repeat(64), // deliberately wrong first
        };

        // 1. Mismatched SHA-256 must fail and leave zero staging or active files behind.
        let err = install_pack_to_storage(&app_dir, None, &base_spec, |_| {}).unwrap_err();
        assert!(err.contains("SHA-256 verification failed"), "got: {err}");
        let packs_dir = app_dir.join("dictionaries").join("packs");
        let entries: Vec<_> = std::fs::read_dir(&packs_dir).unwrap().flatten().collect();
        assert!(entries.is_empty(), "staging must be cleaned up on checksum failure");

        // 2. Valid SHA-256 succeeds, activates atomically, and produces structured bilingual results.
        let mut ok_spec = base_spec.clone();
        ok_spec.sha256 = valid_sha;
        let mut phases = Vec::new();
        let src = install_pack_to_storage(&app_dir, None, &ok_spec, |ev| {
            phases.push(ev.phase);
        })
        .unwrap();
        assert_eq!(src.pack_id.as_deref(), Some("test-cs-pack"));
        assert_eq!(src.license.as_deref(), Some("MIT"));
        assert!(phases.contains(&"downloading".to_owned()));
        assert!(phases.contains(&"verifying".to_owned()));
        assert!(phases.contains(&"done".to_owned()));

        let dict = Dictionary::open(&src.mdx).unwrap();
        let hits = dict.lookup("algorithms").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].headword, "algorithm");
        let st = structured::extract(&hits[0].raw);
        assert_eq!(st.status, StructuredStatus::Structured);
        assert_eq!(st.groups[0].senses[0].definition_zh.as_deref(), Some("算法"));
        drop(dict);

        // 3. Clean uninstall removes the pack folder completely.
        uninstall_pack_files(&app_dir, "test-cs-pack");
        assert!(!packs_dir.join("test-cs-pack").exists());

        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn starter_dictionary_auto_registers_and_returns_structured_bilingual_entries() {
        let root = std::env::temp_dir().join(format!("hy-starter-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mut catalog = Catalog::default();
        let id = ensure_starter_dictionary(&root, None, &mut catalog)
            .expect("bundled MIT starter dictionary must auto-register on fresh launch");
        assert!(catalog.starter_initialized);
        let src = catalog.get(id).unwrap();
        assert!(src.is_builtin);
        assert_eq!(src.controls.priority, hy_core::catalog::DEFAULT_BUILTIN_PRIORITY);
        assert_eq!(src.license.as_deref(), Some("MIT"));

        let dict = Dictionary::open(&src.mdx).unwrap();
        for word in ["run", "algorithm", "ephemeral"] {
            let hits = dict.lookup(word).unwrap();
            assert!(!hits.is_empty(), "starter dictionary missing `{word}`");
            let st = structured::extract(&hits[0].raw);
            assert_eq!(st.status, StructuredStatus::Structured, "word `{word}` not structured");
            assert!(
                st.groups
                    .iter()
                    .flat_map(|g| g.senses.iter())
                    .any(|s| s.definition_zh.is_some()),
                "word `{word}` missing Chinese translation"
            );
        }

        // Removing starter must NOT auto-resurrect on next launch because starter_initialized is true.
        catalog.remove(id);
        assert!(ensure_starter_dictionary(&root, None, &mut catalog).is_none());

        drop(dict);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pack_download_cancellation_aborts_promptly_and_cleans_staging() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        let root = std::env::temp_dir().join(format!("hy-pack-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app_dir = root.join("appdata");
        std::fs::create_dir_all(&app_dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server_stop = Arc::new(AtomicBool::new(false));
        let server_stop_bg = Arc::clone(&server_stop);
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req = [0u8; 1024];
                let _ = stream.read(&mut req);
                let headers = "HTTP/1.1 200 OK\r\nContent-Length: 1048576\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(headers.as_bytes());
                let _ = stream.write_all(&[b'x'; 4096]);
                let _ = stream.flush();
                // Hold the stream open slowly so cancellation interrupts mid-download
                for _ in 0..40 {
                    if server_stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        });

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_trigger = Arc::clone(&cancel_flag);
        let trigger_thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            cancel_trigger.store(true, Ordering::Relaxed);
        });

        let spec = PackSpec {
            id: "slow-cancel-pack".into(),
            name: "Slow Pack".into(),
            description: "Test".into(),
            domain: "General".into(),
            format: "hydict".into(),
            filename: "slow.hydict.tsv.gz".into(),
            bundled_resource: None,
            entry_count: 10,
            size_bytes: 1_048_576,
            license: "MIT".into(),
            attribution_url: "https://example.org".into(),
            download_url: format!("http://{addr}/slow.hydict.tsv.gz"),
            sha256: "a".repeat(64),
        };

        let t0 = Instant::now();
        let mut phases = Vec::new();
        let err = install_pack_to_storage_cancellable(
            &app_dir,
            None,
            &spec,
            Some(cancel_flag),
            |ev| phases.push(ev.phase),
        )
        .unwrap_err();
        let elapsed = t0.elapsed();

        assert_eq!(err, crate::http::DOWNLOAD_CANCELLED_ERR);
        assert!(
            elapsed < Duration::from_secs(2),
            "cancellation took too long: {elapsed:?}"
        );
        assert!(phases.contains(&"cancelled".to_owned()));
        let packs_dir = app_dir.join("dictionaries").join("packs");
        let entries: Vec<_> = std::fs::read_dir(&packs_dir).unwrap().flatten().collect();
        assert!(
            entries.is_empty(),
            "staging and target directories must be cleaned up after cancel"
        );

        server_stop.store(true, Ordering::Relaxed);
        trigger_thread.join().unwrap();
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn older_remote_catalog_cannot_revert_embedded_pack_checksums() {
        let root = std::env::temp_dir().join(format!("hy-catalog-revision-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let embedded = embedded_manifest();
        assert!(embedded.catalog_revision > 0);
        let current_cc = embedded.packs.iter().find(|p| p.id == "cc-cedict").unwrap();

        let mut stale = embedded.clone();
        stale.catalog_revision = embedded.catalog_revision - 1;
        stale.packs.retain(|p| p.id != "de-zh-full");
        stale.packs.iter_mut().find(|p| p.id == "cc-cedict").unwrap().sha256 =
            "9d0a4298c2fb70f2a6b2dcbfa5f9389628be79c42282f9e8511fc4201577b477".into();
        std::fs::write(manifest_cache_path(&root), serde_json::to_vec(&stale).unwrap()).unwrap();
        let loaded = load_manifest(&root);
        assert_eq!(loaded.packs.iter().find(|p| p.id == "cc-cedict").unwrap().sha256, current_cc.sha256);
        assert!(loaded.packs.iter().any(|p| p.id == "de-zh-full"));

        stale.catalog_revision = embedded.catalog_revision;
        std::fs::write(manifest_cache_path(&root), serde_json::to_vec(&stale).unwrap()).unwrap();
        let current_remote = load_manifest(&root);
        assert_eq!(current_remote.packs.iter().find(|p| p.id == "cc-cedict").unwrap().sha256,
            "9d0a4298c2fb70f2a6b2dcbfa5f9389628be79c42282f9e8511fc4201577b477");
        assert!(current_remote.packs.iter().any(|p| p.id == "de-zh-full"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn german_packs_in_embedded_manifest_and_bundled_de_zh_core_lookup() {
        let root = std::env::temp_dir().join(format!("hy-de-packs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let manifest = embedded_manifest();
        let de_core = manifest
            .packs
            .iter()
            .find(|p| p.id == "de-zh-core")
            .expect("embedded manifest must include de-zh-core");
        assert_eq!(de_core.license, "MIT");
        assert_eq!(
            de_core.bundled_resource.as_deref(),
            Some("packs/de-zh-core.hydict.tsv.gz")
        );
        assert!(is_valid_sha256_hex(&de_core.sha256));

        let handedict = manifest
            .packs
            .iter()
            .find(|p| p.id == "handedict-zh-de")
            .expect("embedded manifest must include handedict-zh-de");
        assert_eq!(handedict.format, "cedict");
        assert_eq!(handedict.license, "CC BY-SA 3.0");
        assert_eq!(handedict.bundled_resource.as_deref(), Some("packs/handedict.u8"));
        assert_eq!(
            handedict.sha256,
            "7444cbbb7000472a1bd1785dfd05aee74e915ccd34bad8c06f895f8bc35be3e3"
        );
        let de_full = manifest.packs.iter().find(|p| p.id == "de-zh-full").unwrap();
        assert_eq!(de_full.entry_count, 130_001);
        assert_eq!(de_full.license, "CC BY-SA 4.0");
        assert_eq!(
            Sha256::hash_file(&Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/packs/de-zh-full.hydict.tsv.gz")).unwrap(),
            de_full.sha256
        );

        let catalog = Catalog::default();
        let statuses = list_pack_statuses(&root, None, &catalog);
        let de_core_status = statuses.iter().find(|s| s.id == "de-zh-core").unwrap();
        assert!(de_core_status.bundled_available);
        assert!(de_core_status.installable);
        let handedict_status = statuses.iter().find(|s| s.id == "handedict-zh-de").unwrap();
        assert!(handedict_status.installable);
        assert!(handedict_status.bundled_available);
        let de_full_status = statuses.iter().find(|s| s.id == "de-zh-full").unwrap();
        assert!(de_full_status.bundled_available);

        let src = install_pack_to_storage(&root, None, de_core, |_| {})
            .expect("bundled de-zh-core must install offline");
        assert_eq!(src.pack_id.as_deref(), Some("de-zh-core"));
        let dict = Dictionary::open(&src.mdx).unwrap();
        for query in ["Straße", "Strasse", "Haus", "Algorithmus"] {
            let hits = dict.lookup(query).unwrap();
            assert!(!hits.is_empty(), "de-zh-core missing `{query}`");
            let st = structured::extract(&hits[0].raw);
            assert_eq!(st.status, StructuredStatus::Structured, "`{query}` not structured");
            assert!(
                st.groups
                    .iter()
                    .flat_map(|g| g.senses.iter())
                    .any(|s| s.definition_zh.is_some()),
                "de-zh-core `{query}` missing Chinese translation"
            );
        }

        drop(dict);
        let full_src = install_pack_to_storage(&root, None, de_full, |_| {})
            .expect("bundled 130k German-Chinese pack must install offline");
        let full_dict = Dictionary::open(&full_src.mdx).unwrap();
        for query in ["Wasser", "Arbeit", "Haus", "gehen"] {
            let hits = full_dict.lookup(query).unwrap();
            assert!(!hits.is_empty(), "de-zh-full missing `{query}`");
            let st = structured::extract(&hits[0].raw);
            assert!(st.groups.iter().flat_map(|g| g.senses.iter()).any(|s| s.definition_zh.is_some()));
        }
        drop(full_dict);
        let hand_src = install_pack_to_storage(&root, None, handedict, |_| {})
            .expect("bundled HanDeDict must install offline");
        let hand_dict = Dictionary::open(&hand_src.mdx).unwrap();
        for query in ["Wasser", "水"] {
            assert!(!hand_dict.lookup(query).unwrap().is_empty(), "HanDeDict missing `{query}`");
        }
        drop(hand_dict);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ensure_starter_dictionary_repairs_legacy_pack_ids_and_restores_missing_files() {
        let root = std::env::temp_dir().join(format!("hy-repair-packs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let packs_root = root.join("dictionaries").join("packs");
        let stale_staging = packs_root.join(".staging-old-123");
        std::fs::create_dir_all(&stale_staging).unwrap();
        std::fs::write(stale_staging.join("partial.gz"), b"partial").unwrap();

        let starter_path = packs_root
            .join(STARTER_PACK_ID)
            .join("starter-en-zh.hydict.tsv.gz");
        let cs_path = packs_root.join("cs-terms").join("cs-terms.hydict.tsv.gz");

        let mut catalog = Catalog::default();
        let starter_id = catalog
            .add(hy_core::catalog::Source {
                id: 0,
                name: "Hy-Core Open English-Chinese · MIT".into(),
                alias: None,
                mdx: starter_path.clone(),
                mdd: None,
                entry_count: 1,
                resource_count: None,
                controls: hy_core::catalog::SourceControls {
                    retrieve_enabled: true,
                    display_enabled: true,
                    priority: 42,
                    top_n: None,
                },
                format: hy_core::catalog::SourceFormat::HyDict,
                pack_id: None,
                license: None,
                attribution_url: None,
                is_builtin: false,
            })
            .unwrap();
        let cs_id = catalog
            .add(hy_core::catalog::Source {
                id: 0,
                name: "Computer Science Core Glossary · MIT".into(),
                alias: None,
                mdx: cs_path.clone(),
                mdd: None,
                entry_count: 1,
                resource_count: None,
                controls: hy_core::catalog::SourceControls {
                    retrieve_enabled: true,
                    display_enabled: true,
                    priority: 43,
                    top_n: None,
                },
                format: hy_core::catalog::SourceFormat::HyDict,
                pack_id: None,
                license: None,
                attribution_url: None,
                is_builtin: false,
            })
            .unwrap();
        catalog.update_controls(
            starter_id,
            hy_core::catalog::SourceControls {
                retrieve_enabled: true,
                display_enabled: true,
                priority: 42,
                top_n: None,
            },
        );
        catalog.update_controls(
            cs_id,
            hy_core::catalog::SourceControls {
                retrieve_enabled: true,
                display_enabled: true,
                priority: 43,
                top_n: None,
            },
        );

        let changed = ensure_starter_dictionary(&root, None, &mut catalog);
        assert!(changed.is_some());
        assert!(!stale_staging.exists(), "stale staging dir should be removed");
        assert!(starter_path.is_file(), "missing starter pack should be restored");
        assert!(cs_path.is_file(), "missing cs-terms pack should be restored");

        let repaired_starter = catalog.find_by_pack_id(STARTER_PACK_ID).unwrap();
        assert_eq!(repaired_starter.id, starter_id);
        assert!(repaired_starter.is_builtin);
        assert_eq!(repaired_starter.controls.priority, 42);

        let repaired_cs = catalog.find_by_pack_id("cs-terms").unwrap();
        assert_eq!(repaired_cs.id, cs_id);
        assert!(!repaired_cs.is_builtin);
        assert_eq!(repaired_cs.controls.priority, 43);

        let dict = Dictionary::open(&cs_path).expect("restored cs-terms opens cleanly");
        assert!(!dict.lookup("algorithm").unwrap().is_empty());
        drop(dict);
        let _ = std::fs::remove_dir_all(&root);
    }
}
