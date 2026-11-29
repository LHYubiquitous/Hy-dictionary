# Executable roadmap

Baseline priorities and phases are in `CrossPlatform_Dictionary_PRD_v0.2.md`. A task is done only with its evidence attached to `STATUS.md` or a linked CI run.

## Phase 0 — current

| ID | Task | Dependency | Acceptance |
| --- | --- | --- | --- |
| P0-01 | Establish remote history, branch and CI skeleton | GitHub access | Fetch succeeds; branch based on remote; no sample in `git status`/tracked files |
| P0-02 | Real MDX/MDD parser shootout | Sample and pinned parser toolchain | Exact/redirect/duplicate/resource/corrupt/performance matrix measured and sanitized |
| P0-03 | Windows/macOS framework smoke builds | Two OS environments | Both build/run logs, startup and packaging evidence |
| P0-04 | Raw-entry security prototype | P0-02, P0-03 | Script, file, network and traversal probes blocked; links/resources controlled |
| P0-05 | Structured adapter prototype | P0-02 | Licensed fixtures demonstrate structured fields plus lossless raw fallback |
| P0-06 | Translation provider experiment | Provider terms/model review | English→Chinese, opt-in, offline/error/timeout behavior, measured quality/cost |
| P0-07 | License and architecture decision | P0-02..06 | Exact versions/terms and accepted stack recorded in `DECISIONS.md` |

## Phase 1 detailed implementation backlog

| ID | Task | Dependency | Acceptance on both Windows and macOS |
| --- | --- | --- | --- |
| P1-01 | App shell and one search entry | P0-07 | Launch, focus, Enter, clear, cancellation; keyboard smoke test |
| P1-02 | Catalog and import | P1-01 | Import selected MDX/MDD, identify pairing, missing/corrupt errors |
| P1-03 | Persistent bounded index | P1-02 | Cold build progress; warm reopen skips rebuild; edited file invalidates |
| P1-04 | Exact/phrase/inflection lookup | P1-03 | `run`, `went`, `back out of` where corpus supports; exact phrase first |
| P1-05 | Source control | P1-03 | Retrieval enable, display enable, priority and top N independently tested |
| P1-06 | Safe raw entry and resources | P0-04, P1-04 | Full original view with constrained CSS/media/internal links; malicious fixture blocked |
| P1-07 | Local settings and errors | P1-05 | Restart retains controls; one broken source does not break another |
| P1-08 | Cross-platform packaging and regression | P1-01..07 | Independent Windows/macOS artifacts; T01/02/03/06/10/11/12/13/14/15 evidence |

Phase 2 adds structured adapters and section controls; Phase 3 adds sentence translation and clickable words/phrases; Phase 4 adds manual-only AI. Each phase must retain raw entry availability and source provenance. No phase completion based only on mocked data.

## GitHub workflow after access is restored

One issue per P0/P1 ID; a milestone per phase; short branches such as `phase0/mdict-parser-evaluation`; PR description includes purpose, linked task, commands/results, Windows/macOS matrix, license changes, risks and next task. CI checks lint/tests and builds on Windows/macOS once toolchains are pinned. Keep commercial sample out of GitHub Actions; use independently licensed fixtures in CI and run commercial interoperability locally. Merge only after reviewable evidence; update `STATUS.md` in each PR.
