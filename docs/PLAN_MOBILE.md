# Track 2 Plan — Mobile Apps (iOS & Android via Tauri 2 Mobile)

> **Suggested branch:** `feat/mobile-ios-android` (based on `main`)  
> **Directory ownership (zero conflict with Extension track):** `app/src-tauri/gen/android/`, `app/src-tauri/gen/apple/`, `app/src-tauri/src/mobile*.rs`, mobile CSS/UI responsive layer, `.github/workflows/mobile.yml`

## 1. Product Decisions & Fixed Guardrails

- **Framework (confirmed by user, 2026-12-05):** **Tauri 2 Mobile** — compiles the existing Rust `hy-core` (`mdictlib 0.2.8` + structured parser + sanitizer + inflection/phrase lookup) and `app_lib` directly for **iOS** and **Android**, sharing business logic while adapting the UI and OS boundaries for mobile touchscreens (`CrossPlatform_Dictionary_PRD_v0.2.md` §9.3).
- **Fixed product guardrails (`AGENTS.md` / `PRD.md`):**
  - Offline-first local `.mdx`/`.mdd` lookup with structured primary UI and safe raw fallback.
  - Manual-only AI (never called automatically).
  - No copyrighted dictionaries bundled; users import their own `.mdx`/`.mdd` files via iOS Files / Android Document Picker.
  - No automatic cross-device sync in initial release (optional manual settings export/import later).
- **Current host toolchain audit (2026-12-05):**
  - macOS host currently has OpenJDK 21 (`/opt/homebrew/opt/openjdk@21`), Rust `1.97.1`, and Node 22, but **full Xcode.app is not active** (only CommandLineTools) and **`ANDROID_HOME` is unset**.
  - **Strategy:** Implement and unit-test all mobile Rust & UI refactoring locally, and use **GitHub Actions** (`ubuntu-22.04` with Android SDK/NDK for `.apk`/`.aab`; `macos-latest` with Xcode + iOS SDK for iOS Simulator builds) for automated compilation & packaging until local Xcode / Android Studio is installed.

## 2. Critical Desktop-to-Mobile Gaps to Solve

Before `tauri android build` / `tauri ios build` can work cleanly, 5 desktop assumptions in `app/src-tauri/src/` must be abstracted behind `#[cfg(desktop)]` / `#[cfg(mobile)]`:

1. **HTTP Transport (NO `curl` subprocess on iOS/Android!):**
   - Desktop currently spawns `curl` / `curl.exe` in `ai.rs` and `translate.rs`. iOS sandboxing forbids spawning external binaries, and Android has no guaranteed `curl` binary.
   - **Solution:** Add a clean `app/src-tauri/src/http.rs` module using a pure-Rust HTTP client (audit license first in `LICENSE_AUDIT.md` — e.g. `reqwest` with `rustls-tls` is already MIT/Apache-2.0 and already present in `Cargo.lock`!). Support both regular JSON requests and SSE streaming (`bytes_stream`) on **all** platforms (or mobile first, then optionally unify desktop too).
2. **Offline Translation on Mobile (NO Python venv / Argos subprocess!):**
   - `argos-venv` + Python 3.12 cannot run inside iOS/Android app sandboxes.
   - **Solution:** Gate Argos Python installer/runner with `#[cfg(desktop)]`. On mobile (`#[cfg(mobile)]`), hide the Argos Python package installer in Settings and support:
     - Local/LAN LLM endpoint (Ollama / LM Studio on LAN, opt-in)
     - Online fallback providers (opt-in: MyMemory, DeepL API, Reuse AI Profile, Custom HTTP)
     - Future P3: on-device CoreML / Apple Translation framework (iOS 17.4+) / ML Kit (Android).
3. **OS Credential Storage (`secrets.rs`):**
   - Desktop uses macOS `security` CLI / Windows `advapi32` / Linux `secret-tool`.
   - **Solution:**
     - **iOS:** Native `Security.framework` (`SecItemAdd` / `SecItemCopyMatching` / `SecItemDelete` via small Rust FFI or `security-framework` crate) — zero subprocesses, hardware-backed iOS Keychain!
     - **Android:** Android Keystore + EncryptedSharedPreferences via a small Tauri 2 Kotlin mobile plugin (or `tauri-plugin-stronghold` after license audit).
4. **Clipboard & File Import (`clipboard.rs`, `catalog.rs`):**
   - **Clipboard:** Gate `pbpaste`/Win32/`wl-paste` behind `#[cfg(desktop)]`; on mobile use `tauri-plugin-clipboard-manager` (disable continuous 500 ms background polling on mobile to respect iOS paste banners & Android 10+ background clipboard restrictions — offer an explicit "Paste & Look Up" button instead!).
   - **Dictionary Import (`.mdx` + paired `.mdd`):**
     - iOS Files & Android Storage Access Framework (`content://` URIs) grant temporary security-scoped access to picked files; a sibling `.mdd` file is **not** automatically readable by path alone!
     - **Solution:** On mobile, copy imported `.mdx` (and optionally user-selected paired `.mdd` / `.css` folder or `.zip` bundle) into the app's private `app_data_dir/dictionaries/<source_id>/` directory during import so offline lookups and persistent `.aaidx` indexes always remain readable across restarts!
