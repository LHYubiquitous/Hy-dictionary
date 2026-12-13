//! Dictionary catalog: import validation (MDX + optional paired MDD, StarDict,
//! ABBYY Lingvo DSL, CSV/TSV/JSON glossaries, and compact `.hydict` packs) and a
//! small persisted source list. Paths are stored as given; dictionary content is
//! never copied into `catalog.json`.

use crate::dsl::{is_dsl_path, DslDictionary};
use crate::glossary::{GlossaryDictionary, GlossaryKind};
use crate::stardict::StarDictDictionary;
use mdictlib::{ChecksumPolicy, MddFile, MdxFile, OpenOptions};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Lowest default priority assigned to auto-registered built-in starter packs so
/// any user-imported dictionary automatically ranks above them until reordered.
pub const DEFAULT_BUILTIN_PRIORITY: i32 = 1000;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    #[default]
    Mdx,
    Csv,
    Tsv,
    Json,
    StarDict,
    HyDict,
    Dsl,
}

impl SourceFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        if is_dsl_path(path) {
            return Some(Self::Dsl);
        }
        if let Some(gk) = GlossaryKind::from_path(path) {
            return Some(match gk {
                GlossaryKind::Csv => Self::Csv,
                GlossaryKind::Tsv => Self::Tsv,
                GlossaryKind::Json => Self::Json,
                GlossaryKind::HyDictTsvGz
                | GlossaryKind::HyDictJsonGz
                | GlossaryKind::HyDictTsv
                | GlossaryKind::HyDictJson
                | GlossaryKind::Cedict
                | GlossaryKind::CedictGz => Self::HyDict,
            });
        }
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mdx" => Some(Self::Mdx),
            "ifo" => Some(Self::StarDict),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mdx => "MDX",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Json => "JSON",
            Self::StarDict => "StarDict",
            Self::HyDict => "HyDict",
            Self::Dsl => "DSL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceControls {
    #[serde(default = "default_true")]
    pub retrieve_enabled: bool,
    #[serde(default = "default_true")]
    pub display_enabled: bool,
    /// Lower value = higher priority (appears earlier in results).
    #[serde(default)]
    pub priority: i32,
    /// Maximum hits returned from this source per query (`None` = unlimited).
    #[serde(default)]
    pub top_n: Option<usize>,
}

impl Default for SourceControls {
    fn default() -> Self {
        Self {
            retrieve_enabled: true,
            display_enabled: true,
            priority: 0,
            top_n: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub alias: Option<String>,
    /// Primary dictionary file path (`.mdx`, `.ifo`, `.csv`, `.tsv`, `.json`, or `.hydict.*.gz`).
    /// Field name kept as `mdx` for backward compatibility with existing `catalog.json` files.
    pub mdx: PathBuf,
    /// `None` when no paired MDD exists next to the MDX (or for non-MDX formats).
    pub mdd: Option<PathBuf>,
    pub entry_count: u64,
    pub resource_count: Option<u64>,
    #[serde(default)]
    pub controls: SourceControls,
    #[serde(default)]
    pub format: SourceFormat,
    #[serde(default)]
    pub pack_id: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution_url: Option<String>,
    #[serde(default)]
    pub is_builtin: bool,
}

impl Source {
    pub fn display_name(&self) -> &str {
        self.alias
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.name)
    }

    pub fn primary_path(&self) -> &Path {
        &self.mdx
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    NotFound,
    NotAFile,
    NotMdx,
    CorruptMdx(String),
    /// MDD exists but cannot be read; the MDX alone may still be imported by the caller.
    CorruptMdd(String),
    /// Non-MDX dictionary (StarDict / CSV / TSV / JSON / HyDict) is malformed or incomplete.
    CorruptSource(String),
    AlreadyImported,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "file not found"),
            Self::NotAFile => write!(f, "not a file"),
            Self::NotMdx => write!(
                f,
                "unsupported dictionary format (expected .mdx, .ifo, .dsl/.dsl.dz/.dsl.gz, .csv, .tsv, .json, or .hydict.*.gz)"
            ),
            Self::CorruptMdx(m) => write!(f, "MDX is damaged or unsupported: {m}"),
            Self::CorruptMdd(m) => write!(f, "paired MDD is damaged or unsupported: {m}"),
            Self::CorruptSource(m) => write!(f, "dictionary file is damaged or unsupported: {m}"),
            Self::AlreadyImported => write!(f, "dictionary already imported"),
        }
    }
}

