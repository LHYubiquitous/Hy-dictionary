# Decision log

## D-001 — Product constraints (confirmed in V0.2)

Windows and macOS together; structured primary UI with safe complete raw fallback; manual-only AI; possible future open source; local storage without initial automatic sync. Do not change without user discussion.

## D-002 — Framework and parser (accepted by user, 2026-12-02; provisional on Windows verification)

**Tauri 2 + Rust MDX/MDD core (`mdictlib` 0.2.8 pinned) + web UI.** Decided by the user on 2026-12-02 after: real-sample parser/resource matrix passing on macOS and Windows; Tauri 2.13.0 macOS smoke build and launch (window titled correctly, 10 MiB bundle). Flutter was not built or compared; it is the fallback if Tauri fails a later gate. Still `NOT_RUN`: Windows Tauri smoke build, keyboard/focus check, untrusted-HTML isolation in the webview, signing. Do not mark dual-platform Phase 1 items complete without both OS evidence. See `TECH_STACK.md`.

## D-003 — Translation default (open)

Separate provider abstraction; no online transfer without user enabling it. Argos and LibreTranslate are research candidates; model licenses, costs and packaging remain unresolved. No hardcoded public API as a default.

## D-004 — Commercial sample (confirmed operational rule)

Use only for local interoperability tests. Ignore binary and all derivatives in Git; record sanitized outcomes. No repository or CI upload.

## D-006 — macOS-first development (user instruction, 2026-12-02; expanded to Windows & Linux on 2026-12-04)

The user originally prioritized macOS development (2026-12-02) and requested Windows and Linux adaptation on 2026-12-04. Cross-platform OS adapters (Windows Credential Manager, Win32 clipboard, `http://hyres.localhost` WebView2 protocol, Linux Secret Service / Wayland+X11 clipboard, per-OS Tauri bundle configs, and a 3-OS GitHub Actions test+build workflow) are implemented in the shared source tree. GitHub Actions run `47362644267` (2026-12-04, commit `5d178f2`) passed unit/regression tests and produced release installers on all three OSes (Windows `.exe`/`.msi`, Linux `.deb`/`.rpm`/`.AppImage`, macOS `.dmg`). Interactive desktop runtime smoke tests on physical/VM Windows and Linux hosts remain open before marking full runtime parity complete.

## D-005 — Git history (resolved for Phase 0 baseline)

Remote `main` was fetched over HTTPS on 2026-11-29 and contained only the initial `LICENSE` commit (`1df496c`). The Phase 0 branch is based on that commit and was pushed over HTTPS. SSH authentication failed. No force push; no claim that a PR exists until observed.
