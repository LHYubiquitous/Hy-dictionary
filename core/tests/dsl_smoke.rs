//! Integration test verifying `Dictionary::open` / `open_indexed` on ABBYY Lingvo
//! `.dsl` and `.dsl.gz` dictionaries, including Russian morphology, stress marks,
//! `ё <-> е` normalization, redirects, structured extraction, and HTML sanitization.

use hy_core::{sanitize, structured, Dictionary, MatchKind, RedirectStatus};
use std::path::PathBuf;

#[test]
fn dictionary_open_handles_dsl_and_structured_russian_lookup() {
    let dsl = r#"#NAME "RU-ZH Integration Sample"
#INDEX_LANGUAGE "Russian"
#CONTENTS_LANGUAGE "Chinese"

приве́т
	[t]prʲɪˈvʲet[/t]
	[m1][p]сущ.[/p] [trn]问候；你好[/trn][/m]
	[m2][ex]Привет, друг! — 你好，朋友！[/ex][/m]

кни́га
	[t]ˈknʲiɡə[/t]
	[m1][p]сущ.[/p] [trn]书，书籍[/trn][/m]

чита́ть
	[m1][p]гл.[/p] [trn]读，阅读[/trn][/m]

ещё
	[m1][p]нареч.[/p] [trn]还，仍然[/trn][/m]

книжка
	[m1][ref]книга[/ref][/m]
"#;

    let dir = std::env::temp_dir().join(format!("hy-dsl-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dsl_path = dir.join("ru-zh-sample.dsl");
    std::fs::write(&dsl_path, dsl.as_bytes()).unwrap();

    let (dict, _state) = Dictionary::open_indexed(&dsl_path, &dir).unwrap();
    assert_eq!(dict.entry_count(), 5);

    // Exact + uppercase + stress stripped
    let hits = dict.lookup("Привет").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].headword, "приве́т");
    assert_eq!(hits[0].match_kind, MatchKind::Exact);

    // Structured extraction + HTML sanitizer pipeline
    let parsed = structured::extract(&hits[0].raw);
    assert!(parsed.phonetics.iter().any(|p| p.ipa.contains("prʲɪˈvʲet")));
    assert!(!parsed.groups.is_empty());
    let clean_html = sanitize::sanitize_entry_html(&hits[0].raw, 1);
    assert!(clean_html.contains("问候"));

    // Inflection lookup (`книгу` -> `кни́га`, `читаю` -> `чита́ть`, `еще` -> `ещё`)
    assert_eq!(dict.lookup("книгу").unwrap()[0].headword, "кни́га");
    assert_eq!(dict.lookup("читаю").unwrap()[0].headword, "чита́ть");
    assert_eq!(dict.lookup("еще").unwrap()[0].headword, "ещё");

    // Redirect lookup (`книжка` -> `кни́га`)
    let redir = &dict.lookup("книжка").unwrap()[0];
    assert_eq!(redir.headword, "кни́га");
    assert_eq!(
        redir.redirect,
        RedirectStatus::Followed {
            from: "книжка".into()
        }
    );

    // Optional verification against a locally built Wiktionary `.dsl.gz` pack.
    if let Ok(real_path) = std::env::var("HY_TEST_REAL_RU_DSL") {
        let p = PathBuf::from(&real_path);
        if p.exists() {
            let real_dict = Dictionary::open(&p).expect("open real Wiktionary RU-ZH .dsl.gz");
            assert!(
                real_dict.entry_count() >= 5_000,
                "expected >= 5000 real RU-ZH entries, got {}",
                real_dict.entry_count()
            );
            for (query, expected_sub) in [
                ("привет", "你好"),
                ("книгу", "书"),
                ("читаю", "读"),
                ("еще", "还"),
            ] {
                let hits = real_dict.lookup(query).expect("lookup real query");
                assert!(
                    !hits.is_empty(),
                    "real RU-ZH dictionary missed query `{query}`"
                );
                let joined: String = hits.iter().map(|h| h.raw.as_str()).collect();
                assert!(
                    joined.contains(expected_sub),
                    "expected `{expected_sub}` in lookup for `{query}`, got: {}",
                    &joined[..joined.len().min(300)]
                );
            }
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dictionary_open_handles_dsl_and_structured_german_lookup() {
    let dsl = r#"#NAME "DE-ZH Integration Sample"
#INDEX_LANGUAGE "German"
#CONTENTS_LANGUAGE "Chinese"

Straße
	[t]ˈʃtʁaːsə[/t]
	[m1][p]f[/p] [trn]街道，马路[/trn][/m]
	[m2][ex]Die Straße ist breit. — 这条街道很宽。[/ex][/m]

Haus
	[t]haʊ̯s[/t]
	[m1][p]n[/p] [trn]房子，房屋[/trn][/m]

aufmachen
	[m1][p]v.[/p] [trn]打开，开启[/trn][/m]

groß
	[m1][p]adj.[/p] [trn]大的，伟大的[/trn][/m]

Übung
	[m1][p]f[/p] [trn]练习，训练[/trn][/m]
"#;

    let dir = std::env::temp_dir().join(format!("hy-dsl-de-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dsl_path = dir.join("de-zh-sample.dsl");
    std::fs::write(&dsl_path, dsl.as_bytes()).unwrap();

    let (dict, _state) = Dictionary::open_indexed(&dsl_path, &dir).unwrap();
    assert_eq!(dict.entry_count(), 5);

    // Exact + lowercase umlaut lookup
    let hits = dict.lookup("straße").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].headword, "Straße");
    assert_eq!(hits[0].match_kind, MatchKind::Exact);

    let parsed = structured::extract(&hits[0].raw);
    assert_eq!(parsed.status, structured::StructuredStatus::Structured);
    assert!(parsed.phonetics.iter().any(|p| p.ipa.contains("ˈʃtʁaːsə")));
    assert!(!parsed.groups.is_empty());
    let clean_html = sanitize::sanitize_entry_html(&hits[0].raw, 1);
    assert!(clean_html.contains("街道"));

    // ß <-> ss, umlaut plural, separable Partizip II, comparative, ASCII umlaut fallback
    assert_eq!(dict.lookup("Strasse").unwrap()[0].headword, "Straße");
    assert_eq!(dict.lookup("häuser").unwrap()[0].headword, "Haus");
    assert_eq!(dict.lookup("aufgemacht").unwrap()[0].headword, "aufmachen");
    assert_eq!(dict.lookup("größten").unwrap()[0].headword, "groß");
    assert_eq!(dict.lookup("uebung").unwrap()[0].headword, "Übung");

    if let Ok(real_path) = std::env::var("HY_TEST_REAL_DE_DSL") {
        let p = PathBuf::from(&real_path);
        if p.exists() {
            let real_dict = Dictionary::open(&p).expect("open real DE-ZH .dsl.gz");
            assert!(
                real_dict.entry_count() >= 5_000,
                "expected >= 5000 real DE-ZH entries, got {}",
                real_dict.entry_count()
            );
            for query in ["Straße", "Strasse", "häuser", "gemacht", "gelesen", "größten"] {
                let hits = real_dict.lookup(query).expect("lookup real DE query");
                assert!(!hits.is_empty(), "real DE-ZH dictionary missed `{query}`");
            }
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}