impl std::error::Error for ImportError {}

/// Validates any supported dictionary file (`.mdx` + optional `.mdd`, StarDict `.ifo`,
/// ABBYY Lingvo `.dsl`/`.dsl.dz`/`.dsl.gz`, `.csv`, `.tsv`, `.json`, or `.hydict.*.gz`).
pub fn inspect(path: &Path) -> Result<Source, ImportError> {
    if !path.exists() {
        return Err(ImportError::NotFound);
    }
    if !path.is_file() {
        return Err(ImportError::NotAFile);
    }
    let Some(format) = SourceFormat::from_path(path) else {
        return Err(ImportError::NotMdx);
    };

    match format {
        SourceFormat::Mdx => inspect_mdx(path),
        SourceFormat::StarDict => inspect_stardict(path),
        SourceFormat::Dsl => inspect_dsl(path),
        SourceFormat::Csv | SourceFormat::Tsv | SourceFormat::Json | SourceFormat::HyDict => {
            inspect_glossary(path, format)
        }
    }
}

fn inspect_mdx(mdx: &Path) -> Result<Source, ImportError> {
    let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
    let file = MdxFile::open_with_options(mdx, &options)
        .map_err(|e| ImportError::CorruptMdx(e.to_string()))?;
    let entry_count = file.len() as u64;
    drop(file);

    let mdd_path = find_pair(mdx);
    let resource_count = match &mdd_path {
        Some(p) => {
            let r = MddFile::open_with_options(p, &options)
                .map_err(|e| ImportError::CorruptMdd(e.to_string()))?;
            Some(r.len() as u64)
        }
        None => None,
    };
    let name = mdx
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Source {
        id: 0,
        name,
        alias: None,
        mdx: mdx.to_owned(),
        mdd: mdd_path,
        entry_count,
        resource_count,
        controls: SourceControls::default(),
        format: SourceFormat::Mdx,
        pack_id: None,
        license: None,
        attribution_url: None,
        is_builtin: false,
    })
}

fn inspect_stardict(ifo: &Path) -> Result<Source, ImportError> {
    let dict = StarDictDictionary::open(ifo).map_err(ImportError::CorruptSource)?;
    let name = dict.info().bookname.clone();
    let entry_count = dict.entry_count();
    Ok(Source {
        id: 0,
        name,
        alias: None,
        mdx: ifo.to_owned(),
        mdd: None,
        entry_count,
        resource_count: None,
        controls: SourceControls::default(),
        format: SourceFormat::StarDict,
        pack_id: None,
        license: None,
        attribution_url: None,
        is_builtin: false,
    })
}

fn inspect_glossary(path: &Path, format: SourceFormat) -> Result<Source, ImportError> {
    let dict = GlossaryDictionary::open(path).map_err(ImportError::CorruptSource)?;
    let meta = dict.metadata();
    let fallback_name = strip_compound_stem(path);
    let name = meta
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or(fallback_name);
    Ok(Source {
        id: 0,
        name,
        alias: None,
        mdx: path.to_owned(),
        mdd: None,
        entry_count: dict.entry_count(),
        resource_count: None,
        controls: SourceControls::default(),
        format,
        pack_id: None,
        license: meta.license.clone(),
        attribution_url: meta.attribution_url.clone(),
        is_builtin: false,
    })
}

fn inspect_dsl(path: &Path) -> Result<Source, ImportError> {
    let dict = DslDictionary::open(path).map_err(|e| ImportError::CorruptSource(e.to_string()))?;
    let entry_count = dict.entry_count();
    if entry_count == 0 {
        return Err(ImportError::CorruptSource(
            "DSL dictionary contains no readable entries".into(),
        ));
    }
    let fallback_name = strip_compound_stem(path);
    let name = dict
        .metadata()
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or(fallback_name);
    Ok(Source {
        id: 0,
        name,
        alias: None,
        mdx: path.to_owned(),
        mdd: None,
        entry_count,
        resource_count: None,
        controls: SourceControls::default(),
        format: SourceFormat::Dsl,
        pack_id: None,
        license: None,
        attribution_url: None,
        is_builtin: false,
    })
}

