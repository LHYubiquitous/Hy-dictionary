# Project status

Updated: 2026-11-29 (Australia/Sydney). Phase 0 in progress. No Desktop MVP exists.

## Completed

- V0.2 product baseline read; five fixed decisions preserved in `AGENTS.md` and `PRD.md`.
- Local sample discovered: MDX 54,018,469 bytes and paired MDD 138,373,404 bytes, both with MDict 2.0 XML headers. This is a metadata observation, not a successful entry lookup.
- Initial primary-source research recorded in `RESEARCH.md` and `LICENSE_AUDIT.md`.
- Private dictionary directory and common derivative file types ignored by Git.
- `python -m unittest -v test_mdict_header.py`: 3/3 passed on Windows with Python 3.14.
- `python probes/mdict_header.py <local-mdd> <local-mdx>`: both checksum-valid; MDD header 2,324 bytes, MDX header 2,502 bytes; both engine 2.0 and unencrypted. No entry or resource decoded.
- Added `.github/workflows/phase0.yml` to run the redistributable synthetic header tests on Windows and macOS. The workflow has not run remotely.
- Local Git repository initialized with `origin` set to the private SSH URL. `git status --ignored` confirms the entire commercial sample folder is ignored.
- On 2026-11-29 (Windows), `git ls-remote https://github.com/LHYubiquitous/Hy-dictionary.git HEAD refs/heads/main` and `git fetch https://github.com/LHYubiquitous/Hy-dictionary.git main` succeeded. Remote `main` was `1df496c` (`Initial commit`) and contained only `LICENSE`. Created `hy/phase0-baseline` from that commit; the Phase 0 files are being prepared on top of remote history.
- Re-ran `python -m unittest -v test_mdict_header.py` on Windows: 3/3 passed. `git check-ignore -v` confirmed the commercial sample directory is excluded by `.gitignore` line 30.

## Open gates and blockers

- No MDict parser, Rust toolchain, or Flutter SDK found on this Windows host. Full MDX/MDD lookup and resource validation not yet run.
- No macOS host/build result. Dual-platform gate remains open.
- SSH fetch failed with `Permission denied (publickey)`; `gh auth status` reported an invalid GitHub token. HTTPS fetch succeeded with elevated filesystem/network access. Push authentication is not yet verified; no remote push or PR has occurred.
- The default sandbox rejected `.git/FETCH_HEAD` writes; an approved elevated Git command successfully fetched and created `hy/phase0-baseline`. Staging and committing are not yet verified.
- Codex usage API returned 20% used (80% remaining) in the 5-hour window at the start of this session.
- Translation providers and candidate projects require deeper code-level and executable review. Research notes state verified facts and unresolved checks separately.

## Next exact tasks

1. Audit, commit and push the Phase 0 baseline from `hy/phase0-baseline`, excluding the ignored commercial sample; verify the remote branch after push. If push authentication fails, restore authenticated GitHub access without force-push.
2. Install a pinned parser through an approved package source in a network-enabled development environment; run the real sample matrix in `RESEARCH.md`, recording only counts, hashes, timings, error categories, and sanitized metadata.
3. Run Windows and macOS framework smoke builds with versioned toolchains. Record versions and output, then decide in `DECISIONS.md`.
4. Implement and validate a secure raw-entry renderer prototype, then translation provider prototype.

## Handoff protocol

At the start of each session: check current usage, `git status`, current branch, remote fetch, then this file. At the end: update this file with executed commands and outcomes, commit reviewable changes, and push only after remote history is reconciled. Do not infer success from a planned test.
