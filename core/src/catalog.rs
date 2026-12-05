//! Dictionary catalog: import validation (MDX + optional paired MDD) and a
//! small persisted source list. Paths are stored as given; dictionary content
//! is never copied into the catalog.

use mdictlib::{ChecksumPolicy, MddFile, MdxFile, OpenOptions};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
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
    pub mdx: PathBuf,
    /// `None` when no paired MDD exists next to the MDX.
    pub mdd: Option<PathBuf>,
    pub entry_count: u64,
    pub resource_count: Option<u64>,
    #[serde(default)]
    pub controls: SourceControls,
}

impl Source {
    pub fn display_name(&self) -> &str {
        self.alias
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.name)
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
    AlreadyImported,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "file not found"),
            Self::NotAFile => write!(f, "not a file"),
            Self::NotMdx => write!(f, "not an .mdx file"),
            Self::CorruptMdx(m) => write!(f, "MDX is damaged or unsupported: {m}"),
            Self::CorruptMdd(m) => write!(f, "paired MDD is damaged or unsupported: {m}"),
            Self::AlreadyImported => write!(f, "dictionary already imported"),
        }
    }
}

impl std::error::Error for ImportError {}

/// Validates an MDX (and its same-stem MDD, if present). A missing MDD is not
/// an error; a damaged MDD is reported as `CorruptMdd` so the UI can decide.
pub fn inspect(mdx: &Path) -> Result<Source, ImportError> {
    if !mdx.exists() {
        return Err(ImportError::NotFound);
    }
    if !mdx.is_file() {
        return Err(ImportError::NotAFile);
    }
    if !mdx
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mdx"))
    {
        return Err(ImportError::NotMdx);
    }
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
    })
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
        self.next_id += 1;
        source.id = self.next_id;
        // Default priority preserves import order unless the user reorders.
        source.controls.priority = self.next_id as i32;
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

        // Legacy catalog without `controls` field still loads with defaults.
        let legacy = r#"{"next_id":1,"sources":[{"id":1,"name":"a","mdx":"a.mdx","mdd":null,"entry_count":1,"resource_count":null}]}"#;
        std::fs::write(&file, legacy).unwrap();
        let loaded = Catalog::load(&file).unwrap();
        assert_eq!(loaded.sources()[0].controls, SourceControls::default());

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
}
