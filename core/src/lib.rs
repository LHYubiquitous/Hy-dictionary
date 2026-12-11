//! Dictionary core: bounded MDX lookup with redirect resolution.
//!
//! `raw` is the unmodified dictionary source text for an entry; it is never
//! interpreted here. Callers must treat it as untrusted.

use mdictlib::{
    ChecksumPolicy, Error as MdictError, KeyIndex, KeyIndexOptions, KeyMatches, MatchMode,
    MdxFile, OpenOptions,
};
use std::collections::HashSet;
use std::path::Path;

pub mod catalog;
pub mod dsl;
pub mod language;
pub mod resources;
pub mod sanitize;
pub mod sentence;
pub mod structured;

const LINK_PREFIX: &str = "@@@LINK=";
const MAX_REDIRECT_HOPS: usize = 8;
const MAX_QUERY_CHARS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectStatus {
    /// Entry was a plain entry (no redirect involved).
    None,
    /// Entry was reached by following redirects from the queried headword.
    Followed { from: String },
    /// Redirect target does not exist; `raw` holds the redirect source text.
    Missing,
    Cycle,
    DepthExceeded,
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchKind {
    /// Exact (or case-variant) match for the normalized query.
    Exact,
    /// Matched via English inflection/lemmatization from the queried form.
    Inflection { lemma: String },
    /// Exact phrase missed; fell back to a shorter prefix phrase.
    PhraseFallback { matched: String },
}

impl MatchKind {
    /// Ordering priority: exact phrase/word first, then inflection, then phrase fallback.
    pub const fn rank(&self) -> u8 {
        match self {
            Self::Exact => 0,
            Self::Inflection { .. } => 1,
            Self::PhraseFallback { .. } => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub headword: String,
    pub raw: String,
    pub redirect: RedirectStatus,
    pub match_kind: MatchKind,
}

#[derive(Debug)]
pub enum LookupError {
    EmptyQuery,
    QueryTooLong,
    Dictionary(String),
}

impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyQuery => write!(f, "empty query"),
            Self::QueryTooLong => write!(f, "query too long"),
            Self::Dictionary(m) => write!(f, "dictionary error: {m}"),
        }
    }
}

impl std::error::Error for LookupError {}

impl From<MdictError> for LookupError {
    fn from(e: MdictError) -> Self {
        Self::Dictionary(e.to_string())
    }
}

enum DictionaryBackend {
    Mdx {
        mdx: MdxFile,
        index: Option<KeyIndex>,
    },
    Dsl(dsl::DslDictionary),
}

pub struct Dictionary {
    backend: DictionaryBackend,
}

/// How a persistent key index was obtained when opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexState {
    /// An existing sidecar matched the source and was reused (no rebuild).
    Reused,
    /// A new sidecar was built; `reason` is why the old one was not used.
    Rebuilt { reason: String },
}

pub(crate) fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    match std::fs::rename(tmp, dst) {
        Ok(()) => Ok(()),
        #[cfg(target_os = "windows")]
        Err(_) if dst.exists() => {
            let _ = std::fs::remove_file(dst);
            std::fs::rename(tmp, dst)
        }
        Err(e) => Err(e),
    }
}

fn sidecar_path(index_dir: &Path, mdx: &Path) -> std::path::PathBuf {
    // FNV-1a of the MDX path: stable across Rust versions and runs.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in mdx.to_string_lossy().as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    index_dir.join(format!("{hash:016x}.aaidx"))
}

impl Dictionary {
    /// Opens an MDX (with checksum verification) or ABBYY Lingvo `.dsl`/`.dsl.dz`/`.dsl.gz`
    /// dictionary without a persistent sidecar index.
    pub fn open(path: &Path) -> Result<Self, LookupError> {
        if dsl::is_dsl_path(path) {
            return Ok(Self {
                backend: DictionaryBackend::Dsl(dsl::DslDictionary::open(path)?),
            });
        }
        let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
        Ok(Self {
            backend: DictionaryBackend::Mdx {
                mdx: MdxFile::open_with_options(path, &options)?,
                index: None,
            },
        })
    }

