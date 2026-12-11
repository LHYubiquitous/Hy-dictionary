//! Comprehensive regression tests for OD-01 multi-format open dictionary backends:
//! CSV/TSV/JSON glossaries, compact `.hydict.tsv.gz`/`.hydict.json.gz`, and StarDict
//! (v2.4.2 32-bit, v3.0.0 64-bit, `.idx.gz`, `.dict`, and multi-chunk DictZip `.dict.dz`).

use flate2::write::GzEncoder;
use flate2::Compression;
use hy_core::catalog::{self, Catalog, ImportError, SourceFormat};
use hy_core::glossary::{write_hydict_tsv_gz, GlossaryEntry, GlossaryMetadata};
use hy_core::stardict::{encode_dictzip, write_stardict};
use hy_core::structured::{self, StructuredStatus};
use hy_core::{Dictionary, MatchKind};
use std::io::Write;
use std::path::PathBuf;

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hy-od-reg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn csv_bom_crlf_ecdict_headers_and_json_map_variants() {
    let d = tmpdir("csv_json");

    // UTF-8 BOM + CRLF + ECDICT-style columns + quoted commas & escaped quotes
    let csv = d.join("ecdict_like.csv");
    let raw_csv = "\u{FEFF}word,phonetic,definition,translation,pos,collins,oxford,tag\r\n\
                   run,rʌn,\"v. move fast on foot\\nn. a \"\"quick\"\" sprint\",\"v. 跑, 奔跑\\nn. 跑步\",,5,1,cet4\r\n\
                   back out of,bæk aʊt ɒv,v. withdraw from a promise,v. 退出；食言,,,1,ielts\r\n";
    std::fs::write(&csv, raw_csv).unwrap();

    let src = catalog::inspect(&csv).unwrap();
    assert_eq!(src.format, SourceFormat::Csv);
    assert_eq!(src.entry_count, 2);

    let dict = Dictionary::open(&csv).unwrap();
    let run_hits = dict.lookup("RUNNING").unwrap();
    assert_eq!(run_hits.len(), 1);
    assert_eq!(run_hits[0].headword, "run");
    assert_eq!(
        run_hits[0].match_kind,
        MatchKind::Inflection {
            lemma: "run".into()
        }
    );
    let st = structured::extract(&run_hits[0].raw);
    assert_eq!(st.status, StructuredStatus::Structured);
    assert_eq!(st.phonetics[0].ipa, "rʌn");
    assert_eq!(st.groups.len(), 2);
    assert_eq!(st.groups[0].pos.as_deref(), Some("verb"));
    assert_eq!(st.groups[1].pos.as_deref(), Some("noun"));
    assert!(st.groups[1].senses[0].definition_en.contains("\"quick\""));

    // Inflected phrasal verb + phrase prefix fallback
    let phr = dict.lookup("backed out of").unwrap();
    assert_eq!(phr[0].headword, "back out of");
    assert_eq!(
        phr[0].match_kind,
        MatchKind::Inflection {
            lemma: "back out of".into()
        }
    );
    let fb = dict.lookup("back out of the contract").unwrap();
    assert_eq!(fb[0].headword, "back out of");
    assert_eq!(
        fb[0].match_kind,
        MatchKind::PhraseFallback {
            matched: "back out of".into()
        }
    );

    // Simple JSON string map `{ "headword": "translation" }` + UTF-8 Russian/Chinese lookup
    let json_map = d.join("ru_map.json");
    std::fs::write(
        &json_map,
        r#"{"алгоритм": "算法", "привет": "你好", "深度学习": "deep learning"}"#,
    )
    .unwrap();
    let jdict = Dictionary::open(&json_map).unwrap();
    assert_eq!(jdict.entry_count(), 3);
    let ru = jdict.lookup("АЛГОРИТМ").unwrap();
    assert_eq!(ru.len(), 1);
    assert_eq!(ru[0].headword, "алгоритм");
    let ru_st = structured::extract(&ru[0].raw);
    assert_eq!(ru_st.status, StructuredStatus::Structured);
    assert_eq!(ru_st.groups[0].senses[0].definition_zh.as_deref(), Some("算法"));

    let zh = jdict.lookup("深度学习").unwrap();
    assert_eq!(zh.len(), 1);

    // Compact `.hydict.json.gz`
    let jgz = d.join("compact.hydict.json.gz");
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(
        r#"{"meta":{"name":"Compact JSON","license":"MIT"},"entries":[{"headword":"ephemeral","translation":"短暂的","definition":"lasting a very short time","pos":"adjective"}]}"#.as_bytes(),
    )
    .unwrap();
    std::fs::write(&jgz, enc.finish().unwrap()).unwrap();
    let jgz_src = catalog::inspect(&jgz).unwrap();
    assert_eq!(jgz_src.format, SourceFormat::HyDict);
    assert_eq!(jgz_src.name, "Compact JSON");
    assert_eq!(jgz_src.license.as_deref(), Some("MIT"));
    let jgz_dict = Dictionary::open(&jgz).unwrap();
    assert_eq!(jgz_dict.lookup("ephemeral").unwrap().len(), 1);

    // Native CC-CEDICT `.u8.gz` (Simplified + Traditional headwords + Pinyin)
    let cedict_gz = d.join("cedict_ts.u8.gz");
    let mut cenc = GzEncoder::new(Vec::new(), Compression::default());
    cenc.write_all(
        "# CC-CEDICT\n傳統 传统 [chuan2 tong3] /tradition/traditional/convention/\n算法 算法 [suan4 fa3] /algorithm/method of calculation/\n"
            .as_bytes(),
    )
    .unwrap();
    std::fs::write(&cedict_gz, cenc.finish().unwrap()).unwrap();
    let csrc = catalog::inspect(&cedict_gz).unwrap();
    assert_eq!(csrc.entry_count, 2);
    assert_eq!(csrc.license.as_deref(), Some("CC BY-SA 4.0"));
    let cdict = Dictionary::open(&cedict_gz).unwrap();
    let simp = cdict.lookup("传统").unwrap();
    assert_eq!(simp.len(), 1);
    let trad = cdict.lookup("傳統").unwrap();
    assert_eq!(trad.len(), 1);
    let cst = structured::extract(&simp[0].raw);
    assert_eq!(cst.status, StructuredStatus::Structured);
    assert_eq!(cst.phonetics[0].ipa, "chuan2 tong3");

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn stardict_v3_64bit_idxgz_and_multichunk_dictzip() {
    let d = tmpdir("stardict_v3");

    // Build a StarDict v3.0.0 with 64-bit offsets, `.idx.gz`, `sametypesequence=tm`, and DictZip `.dict.dz`
    let mut dict_raw = Vec::new();
    let mut idx_raw = Vec::new();
    let items = [
        ("go", "ɡəʊ\0v. move from one place to another\nv. 去；前进"),
        (
            "ubiquitous",
            "juːˈbɪkwɪtəs\0adj. present, appearing, or found everywhere across distributed systems and everyday computing\nadj. 无处不在的；普遍存在的",
        ),
        (
            "heuristic",
            "hjʊəˈrɪstɪk\0n. practical problem-solving shortcut trading optimality for speed\nn. 启发式方法",
        ),
    ];
    for (word, payload) in items {
        let off = dict_raw.len() as u64;
        dict_raw.extend_from_slice(payload.as_bytes());
        let sz = payload.len() as u32;
        idx_raw.extend_from_slice(word.as_bytes());
        idx_raw.push(0);
        idx_raw.extend_from_slice(&off.to_be_bytes()); // 64-bit big-endian offset
        idx_raw.extend_from_slice(&sz.to_be_bytes());
    }

    let ifo = d.join("v3.ifo");
    std::fs::write(
        &ifo,
        format!(
            "StarDict's dict ifo file\nversion=3.0.0\nwordcount={}\nidxfilesize={}\nidxoffsetbits=64\nbookname=StarDict V3 64-bit\nsametypesequence=tm\n",
            items.len(),
            idx_raw.len()
        ),
    )
    .unwrap();

    // Compress `.idx` into `.idx.gz`
    let mut idx_enc = GzEncoder::new(Vec::new(), Compression::default());
    idx_enc.write_all(&idx_raw).unwrap();
    std::fs::write(d.join("v3.idx.gz"), idx_enc.finish().unwrap()).unwrap();

    // Compress `.dict` into DictZip `.dict.dz` with tiny 32-byte chunks so entries span multiple chunks
    let dz = encode_dictzip(&dict_raw, 32).unwrap();
    std::fs::write(d.join("v3.dict.dz"), dz).unwrap();

    let src = catalog::inspect(&ifo).unwrap();
    assert_eq!(src.format, SourceFormat::StarDict);
    assert_eq!(src.name, "StarDict V3 64-bit");
    assert_eq!(src.entry_count, 3);

    let dict = Dictionary::open(&ifo).unwrap();
    // Irregular inflection `went` -> `go`
    let went = dict.lookup("went").unwrap();
    assert_eq!(went[0].headword, "go");
    assert_eq!(went[0].match_kind, MatchKind::Inflection { lemma: "go".into() });
    let st = structured::extract(&went[0].raw);
    assert_eq!(st.status, StructuredStatus::Structured);
    assert_eq!(st.phonetics[0].ipa, "ɡəʊ");

    // Multi-chunk entry spanning >4 DictZip chunks
    let ubiq = dict.lookup("UBIQUITOUS").unwrap();
    assert_eq!(ubiq[0].headword, "ubiquitous");
    let ust = structured::extract(&ubiq[0].raw);
    assert_eq!(ust.phonetics[0].ipa, "juːˈbɪkwɪtəs");
    assert_eq!(
        ust.groups[0].senses[0].definition_zh.as_deref(),
        Some("无处不在的；普遍存在的")
    );

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rejects_malformed_inputs_and_persists_catalog_atomically() {
    let d = tmpdir("malformed_persist");

    // Binary NUL bytes in CSV
    let nul_csv = d.join("nul.csv");
    std::fs::write(&nul_csv, b"word,translation\nrun,\x00bad\n").unwrap();
    assert!(matches!(
        catalog::inspect(&nul_csv),
        Err(ImportError::CorruptSource(_))
    ));

    // Single-column TSV (missing translation/definition column)
    let one_col = d.join("onecol.tsv");
    std::fs::write(&one_col, "onlyonecolumn\nanotherline\n").unwrap();
    assert!(matches!(
        catalog::inspect(&one_col),
        Err(ImportError::CorruptSource(_))
    ));

    // StarDict with mismatched wordcount
    let bad_sd = write_stardict(&d, "mismatch", "Bad", "m", &[("a", "b")], true).unwrap();
    let ifo_text = std::fs::read_to_string(&bad_sd).unwrap();
    std::fs::write(&bad_sd, ifo_text.replace("wordcount=1", "wordcount=99")).unwrap();
    assert!(matches!(
        catalog::inspect(&bad_sd),
        Err(ImportError::CorruptSource(_))
    ));

    // Atomic `.hydict.tsv.gz` overwrite + Catalog atomic save/reload
    let pack = d.join("atomic.hydict.tsv.gz");
    write_hydict_tsv_gz(
        &pack,
        &GlossaryMetadata {
            name: Some("V1".into()),
            license: Some("MIT".into()),
            ..Default::default()
        },
        &[GlossaryEntry {
            headword: "alpha".into(),
            translation: Some("一".into()),
            ..Default::default()
        }],
    )
    .unwrap();
    // Overwrite atomically with V2
    write_hydict_tsv_gz(
        &pack,
        &GlossaryMetadata {
            name: Some("V2".into()),
            license: Some("MIT".into()),
            ..Default::default()
        },
        &[
            GlossaryEntry {
                headword: "alpha".into(),
                translation: Some("一".into()),
                ..Default::default()
            },
            GlossaryEntry {
                headword: "beta".into(),
                translation: Some("二".into()),
                ..Default::default()
            },
        ],
    )
    .unwrap();

    let src = catalog::inspect(&pack).unwrap();
    assert_eq!(src.name, "V2");
    assert_eq!(src.entry_count, 2);

    let cat_path = d.join("catalog.json");
    let mut cat = Catalog::load(&cat_path).unwrap();
    cat.starter_initialized = true;
    cat.add(src).unwrap();
    cat.save(&cat_path).unwrap();

    let reloaded = Catalog::load(&cat_path).unwrap();
    assert!(reloaded.starter_initialized);
    assert_eq!(reloaded.sources().len(), 1);
    assert_eq!(reloaded.sources()[0].name, "V2");
    assert_eq!(reloaded.sources()[0].format, SourceFormat::HyDict);

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn handedict_cedict_format_supports_bidirectional_ranked_lookup() {
    let d = tmpdir("handedict_syn");
    let u8_path = d.join("handedict_reg.u8");
    let sample = "\
# HanDeDict @ https://handedict.zydeo.net/
# License: CC BY-SA 3.0
水電煤 水电煤 [shui3 dian4 mei2] /Wasser, Strom und Kohle (u.E.)/
水 水 [shui3] /Wasser (S)/Fluss (S)/
街 街 [jie1] /Straße (S)/Gasse (S)/
房子 房子 [fang2 zi5] /Haus (S)/Gebäude (S)/
書 书 [shu1] /Buch (S)/Schreiben (S)/
練習 练习 [lian4 xi2] /Übung (S)/üben (V)/
限速 限速 [xian4 su4] /Geschwindigkeitsbegrenzung (S)/
";
    std::fs::write(&u8_path, sample).unwrap();

    let src = catalog::inspect(&u8_path).unwrap();
    assert_eq!(src.format, SourceFormat::HyDict);
    assert_eq!(src.license.as_deref(), Some("CC BY-SA 3.0"));
    assert_eq!(src.entry_count, 7);

    let dict = Dictionary::open(&u8_path).unwrap();
    assert_eq!(dict.lookup("水").unwrap()[0].headword, "水");
    assert_eq!(dict.lookup("書").unwrap()[0].headword, "书");

    let wasser = dict.lookup("Wasser").unwrap();
    assert_eq!(wasser[0].headword, "水");
    let st = structured::extract(&wasser[0].raw);
    assert_eq!(st.status, StructuredStatus::Structured);

    assert_eq!(dict.lookup("Strasse").unwrap()[0].headword, "街");
    assert_eq!(dict.lookup("Straße").unwrap()[0].headword, "街");
    assert_eq!(dict.lookup("Haus").unwrap()[0].headword, "房子");
    assert_eq!(dict.lookup("Buch").unwrap()[0].headword, "书");
    assert_eq!(dict.lookup("Übung").unwrap()[0].headword, "练习");
    assert_eq!(
        dict.lookup("Geschwindigkeitsbegrenzung").unwrap()[0].headword,
        "限速"
    );

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn real_handedict_smoke_when_env_set() {
    let Some(path) = std::env::var_os("HY_TEST_REAL_HANDEDICT") else {
        return;
    };
    let started = std::time::Instant::now();
    let dict = Dictionary::open(std::path::Path::new(&path)).expect("open real handedict.u8");
    let elapsed_ms = started.elapsed().as_millis();
    eprintln!(
        "real_handedict_smoke: loaded {} entries in {} ms",
        dict.entry_count(),
        elapsed_ms
    );
    assert!(
        dict.entry_count() >= 150_000,
        "expected >= 150,000 entries, got {}",
        dict.entry_count()
    );
    for query in [
        "水",
        "Wasser",
        "Straße",
        "Strasse",
        "Haus",
        "Buch",
        "Übung",
        "Geschwindigkeitsbegrenzung",
    ] {
        let hits = dict.lookup(query).unwrap();
        assert!(!hits.is_empty(), "expected hits for `{query}` in real HanDeDict");
        if query == "Wasser" {
            eprintln!("Wasser top hit: {} ({:?})", hits[0].headword, hits[0].raw);
            assert_eq!(
                hits[0].headword, "水",
                "expected 水 as top hit for Wasser, got {}",
                hits[0].headword
            );
        }
        if matches!(query, "Straße" | "Übung" | "Buch") {
            eprintln!("{} top hit: {}", query, hits[0].headword);
        }
    }
}
