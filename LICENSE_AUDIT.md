# License and provenance ledger

No third-party source code or dictionary data has been imported. This ledger records upstream claims; verify exact versions, dependency trees and redistribution terms before inclusion. Project license remains undecided.

| Component | Upstream license claim | Intended mode | Gate |
| --- | --- | --- | --- |
| [mdictlib 0.2.8](https://github.com/lonelam/mdictlib) | MIT per crate manifest | Local Rust interoperability comparator | Cargo.lock pins dependencies; audit their licenses and implementation before shipped use |
| [rs-mdict](https://github.com/unico-serein/rs-mdict) | MIT | Alternative library | Same audit and sample tests |
| [mdict-parser](https://github.com/eatgrass/mdict-parser) | MIT | Research only | MDD support missing upstream |
| [mdict-rs](https://github.com/Initsnow/mdict-rs) | AGPL-3.0-only | Alternative under license review | Decide compatibility before any embedding |
| [js-mdict](https://github.com/terasum/js-mdict) | AGPL-3.0 on current upstream | Alternative under license review | Verify pinned version and obligations |
| [mdtta 2.0.2](https://pypi.org/project/mdtta/) | MIT on PyPI | Local Python interoperability comparator | Audit exact wheel and transitive dependencies before any shipped use; not selected for product |
| [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng) | GPLv3+ | Architecture reference only | No code copying without deliberate project licensing |
| [ECDICT](https://github.com/skywind3000/ECDICT) | Repo advertises MIT | Potential data import | Audit dataset origin and individual file terms |
| [Argos Translate](https://github.com/argosopentech/argos-translate) | Library advertises MIT/CC0 | Translation research | Audit model packages independently |
| [Argos en→zh model 1.9](https://github.com/argosopentech/argospm-index/blob/main/index.json) | Installed package README identifies underlying OPUS model as CC BY 4.0; index has no license field | Local translation research only | Verify exact archive, attribution and redistribution conditions before packaging |
| [MiniSBD](https://github.com/LibreTranslate/MiniSBD/blob/main/README.md) | Upstream declares AGPLv3 for code and converted models | Local sentence-splitting research only | Do not bundle into a release without deliberate license decision and full dependency review |
| [pdfjs-dist 4.10.38](https://github.com/mozilla/pdf.js) | Apache-2.0 (`LICENSE` vendored alongside assets) | Vendored browser runtime (`app/ui/vendor/pdfjs/`: `pdf.min.mjs`, `pdf.worker.min.mjs`, `cmaps/`, `standard_fonts/`) for offline PDF rendering & text extraction | Keep Apache-2.0 `LICENSE` file in bundle; zero GPL/AGPL transitive dependencies |
| Apple `Vision.framework` (`macos_vision_ocr.m`) | macOS/iOS system framework (dynamically linked) | Native Apple offline OCR bridge | System API only; no third-party model weights redistributed |
| Windows WinRT `Windows.Media.Ocr` (`vision.rs`) | Windows built-in OS API | Native Windows offline OCR bridge via hidden PowerShell WinRT | System API only; zero bundled binaries/weights |
| User supplied Oxford MDX/MDD and extras | Commercial, redistribution rights unverified | Local interoperability test only | Never commit, bundle, publish, quote entries or upload to CI |
| [reqwest 0.13](https://crates.io/crates/reqwest) | MIT OR Apache-2.0 | Pure-Rust HTTP/SSE transport for Desktop + Mobile (`app/src-tauri/src/http.rs`) | Already in `app/src-tauri/Cargo.lock` (`0.13.5`); configured with `default-features = false` + `rustls-no-provider` |
| [rustls 0.23](https://crates.io/crates/rustls) (with `ring`) | Apache-2.0 OR ISC OR MIT (`ring`: ISC / OpenSSL-derived permissive) | Pure-Rust TLS backend for `reqwest` on Desktop + iOS + Android | Same `rustls` + `ring` stack used by `tauri 2.13.0` (`rustls-tls`); verify `ring` NOTICE before public release |
| [webpki-roots 1](https://crates.io/crates/webpki-roots) | CDLA-Permissive-2.0 | Bundled CCADB Mozilla root certificates for `rustls` (avoids Android `rustls-platform-verifier` JNI panic) | Permissive data license; include attribution in release SBOM |
| [tokio 1](https://crates.io/crates/tokio) | MIT | Async runtime primitives for `http.rs` | Already in `app/src-tauri/Cargo.lock` (`1.54.1`) via `tauri` |
| [tauri-plugin-fs 2](https://crates.io/crates/tauri-plugin-fs) | MIT OR Apache-2.0 | Sandboxed file access (`content://` URIs on Android, security-scoped URLs on iOS) for mobile dictionary import | Already in `app/src-tauri/Cargo.lock` (`2.8.0`) via `tauri-plugin-dialog` |
| [tauri-plugin-clipboard-manager 2](https://crates.io/crates/tauri-plugin-clipboard-manager) | MIT OR Apache-2.0 | Mobile (iOS/Android) explicit Paste & Copy clipboard support | Official Tauri v2 plugin; background polling disabled on mobile |
| Apple `Security.framework` / `CoreFoundation.framework` (iOS) & Android `AndroidKeyStore` (API 24+) | OS platform SDKs | Hardware-backed mobile credential storage (`secrets.rs` / Kotlin plugin) | Zero third-party crypto crates or Gradle libraries added |

Dictionary content, code, model weights and translations have separate rights. A locally imported file's usability does not imply permission to redistribute it. Keep all test fixtures original and freely licensed. Before public release, generate an SBOM and attribution notices from pinned dependencies and review all packaged assets.

## Locked Rust probe dependency metadata, Windows, 2026-11-29

`cargo fetch --manifest-path probes/rust_mdict_probe/Cargo.toml --locked`, followed by `cargo metadata --format-version 1 --locked --offline` and `cargo tree --locked --offline -e normal`, inspected the pinned `mdictlib 0.2.8` probe graph. All third-party package manifests reported permissive license expressions: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, Zlib or Unicode-3.0 combinations. `encoding_rs 0.8.44` reports `(Apache-2.0 OR MIT) AND BSD-3-Clause`; `unicode-ident 1.0.27` reports `(MIT OR Apache-2.0) AND Unicode-3.0`. `core_detect 1.0.0` uses the non-SPDX string `MIT/Apache-2.0`, which needs exact LICENSE-file review. The lock also includes target-specific packages that were not used in this Windows build, including an `r-efi` expression with an LGPL alternative; the chosen licensing path and notices require review before shipping. The local `rust_mdict_probe` crate has no declared license because it is an unpublished research tool. Manifest declarations are not a completed legal or source-provenance audit.

## Locked Mobile App dependency metadata, macOS, 2026-12-05

`cargo metadata --format-version 1 --locked --offline --manifest-path app/src-tauri/Cargo.toml` inspected all 494 third-party crates in the updated `app/src-tauri/Cargo.lock` after adding `reqwest 0.13.5`, `rustls 0.23.48` (`ring 0.17.14`), `webpki-roots 1.0.12`, `tokio 1.54.1`, `tauri-plugin-fs 2.8.0`, and `tauri-plugin-clipboard-manager 2.5.0`. Zero GPL/AGPL-only or unlicensed crates are present. Notable non-MIT/Apache expressions in the full graph: `ring 0.17.14` (`Apache-2.0 AND ISC`), `rustls-webpki 0.103.17` / `untrusted 0.9.0` / `libloading 0.9.1` (`ISC`), `webpki-roots 1.0.12` / `webpki-root-certs 1.0.12` (`CDLA-Permissive-2.0`), and Tauri's pre-existing `cssparser`/`selectors`/`dtoa-short`/`option-ext` (`MPL-2.0`, file-level weak copyleft). Include full SBOM and `ring` / `CDLA-Permissive-2.0` / `MPL-2.0` notices before public release.

## Desktop copy-popup & tray dependencies, macOS, 2026-12-06

`cargo metadata --offline --manifest-path app/src-tauri/Cargo.toml --format-version 1` inspected the newly enabled desktop tray, global shortcut, and native clipboard crates:
- `tauri-plugin-global-shortcut 2.4.1`: `Apache-2.0 OR MIT`
- `global-hotkey 0.8.0`: `Apache-2.0 OR MIT`
- `tray-icon 0.27.0`: `MIT OR Apache-2.0`
- `image 0.25.10`: `MIT OR Apache-2.0`
- `keyboard-types 0.7.0 / 0.8.3`: `MIT OR Apache-2.0`
- `objc2-app-kit 0.3.2`: `Zlib OR Apache-2.0 OR MIT`
- `objc2-foundation 0.3.2`: `MIT`
All reported permissive license expressions compatible with redistribution.

## Open-source dictionary engine, starter pack & domain packs (`feat/open-dict-packs`), macOS, 2026-12-10

### Newly added Rust dependencies in `hy-core` (`core/Cargo.toml` / `core/Cargo.lock`)
- `flate2 1.1.11` (`default-features = false, features = ["rust_backend"]`): `MIT OR Apache-2.0` (pure-Rust gzip/deflate for `.hydict.*.gz` and StarDict `.dict.dz` / `.idx.gz`; zero native C dependencies)
- `crc32fast 1.5.6`: `MIT OR Apache-2.0`
- `simd-adler32 0.3.10`: `MIT`
- Zero new crates added to `app/src-tauri/Cargo.toml` (SHA-256 pack verification uses a self-contained pure-Rust FIPS 180-4 implementation verified against NIST vectors).

### Bundled & downloadable open-source dictionary packs (zero commercial MDX/MDD data)
- Upstream `skywind3000/ECDICT` `LICENSE` was retrieved on 2026-12-10 and confirmed as `MIT License` (`Copyright (c) 2025 Linwei`).
- Full upstream `skywind3000/ECDICT` `ecdict.csv` (770,611 entries, 66,009,548 bytes) and official MDBG `CC-CEDICT` `cedict_1_0_ts_utf-8_mdbg.txt.gz` (125,568 entries, 3,990,591 bytes, `CC BY-SA 4.0`) were downloaded to ignored `.tools/scratch/ecdict/` and SHA-256 verified on 2026-12-11.
- `scripts/build_starter_dict.py` reproducibly filtered `skywind3000/ECDICT` (`ecdict.csv`, `MIT`) merged with `scripts/starter_seed_en_zh.tsv` (`MIT`) into the bundled 45,000-entry core starter pack (`2.86 MiB`, strictly `<= 4 MiB`).

| Pack ID | File | Entries | Size (bytes) | License | Attribution | SHA-256 |
| --- | --- | ---: | ---: | --- | --- | --- |
| `hy-starter-en-zh` | `app/src-tauri/resources/starter-en-zh.hydict.tsv.gz` | 45,000 | 3,003,792 | MIT | ECDICT (`https://github.com/skywind3000/ECDICT`) | `e2f2e7762b52c8a193f464fdd45d525e6f2040404669b3c4fda252efd2f9d4eb` |
| `cs-terms` | `app/src-tauri/resources/packs/cs-terms.hydict.tsv.gz` | 4,034 | 255,092 | MIT | ECDICT `[计]` + curated CS glossary (`scripts/build_domain_packs.py`) | `0fd84cb6a8b9cdaa3f7c85e8d8a2d09c6132d63f4f85a512d957d7b817d4bfac` |
| `math-stats` | `app/src-tauri/resources/packs/math-stats.hydict.tsv.gz` | 416 | 27,497 | MIT | ECDICT `[数]`/`[统]` + curated Math & Stats glossary (`scripts/build_domain_packs.py`) | `4f74d55e737bcdf8fb86ba02d0796dae1a8553c9a45eef9384a2c7fadf3f7399` |
| `ml-ai` | `app/src-tauri/resources/packs/ml-ai.hydict.tsv.gz` | 832 | 31,261 | MIT | ECDICT + curated AI/ML glossary (`scripts/build_domain_packs.py`) | `0b4ab0180fc52becec100be14af19ccf7ee54be7c78dba46f172e43c11edb228` |
| `medicine-core` | `app/src-tauri/resources/packs/medicine-core.hydict.tsv.gz` | 3,500 | 217,394 | MIT | ECDICT `[医]` (`https://github.com/skywind3000/ECDICT`) | `6204ad627fe36569dc748ccc64f73a5d27a27ad302d371b8adaf0246533ca353` |
| `finance-core` | `app/src-tauri/resources/packs/finance-core.hydict.tsv.gz` | 3,000 | 125,840 | MIT | ECDICT `[经]` (`https://github.com/skywind3000/ECDICT`) | `ec84e5010836591e72957665e79834988a28f11785c398ebe8ff65a72947395d` |
| `law-core` | `app/src-tauri/resources/packs/law-core.hydict.tsv.gz` | 2,500 | 145,239 | MIT | ECDICT `[法]` (`https://github.com/skywind3000/ECDICT`) | `09f33a2b81087be8bb5b038a25cca0eeb720236094dfaab27f54fd14b3ceff25` |
| `ru-zh-core` | `app/src-tauri/resources/packs/ru-zh-core.hydict.tsv.gz` | 100 | 4,034 | MIT | Hy-dictionary curated RU-ZH vocabulary (`scripts/build_domain_packs.py`) | `be157fe76a009524844777e6aa56028e61f51bd9164c07595520728b3cafc7b8` |
| `ecdict-full` | Remote download (`ecdict.csv`) | 770,611 | 66,009,548 | MIT | `https://github.com/skywind3000/ECDICT` | `d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc` |
| `cc-cedict` | Remote download (`cedict_1_0_ts_utf-8_mdbg.txt.gz`) | 125,568 | 3,990,591 | CC BY-SA 4.0 | `https://www.mdbg.net/chinese/dictionary?page=cc-cedict` | `9d0a4298c2fb70f2a6b2dcbfa5f9389628be79c42282f9e8511fc4201577b477` |