    /// Opens an MDX with a persistent key index stored in `index_dir`, or opens
    /// an ABBYY Lingvo `.dsl`/`.dsl.dz`/`.dsl.gz` dictionary directly in memory.
    /// For MDX, the sidecar is bound to the source's identity (length etc.); if
    /// it is missing, stale or damaged it is rebuilt atomically (temp file, rename).
    pub fn open_indexed(path: &Path, index_dir: &Path) -> Result<(Self, IndexState), LookupError> {
        if dsl::is_dsl_path(path) {
            let dict = Self::open(path)?;
            return Ok((dict, IndexState::Reused));
        }
        let mut dict = Self::open(path)?;
        std::fs::create_dir_all(index_dir).map_err(|e| LookupError::Dictionary(e.to_string()))?;
        let sidecar = sidecar_path(index_dir, path);
        let index_options = KeyIndexOptions::new().with_scratch_directory(index_dir);
        let DictionaryBackend::Mdx { mdx, index } = &mut dict.backend else {
            unreachable!();
        };
        let identity = mdx.key_index_source_identity()?;
        let reason = match mdx.open_key_index(&sidecar, &identity, &index_options) {
            Ok(opened_index) => {
                *index = Some(opened_index);
                return Ok((dict, IndexState::Reused));
            }
            Err(e) => e.to_string(),
        };
        let tmp = sidecar.with_extension("aaidx.tmp");
        let build = mdx.build_key_index_to_path(&tmp, &index_options, || false)?;
        replace_file(&tmp, &sidecar).map_err(|e| LookupError::Dictionary(e.to_string()))?;
        *index = Some(mdx.open_key_index(&sidecar, &build.source_identity(), &index_options)?);
        Ok((dict, IndexState::Rebuilt { reason }))
    }

    pub fn has_persistent_index(&self) -> bool {
        match &self.backend {
            DictionaryBackend::Mdx { index, .. } => index.is_some(),
            DictionaryBackend::Dsl(_) => false,
        }
    }

    fn locate(&self, query: &str) -> Result<Option<KeyMatches>, MdictError> {
        match &self.backend {
            DictionaryBackend::Mdx { mdx, index: Some(index) } => {
                mdx.locate_with_key_index_and_mode(index, query, MatchMode::IncludeCaseVariants)
            }
            DictionaryBackend::Mdx { mdx, index: None } => {
                mdx.locate_with_mode(query, MatchMode::IncludeCaseVariants)
            }
            DictionaryBackend::Dsl(_) => Ok(None),
        }
    }

    fn first_entry_text(&self, query: &str) -> Result<Option<String>, MdictError> {
        let DictionaryBackend::Mdx { mdx, .. } = &self.backend else {
            return Ok(None);
        };
        let Some(matches) = self.locate(query)? else {
            return Ok(None);
        };
        for ordinal in matches.iter() {
            if let Some(entry) = mdx.entry_at(ordinal)? {
                return Ok(Some(entry.text().to_owned()));
            }
        }
        Ok(None)
    }

    pub fn entry_count(&self) -> u64 {
        match &self.backend {
            DictionaryBackend::Mdx { mdx, .. } => mdx.len() as u64,
            DictionaryBackend::Dsl(d) => d.entry_count(),
        }
    }

