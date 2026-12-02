//! Dictionary core: bounded MDX lookup with redirect resolution.
//!
//! `raw` is the unmodified dictionary source text for an entry; it is never
//! interpreted here. Callers must treat it as untrusted.

use mdictlib::{ChecksumPolicy, Error as MdictError, MdxFile, OpenOptions};
use std::collections::HashSet;
use std::path::Path;

pub mod catalog;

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
pub struct Hit {
    pub headword: String,
    pub raw: String,
    pub redirect: RedirectStatus,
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

pub struct Dictionary {
    mdx: MdxFile,
}

impl Dictionary {
    /// Opens an MDX with checksum verification.
    pub fn open(path: &Path) -> Result<Self, LookupError> {
        let options = OpenOptions::new().with_checksum_policy(ChecksumPolicy::Verify);
        Ok(Self {
            mdx: MdxFile::open_with_options(path, &options)?,
        })
    }

    pub fn entry_count(&self) -> u64 {
        self.mdx.len() as u64
    }

    /// Exact headword lookup. Returns one hit per physical entry (duplicate
    /// headwords yield several). Unknown headword yields an empty vector.
    pub fn lookup(&self, query: &str) -> Result<Vec<Hit>, LookupError> {
        let query = query.trim();
        if query.is_empty() {
            return Err(LookupError::EmptyQuery);
        }
        if query.chars().count() > MAX_QUERY_CHARS {
            return Err(LookupError::QueryTooLong);
        }
        let Some(matches) = self.mdx.locate(query)? else {
            return Ok(Vec::new());
        };
        let mut hits = Vec::new();
        for ordinal in matches.iter() {
            let Some(entry) = self.mdx.entry_at(ordinal)? else {
                continue;
            };
            let text = entry.text().to_owned();
            hits.push(self.resolve(query, text)?);
        }
        Ok(hits)
    }

    fn resolve(&self, headword: &str, source: String) -> Result<Hit, LookupError> {
        let Some(first_target) = link_target(&source) else {
            return Ok(Hit {
                headword: headword.to_owned(),
                raw: source,
                redirect: RedirectStatus::None,
            });
        };
        let miss = |status| Hit {
            headword: headword.to_owned(),
            raw: source.clone(),
            redirect: status,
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
            let Some(entry) = self.mdx.lookup(&target)? else {
                return Ok(miss(RedirectStatus::Missing));
            };
            let text = entry.text().to_owned();
            match link_target(&text) {
                None => {
                    return Ok(Hit {
                        headword: target,
                        raw: text,
                        redirect: RedirectStatus::Followed {
                            from: headword.to_owned(),
                        },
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

    fn synthetic(name: &str) -> Dictionary {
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
        std::fs::remove_file(path).unwrap();
        d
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

    #[test]
    fn query_validation() {
        let d = synthetic("query");
        assert!(matches!(d.lookup("   "), Err(LookupError::EmptyQuery)));
        assert!(matches!(d.lookup(&"x".repeat(300)), Err(LookupError::QueryTooLong)));
    }
}
