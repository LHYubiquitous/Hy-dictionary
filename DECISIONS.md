# Decision log

## D-001 — Product constraints (confirmed in V0.2)

Windows and macOS together; structured primary UI with safe complete raw fallback; manual-only AI; possible future open source; local storage without initial automatic sync. Do not change without user discussion.

## D-002 — Framework and parser (open)

Candidate: Tauri 2 + Rust MDX/MDD core, with Flutter + isolated core as comparator. Rationale: HTML-heavy entries and potential Rust parser reuse. No final selection until real-file lookup/resources and both OS smoke builds. See `TECH_STACK.md`.

## D-003 — Translation default (open)

Separate provider abstraction; no online transfer without user enabling it. Argos and LibreTranslate are research candidates; model licenses, costs and packaging remain unresolved. No hardcoded public API as a default.

## D-004 — Commercial sample (confirmed operational rule)

Use only for local interoperability tests. Ignore binary and all derivatives in Git; record sanitized outcomes. No repository or CI upload.

## D-005 — Git history (resolved for Phase 0 baseline)

Remote `main` was fetched over HTTPS on 2026-11-29 and contained only the initial `LICENSE` commit (`1df496c`). The Phase 0 branch is based on that commit and was pushed over HTTPS. SSH authentication failed. No force push; no claim that a PR exists until observed.
