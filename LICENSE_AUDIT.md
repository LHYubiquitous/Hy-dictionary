# License and provenance ledger

Third-party code is consumed through pinned dependencies; no private dictionary content is included. This ledger records upstream claims; verify exact versions, dependency trees and redistribution terms before inclusion. Project license remains undecided.

| Component | Upstream license claim | Intended mode | Gate |
| --- | --- | --- | --- |
| [mdictlib 0.2.8](https://github.com/lonelam/mdictlib) | MIT per crate manifest | Local Rust interoperability comparator | Cargo.lock pins dependencies; audit their licenses and implementation before shipped use |
| [whatlang 0.18.0](https://github.com/greyblake/whatlang-rs) | MIT per crate manifest | Local source-language detection before offline/online translation routing | Cargo.lock pins exact version and `hashbrown` dependency; short inputs remain uncertain and use conservative routing |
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
| [Argos de↔en models 1.3](https://github.com/argosopentech/argospm-index/blob/main/index.json) (`translate-de_en-1_3.argosmodel` 150,512,831 B, `translate-en_de-1_3.argosmodel` 150,508,297 B from `argos-net.com/v1/`) | Argos index/library is MIT/CC0; underlying OPUS-MT / Argos model archives carry CC BY 4.0 / per-package README terms | Optional user-triggered on-demand desktop download into App Data (never bundled in repo or installers); enables offline `DE ↔ EN` and 2-hop `DE ↔ ZH` / `DE ↔ RU` pivot | Keep out of Git and shipped installers; HTTP/2 200 & exact byte lengths verified on 2026-12-11 against `argos-net.com/v1/` |
| Google Translate Free (`translate.googleapis.com/translate_a/single?client=gtx`) | Unofficial public web-client endpoint; no bundled code/weights; subject to upstream rate-limiting and terms of service | Opt-in online provider (`google-free`, off by default on desktop per D-003); zero API key required | Clearly labeled unofficial opt-in endpoint; never invoked unless user explicitly enables online translation and selects it |
| [miniz_oxide 0.9.1](https://crates.io/crates/miniz_oxide) | MIT OR Zlib OR Apache-2.0 | Direct dependency of `hy-core` (`core/src/dsl.rs`) for bounded RFC 1952 GZIP / dictzip (`.dsl.dz`, `.dsl.gz`) decompression | Already pinned in `core/Cargo.lock` and `app/src-tauri/Cargo.lock` via `mdictlib`; zero new crates fetched |
| [FreeDict + WikDict `rus-zho.tei`](https://download.wikdict.com/dictionaries/tei/recommended/rus-zho.tei) & [Kaikki / Wiktionary](https://kaikki.org/dictionary/Russian/) | CC BY-SA 4.0 (Wiktionary contributors via DBnary / wiktextract) | On-demand open-source RU→ZH dictionary generator (`scripts/build_ru_zh_dict.py`, Python stdlib only) outputting `.hydict.tsv.gz` & `.dsl.gz` | Keep generated CC BY-SA 4.0 packs out of Git until project license/redistribution is finalized; distribute only with explicit CC BY-SA 4.0 attribution |
| [FreeDict + WikDict `deu-zho.tei`](https://download.wikdict.com/dictionaries/tei/recommended/deu-zho.tei), [`zho-deu.tei`](https://download.wikdict.com/dictionaries/tei/recommended/zho-deu.tei), [Kaikki / German Wiktionary](https://kaikki.org/dictionary/German/) & optional local [HanDeDict](https://handedict.zydeo.net/) (`gugray/HanDeDict` commit `d75d5cb8657dd48eff8d139ac93dea3d580272c4`, `handedict.u8` 61,781,393 B, SHA-256 `7444cbbb7000472a1bd1785dfd05aee74e915ccd34bad8c06f895f8bc35be3e3`) | WikDict/Kaikki: CC BY-SA 4.0 (Wiktionary contributors); HanDeDict: CC BY-SA 3.0 (`handedict.u8` header) / CC BY-SA 2.0 (`README.md`) | On-demand open-source DE→ZH dictionary generator (`scripts/build_de_zh_dict.py`, Python stdlib only) outputting `.hydict.tsv.gz` & `.dsl.gz` compatible with `hy-core::dsl` | Bundle only the reviewed HanDeDict snapshot and `de-zh-full` pack with source and license attribution; keep other downloaded datasets outside Git |
| [MiniSBD](https://github.com/LibreTranslate/MiniSBD/blob/main/README.md) | Upstream declares AGPLv3 for code and converted models | Local sentence-splitting research only | Do not bundle into a release without deliberate license decision and full dependency review |
| [pdfjs-dist 4.10.38](https://github.com/mozilla/pdf.js) | Apache-2.0 (`LICENSE` vendored alongside assets) | Vendored browser runtime (`app/ui/vendor/pdfjs/`: `pdf.min.mjs`, `pdf.worker.min.mjs`, `cmaps/`, `standard_fonts/`) for offline PDF rendering & text extraction | Keep Apache-2.0 `LICENSE` file in bundle; zero GPL/AGPL transitive dependencies |
| Apple `Vision.framework` (`macos_vision_ocr.m`) | macOS/iOS system framework (dynamically linked) | Native Apple offline OCR bridge | System API only; no third-party model weights redistributed |
| Windows WinRT `Windows.Media.Ocr` (`vision.rs`) | Windows built-in OS API | Native Windows offline OCR bridge via hidden PowerShell WinRT | System API only; zero bundled binaries/weights |
| User supplied Oxford MDX/MDD and extras | Commercial, redistribution rights unverified | Local interoperability test only | Never commit, bundle, publish, quote entries or upload to CI |
| [reqwest 0.13](https://crates.io/crates/reqwest) | MIT OR Apache-2.0 | Pure-Rust HTTP/SSE transport for Desktop + Mobile (`app/src-tauri/src/http.rs`) | Already in `app/src-tauri/Cargo.lock` (`0.13.5`); configured with `default-features = false` + `rustls-no-provider` |
| [rustls 0.23](https://crates.io/crates/rustls) (with `ring`) | Apache-2.0 OR ISC OR MIT (`ring`: ISC / OpenSSL-derived permissive) | Pure-Rust TLS backend for App HTTP on Desktop + Android; iOS selects native TLS | Same `rustls` + `ring` stack used by `tauri 2.13.0` (`rustls-tls`); verify `ring` NOTICE before public release |
| [native-tls 0.2.18](https://crates.io/crates/native-tls) / [hyper-tls 0.6](https://crates.io/crates/hyper-tls) / [tokio-native-tls 0.3](https://crates.io/crates/tokio-native-tls) | MIT OR Apache-2.0 / MIT-Apache-2.0 / MIT per crate manifests | iOS App HTTP uses Apple Security.framework TLS through `reqwest` after live Google Free HTTP 429 with rustls | `Cargo.lock` also records platform-specific OpenSSL crates; the iOS target uses Security.framework, and Android target check must remain green |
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
- Full upstream `skywind3000/ECDICT` `ecdict.csv` (770,611 entries, 66,009,548 bytes) and CC-CEDICT (`CC BY-SA 4.0`) were inspected on 2026-12-11. MDBG regenerates its export and prohibits scripted access on its download page. The app uses the unchanged 2026-10-07 gzip export redistributed in a fixed GitHub release; its 3,979,067 bytes and 125,215 entries match the source header. The installer verifies SHA-256, gzip, UTF-8, source/license header, every-entry syntax, size, entry count, and parser count. Future dictionary revisions require a new pinned asset and audit.
- `scripts/build_starter_dict.py` reproducibly filtered `skywind3000/ECDICT` (`ecdict.csv`, `MIT`) merged with `scripts/starter_seed_en_zh.tsv` (`MIT`) into the bundled 45,000-entry core starter pack (`2.86 MiB`, strictly `<= 4 MiB`).

| Pack ID | File | Entries | Size (bytes) | License | Attribution | SHA-256 |
| --- | --- | ---: | ---: | --- | --- | --- |
| `hy-starter-en-zh` | `app/src-tauri/resources/starter-en-zh.hydict.tsv.gz` | 45,000 | 3,003,792 | MIT | ECDICT (`https://github.com/skywind3000/ECDICT`) | `e2f2e7762b52c8a193f464fdd45d525e6f2040404669b3c4fda252efd2f9d4eb` |
| `cs-terms` | `app/src-tauri/resources/packs/cs-terms.hydict.tsv.gz` | 4,034 | 74,318 | MIT | ECDICT `[计]` + curated CS glossary (`scripts/build_domain_packs.py`) | `1068281b506ac89dda150949fc7a2f33a9d0e08353584416032bee20de681b3e` |
| `math-stats` | `app/src-tauri/resources/packs/math-stats.hydict.tsv.gz` | 216 | 9,526 | MIT | ECDICT `[数]`/`[统]` + curated Math & Stats glossary (`scripts/build_domain_packs.py`) | `3c9bfb0f0a9c8d44270ad6bdaa80302fa0455717ece9cb73e165e77ef4f9b396` |
| `ml-ai` | `app/src-tauri/resources/packs/ml-ai.hydict.tsv.gz` | 194 | 9,227 | MIT | ECDICT + curated AI/ML glossary (`scripts/build_domain_packs.py`) | `d9c143e13d3e22bd609b74057c1bc0d0e1c2d21f361c7a8215ac36edb303e6b6` |
| `medicine-core` | `app/src-tauri/resources/packs/medicine-core.hydict.tsv.gz` | 3,500 | 73,360 | MIT | ECDICT `[医]` (`https://github.com/skywind3000/ECDICT`) | `bf100b8299aea299a4b837132df4e075567e09afe2d3f8f3abfc7709ecee9bc3` |
| `finance-core` | `app/src-tauri/resources/packs/finance-core.hydict.tsv.gz` | 3,000 | 55,546 | MIT | ECDICT `[经]` (`https://github.com/skywind3000/ECDICT`) | `b9034e9d9f4554080934cea9f52473af7a9d69eff879cbdf16033a9f46ef8847` |
| `law-core` | `app/src-tauri/resources/packs/law-core.hydict.tsv.gz` | 2,500 | 61,423 | MIT | ECDICT `[法]` (`https://github.com/skywind3000/ECDICT`) | `81207d1274d0d17c332de9629b34c03ab6c0693845828209f875129e4591fe60` |
| `ru-zh-core` | `app/src-tauri/resources/packs/ru-zh-core.hydict.tsv.gz` | 100 | 4,094 | MIT | Hy-dictionary curated RU-ZH vocabulary (`scripts/build_domain_packs.py`) | `2cbe3948fe9f4808c8c66d6f3e790269fbe416ec044a9c055972098c6bb6da2b` |
| `de-zh-core` | `app/src-tauri/resources/packs/de-zh-core.hydict.tsv.gz` | 197 | 8,610 | MIT | Hy-dictionary curated DE-ZH/EN core vocabulary (`scripts/build_domain_packs.py`) | `a6a794e72825adba9ec1c681a646b4cfb2bc2d0ec77f8783c4611b83f38d1a9e` |
| `de-zh-full` | `app/src-tauri/resources/packs/de-zh-full.hydict.tsv.gz` | 130,001 | 2,528,376 | CC BY-SA 4.0 | [WikDict/Wiktionary](https://www.wikdict.com/) (CC BY-SA 4.0) and [HanDeDict](https://handedict.zydeo.net/) (CC BY-SA 3.0), adapted and combined under CC BY-SA 4.0; `scripts/build_de_zh_dict.py` | `cf2537e99959ee95a808745ba911cfc6bf043aa145fd3b51e3a9911423457604` |
| `ecdict-full` | Remote download (`ecdict.csv`) | 770,611 | 66,009,548 | MIT | `https://github.com/skywind3000/ECDICT` | `d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc` |
| `cc-cedict` | Pinned GitHub release (`1.0+20261007032622`, original MDBG gzip export) | 125,215 | 3,979,067 | CC BY-SA 4.0 | `https://www.mdbg.net/chinese/dictionary?page=cc-cedict`; unchanged mirror `https://github.com/oxalis-ink/cc-cedict` | `00e6c188df0056c42c0448386d0b4f532aa805d9fdd87aef139f72b421ace2f4` |
| `handedict-zh-de` | Bundled `app/src-tauri/resources/packs/handedict.u8` (`gugray/HanDeDict` @ `d75d5cb8`) | 161,292 | 61,781,393 | CC BY-SA 3.0 | `https://handedict.zydeo.net/` | `7444cbbb7000472a1bd1785dfd05aee74e915ccd34bad8c06f895f8bc35be3e3` |

## Android on-device offline translation & network failover (`feat/android-offline-ct2`), macOS, 2026-12-11

### Native Android C++ runtime (`libhy_ct2.so`, `arm64-v8a`, compiled from pinned tags in CI)
- [`OpenNMT/CTranslate2 v4.5.0`](https://github.com/OpenNMT/CTranslate2/releases/tag/v4.5.0): `MIT` (built statically with `-DWITH_RUY=ON -DOPENMP_RUNTIME=NONE`; bundled submodules: `google/ruy` `Apache-2.0`, `google/cpu_features` `Apache-2.0`, `gabime/spdlog` `MIT`, `cxxopts` `MIT`, `half` `MIT`, `nlohmann/json` `MIT`, `thrust` not enabled). Zero GPL/AGPL components.
- [`google/sentencepiece v0.2.0`](https://github.com/google/sentencepiece/releases/tag/v0.2.0): `Apache-2.0` (built statically with `SPM_USE_BUILTIN_PROTOBUF=ON`; bundled `protobuf-lite` is `BSD-3-Clause`).
- `flate2 1.1.11` (`default-features = false, features = ["rust_backend"]`): `MIT OR Apache-2.0` — added as a direct dependency of `app/src-tauri/Cargo.toml` for pure-Rust `.argosmodel` ZIP extraction (`app/src-tauri/src/argos_zip.rs`). Already pinned in `app/src-tauri/Cargo.lock` via `hy-core`; zero new crates downloaded.

### Optional online & offline model endpoints (never bundled in repo or APK)
- **Argos `.argosmodel` packs (1.9)**: User-triggered on-demand download (with custom mirror URL support + multi-host fallback across `data.argosopentech.com`, `www.argosopentech.com`, `argos-net.com`, and `github.com/argosopentech/argospm-index`) or 100% offline local `.argosmodel` file import. Model archives are never committed to Git or bundled in the APK.
- **Yandex Cloud Translate API v2** (`https://translate.api.cloud.yandex.net/translate/v2/translate`): Opt-in online provider (`kind: "yandex"`) using user-supplied API key / IAM token stored in OS credential storage (`AndroidKeyStore` / Keychain / Credential Manager). Zero third-party SDK bundled.

## Android offline real-time voice translation (`feat/android-offline-voice-ru-zh`), macOS, 2026-12-20

### Bundled Android native runtime (`arm64-v8a` only, extracted from pinned official AAR during Android build)
- [`k2-fsa/sherpa-onnx` v2.0.4](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.4) (`sherpa-onnx-static-link-onnxruntime-2.0.4.aar`, SHA-256 `0a8a733aeec4da28f0a22375606ee1c7d8b9c7125babd707a9a0d4e3a3975087`): `Apache-2.0`. Only `classes.jar` (263 KB) and `jni/arm64-v8a/libsherpa-onnx-jni.so` (26.5 MB uncompressed, ~9.8 MB compressed) are staged into Tauri's generated Android project by `app/scripts/fetch_android_sherpa.sh` after SHA-256 verification. Zero GPL/AGPL components.
- [`microsoft/onnxruntime`](https://github.com/microsoft/onnxruntime/blob/main/LICENSE) (statically linked inside `libsherpa-onnx-jni.so`): `MIT`.
- Android system `android.speech.tts.TextToSpeech`: OS platform API only; zero third-party TTS weights or binaries bundled.

### Newly added Rust dependencies (`app/src-tauri/Cargo.toml` / `app/src-tauri/Cargo.lock`)
- `bzip2 0.6.1`: `MIT OR Apache-2.0` — pure-Rust streaming `.tar.bz2` decompression for verified Sherpa-ONNX ASR archives.
- `libbz2-rs-sys 0.2.8`: `bzip2-1.0.6` (BSD-like permissive license) — pure-Rust default backend for `bzip2 0.6.1` (zero C dependencies, zero cross-compilation toolchain requirements).

### On-demand offline voice models (NEVER committed to Git or bundled in APK)
All voice models are downloaded only on explicit user action or imported locally offline, with exact SHA-256 verification before atomic activation:

| Model ID | Upstream Asset & Release URL | Size (bytes) | Pinned SHA-256 | License & Attribution |
| --- | --- | ---: | --- | --- |
| `silero-vad` | [`silero_vad.onnx`](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx) | 643,854 | `9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6` | `MIT` ([`snakers4/silero-vad`](https://github.com/snakers4/silero-vad/blob/master/LICENSE)) |
| `asr-ru` | [`sherpa-onnx-nemo-transducer-giga-am-v2-russian-2025-04-19.tar.bz2`](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-transducer-giga-am-v2-russian-2025-04-19.tar.bz2) | 172,422,327 | `6c4bec4c4a70961fc4ec583bf5506089480a9a649c1816ef96b6e4fb8338cd71` | `MIT` ([`salute-developers/GigaAM`](https://github.com/salute-developers/GigaAM/blob/main/LICENSE)) |
| `asr-zh` | [`sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2`](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2) | 163,002,883 | `7d1efa2138a65b0b488df37f8b89e3d91a60676e416f515b952358d83dfd347e` | Code `MIT` ([`FunAudioLLM/SenseVoice`](https://github.com/FunAudioLLM/SenseVoice/blob/main/LICENSE)); Weights `FunASR Model Open Source License Agreement v1.1` ([`modelscope/FunASR/MODEL_LICENSE`](https://github.com/modelscope/FunASR/blob/main/MODEL_LICENSE), free to use/copy/modify/share with attribution; non-OSI clause 4.2 noted — never redistributed in repo/APK). Official Mandarin ITN + punctuation build (`2024-07-17`; the newer `2025-09-09` build is a Cantonese-finetuned variant without Mandarin punctuation and is accepted only as an alternate offline import hash). Evaluated `sherpa-onnx-paraformer-zh-small-2024-03-09` (77.9 MB) as an alternative: it shares the same Alibaba FunASR `MODEL_LICENSE` and lacks built-in punctuation/ITN needed by Argos `zh→en→ru` segmentation, so SenseVoice int8 was retained with strict single-recognizer lazy load/unload (`HyVoiceEngine`) to prevent Android OOM alongside Argos CT2. |
