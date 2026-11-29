# Phase 0 research and experiment log

Status: preliminary source review plus Windows real-file header and streaming probes. No parser or app has passed the full Phase 0 gate. Checked on 2026-11-29.

## Candidate parser shortlist

| Candidate | Observed from upstream | Next verification |
| --- | --- | --- |
| [mdictlib](https://github.com/lonelam/mdictlib) | MIT, Rust library, lazy file-backed MDX/MDD reads, distinct key ordinals, finite limits and persistent-key-index claims | Pin a release and run this sample's exact/duplicate/redirect/resource matrix; audit implementation and benchmark |
| [rs-mdict](https://github.com/unico-serein/rs-mdict) | MIT, Rust MDX/MDD lookup and resource APIs | Test malformed blocks, memory bounds, large-file indexing, supported variants |
| [mdict-parser](https://github.com/eatgrass/mdict-parser) | MIT, Rust MDX parsing; upstream lists MDD as unimplemented | Not sufficient alone for paired-resource requirement |
| [mdict-rs](https://github.com/Initsnow/mdict-rs) | AGPL-3.0-only, conservative v2.0 coverage and lazy access claims | License decision before embedding; test sample and feature flags |
| [js-mdict](https://github.com/terasum/js-mdict) | Upstream reports AGPL-3.0 transition in March 2026 | Check exact pinned version/license; cannot assume old MIT terms for latest code |
| [mdtta](https://pypi.org/project/mdtta/), 2.0.2 | MIT Python package; local Windows scan decoded the supplied MDX/MDD pair | Research comparator only; verify random lookup, redirect resolution, bounds and both OSes before selecting a core |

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
| Exact `run`, `went`, `back out of` | Match count, redirect status, sanitized field shapes | Windows streaming scan: `run` 1, `went` 1, `back out of` 0; shapes and random lookup pending |
| Duplicate headwords | Count and distinct ordinal IDs | 1,228 duplicate headword groups; ordinal identity pending |
| `@@@LINK` | Cycle/depth behavior and target resolution | 150,260 redirect records counted; resolution/cycle/depth pending |
| CSS/image/audio via MDD | Resource keys, bytes, MIME and blocked traversal | 1 CSS and 1,385 images decoded; no audio extension observed; MIME/traversal pending |
| Cold/warm open, 100 lookups | Times and peak process memory | Pending parser |
| Corrupt/truncated copies | Scoped error, no crash or excessive allocation | Pending parser |
| Windows/macOS repeat | Toolchain, OS and same checks | Windows streaming comparator partial; macOS `NOT_RUN` |

### Windows streaming experiment, 2026-11-29

Host: Windows, Python 3.14.4, `mdtta==2.0.2` installed from official PyPI into ignored project `.venv`. Command: `.venv/Scripts/python.exe probes/local_mdtta_probe.py <local-sample-dir>`. Input: MDX 54,018,469 bytes (SHA-256 prefix `bbea73261206`), paired MDD 138,373,404 bytes (prefix `9b1bffe2404a`). The script emits counts and byte lengths only; no headwords other than the three planned probes, definitions, resource keys or payloads are stored in Git.

| Measure | Observed |
| --- | --- |
| Full MDX stream | 205,027 entries in 2.850 s; 1,228 duplicate headword groups; 150,260 records beginning with `@@@LINK` |
| Exact targets | `run`: 1 record, 287,656 bytes, no redirect; `went`: 1 record, 1,392 bytes, no redirect; `back out of`: 0 |
| Full MDD stream | 1,388 resources in 0.887 s: 1 CSS, 1,385 image extensions, 2 other; first CSS payload 5,096 bytes and first image payload 143,189 bytes |

These are one-run wall times, not a benchmark. Peak RSS is unknown. The scanner decodes every record sequentially and classifies MDD keys by extension; it does not prove indexed lookup, redirect resolution, MIME correctness, duplicate ordinal identity, safe HTML rendering, corrupted-input behavior, or macOS compatibility. The sample has no observed audio extension, so audio retrieval remains `NOT_RUN` for this corpus. The Python parser is a comparator, not the selected application core.

Two other pinned Python candidates failed before any real-file record result: `readmdict==0.1.1` imported with a mandatory `python-lzo` error on Python 3.14; `mdict-mquery==2.1.0` raised `NameError` during the first MDX index build. The latter also loads a local pickle cache on warm open, which requires a separate security decision before using it with untrusted dictionary-derived files. No result from either failure is counted as parser support.

## Reproducible evidence format

For each experiment record date, OS/architecture, toolchain versions, parser git revision or package version, input byte lengths and SHA-256 prefix (never upload source), command, elapsed time, peak memory, expected and observed sanitized outcome, and limitations. Keep full hashes local if they reveal sensitive corpus provenance. Do not paste dictionary definitions into issues or CI logs.