    /// Exact, phrase, and inflection lookup. Exact (and case-variant) matches
    /// are always tried first; if none exist, inflected base forms and then
    /// shorter phrase prefixes are tried.
    pub fn lookup(&self, query: &str) -> Result<Vec<Hit>, LookupError> {
        if let DictionaryBackend::Dsl(d) = &self.backend {
            return d.lookup(query);
        }
        let normalized = language::normalize_query(query);
        if normalized.is_empty() {
            return Err(LookupError::EmptyQuery);
        }
        if normalized.chars().count() > MAX_QUERY_CHARS {
            return Err(LookupError::QueryTooLong);
        }

        let exact = self.lookup_exact(&normalized, MatchKind::Exact)?;
        if !exact.is_empty() {
            return Ok(exact);
        }

        // Unicode lowercase fallback (ensures Cyrillic `Привет` matches `привет`
        // even if underlying MDX index only folds ASCII case).
        let lowered = normalized.to_lowercase();
        if lowered != normalized {
            let exact_lower = self.lookup_exact(&lowered, MatchKind::Exact)?;
            if !exact_lower.is_empty() {
                return Ok(exact_lower);
            }
        }

        let is_phrase = normalized.contains(' ');
        let inflections = if is_phrase {
            language::phrase_inflection_candidates(&normalized)
        } else {
            language::inflection_candidates(&normalized)
        };
        for lemma in inflections {
            let hits = self.lookup_exact(
                &lemma,
                MatchKind::Inflection {
                    lemma: lemma.clone(),
                },
            )?;
            if !hits.is_empty() {
                return Ok(hits);
            }
        }

        if is_phrase {
            for prefix in language::phrase_prefixes(&normalized) {
                let hits = self.lookup_exact(
                    &prefix,
                    MatchKind::PhraseFallback {
                        matched: prefix.clone(),
                    },
                )?;
                if !hits.is_empty() {
                    return Ok(hits);
                }
            }
        }

        Ok(Vec::new())
    }

    fn lookup_exact(&self, headword: &str, match_kind: MatchKind) -> Result<Vec<Hit>, LookupError> {
        let DictionaryBackend::Mdx { mdx, .. } = &self.backend else {
            return Ok(Vec::new());
        };
        let Some(matches) = self.locate(headword)? else {
            return Ok(Vec::new());
        };
        let mut hits = Vec::new();
        for ordinal in matches.iter() {
            let Some(entry) = mdx.entry_at(ordinal)? else {
                continue;
            };
            let text = entry.text().to_owned();
            hits.push(self.resolve(headword, text, match_kind.clone())?);
        }
        Ok(hits)
    }

    fn resolve(
        &self,
        headword: &str,
        source: String,
        match_kind: MatchKind,
    ) -> Result<Hit, LookupError> {
        let Some(first_target) = link_target(&source) else {
            return Ok(Hit {
                headword: headword.to_owned(),
                raw: source,
                redirect: RedirectStatus::None,
                match_kind,
            });
        };
        let miss = |status| Hit {
            headword: headword.to_owned(),
            raw: source.clone(),
            redirect: status,
            match_kind: match_kind.clone(),
        };
        let Some(mut target) = first_target else {
            return Ok(miss(RedirectStatus::Malformed));
        };
        let mut visited = HashSet::new();
        visited.insert(headword.to_owned());
        for hop in 0..MAX_REDIRECT_HOPS {
            if !visited.insert(target.clone()) {
                return Ok(miss(RedirectStatus::Cycle));
            }
            let Some(text) = self.first_entry_text(&target)? else {
                return Ok(miss(RedirectStatus::Missing));
            };
            match link_target(&text) {
                None => {
                    return Ok(Hit {
                        headword: target,
                        raw: text,
                        redirect: RedirectStatus::Followed {
                            from: headword.to_owned(),
                        },
                        match_kind,
                    });
                }
                Some(None) => return Ok(miss(RedirectStatus::Malformed)),
                Some(Some(next)) => {
                    if hop + 1 == MAX_REDIRECT_HOPS {
                        return Ok(miss(RedirectStatus::DepthExceeded));
                    }
                    target = next;
                }
            }
        }
        Ok(miss(RedirectStatus::DepthExceeded))
    }
}

