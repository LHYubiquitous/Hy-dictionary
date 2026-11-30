# Phase 0 research and experiment log

Status: preliminary source review plus Windows real-file header and streaming probes. No parser or app has passed the full Phase 0 gate. Checked on 2026-11-29.

## Candidate parser shortlist

| Candidate | Observed from upstream | Next verification |
| --- | --- | --- |
| [mdictlib](https://github.com/lonelam/mdictlib) | MIT, Rust library, lazy file-backed MDX/MDD reads, distinct key ordinals and finite limits; pinned 0.2.8 passed a partial Windows real-sample matrix below | Audit implementation and dependencies; test persistent index reopen, deeper corruption and macOS |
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

### Local English→Chinese Argos experiment, Windows, 2026-12-01

On Windows/CPython 3.12.12, installed `argostranslate==1.11.0` and its resolved dependencies in ignored `.tools/argos-venv`. The official [package index](https://github.com/argosopentech/argospm-index/blob/main/index.json) identified direct `en→zh` model 1.9; downloaded its 70,743,021-byte archive into ignored `.tools`, along with an English MiniSBD model (188,043 bytes). Argos settings and the MiniSBD cache were redirected under `.tools`. No dictionary text or user data was sent to a provider; only original test sentences were translated locally. Offline-ready test command: `.tools/argos-venv/Scripts/python.exe -c "import argostranslate.translate as t; ..."` with `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `ARGOS_PACKAGES_DIR`, `ARGOS_CHUNK_TYPE=MINISBD`, and `ARGOS_STANZA_AVAILABLE=0` set to project-local values. The first three short translations took 0.9 s after process/model startup (one run, not a benchmark):

| Original input | Observed output | Assessment |
| --- | --- | --- |
| The small blue robot opened the library door. | 小蓝机器人打开图书馆门. | Meaning broadly retained; terse phrasing |
| Please close the window before the rain starts. | 雨起前请关窗. | Understandable but unnatural phrasing |
| I looked up the word and saved it for later. | 我查了一下这个字,留了一会儿 | “saved it for later” meaning lost; quality failure |

Default Argos sentence splitting tried to fetch Stanza resources on first use and failed without network. `ARGOS_CHUNK_TYPE=MINISBD` also attempted a model download until the ONNX file was preplaced in Argos's project-local MiniSBD cache. The subsequent local translation succeeded without network access in the execution sandbox. The checked-in `translation_provider.py` requires explicit enablement, preflights both model files, bounds input and process time, preserves the original text, and keeps translation provenance separate. Its three dependency-free boundary tests passed on Windows/Python 3.14.4; the real-model call passed on Python 3.12.12. Online transfer, online-provider opt-in, macOS model execution, packaged desktop integration, quality across a representative corpus, and peak memory remain `NOT_RUN`.

The [Argos Python release](https://pypi.org/project/argostranslate/1.11.0/) is MIT licensed; the installed en→zh package README identifies its underlying OPUS model as CC BY 4.0. [MiniSBD's repository](https://github.com/LibreTranslate/MiniSBD/blob/main/README.md) declares AGPLv3, including its converted models. This is a **license gate for distribution**: local research use does not establish a compatible, publishable desktop bundle. Model 1.9 has no explicit license field in its index metadata, so verify exact archive and attribution terms before any shipment. The local route has no per-request provider fee; the observed project-local environment occupied 890,023,894 bytes across 22,396 files, and the unpacked translation model occupied 85,640,765 bytes across 8 files. Those are research-environment sizes, not packaged-app measurements. Packaging size and maintenance costs remain unmeasured. The [LibreTranslate FAQ](https://docs.libretranslate.com/guides/faq/) states its hosted production API requires a paid key; no online API was called.

## Real sample observations (Windows host)

The user supplied a local commercial Oxford MDX (54,018,469 bytes) and MDD (138,373,404 bytes). The header-only probe validated each bounded UTF-16LE XML header and Adler-32 checksum. Both advertise MDict engine 2.0; the MDX header advertises UTF-8 entries and `Encrypted=0`. The corpus is ignored, and no entry text is committed. These facts do not establish that records or MDD resources decode.

Run the header probe with `python probes/mdict_header.py <local-mdx> <local-mdd>`. Commands and outcomes below should contain no copyrighted entry payloads.

| Check | Expected recorded result | Current |
| --- | --- | --- |
| Header/checksum | Both valid, size and version | Pass, header-only |
| Exact `run`, `went`, `back out of` | Match count, redirect status, sanitized field shapes | Rust indexed lookup agrees with Python counts; structured shapes pending |
| Duplicate headwords | Count and distinct ordinal IDs | 1,228 duplicate groups in Python scan; Rust located one group with 2 distinct ordinals |
| `@@@LINK` | Cycle/depth behavior and target resolution | 150,260 redirect records in Python scan; Rust resolved a bounded sample of 100; synthetic success/missing/cycle/depth/malformed cases passed |
| CSS/image/audio via MDD | Resource keys, bytes, MIME and blocked traversal | Rust read one CSS and one image; CSS decoded as UTF-8 and one JPEG signature matched its extension; broader MIME/traversal pending; no audio extension observed |
| Cold/warm open, 100 lookups | Times and peak process memory | Rust 100/100 found on two passes; persistent sidecar reopened in a second process; external RSS pending |
| Corrupt/truncated copies | Scoped error, no crash or excessive allocation | Rust rejected 32-byte truncation and a modified header; deeper malformed blocks pending |
| Windows/macOS repeat | Toolchain, OS and same checks | Windows real sample partial; macOS real sample `NOT_RUN`; synthetic CI passed on both runners |

CI scope: [run 46263650776](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46263650776) passed on `windows-latest` and `macos-latest` with Python 3.13 header fixtures and Rust 1.97.1 synthetic parser boundary checks. The commercial sample stayed local. Thus macOS synthetic parser checks passed, while macOS real-sample interoperability and framework builds remain `NOT_RUN` without a real test machine.

## Structured-entry and raw-fallback fixture experiment, 2026-12-01

Original, independently redistributable fixtures: `probes/fixtures/structured_entry.xhtml` and `probes/fixtures/complex_raw_entry.html`. Command on Windows/Python 3.14.4: `python -m unittest -v test_entry_adapter.py` from `probes`; 5/5 passed. `entry_adapter.py` accepts an explicit source ID and ordinal, extracts a known `hy-fixture-v1` headword and two senses as dictionary-authored fields, and retains the exact input raw markup. Unknown, hostile, malformed and oversized markup returns `raw_only`; the fallback escapes the complete source into a text `<pre>`. Tests also reject unmapped text and nested paragraphs so a partial structured extraction is not silently presented as complete. No Oxford-derived text appears in the fixtures or tests. This proof is limited to an original XHTML schema; rich browser rendering, CSS/media handling, real dictionary schema adaptation, and Windows/macOS app rendering remain `NOT_RUN`.

## Isolated raw-source browser probe, Windows, 2026-12-01

`probes/raw_renderer/host.html` uses a restrictive CSP and `host.js` places an allowlisted fixture into a `<pre>` with `textContent`. Run `python -m http.server 8765 --bind 127.0.0.1 --directory probes`, then open `http://127.0.0.1:8765/raw_renderer/host.html?fixture=complex` in a local browser. Tested with Playwright CLI 0.1.25 and Headless Chromium 158 on Windows. Commands: Playwright `goto`, `snapshot`, and `eval` on `?fixture=complex`, `?fixture=..%2Ffixture-only%2Fescape`, and `?fixture=structured`.

| Probe | Observed |
| --- | --- |
| Hostile raw fixture | `data-state=ready`; literal `<script>` remained in `textContent`; zero child elements under `#raw`; fixture script and click handler flags stayed false |
| File/external URLs in fixture | No parsed CSS/image/link elements; browser resource timing and local server access log contained only `host.css`, `host.js`, and the allowlisted local fixture |
| Traversal-like fixture parameter | `data-state=rejected`, “Unknown fixture”; no fixture request, only host CSS/JS |
| Structured fixture source | `data-state=ready`; complete closing `</article>` visible as text; zero child elements under `#raw` |

These observations support a safe complete **source-text** fallback in Chromium for the original fixtures. The fixture's URL, CSS and link payloads were never interpreted, so they do not validate a rich HTML renderer, app-mediated resources, external navigation prompts, Tauri WebView2, or macOS WKWebView. The CSP is defense in depth; `textContent` and the fixture allowlist are the primary barriers in this prototype. No commercial dictionary content was used in the browser.

### Same-source resource key policy, 2026-12-01

Added `probes/resource_policy.py` with original tests; command on Windows/Python 3.14.4: `python -m unittest -v test_resource_policy.py` from `probes`, 3/3 passed (the combined Python suite passed 14/14). The function takes a validated source ID and the caller's known MDD key set, decodes a URL once, rejects residual percent escapes, schemes, UNC paths, query/fragment, controls, empty/dot/traversal segments, and then returns only an exact allowlisted key under that source identity. Original CSS/image paths resolve; external, file, data, JavaScript, encoded traversal, double encoding, unknown key and invalid source fixtures do not. It never reads resource bytes or returns an external URL. This is a pure policy boundary, not wired to the browser or desktop app; CSS/SVG sanitization, link consent, actual resource serving, and cross-platform app behavior remain `NOT_RUN`.

A follow-up boundary rejects malformed Unicode surrogate input and URLs above 2,048 UTF-8 bytes before decoding. Four focused tests and 15 combined Python tests passed locally on Windows; the malformed input is an original synthetic case.

### Windows streaming experiment, 2026-11-29

Host: Windows, Python 3.14.4, `mdtta==2.0.2` installed from official PyPI into ignored project `.venv`. Command: `.venv/Scripts/python.exe probes/local_mdtta_probe.py <local-sample-dir>`. Input: MDX 54,018,469 bytes (SHA-256 prefix `bbea73261206`), paired MDD 138,373,404 bytes (prefix `9b1bffe2404a`). The script emits counts and byte lengths only; no headwords other than the three planned probes, definitions, resource keys or payloads are stored in Git.

| Measure | Observed |
| --- | --- |
| Full MDX stream | 205,027 entries in 2.850 s; 1,228 duplicate headword groups; 150,260 records beginning with `@@@LINK` |
| Exact targets | `run`: 1 record, 287,656 bytes, no redirect; `went`: 1 record, 1,392 bytes, no redirect; `back out of`: 0 |
| Full MDD stream | 1,388 resources in 0.887 s: 1 CSS, 1,385 image extensions, 2 other; first CSS payload 5,096 bytes and first image payload 143,189 bytes |

These are one-run wall times, not a benchmark. Peak RSS is unknown. The scanner decodes every record sequentially and classifies MDD keys by extension; it does not prove indexed lookup, redirect resolution, MIME correctness, duplicate ordinal identity, safe HTML rendering, corrupted-input behavior, or macOS compatibility. The sample has no observed audio extension, so audio retrieval remains `NOT_RUN` for this corpus. The Python parser is a comparator, not the selected application core.

### Windows Rust parser experiment, 2026-11-29

Toolchain: project-local Rust 1.97.1 (`x86_64-pc-windows-gnu`, minimal profile), GCC from Strawberry Perl, `mdictlib==0.2.8` with `lzo`, Cargo dependencies pinned in `probes/rust_mdict_probe/Cargo.lock`. The official Rustup installer was checked against its published SHA-256 (`38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db`) before installation into ignored `.tools`. Commands: `cargo build --manifest-path probes/rust_mdict_probe/Cargo.toml --release --locked` with local `RUSTUP_HOME`, `CARGO_HOME`, and `CARGO_TARGET_DIR`; then `.tools/target/release/rust_mdict_probe.exe <local-sample-dir> .tools`. The probe uses `ChecksumPolicy::Verify`, reports only sanitized counts/byte lengths, and writes only short-lived damaged header fragments into ignored `.tools` for rejection checks.

| Measure | Observed, one Windows run |
| --- | --- |
| MDX metadata open | 205,027 entries; 0.001 s |
| Exact indexed lookup | `run`: 1, 287,656 bytes, 0.1490 s including initial locator work; `went`: 1, 1,392 bytes, 0.0011 s; `back out of`: 0 |
| Duplicate identity and redirects | One duplicate headword gave 2 matches with 2 distinct ordinals; one redirect in the first 2,000 physical entries had a resolvable target |
| 100 distinct lookup batch | First pass 100/100 in 0.0010 s; second pass 100/100 in 0.0009 s, after locator creation |
| Parser accounting | Peak accounted allocation at the measurement point: 6,146,833 bytes; external peak RSS unknown |
| Damaged inputs | 32-byte truncated MDX header and a header with one modified byte both rejected without a process crash; exact error categories and deeper malformed blocks not measured |
| MDD metadata and resources | 1,388 resources; metadata open <0.001 s; one CSS 5,096 bytes and one image 143,189 bytes read successfully |
| Persistent key index | Built an ignored sidecar in 0.099 s, reopened twice in the build process with `run` count 1, then reopened in a separate process in 0.0021 s with the same count; the sidecar was deleted after verification |
| Resource signature spot check | One CSS resource was valid UTF-8; one image had a JPEG magic signature matching its filename extension. This is not a full MDD MIME audit. |

These results support partial v2 MDX/MDD compatibility on Windows for this one local pair. The 100 queries were drawn from the first 100 distinct physical keys, so they are not a representative latency sample. Real-sample source edits were not attempted; the synthetic source-length check is below. Full resource MIME checks, broader hostile record blocks, external RSS, and macOS remain `NOT_RUN`. No framework or parser has been selected for the app.

On 2026-12-01, the Rust probe gained a strict `@@@LINK=` resolver with an eight-hop ceiling and cycle detection. Command: `.tools/target/release/rust_mdict_probe.exe <local-sample-dir> .tools build` followed by `verify`. Among the first 2,000 physical entries, the first 100 redirect records selected for the probe all resolved; missing, cycle, depth and malformed counts were zero. This is a deterministic early-file sample, not a corpus-wide redirect audit. The `synthetic` command generated original redirect success, missing-target, two-node cycle, empty-target and over-depth entries; all five expected outcomes passed on Windows. The resolver selects the parser's first match when a headword has duplicates; contextual redirect selection remains untested.

On 2026-12-01, added a second, corpus-spanning `redirect-audit` mode and rebuilt with project-local Rust 1.97.1 GNU: `.tools/cargo/bin/cargo.exe build --manifest-path probes/rust_mdict_probe/Cargo.toml --release --locked --offline`, then `.tools/target/release/rust_mdict_probe.exe <local-sample-dir> .tools redirect-audit`. Windows result: 512 equally spaced physical positions among 205,027 entries; 382 redirect entries and 130 non-redirect entries. All 382 sampled redirects resolved within eight hops; missing, cycle, depth, malformed, record read error and lookup error counts were zero. Elapsed audit time was 0.461 s, excluding build. The same build's original synthetic boundary mode passed. This is deterministic stratified sampling, not all 150,260 redirects; it still resolves a duplicate headword via the first lookup match. No key, target or definition was printed or committed. macOS real-sample repeat is `NOT_RUN`.

The subsequent full-corpus command, `.tools/target/release/rust_mdict_probe.exe <local-sample-dir> .tools redirect-audit-all`, visited all 205,027 physical entries in 85.393 s on Windows: 150,260 redirect entries, 54,767 non-redirect entries, 150,259 resolved redirects, **one missing target**, zero cycles, depth-exceeded or malformed outcomes, and zero record/lookup errors. The aggregate redirect count matches the earlier Python streaming scan. The missing case was not in the 512-position sample. Its cause is `unknown`; current lookup chooses the first duplicate headword and may not match dictionary-specific normalization. Investigate locally with sanitized diagnostics before changing resolution rules. No dictionary text, target or content hash entered the command output or repository. macOS real-sample full audit remains `NOT_RUN`.

A second full-corpus run with aggregate-only diagnostics took 82.614 s and reproduced the same counts. The single missing outcome is at the **direct target**, rather than a later hop, and its source headword has no duplicate lookup matches. This rules out an intermediate redirect hop and a duplicate source headword as explanations under the current parser. Whether the target is absent from the corpus or requires dictionary-specific normalization remains `unknown`; no rule was changed based on one case. No target or entry text was printed.

A third full-corpus pass (83.573 s) again found the same one missing direct target. Neither lowercasing nor uppercasing that target produced a parser lookup match. These two simple case transformations do not establish absence from the corpus; Unicode normalization and format-specific aliases remain untested. No automatic fallback was introduced and no target text was logged.

The same Windows/Rust 1.97.1 GNU probe gained `resource-audit` mode: `.tools/target/release/rust_mdict_probe.exe <local-sample-dir> .tools resource-audit`. It visited all 1,388 paired MDD records in 0.749 s: one CSS resource (valid UTF-8), 1,385 image-extension resources (1,383 matched a basic PNG/JPEG/GIF/SVG signature, two `.svg` did not match the strict leading-`<svg` check), zero audio-extension resources, two other-extension resources, and zero read errors. Total decoded bytes were 147,098,223; largest decoded record was 2,712,016 bytes. These are aggregate metadata and basic magic checks, not a secure MIME sniffer or a rendering test. The two SVG mismatches need local sanitized diagnosis before any media rendering; audio behavior remains `NOT_RUN` for this corpus. No resource paths or payloads were printed or committed.

A subsequent aggregate-only SVG classification found both mismatched records valid UTF-8 and containing `<svg` somewhere, but neither had a leading `<svg` after whitespace/BOM or an XML prolog immediately followed by `<svg`; neither had a recognized leading HTML prefix. This does not establish their document structure or safety. Both should remain blocked from rendering until a strict parser and sanitizer are tested; the probe deliberately did not relax its signature acceptance. No payload fragment or path was logged.

Added original, synthetic MDD resources to the Rust `synthetic` mode on Windows/Rust 1.97.1 GNU. Command: `.tools/target/release/rust_mdict_probe.exe . .tools synthetic` after a locked offline release build. Exact CSS lookup and absent-resource lookup behaved as expected; a changed compressed resource block was rejected, and a 4,096-byte resource exceeded a 64-byte materialized-record limit. All three new MDD checks and the existing MDX/redirect checks passed. Files were generated only in ignored `.tools` and removed by the probe. This tests basic MDD boundaries with original bytes, not the commercial corpus's malformed resource handling or rich rendering. The existing GitHub Actions synthetic job will rerun these checks on Windows and macOS after push.

### Redistributable parser boundary experiment, Windows, 2026-11-29

Command: `.tools/target/release/rust_mdict_probe.exe . .tools synthetic` after the locked Rust build above. The probe generates original synthetic MDX entries locally, builds a key-index sidecar, appends one byte to the source, flips one byte in a zlib record block, and requests a 4,096-byte entry with a 64-byte materialization limit. Observed: source-length change rejected with `KeyIndexRejection::SourceLengthMismatch`; corrupted record rejected as `InvalidData` (zlib Adler-32 mismatch); oversized materialization rejected as `LimitExceeded`. Redirect success, missing, cycle, depth and malformed cases also matched expected outcomes. All checks were `true`, and the command exited 0. Only generated synthetic files were modified; the commercial sample was not mutated. This checks specific parser boundaries, not all hostile inputs.

Two other pinned Python candidates failed before any real-file record result: `readmdict==0.1.1` imported with a mandatory `python-lzo` error on Python 3.14; `mdict-mquery==2.1.0` raised `NameError` during the first MDX index build. The latter also loads a local pickle cache on warm open, which requires a separate security decision before using it with untrusted dictionary-derived files. No result from either failure is counted as parser support.

## Reproducible evidence format

For each experiment record date, OS/architecture, toolchain versions, parser git revision or package version, input byte lengths and SHA-256 prefix (never upload source), command, elapsed time, peak memory, expected and observed sanitized outcome, and limitations. Keep full hashes local if they reveal sensitive corpus provenance. Do not paste dictionary definitions into issues or CI logs.