5. **Custom URI Scheme (`hyres`) on Mobile:**
   - Verified in Tauri 2 (`tauri-2.13.0/src/app.rs:2353-2354`):
     - **iOS (WKWebView):** `hyres://localhost/<source_id>/<key>` (same as macOS/Linux)
     - **Android (WebView):** `http://hyres.localhost/<source_id>/<key>` (same as Windows!)
   - **Fix in `core/src/sanitize.rs`:** Update `resource_base_url()` condition from `#[cfg(target_os = "windows")]` to `#[cfg(any(target_os = "windows", target_os = "android"))]`!

## 3. Touch-First Mobile UI Adaptation (`app/ui/`)

Per `CrossPlatform_Dictionary_PRD_v0.2.md` §9.3, do not cram desktop chrome onto a 390 px screen:

- **Viewport & Safe Areas:** Add `<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">` and apply `env(safe-area-inset-top)` / `env(safe-area-inset-bottom)` padding for iOS Dynamic Island / home indicator and Android gesture bar.
- **Responsive layout (`@media (max-width: 720px)`):**
  - Compact top search bar with thumb-friendly 44×44 px touch targets; hide desktop Clipboard Watch toggle on mobile (replace with one-tap Paste button).
  - Settings modal switches from left-sidebar 2-column desktop shell to full-screen single-column sheet with top horizontal segmented tabs.
  - Dictionary list replaces HTML table + pointer drag-and-drop with touch-friendly cards + `↑` / `↓` reorder buttons.
  - Selection preview popover switches from floating mouse-coordinate box to a clean **bottom sheet** so mobile OS text-selection loupes never overlap it.
  - Collapse secondary tabs into a swipeable compact tab strip or tab-switcher drawer.

## 4. Ordered Milestones & Acceptance Criteria

| ID | Milestone | Acceptance Criteria |
| --- | --- | --- |
| `MOB-01` | Core & backend mobile readiness (`sanitize.rs`, `http.rs`, `#[cfg(desktop)]` splits) | `resource_base_url()` handles `windows` + `android`; pure-Rust HTTP client (with SSE streaming) replaces `curl` on mobile; `cargo check --lib` passes for desktop AND mobile targets (`aarch64-linux-android`, `aarch64-apple-ios-sim`). |
| `MOB-02` | Mobile secrets, clipboard & sandboxed `.mdx`/`.mdd` import | iOS `Security.framework` Keychain & Android Keystore storage implemented; mobile import copies selected `.mdx` + optional `.mdd` into `app_data_dir/dictionaries/` with duplicate/corrupt validation and persistent `.aaidx` index. |
| `MOB-03` | Touch-first responsive UI (`app/ui/`) | Clean layout at 375×812 (iPhone) and 412×915 (Android); safe-area insets; full-screen Settings sheet; bottom-sheet selection lookup; `↑`/`↓` dictionary reorder; `node app/scripts/check_ui.mjs` passes. |
| `MOB-04` | Android Tauri 2 initialization & debug/release APK | `tauri android init` configured (`minSdkVersion` 24+, adaptive app icons from `assets/brand/logo_a2/`); CI builds signed/unsigned `arm64-v8a` `.apk` cleanly on `ubuntu-22.04`. |
| `MOB-05` | iOS Tauri 2 initialization & Simulator build | `tauri ios init` configured (iOS 15+, AppIcon set from `assets/brand/logo_a2/`, `Info.plist` file-sharing/document-types for `.mdx`/`.mdd`); CI builds iOS Simulator `.app` on `macos-latest` with Xcode. |
| `MOB-06` | System-level quick lookup integrations | Android `ACTION_PROCESS_TEXT` ("Look up in Hy-dictionary" from any app's text selection menu); iOS Share Extension / URL scheme (`hydict://lookup?q=...`). |
| `MOB-07` | Mobile CI workflow (`.github/workflows/mobile.yml`) & device smoke tests | Automated Android `.apk` + iOS Simulator build on CI; record separate iOS and Android real-device verification in `STATUS.md`. |

## 5. Ready-to-Paste Prompt for a Dedicated Task Window

```text
请阅读 docs/PLAN_MOBILE.md、AGENTS.md、LICENSE_AUDIT.md 和 STATUS.md，按计划在独立分支 feat/mobile-ios-android 上基于 Tauri 2 Mobile 开发 Hy-dictionary 移动端（iOS + Android），复用 core/ (hy-core) 并重构移动端触控 UI 与系统适配（纯 Rust HTTP/SSE、iOS Keychain / Android Keystore、移动端沙盒词典导入、Android http://hyres.localhost 协议、CI 自动构建 APK 与 iOS Simulator）。先从 MOB-01 开始，新增任何 Cargo 依赖前先在 LICENSE_AUDIT.md 登记许可证，每完成一个里程碑更新 STATUS.md。
```