/// `None` = not a redirect; `Some(None)` = malformed (empty target);
/// `Some(Some(t))` = redirect to `t`.
fn link_target(text: &str) -> Option<Option<String>> {
    let rest = text.trim().strip_prefix(LINK_PREFIX)?;
    let rest = rest.trim();
    Some((!rest.is_empty()).then(|| rest.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdictlib::MdxBuilder;

    struct TestDict {
        dict: Option<Dictionary>,
        path: std::path::PathBuf,
    }

    impl std::ops::Deref for TestDict {
        type Target = Dictionary;
        fn deref(&self) -> &Self::Target {
            self.dict.as_ref().unwrap()
        }
    }

    impl Drop for TestDict {
        fn drop(&mut self) {
            // Release file handle before removing temp file (required on Windows).
            self.dict.take();
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn synthetic(name: &str) -> TestDict {
        let mut b = MdxBuilder::new();
        b.add_entry("alpha", "A").unwrap();
        b.add_entry("alpha", "A2").unwrap();
        b.add_entry("go", "@@@LINK=went").unwrap();
        b.add_entry("went", "past of go").unwrap();
        b.add_entry("cycle-a", "@@@LINK=cycle-b").unwrap();
        b.add_entry("cycle-b", "@@@LINK=cycle-a").unwrap();
        b.add_entry("gone", "@@@LINK=absent").unwrap();
        b.add_entry("bad", "@@@LINK=").unwrap();
        for i in 0..10 {
            b.add_entry(&format!("c{i}"), &format!("@@@LINK=c{}", i + 1)).unwrap();
        }
        b.add_entry("c10", "end").unwrap();
        let mut bytes = Vec::new();
        b.finish(&mut bytes).unwrap();
        let path = std::env::temp_dir().join(format!("hy-core-{name}-{}.mdx", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let d = Dictionary::open(&path).unwrap();
        TestDict {
            dict: Some(d),
            path,
        }
    }

    #[test]
    fn exact_duplicate_and_missing() {
        let d = synthetic("exact");
        assert_eq!(d.lookup("alpha").unwrap().len(), 2);
        assert!(d.lookup("nothing").unwrap().is_empty());
    }

    #[test]
    fn redirect_cases() {
        let d = synthetic("redir");
        let h = &d.lookup("go").unwrap()[0];
        assert_eq!(h.headword, "went");
        assert_eq!(h.redirect, RedirectStatus::Followed { from: "go".into() });
        assert_eq!(d.lookup("cycle-a").unwrap()[0].redirect, RedirectStatus::Cycle);
        assert_eq!(d.lookup("gone").unwrap()[0].redirect, RedirectStatus::Missing);
        assert_eq!(d.lookup("bad").unwrap()[0].redirect, RedirectStatus::Malformed);
        assert_eq!(d.lookup("c0").unwrap()[0].redirect, RedirectStatus::DepthExceeded);
    }

    fn write_mdx(path: &Path, extra: usize) {
        let mut b = MdxBuilder::new();
        b.add_entry("alpha", "A").unwrap();
        b.add_entry("go", "@@@LINK=went").unwrap();
        b.add_entry("went", "past of go").unwrap();
        for i in 0..extra {
            b.add_entry(&format!("extra{i:04}"), &"x".repeat(50)).unwrap();
        }
        let mut v = Vec::new();
        b.finish(&mut v).unwrap();
        std::fs::write(path, v).unwrap();
    }

    #[test]
    fn persistent_index_cold_warm_stale_and_damaged() {
        let dir = std::env::temp_dir().join(format!("hy-core-idx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mdx = dir.join("d.mdx");
        let idx = dir.join("idx");
        write_mdx(&mdx, 0);

        let (cold, state) = Dictionary::open_indexed(&mdx, &idx).unwrap();
        assert!(matches!(state, IndexState::Rebuilt { .. }));
        assert!(cold.has_persistent_index());
        let plain = Dictionary::open(&mdx).unwrap();
        for q in ["alpha", "go", "went", "nothing"] {
            assert_eq!(cold.lookup(q).unwrap(), plain.lookup(q).unwrap(), "{q}");
        }
        drop(cold);

        let (warm, state) = Dictionary::open_indexed(&mdx, &idx).unwrap();
        assert_eq!(state, IndexState::Reused);
        assert_eq!(warm.lookup("go").unwrap()[0].headword, "went");
        drop(warm);

        // Source replaced by a different file at the same path: index is stale.
        write_mdx(&mdx, 40);
        let (changed, state) = Dictionary::open_indexed(&mdx, &idx).unwrap();
        assert!(matches!(state, IndexState::Rebuilt { .. }), "{state:?}");
        assert_eq!(changed.lookup("extra0007").unwrap().len(), 1);
        drop(changed);

        // Damaged sidecar is rebuilt rather than trusted.
        let sidecar = std::fs::read_dir(&idx)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|e| e == "aaidx"))
            .unwrap();
        std::fs::write(&sidecar, b"garbage").unwrap();
        let (fixed, state) = Dictionary::open_indexed(&mdx, &idx).unwrap();
        assert!(matches!(state, IndexState::Rebuilt { .. }), "{state:?}");
        assert_eq!(fixed.lookup("extra0007").unwrap().len(), 1);
        drop(fixed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn query_validation() {
        let d = synthetic("query");
        assert!(matches!(d.lookup("   "), Err(LookupError::EmptyQuery)));
        assert!(matches!(d.lookup(&"x".repeat(300)), Err(LookupError::QueryTooLong)));
    }

    #[test]
    fn exact_phrase_first_and_inflection_fallback() {
        let mut b = MdxBuilder::new();
        b.add_entry("run", "verb run").unwrap();
        b.add_entry("go", "verb go").unwrap();
        b.add_entry("back", "noun back").unwrap();
        b.add_entry("back out of", "withdraw from").unwrap();
        let mut bytes = Vec::new();
        b.finish(&mut bytes).unwrap();
        let path = std::env::temp_dir().join(format!("hy-core-p104-{}.mdx", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let d = TestDict {
            dict: Some(Dictionary::open(&path).unwrap()),
            path,
        };

        // Exact phrase wins over prefix "back".
        let phrase = d.lookup("  back   out of ").unwrap();
        assert_eq!(phrase.len(), 1);
        assert_eq!(phrase[0].headword, "back out of");
        assert_eq!(phrase[0].match_kind, MatchKind::Exact);

        // Inflected phrase resolves to exact phrase.
        let inflected_phrase = d.lookup("backed out of").unwrap();
        assert_eq!(inflected_phrase[0].headword, "back out of");
        assert_eq!(
            inflected_phrase[0].match_kind,
            MatchKind::Inflection {
                lemma: "back out of".into()
            }
        );

        // Inflected single words when inflected headword is absent.
        let went = d.lookup("went").unwrap();
        assert_eq!(went[0].headword, "go");
        assert_eq!(went[0].match_kind, MatchKind::Inflection { lemma: "go".into() });

        let running = d.lookup("running").unwrap();
        assert_eq!(running[0].headword, "run");
        assert_eq!(
            running[0].match_kind,
            MatchKind::Inflection {
                lemma: "run".into()
            }
        );

        // Missing multi-word phrase falls back to longest multi-word prefix (>= 2 words).
        let fallback = d.lookup("back out of the deal").unwrap();
        assert_eq!(fallback[0].headword, "back out of");
        assert_eq!(
            fallback[0].match_kind,
            MatchKind::PhraseFallback {
                matched: "back out of".into()
            }
        );

        // Never degrades a multi-word phrase down to a single unrelated first word.
        let no_single_fallback = d.lookup("back away slowly").unwrap();
        assert!(no_single_fallback.is_empty());
    }
}
