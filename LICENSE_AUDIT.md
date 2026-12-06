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

Dictionary content, code, model weights and translations have separate rights. A locally imported file's usability does not imply permission to redistribute it. Keep all test fixtures original and freely licensed. Before public release, generate an SBOM and attribution notices from pinned dependencies and review all packaged assets.

## Locked Rust probe dependency metadata, Windows, 2026-11-29

`cargo fetch --manifest-path probes/rust_mdict_probe/Cargo.toml --locked`, followed by `cargo metadata --format-version 1 --locked --offline` and `cargo tree --locked --offline -e normal`, inspected the pinned `mdictlib 0.2.8` probe graph. All third-party package manifests reported permissive license expressions: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, Zlib or Unicode-3.0 combinations. `encoding_rs 0.8.44` reports `(Apache-2.0 OR MIT) AND BSD-3-Clause`; `unicode-ident 1.0.27` reports `(MIT OR Apache-2.0) AND Unicode-3.0`. `core_detect 1.0.0` uses the non-SPDX string `MIT/Apache-2.0`, which needs exact LICENSE-file review. The lock also includes target-specific packages that were not used in this Windows build, including an `r-efi` expression with an LGPL alternative; the chosen licensing path and notices require review before shipping. The local `rust_mdict_probe` crate has no declared license because it is an unpublished research tool. Manifest declarations are not a completed legal or source-provenance audit.
