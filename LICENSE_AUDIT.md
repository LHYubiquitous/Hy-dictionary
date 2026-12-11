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
| [Argos ru↔en models 1.9](https://github.com/argosopentech/argospm-index/blob/main/index.json) (`translate-ru_en-1_9.argosmodel`, `translate-en_ru-1_9.argosmodel` from `argos-net.com/v1/`) | Argos index/library is MIT/CC0; underlying OPUS-MT / Argos model archives carry CC BY 4.0 / per-package README terms | Optional user-triggered on-demand desktop download into App Data (never bundled in repo or installers); enables offline `RU ↔ EN` and 2-hop `RU ↔ ZH` pivot | Keep out of Git and shipped installers; verify archive attribution before any future redistribution |
| Google Translate Free (`translate.googleapis.com/translate_a/single?client=gtx`) | Unofficial public web-client endpoint; no bundled code/weights; subject to upstream rate-limiting and terms of service | Opt-in online provider (`google-free`, off by default on desktop per D-003); zero API key required | Clearly labeled unofficial opt-in endpoint; never invoked unless user explicitly enables online translation and selects it |
| [miniz_oxide 0.9.1](https://crates.io/crates/miniz_oxide) | MIT OR Zlib OR Apache-2.0 | Direct dependency of `hy-core` (`core/src/dsl.rs`) for bounded RFC 1952 GZIP / dictzip (`.dsl.dz`, `.dsl.gz`) decompression | Already pinned in `core/Cargo.lock` and `app/src-tauri/Cargo.lock` via `mdictlib`; zero new crates fetched |
| [FreeDict + WikDict `rus-zho.tei`](https://download.wikdict.com/dictionaries/tei/recommended/rus-zho.tei) & [Kaikki / Wiktionary](https://kaikki.org/dictionary/Russian/) | CC BY-SA 4.0 (Wiktionary contributors via DBnary / wiktextract) | On-demand open-source RU→ZH dictionary generator (`scripts/build_ru_zh_dict.py`, Python stdlib only) outputting `.hydict.tsv.gz` & `.dsl.gz` | Keep generated CC BY-SA 4.0 packs out of Git until project license/redistribution is finalized; distribute only with explicit CC BY-SA 4.0 attribution |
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
