# Track 1 Plan — Browser Extension (Hybrid Mode: Chrome / Edge / Brave + Safari)

> **Suggested branch:** `feat/browser-extension` (based on `main`)  
> **Directory ownership (zero conflict with Mobile track):** `extension/`, `app/src-tauri/src/bridge.rs`, `.github/workflows/extension.yml`

## 1. Product Decisions & Fixed Guardrails

- **Hybrid architecture (confirmed by user, 2026-12-05):**
  1. **Primary path (Desktop Bridge):** Connects to a running local desktop Hy-dictionary loopback bridge (`http://127.0.0.1:<port>`) for instant offline `.mdx`/`.mdd` lookup, offline Argos/Ollama sentence translation, and reusing desktop AI profiles without duplicating dictionaries or secrets.
  2. **Standalone fallback:** When desktop Hy-dictionary is not running (or disabled), the extension gracefully falls back to standalone online translation (opt-in only, e.g. MyMemory / DeepL / user-configured OpenAI-compatible endpoint) and manual-only AI supplement using `chrome.storage.local` / `browser.storage.local`.
- **Target browsers:**
  - **Chromium MV3:** Chrome, Edge, Brave (`extension/dist/chromium/`).
  - **Safari Web Extension (macOS & iOS):** Shared WebExtension MV3 codebase wrapped via `xcrun safari-web-extension-converter` (`extension/safari/`, built on macOS with Xcode or `macos-latest` CI runner).
- **Fixed product guardrails (`AGENTS.md` / `PRD.md`):**
  - **Manual-only AI (D-03):** Selecting text on a webpage NEVER triggers AI automatically; AI runs only after an explicit click on **Ask AI** inside the popover/side panel.
  - **Structured primary + safe raw fallback:** Dictionary responses preserve structured senses plus raw text without injecting unsanitized dictionary HTML into host webpages.
  - **No private dictionaries / credentials in Git or CI.**

## 2. Desktop Loopback Bridge Contract (`app/src-tauri/src/bridge.rs`)

Guard with `#[cfg(desktop)]` so it never interferes with Tauri Mobile builds.

- **Binding:** Strictly `127.0.0.1` (default port `18423`, configurable; **never** `0.0.0.0`).
- **Opt-in & Auth:** Toggleable in desktop `Settings → Browser Extension` (generates a random 32-byte hex Bearer token saved locally; one-click Copy Token). Every endpoint except `/health` requires `Authorization: Bearer <token>`.
- **CORS / Origin check:** Allow ONLY `chrome-extension://*`, `safari-web-extension://*`, and `moz-extension://*` origins (reject arbitrary web origins to prevent drive-by localhost access from malicious websites).
- **Endpoints (JSON):**
  - `GET /v1/health` → `{ "ok": true, "version": "0.1.0", "sources": N }` (no auth needed for connection status dot; leaks no dictionary data).
  - `POST /v1/search` `{ "query": "back out of" }` → reuses desktop `execute_search` (returns `hits` with `structured`, `raw`, `source_name`, `match_kind`, `redirect`).
  - `POST /v1/translate` `{ "query": "...", "force_sentence": true }` → reuses desktop `translate_sentence_with_ai` (respects desktop offline-first + online opt-in settings).
  - `POST /v1/ai` `{ "tasks": [...], "query": "...", "context": "...", "profile_id": null }` → manual-only AI supplement (only invoked on explicit user button click).
  - `POST /v1/open` `{ "query": "..." }` → focuses the desktop window and opens the query in a new desktop tab.

## 3. Extension Architecture (`extension/`)

