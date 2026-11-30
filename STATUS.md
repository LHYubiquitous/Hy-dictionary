# Project status

Updated: 2026-12-01 (Australia/Sydney). Phase 0 in progress. No Desktop MVP exists.

## Completed

- V0.2 product baseline read; five fixed decisions preserved in `AGENTS.md` and `PRD.md`.
- Local sample discovered: MDX 54,018,469 bytes and paired MDD 138,373,404 bytes, both with MDict 2.0 XML headers. This is a metadata observation, not a successful entry lookup.
- Initial primary-source research recorded in `RESEARCH.md` and `LICENSE_AUDIT.md`.
- Private dictionary directory and common derivative file types ignored by Git.
- `python -m unittest -v test_mdict_header.py`: 3/3 passed on Windows with Python 3.14.
- `python probes/mdict_header.py <local-mdd> <local-mdx>`: both checksum-valid; MDD header 2,324 bytes, MDX header 2,502 bytes; both engine 2.0 and unencrypted. No entry or resource decoded.
- Added `.github/workflows/phase0.yml` for redistributable Python header and Rust parser boundary checks on Windows and macOS CI runners.
- Local Git repository initialized with `origin` set to the private SSH URL. `git status --ignored` confirms the entire commercial sample folder is ignored.
- On 2026-11-29 (Windows), `git ls-remote https://github.com/LHYubiquitous/Hy-dictionary.git HEAD refs/heads/main` and `git fetch https://github.com/LHYubiquitous/Hy-dictionary.git main` succeeded. Remote `main` was `1df496c` (`Initial commit`) and contained only `LICENSE`. Created `hy/phase0-baseline` from that commit.
- Re-ran `python -m unittest -v test_mdict_header.py` on Windows: 3/3 passed. `git check-ignore -v` confirmed the commercial sample directory is excluded by `.gitignore` line 30.
- Committed 16 Phase 0 files as `65c9518` (`docs: establish Phase 0 baseline and header probe`) and the publication log as `5e79945` on `hy/phase0-baseline`. `git ls-remote` confirmed the remote branch at `5e79945` and `main` still at `1df496c`. No force push was used.
- On `hy/phase0-parser-probe`, installed `readmdict==0.1.1`, `mdict-mquery==2.1.0`, and `mdtta==2.0.2` from official PyPI into ignored `.venv` on Windows/Python 3.14.4. The first required unavailable `python-lzo`; the second failed with `NameError` during index creation. `python probes/local_mdtta_probe.py <local-sample-dir>` completed a sanitized MDX/MDD scan: 205,027 entries, 1,228 duplicate headword groups, 150,260 redirects, and 1,388 resources. Details and limitations are in `RESEARCH.md`.
- Installed project-local Rust 1.97.1 GNU toolchain under ignored `.tools` after checking the official Rustup installer SHA-256. Built the locked `mdictlib 0.2.8` probe on Windows and ran it against the same local pair: exact `run`/`went` lookup, one distinct-ordinal duplicate group, one redirect target, 100/100 queries on two passes, CSS/image retrieval, and two damaged-header rejections passed. See `RESEARCH.md` for measurements and limits.
- Committed and pushed the first Rust probe as `c0f7b8a` on `hy/phase0-parser-probe`; remote `ls-remote` verified the commit. Extended the probe to build a private persistent key index and reopen it in a separate process: `run` matched once in 0.0021 s; the ignored sidecar was removed after verification.
- Pushed cross-process index evidence as `ea3f67b` and verified the remote branch. Added original synthetic Rust boundary checks: source-length change, corrupted zlib record, and 64-byte materialization ceiling all returned their expected structured errors on Windows. Spot-checked one MDD CSS resource as UTF-8 and one image as JPEG matching its extension. Added synthetic Rust checks to the Windows/macOS CI matrix.
- Pushed the synthetic checks as `d64414e`. [GitHub Actions run 46263650776](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46263650776) completed successfully: Windows runner 49 s and macOS runner 28 s; both ran Python header fixtures and Rust synthetic parser boundaries. No private dictionary was sent to CI. This is synthetic macOS evidence only, not a real-dictionary or application build result.
- Fetched the complete locked Rust probe dependency graph into ignored `.tools` and audited Cargo manifest license expressions with offline `cargo metadata` and the normal dependency tree with `cargo tree`; findings and unresolved exact-license checks are in `LICENSE_AUDIT.md`.
- On 2026-12-01, reran local Rust synthetic checks and real-sample probe after adding bounded `@@@LINK=` resolution: synthetic success/missing/cycle/depth/malformed outcomes passed; 100 early-file real-sample redirects all resolved within eight hops. No dictionary text or redirect targets were logged. Five-hour Codex usage was 0% used at session start.
- Pushed redirect probe commit `8071fcd`; [GitHub Actions run 46431863584](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46431863584) passed synthetic checks on Windows and macOS runners. Created `hy/phase0-entry-adapter` from it. Added original structured and complex raw-entry fixtures plus a strict known-schema adapter with exact escaped raw fallback; `python -m unittest -v test_entry_adapter.py` passed 5/5 on Windows.
- Pushed adapter commit `30de3f4`; [GitHub Actions run 46432739387](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46432739387) passed the 8 Python fixture tests and Rust synthetic parser boundaries on Windows and macOS runners. Created `hy/phase0-raw-renderer` from that commit. On Windows/Headless Chromium 158, a `textContent` raw-source browser probe kept hostile fixture markup inert, loaded only local allowlisted resources, and rejected a traversal-like fixture parameter. Details are in `RESEARCH.md`.