fn strip_compound_stem(path: &Path) -> String {
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for suffix in [
        ".hydict.tsv.gz",
        ".hydict.json.gz",
        ".hydict.tsv",
        ".hydict.json",
        ".dsl.dz",
        ".dsl.gz",
    ] {
        if fname.to_ascii_lowercase().ends_with(suffix) {
            return fname[..fname.len() - suffix.len()].to_owned();
        }
    }
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or(fname)
}

fn find_pair(mdx: &Path) -> Option<PathBuf> {
    let direct = mdx.with_extension("mdd");
    if direct.is_file() {
        return Some(direct);
    }
    let upper = mdx.with_extension("MDD");
    if upper.is_file() {
        return Some(upper);
    }
    // Case-insensitive fallback for case-sensitive Linux filesystems (e.g. `.Mdd` or case mismatch in stem).
    let stem = mdx.file_stem()?.to_string_lossy();
    let parent = mdx.parent()?;
    for entry in std::fs::read_dir(parent).ok()?.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext_ok = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mdd"));
        let stem_ok = p
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&stem));
        if ext_ok && stem_ok {
            return Some(p);
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleVisibility {
    #[serde(default = "default_true")]
    pub phonetics: bool,
    #[serde(default = "default_true")]
    pub pos: bool,
    #[serde(default = "default_true")]
    pub definitions: bool,
    #[serde(default = "default_true")]
    pub examples: bool,
    #[serde(default = "default_true")]
    pub etymology: bool,
    #[serde(default = "default_true")]
    pub phrases: bool,
}

impl Default for ModuleVisibility {
    fn default() -> Self {
        Self {
            phonetics: true,
            pos: true,
            definitions: true,
            examples: true,
            etymology: true,
            phrases: true,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    next_id: u32,
    sources: Vec<Source>,
    #[serde(default)]
    pub modules: ModuleVisibility,
    /// True once the built-in open-source starter dictionary has been auto-registered on first launch.
    /// Prevents resurrecting the starter dictionary if the user later removes it.
    #[serde(default)]
    pub starter_initialized: bool,
}

impl Catalog {
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// Missing file yields an empty catalog; a malformed file is an error so
    /// user data is never silently overwritten.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("catalog unreadable: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("catalog unreadable: {e}")),
        }
    }

    /// Atomic write: temp file in the same directory, then rename.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        crate::replace_file(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn add(&mut self, mut source: Source) -> Result<u32, ImportError> {
        if self.sources.iter().any(|s| s.mdx == source.mdx) {
            return Err(ImportError::AlreadyImported);
        }
        if let Some(ref pid) = source.pack_id {
            if self
                .sources
                .iter()
                .any(|s| s.pack_id.as_deref() == Some(pid.as_str()))
            {
                return Err(ImportError::AlreadyImported);
            }
        }
        self.next_id += 1;
        source.id = self.next_id;
        // Built-in starter packs default to lowest priority so user-imported dictionaries
        // automatically rank above them until the user explicitly reorders.
        if source.is_builtin {
            if source.controls.priority == 0 {
                source.controls.priority = DEFAULT_BUILTIN_PRIORITY;
            }
        } else {
            let max_user_prio = self
                .sources
                .iter()
                .filter(|s| !s.is_builtin)
                .map(|s| s.controls.priority)
                .max()
                .unwrap_or(0);
            source.controls.priority = max_user_prio.saturating_add(1).max(1);
        }
        self.sources.push(source);
        Ok(self.next_id)
    }

    pub fn remove(&mut self, id: u32) -> Option<Source> {
        let pos = self.sources.iter().position(|s| s.id == id)?;
        Some(self.sources.remove(pos))
    }

    pub fn get(&self, id: u32) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    pub fn find_by_pack_id(&self, pack_id: &str) -> Option<&Source> {
        self.sources
            .iter()
            .find(|s| s.pack_id.as_deref() == Some(pack_id))
    }

    pub fn find_id_by_path(&self, path: &Path) -> Option<u32> {
        self.sources.iter().find(|s| s.mdx == path).map(|s| s.id)
    }

    /// Restores missing `pack_id` / license / attribution / `is_builtin` metadata for an
    /// existing source while preserving user-configured `controls` and `alias`.
    pub fn repair_pack_metadata(
        &mut self,
        id: u32,
        pack_id: String,
        license: Option<String>,
        attribution_url: Option<String>,
        is_builtin: bool,
    ) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.pack_id = Some(pack_id);
        if let Some(lic) = license.filter(|s| !s.trim().is_empty()) {
            if src.license.is_none() {
                src.license = Some(lic);
            }
        }
        if let Some(url) = attribution_url.filter(|s| !s.trim().is_empty()) {
            if src.attribution_url.is_none() {
                src.attribution_url = Some(url);
            }
        }
        src.is_builtin = is_builtin;
        true
    }

    pub fn update_media_metadata(
        &mut self,
        id: u32,
        mdd: Option<PathBuf>,
        resource_count: Option<u64>,
    ) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.mdd = mdd;
        src.resource_count = resource_count;
        true
    }

    pub fn update_source_paths(&mut self, id: u32, mdx: PathBuf, mdd: Option<PathBuf>) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.mdx = mdx;
        src.mdd = mdd;
        true
    }

    pub fn update_entry_count(&mut self, id: u32, entry_count: u64) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.entry_count = entry_count;
        true
    }

    /// Returns sources sorted by `(priority, id)`.
    pub fn ordered_sources(&self) -> Vec<&Source> {
        let mut list: Vec<&Source> = self.sources.iter().collect();
        list.sort_by_key(|s| (s.controls.priority, s.id));
        list
    }

    pub fn update_controls(&mut self, id: u32, controls: SourceControls) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.controls = controls;
        true
    }

    pub fn set_alias(&mut self, id: u32, alias: Option<String>) -> bool {
        let Some(src) = self.sources.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        src.alias = alias.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        true
    }

    /// Reassigns contiguous 1-based priorities matching `ordered_ids` (top = 1).
    pub fn reorder_sources(&mut self, ordered_ids: &[u32]) {
        let mut next = 1i32;
        for &id in ordered_ids {
            if let Some(src) = self.sources.iter_mut().find(|s| s.id == id) {
                src.controls.priority = next;
                next += 1;
            }
        }
        for src in &mut self.sources {
            if !ordered_ids.contains(&src.id) {
                src.controls.priority = next;
                next += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glossary::{write_hydict_tsv_gz, GlossaryEntry, GlossaryMetadata};
    use crate::stardict::write_stardict;
    use mdictlib::{MddBuilder, MdxBuilder};

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hy-cat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_mdx(path: &Path) {
        let mut b = MdxBuilder::new();
        b.add_entry("a", "A").unwrap();
        let mut v = Vec::new();
        b.finish(&mut v).unwrap();
        std::fs::write(path, v).unwrap();
    }

    fn write_mdd(path: &Path) {
        let mut b = MddBuilder::new();
        b.add_resource("\\x.css", b"body{}").unwrap();
        let mut v = Vec::new();
        b.finish(&mut v).unwrap();
        std::fs::write(path, v).unwrap();
    }

    #[test]
    fn pair_missing_pair_and_errors() {
        let d = tmpdir("inspect");
        write_mdx(&d.join("p.mdx"));
        write_mdd(&d.join("p.mdd"));
        let s = inspect(&d.join("p.mdx")).unwrap();
        assert_eq!(s.entry_count, 1);
        assert_eq!(s.resource_count, Some(1));
        assert_eq!(s.format, SourceFormat::Mdx);

        write_mdx(&d.join("solo.mdx"));
        let s = inspect(&d.join("solo.mdx")).unwrap();
        assert!(s.mdd.is_none() && s.resource_count.is_none());

        // Case-insensitive MDD pairing (important on case-sensitive Linux filesystems).
        write_mdx(&d.join("MixedCase.mdx"));
        write_mdd(&d.join("mixedcase.Mdd"));
        let mixed = inspect(&d.join("MixedCase.mdx")).unwrap();
        assert!(mixed.mdd.is_some());
        assert_eq!(mixed.resource_count, Some(1));

        assert_eq!(inspect(&d.join("none.mdx")), Err(ImportError::NotFound));
        assert_eq!(inspect(&d), Err(ImportError::NotAFile));
        std::fs::write(d.join("x.txt"), "x").unwrap();
        assert_eq!(inspect(&d.join("x.txt")), Err(ImportError::NotMdx));
        std::fs::write(d.join("bad.mdx"), b"not a dictionary").unwrap();
        assert!(matches!(inspect(&d.join("bad.mdx")), Err(ImportError::CorruptMdx(_))));

        write_mdx(&d.join("q.mdx"));
        std::fs::write(d.join("q.mdd"), b"junk").unwrap();
        assert!(matches!(inspect(&d.join("q.mdx")), Err(ImportError::CorruptMdd(_))));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn inspects_glossary_stardict_hydict_and_builtin_ranks_below_user_mdx() {
        let d = tmpdir("multiformat");

        let gz = d.join("starter.hydict.tsv.gz");
        write_hydict_tsv_gz(
            &gz,
            &GlossaryMetadata {
                name: Some("Hy-Core Starter".into()),
                license: Some("MIT".into()),
                attribution_url: Some("https://github.com/skywind3000/ECDICT".into()),
                domain: Some("General".into()),
            },
            &[GlossaryEntry {
                headword: "run".into(),
                translation: Some("跑".into()),
                ..Default::default()
            }],
        )
        .unwrap();
        let mut starter = inspect(&gz).unwrap();
        assert_eq!(starter.format, SourceFormat::HyDict);
        assert_eq!(starter.license.as_deref(), Some("MIT"));
        starter.is_builtin = true;
        starter.pack_id = Some("hy-starter-en-zh".into());

        let csv_p = d.join("terms.csv");
        std::fs::write(&csv_p, "headword,translation\nalgorithm,算法\n").unwrap();
        let csv_src = inspect(&csv_p).unwrap();
        assert_eq!(csv_src.format, SourceFormat::Csv);

        let ifo_p = write_stardict(&d, "sd", "Open StarDict", "m", &[("go", "去")], true).unwrap();
        let sd_src = inspect(&ifo_p).unwrap();
        assert_eq!(sd_src.format, SourceFormat::StarDict);
        assert_eq!(sd_src.name, "Open StarDict");

        write_mdx(&d.join("user.mdx"));
        let user_mdx = inspect(&d.join("user.mdx")).unwrap();

        let mut cat = Catalog::default();
        let id_starter = cat.add(starter).unwrap();
        let id_user = cat.add(user_mdx).unwrap();
        let id_csv = cat.add(csv_src).unwrap();
        let id_sd = cat.add(sd_src).unwrap();

        // User-imported dictionaries must automatically rank above the built-in starter pack.
        let ordered: Vec<u32> = cat.ordered_sources().iter().map(|s| s.id).collect();
        assert_eq!(ordered, vec![id_user, id_csv, id_sd, id_starter]);

        let cat_path = d.join("catalog.json");
        cat.save(&cat_path).unwrap();
        let reloaded = Catalog::load(&cat_path).unwrap();
        assert_eq!(reloaded.sources().len(), 4);
        assert_eq!(
            reloaded.find_by_pack_id("hy-starter-en-zh").map(|s| s.id),
            Some(id_starter)
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn catalog_roundtrip_dedup_and_malformed() {
        let d = tmpdir("catalog");
        write_mdx(&d.join("p.mdx"));
        let src = inspect(&d.join("p.mdx")).unwrap();
        let file = d.join("sub").join("catalog.json");
        let mut c = Catalog::load(&file).unwrap();
        let id = c.add(src.clone()).unwrap();
        assert_eq!(c.add(src), Err(ImportError::AlreadyImported));
        c.save(&file).unwrap();
        let again = Catalog::load(&file).unwrap();
        assert_eq!(again.sources().len(), 1);
        assert_eq!(again.sources()[0].id, id);
        let mut again = again;
        assert!(again.remove(id).is_some() && again.remove(id).is_none());
        std::fs::write(&file, "{ broken").unwrap();
        assert!(Catalog::load(&file).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn controls_persist_priority_and_legacy_compat() {
        let d = tmpdir("controls");
        write_mdx(&d.join("a.mdx"));
        write_mdx(&d.join("b.mdx"));
        let file = d.join("catalog.json");

        // Legacy catalog without `controls` or `format` field still loads with defaults.
        let legacy = r#"{"next_id":1,"sources":[{"id":1,"name":"a","mdx":"a.mdx","mdd":null,"entry_count":1,"resource_count":null}]}"#;
        std::fs::write(&file, legacy).unwrap();
        let loaded = Catalog::load(&file).unwrap();
        assert_eq!(loaded.sources()[0].controls, SourceControls::default());
        assert_eq!(loaded.sources()[0].format, SourceFormat::Mdx);
        assert!(!loaded.starter_initialized);

        let mut c = Catalog::default();
        let id_a = c.add(inspect(&d.join("a.mdx")).unwrap()).unwrap();
        let id_b = c.add(inspect(&d.join("b.mdx")).unwrap()).unwrap();
        assert_eq!(
            c.ordered_sources().iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![id_a, id_b]
        );

        assert!(c.update_controls(
            id_b,
            SourceControls {
                retrieve_enabled: true,
                display_enabled: false,
                priority: -1,
                top_n: Some(2),
            }
        ));
        assert!(!c.update_controls(999, SourceControls::default()));
        c.save(&file).unwrap();

        let reloaded = Catalog::load(&file).unwrap();
        let ordered = reloaded.ordered_sources();
        assert_eq!(ordered[0].id, id_b);
        assert_eq!(ordered[1].id, id_a);
        assert!(!ordered[0].controls.display_enabled);
        assert_eq!(ordered[0].controls.top_n, Some(2));

        c.reorder_sources(&[id_a, id_b]);
        assert_eq!(
            c.ordered_sources().iter().map(|s| (s.id, s.controls.priority)).collect::<Vec<_>>(),
            vec![(id_a, 1), (id_b, 2)]
        );
        c.reorder_sources(&[id_b, id_a]);
        assert_eq!(
            c.ordered_sources().iter().map(|s| (s.id, s.controls.priority)).collect::<Vec<_>>(),
            vec![(id_b, 1), (id_a, 2)]
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn find_id_by_path_and_repair_pack_metadata_preserve_user_controls() {
        let mut c = Catalog::default();
        let path = PathBuf::from("/tmp/packs/cs-terms/cs-terms.hydict.tsv.gz");
        let id = c
            .add(Source {
                id: 0,
                name: "CS Terms".into(),
                alias: Some("My CS".into()),
                mdx: path.clone(),
                mdd: None,
                entry_count: 100,
                resource_count: None,
                controls: SourceControls {
                    retrieve_enabled: true,
                    display_enabled: false,
                    priority: 7,
                    top_n: Some(3),
                },
                format: SourceFormat::HyDict,
                pack_id: None,
                license: None,
                attribution_url: None,
                is_builtin: false,
            })
            .unwrap();
        assert_eq!(c.find_id_by_path(&path), Some(id));
        assert!(c.find_by_pack_id("cs-terms").is_none());
        assert!(c.update_controls(
            id,
            SourceControls {
                retrieve_enabled: true,
                display_enabled: false,
                priority: 7,
                top_n: Some(3),
            }
        ));

        assert!(c.repair_pack_metadata(
            id,
            "cs-terms".into(),
            Some("MIT".into()),
            Some("https://example.org".into()),
            false,
        ));
        assert!(!c.repair_pack_metadata(9999, "x".into(), None, None, false));

        let repaired = c.find_by_pack_id("cs-terms").unwrap();
        assert_eq!(repaired.id, id);
        assert_eq!(repaired.alias.as_deref(), Some("My CS"));
        assert_eq!(repaired.controls.priority, 7);
        assert!(!repaired.controls.display_enabled);
        assert_eq!(repaired.controls.top_n, Some(3));
        assert_eq!(repaired.license.as_deref(), Some("MIT"));
        assert_eq!(
            repaired.attribution_url.as_deref(),
            Some("https://example.org")
        );
    }

    #[test]
    fn inspects_dsl_utf8_utf16_and_dictzip_and_rejects_empty_or_corrupt() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;

        let d = tmpdir("dsl");

        // 1. UTF-8 `.dsl` with `#NAME` header
        let dsl_text = "#NAME \"Russian-Chinese DSL\"\nприве́т\n\t[m1][p]сущ.[/p] [trn]你好[/trn][/m]\nкни́га\n\t[m1][p]сущ.[/p] [trn]书[/trn][/m]\n";
        let utf8_path = d.join("ru-zh.dsl");
        std::fs::write(&utf8_path, dsl_text).unwrap();
        let src_u8 = inspect(&utf8_path).unwrap();
        assert_eq!(src_u8.format, SourceFormat::Dsl);
        assert_eq!(src_u8.format.label(), "DSL");
        assert_eq!(src_u8.name, "Russian-Chinese DSL");
        assert_eq!(src_u8.entry_count, 2);

        // 2. GZIP / dictzip `.dsl.dz` without `#NAME` uses compound stem fallback (`de-zh-sample`, not `de-zh-sample.dsl`)
        let no_name_dsl = "Wasser\n\t[m1][p]Subst.[/p] [trn]水[/trn][/m]\n";
        let dz_path = d.join("de-zh-sample.dsl.dz");
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(no_name_dsl.as_bytes()).unwrap();
        std::fs::write(&dz_path, enc.finish().unwrap()).unwrap();
        let src_dz = inspect(&dz_path).unwrap();
        assert_eq!(src_dz.format, SourceFormat::Dsl);
        assert_eq!(src_dz.name, "de-zh-sample");
        assert_eq!(src_dz.entry_count, 1);

        // 3. UTF-16LE `.dsl.gz`
        let mut utf16le = vec![0xFF, 0xFE];
        for unit in dsl_text.encode_utf16() {
            utf16le.extend_from_slice(&unit.to_le_bytes());
        }
        let gz_path = d.join("utf16-ru.dsl.gz");
        let mut enc16 = GzEncoder::new(Vec::new(), Compression::default());
        enc16.write_all(&utf16le).unwrap();
        std::fs::write(&gz_path, enc16.finish().unwrap()).unwrap();
        let src_gz = inspect(&gz_path).unwrap();
        assert_eq!(src_gz.format, SourceFormat::Dsl);
        assert_eq!(src_gz.name, "Russian-Chinese DSL");
        assert_eq!(src_gz.entry_count, 2);

        // 4. Catalog persistence roundtrip + Dictionary::open_indexed lookup
        let mut cat = Catalog::default();
        let id = cat.add(src_dz).unwrap();
        let cat_path = d.join("catalog.json");
        cat.save(&cat_path).unwrap();
        let reloaded = Catalog::load(&cat_path).unwrap();
        let persisted = reloaded.get(id).unwrap();
        assert_eq!(persisted.format, SourceFormat::Dsl);
        let (opened, _) = crate::Dictionary::open_indexed(&persisted.mdx, &d.join("idx")).unwrap();
        assert_eq!(opened.lookup("wasser").unwrap()[0].headword, "Wasser");

        // 5. Empty DSL (no entries) and corrupt gzip must be rejected as CorruptSource
        let empty_path = d.join("empty.dsl");
        std::fs::write(&empty_path, "#NAME \"Empty\"\n\n").unwrap();
        assert!(matches!(inspect(&empty_path), Err(ImportError::CorruptSource(_))));

        let bad_gz = d.join("broken.dsl.dz");
        std::fs::write(&bad_gz, b"\x1f\x8b\x08\x00not-valid-deflate").unwrap();
        assert!(matches!(inspect(&bad_gz), Err(ImportError::CorruptSource(_))));

        std::fs::remove_dir_all(d).unwrap();
    }
}