```text
extension/
├── manifest.json            # Manifest V3 (Chrome/Edge/Brave + Safari compatible)
├── src/
│   ├── background.js        # Service worker: bridge discovery, token auth, fallback fetch, context menu
│   ├── content.js           # Selection listener + isolated Shadow DOM floating lookup card
│   ├── content.css          # Scoped styles injected inside Shadow DOM (never leaks to host page)
│   ├── api.js               # Unified Hybrid client (Desktop Bridge -> Standalone fallback)
│   ├── popup/               # Toolbar quick search + bridge connection status + quick toggles
│   ├── sidepanel/           # Full bilingual entry / sentence / AI panel (Chrome sidePanel + fallback window)
│   └── options/             # Bridge URL/token pairing, standalone online/AI config, site blocklist
├── assets/                  # Reuse finalized logo_a2 PNG icons (16/32/48/128)
├── scripts/
│   ├── build.mjs            # Produces dist/chromium and dist/safari-webext bundles
│   └── test.mjs             # Unit & contract tests (Node built-in test runner, zero heavy deps)
└── safari/                  # Safari Web Extension Xcode project wrapper (generated/verified on macOS)
```

### Security Rules for Content Script
- Render floating lookup UI inside a **closed Shadow DOM** (`attachShadow({ mode: 'closed' })`) so host page CSS/JS cannot tamper with the card or read tokens.
- Render structured senses, translations, and raw fallback strictly via `textContent` / DOM creation (zero `innerHTML` on dictionary/AI strings).
- Never send selected page text over the network unless the user clicks the floating lookup trigger (or explicitly enables instant lookup in Options) AND online fallback is enabled.
- All network calls (`127.0.0.1` bridge or standalone APIs) go through `background.js` service worker, never directly from page content scripts.

## 4. Ordered Milestones & Acceptance Criteria

| ID | Milestone | Acceptance Criteria |
| --- | --- | --- |
| `EXT-01` | Desktop opt-in loopback bridge (`bridge.rs`) | Loopback-only (`127.0.0.1`), Bearer token auth, strict extension-only Origin check; Rust unit/integration tests verify 401 without token, 403 for `https://evil.com` Origin, 200 for `/v1/search` & `/v1/translate`. |
| `EXT-02` | Extension scaffold + Hybrid API client (`extension/src/api.js`, `background.js`) | Detects desktop bridge (`/v1/health`), routes search/translate/AI via bridge when online, falls back cleanly when desktop is closed; `node --test` passes mocked bridge & fallback tests. |
| `EXT-03` | Webpage selection popover (`content.js`, Shadow DOM) | Selecting a word or sentence shows non-intrusive trigger icon (or card); clicking displays structured senses + bilingual translation + `Open in Desktop ↗` + manual `Ask AI` button; works cleanly on dark/light sites without CSS bleed. |
| `EXT-04` | Toolbar Popup, Side Panel & Options page | Quick search in popup; full view in Chrome Side Panel; Options page pairs desktop token (with Test Connection), configures standalone fallback, site exclusion list, and trigger mode (icon-click vs shortcut vs instant). |
| `EXT-05` | Chromium MV3 packaging & smoke test | `node extension/scripts/build.mjs` outputs loadable unpacked dir + `.zip` for Chrome/Edge/Brave; tested on real pages (GitHub, Wikipedia, news articles). |
| `EXT-06` | Safari Web Extension (macOS & iOS) | Convert MV3 bundle via `xcrun safari-web-extension-converter` (requires full Xcode on macOS or `macos-latest` CI); verify `browser.*` namespace compatibility & storage/messaging differences in Safari. |
| `EXT-07` | CI workflow (`.github/workflows/extension.yml`) | Runs `cargo test` for `bridge.rs`, `node --test` for extension unit tests, MV3 manifest validation, Chromium `.zip` artifact upload, and macOS Safari extension build check. |

## 5. Ready-to-Paste Prompt for a Dedicated Task Window

```text
请阅读 docs/PLAN_BROWSER_EXTENSION.md、AGENTS.md 和 STATUS.md，按计划在独立分支 feat/browser-extension 上开发 Hy-dictionary 浏览器插件（混合模式：优先连接本机桌面端 loopback bridge，桌面未开时降级独立在线翻译/手动 AI；目标浏览器为 Chrome/Edge/Brave MV3 + Safari Web Extension）。先从 EXT-01 和 EXT-02 开始，每完成一个里程碑跑测试并更新 STATUS.md。
```