## Open gates and blockers

- Python and Rust comparators have exercised the real MDX/MDD pair on Windows. Redirect cycle/depth behavior is covered only by original synthetic entries; corpus-wide redirects, deeper malformed blocks and complete security limits remain open. Flutter SDK is absent; no production core is selected.
- The user confirmed no real macOS test machine is currently available. Local macOS real-dictionary and framework tests remain `NOT_RUN`; the dual-platform gate remains open. The successful macOS CI run covers synthetic parser checks only.
- SSH fetch failed with `Permission denied (publickey)`; `gh auth status` reported an invalid GitHub token. HTTPS fetch and push succeeded with elevated filesystem/network access. No PR has been opened.
- The default sandbox rejected `.git/FETCH_HEAD` writes; approved elevated Git commands completed fetch, branch creation, staging, commit and push.
- Codex usage API returned 46% used (54% remaining) in the 5-hour window at the start of this continuation.
- Translation providers and candidate projects require deeper code-level and executable review. Research notes state verified facts and unresolved checks separately.
- Windows framework smoke build is `NOT_RUN`. The official Tauri prerequisites require Microsoft C++ Build Tools and WebView2; `cl.exe` was not in PATH and the standard `vswhere.exe` location was absent on this host. This does not prove all Build Tools components are absent. No system-level installer was run; WebView2 availability remains unknown.
- The browser probe displays complete escaped source text. Rich dictionary HTML, CSS/media mediation, internal links, external navigation consent, Tauri WebView2 and macOS WKWebView remain `NOT_RUN`.
- Pushed translation commit `7edc8fa`; [GitHub Actions run 46436446457](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46436446457) passed 11 Python boundary tests and Rust synthetic boundaries on Windows and macOS runners. A separate Windows project-local Argos 1.11.0 + en→zh model 1.9 experiment translated three original sentences. The third lost a key meaning. First-use Stanza/MiniSBD downloads and MiniSBD AGPLv3 licensing are deployment gates. No online provider was called, and no model, commercial data or credentials were added to Git. See `RESEARCH.md` for commands, outputs and limits.
- Pushed parser coverage commit `7b84d3e`; [GitHub Actions run 46437011355](https://github.com/LHYubiquitous/Hy-dictionary/actions/runs/46437011355) passed synthetic checks on Windows and macOS runners. A deterministic 512-position Windows real-sample audit found 382 redirects, all resolved within eight hops. A subsequent full-corpus Windows audit visited all 205,027 entries: 150,260 redirects, 150,259 resolved, **one missing target**, zero read/lookup errors, 85.393 s. The missing case is unresolved and no dictionary content was logged. Commands and limitations are in `RESEARCH.md`; macOS real-sample audit remains `NOT_RUN`.
- A second Windows full-corpus audit reproduced the single missing redirect in 82.614 s. Aggregate-only diagnostics show a missing **direct** target and a unique source headword; the exact cause remains `unknown`. No dictionary text or target was logged.

## Next exact tasks

1. Open a reviewable PR for `hy/phase0-baseline` when requested; keep the commercial sample excluded.
2. Check whether the one missing direct redirect target requires normalization or is absent, without logging dictionary content; extend hostile block and resource MIME tests. Repeat the real-sample matrix on macOS when a machine is available.
3. Run a Windows framework smoke build with a versioned toolchain. Keep macOS framework verification `NOT_RUN` until a Mac is available; defer the stack decision in `DECISIONS.md`.
4. Design and validate a constrained rich-entry renderer with resource mediation and external-link consent; keep the complete source-text fallback available. Audit offline translation dependency/model licenses and prototype a separately enabled online provider only after terms and privacy behavior are defined.

## Handoff protocol

At the start of each session: check current usage, `git status`, current branch, remote fetch, then this file. At the end: update this file with executed commands and outcomes, commit reviewable changes, and push only after remote history is reconciled. Do not infer success from a planned test.
