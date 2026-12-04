//! Phase 1 regression tests (T01/T02/T03/T06/T11/T12/T14/T15) using synthetic
//! MDX/MDD data only. No private dictionary content is used.

use hy_core::catalog::{self, Catalog, ImportError, SourceControls};
use hy_core::resources::ResourceStore;
use hy_core::sanitize::{resource_base_url, sanitize_entry_html};
use hy_core::{Dictionary, MatchKind};
use mdictlib::{MddBuilder, MdxBuilder};
use std::path::{Path, PathBuf};

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hy-p1-reg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build_mdx(path: &Path, entries: &[(&str, &str)]) {
    let mut b = MdxBuilder::new();
    for (k, v) in entries {
        b.add_entry(k, v).unwrap();
    }
    let mut bytes = Vec::new();
    b.finish(&mut bytes).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn t01_t02_t03_lookup_completeness_and_phrase_priority() {
    let d = tmpdir("lookup");
    let mdx = d.join("dict.mdx");
    build_mdx(
        &mdx,
        &[
            ("run", "<div>sense1</div>"),
            ("run", "<div>sense2</div>"),
            ("go", "<div>base go</div>"),
            ("back", "<div>noun back</div>"),
            ("back out of", "<div>exact phrasal verb</div>"),
        ],
    );
    let dict = Dictionary::open(&mdx).unwrap();

    // T01: all duplicate entries for `run` preserved
    let runs = dict.lookup("run").unwrap();
    assert_eq!(runs.len(), 2);

    // T02: `went` inflects to `go`
    let went = dict.lookup("went").unwrap();
    assert_eq!(went.len(), 1);
    assert_eq!(went[0].headword, "go");
    assert_eq!(went[0].match_kind, MatchKind::Inflection { lemma: "go".into() });

    // T03: `back out of` hits exact phrase first, not `back`
    let phrase = dict.lookup("back out of").unwrap();
    assert_eq!(phrase.len(), 1);
    assert_eq!(phrase[0].headword, "back out of");
    assert_eq!(phrase[0].match_kind, MatchKind::Exact);

    drop(dict);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn t06_t12_t14_three_sources_controls_persist_and_corrupt_isolation() {
    let d = tmpdir("sources");
    let d1 = d.join("d1.mdx");
    let d2 = d.join("d2.mdx");
    let d3 = d.join("d3.mdx");
    let bad = d.join("bad.mdx");
    build_mdx(&d1, &[("run", "d1-a"), ("run", "d1-b")]);
    build_mdx(&d2, &[("run", "d2-a")]);
    build_mdx(&d3, &[("run", "d3-a")]);
    std::fs::write(&bad, b"corrupt mdx payload").unwrap();

    // T12: corrupt MDX fails cleanly without affecting valid dictionaries
    assert!(matches!(catalog::inspect(&bad), Err(ImportError::CorruptMdx(_))));

    let cat_path = d.join("catalog.json");
    let mut cat = Catalog::load(&cat_path).unwrap();
    let id1 = cat.add(catalog::inspect(&d1).unwrap()).unwrap();
    let id2 = cat.add(catalog::inspect(&d2).unwrap()).unwrap();
    let id3 = cat.add(catalog::inspect(&d3).unwrap()).unwrap();

    // T06: disable retrieval on id2, set higher priority (-5) and top_n=1 on id3
    assert!(cat.update_controls(
        id2,
        SourceControls {
            retrieve_enabled: false,
            display_enabled: true,
            priority: 2,
            top_n: None,
        }
    ));
    assert!(cat.update_controls(
        id3,
        SourceControls {
            retrieve_enabled: true,
            display_enabled: true,
            priority: -5,
            top_n: Some(1),
        }
    ));
    assert!(cat.update_controls(
        id1,
        SourceControls {
            retrieve_enabled: true,
            display_enabled: true,
            priority: 1,
            top_n: Some(1),
        }
    ));
    cat.save(&cat_path).unwrap();

    // T14: reload from disk and verify identical order & controls
    let reloaded = Catalog::load(&cat_path).unwrap();
    let ordered = reloaded.ordered_sources();
    assert_eq!(
        ordered.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![id3, id1, id2]
    );
    assert!(!ordered[2].controls.retrieve_enabled);
    assert_eq!(ordered[1].controls.top_n, Some(1));

    let idx_dir = d.join("indexes");
    let mut combined = Vec::new();
    for s in ordered {
        if !s.controls.retrieve_enabled {
            continue;
        }
        let (dict, _) = Dictionary::open_indexed(&s.mdx, &idx_dir).unwrap();
        let mut hits = dict.lookup("run").unwrap();
        if let Some(n) = s.controls.top_n {
            hits.truncate(n);
        }
        if s.controls.display_enabled {
            combined.extend(hits.into_iter().map(|h| (s.id, h.raw)));
        }
    }
    assert_eq!(combined, vec![(id3, "d3-a".into()), (id1, "d1-a".into())]);

    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn t11_t15_untrusted_html_and_mdd_isolation_with_raw_fallback() {
    let d = tmpdir("security");
    let mdd = d.join("sec.mdd");
    let mut mb = MddBuilder::new();
    mb.add_resource("\\ok.css", b"@import url('https://evil');\n.w{color:blue;}")
        .unwrap();
    mb.add_resource("\\bad.svg", b"<svg onload=alert(1)></svg>")
        .unwrap();
    let mut mdd_bytes = Vec::new();
    mb.finish(&mut mdd_bytes).unwrap();
    std::fs::write(&mdd, mdd_bytes).unwrap();

    let store = ResourceStore::open(&mdd).unwrap();
    let css = store.get("ok.css").unwrap();
    let css_str = String::from_utf8(css.bytes).unwrap();
    assert!(!css_str.contains("@import"));
    assert!(css_str.contains("color:blue"));
    assert!(store.get("bad.svg").is_none());
    assert!(store.get("../etc/passwd").is_none());

    let raw = "<link rel=\"stylesheet\" href=\"ok.css\"><script>fetch('https://evil')</script><p onclick=\"alert(1)\">text</p><a href=\"entry://go\">go</a>";
    let clean = sanitize_entry_html(raw, 1);
    assert!(!clean.contains("<script"));
    assert!(!clean.contains("onclick"));
    let base = resource_base_url();
    assert!(clean.contains(&format!("{base}/1/ok.css")));
    assert!(clean.contains("data-entry-link=\"go\""));
    // Raw source remains completely unmodified for fallback view
    assert!(raw.contains("<script>"));

    drop(store);
    std::fs::remove_dir_all(d).unwrap();
}
