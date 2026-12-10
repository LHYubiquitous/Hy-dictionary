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
- `scripts/build_starter_dict.py` reproducibly filters `skywind3000/ECDICT` (`ecdict.csv`, `MIT`) and/or `scripts/starter_seed_en_zh.tsv` (`MIT`) into a compact `<= 4 MiB` `.hydict.tsv.gz` starter pack. Because outbound GitHub/SourceForge bandwidth was severely throttled (~2 KB/s) during this build session, the currently bundled starter artifact is built from the MIT starter seed (244 curated bilingual entries) and upgrades cleanly to the full 45,000-entry ECDICT core pack by running `python3 scripts/build_starter_dict.py` on a normal network link.

| Pack ID | File | Entries | Size (bytes) | License | Attribution | SHA-256 |
| --- | --- | ---: | ---: | --- | --- | --- |
| `hy-starter-en-zh` | `app/src-tauri/resources/starter-en-zh.hydict.tsv.gz` | 244 | 16,697 | MIT | Hy-dictionary Open Starter Seed / ECDICT (`https://github.com/skywind3000/ECDICT`) | `a74f9714207a7da6ec8dcd56b64695e422198692c4a0f3c8a6a1937cb9e8a523` |
| `cs-terms` | `app/src-tauri/resources/packs/cs-terms.hydict.tsv.gz` | 34 | 2,649 | MIT | Hy-dictionary curated CS glossary (`scripts/build_domain_packs.py`) | `42ba30fe9a9f3b7cf00d5b9284fab09e788156ee9372815885aba9d447d3adca` |
| `math-stats` | `app/src-tauri/resources/packs/math-stats.hydict.tsv.gz` | 31 | 2,293 | MIT | Hy-dictionary curated Math & Stats glossary (`scripts/build_domain_packs.py`) | `64465f60ba46be6bdb15732ee8026da865d7fffa5d1bcb48cd1a248e5022dfac` |
| `ml-ai` | `app/src-tauri/resources/packs/ml-ai.hydict.tsv.gz` | 32 | 2,531 | MIT | Hy-dictionary curated AI/ML glossary (`scripts/build_domain_packs.py`) | `2f92bdfd26073af95c0a03ab50ecb20067257fadfbcaa02ccc8e5eae012e6d2d` |
| `ru-zh-core` | `app/src-tauri/resources/packs/ru-zh-core.hydict.tsv.gz` | 32 | 1,698 | MIT | Hy-dictionary curated RU-ZH vocabulary (`scripts/build_domain_packs.py`) | `76a36e791ffaf86ed690d483943527a14ded5160125d7dc7f8850ebbd01a7736` |
| `ecdict-full` | Remote download (`ecdict.csv`) | ~770,611 | ~67.2 MB | MIT | `https://github.com/skywind3000/ECDICT` | Enforced via remote manifest SHA-256 before activation |
| `cc-cedict` | Remote download (`cc-cedict.hydict.tsv.gz`) | ~124,000 | ~3.85 MB | CC BY-SA 4.0 | `https://www.mdbg.net/chinese/dictionary?page=cc-cedict` | Enforced via remote manifest SHA-256 before activation |
