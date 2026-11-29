# Phase 0 research and experiment log

Status: preliminary source review plus real-file header probe. No parser or app has passed end-to-end validation. Checked on 2026-11-29.

## Candidate parser shortlist

| Candidate | Observed from upstream | Next verification |
| --- | --- | --- |
| [mdictlib](https://github.com/lonelam/mdictlib) | MIT, Rust library, lazy file-backed MDX/MDD reads, distinct key ordinals, finite limits and persistent-key-index claims | Pin a release and run this sample's exact/duplicate/redirect/resource matrix; audit implementation and benchmark |
| [rs-mdict](https://github.com/unico-serein/rs-mdict) | MIT, Rust MDX/MDD lookup and resource APIs | Test malformed blocks, memory bounds, large-file indexing, supported variants |
| [mdict-parser](https://github.com/eatgrass/mdict-parser) | MIT, Rust MDX parsing; upstream lists MDD as unimplemented | Not sufficient alone for paired-resource requirement |
| [mdict-rs](https://github.com/Initsnow/mdict-rs) | AGPL-3.0-only, conservative v2.0 coverage and lazy access claims | License decision before embedding; test sample and feature flags |
| [js-mdict](https://github.com/terasum/js-mdict) | Upstream reports AGPL-3.0 transition in March 2026 | Check exact pinned version/license; cannot assume old MIT terms for latest code |

These are upstream claims, not measured compatibility. No code copied into this repository.

## Other reuse candidates

- [GoldenDict-ng](https://github.com/xiaoyifang/goldendict-ng): useful reference for formats, UI behavior and large dictionaries; GPLv3+ means copying code requires a deliberate license decision.
- [ECDICT](https://github.com/skywind3000/ECDICT): possible open baseline for English–Chinese entries; audit the specific data files, provenance and schema before redistribution. Repo license alone is insufficient for third-party corpora.
- Easydict, Medict, OpenMDict, LumaLex, WordNet and Wiktextract: **not yet verified at code, data, license and maintenance level**. Do not mark selected based on name or README alone.

## Translation candidates

- [Argos Translate](https://github.com/argosopentech/argos-translate): offline Python library supporting Chinese/English in upstream documentation; a desktop integration and model package licenses/size require proof. First-use resource download can undermine offline expectations; prepare offline and test.
- [LibreTranslate](https://docs.libretranslate.com/guides/faq/): self-hosted server can be free to run, but the official hosted production API requires a paid key. A local service adds deployment/model overhead and is not a zero-cost cloud default.
- System translation and commercial APIs: terms, quotas, prices, availability on both desktop OSes, and transmission privacy **not yet verified**. No default provider selected.

## Real sample observations (Windows host)

The user supplied a local commercial Oxford MDX (54,018,469 bytes) and MDD (138,373,404 bytes). The header-only probe validated each bounded UTF-16LE XML header and Adler-32 checksum. Both advertise MDict engine 2.0; the MDX header advertises UTF-8 entries and `Encrypted=0`. The corpus is ignored, and no entry text is committed. These facts do not establish that records or MDD resources decode.

Run the header probe with `python probes/mdict_header.py <local-mdx> <local-mdd>`. Commands and outcomes below should contain no copyrighted entry payloads.

| Check | Expected recorded result | Current |
| --- | --- | --- |
| Header/checksum | Both valid, size and version | Pass, header-only |
| Exact `run`, `went`, `back out of` | Match count, redirect status, sanitized field shapes | Pending parser |
| Duplicate headwords | Count and distinct ordinal IDs | Pending parser |
| `@@@LINK` | Cycle/depth behavior and target resolution | Pending parser |
| CSS/image/audio via MDD | Resource keys, bytes, MIME and blocked traversal | Pending parser |
| Cold/warm open, 100 lookups | Times and peak process memory | Pending parser |
| Corrupt/truncated copies | Scoped error, no crash or excessive allocation | Pending parser |
| Windows/macOS repeat | Toolchain, OS and same checks | Windows parser pending; macOS unavailable |

## Reproducible evidence format

For each experiment record date, OS/architecture, toolchain versions, parser git revision or package version, input byte lengths and SHA-256 prefix (never upload source), command, elapsed time, peak memory, expected and observed sanitized outcome, and limitations. Keep full hashes local if they reveal sensitive corpus provenance. Do not paste dictionary definitions into issues or CI logs.
