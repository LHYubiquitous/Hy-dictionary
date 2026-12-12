# Hy-dictionary

**English** | [简体中文](README.zh-CN.md)

## Overview & Motivation

**Hy-dictionary** is a cross-platform dictionary, reader, and translator built with **Tauri 2 + Rust (`hy-core` / `mdictlib`)** across **Desktop (macOS, Windows, Linux)**, **Browser Extension (Chrome / Edge / Brave / Safari MV3)**, **Mobile (iOS & Android)**, and **WeChat Mini Program (`miniprogram/`)**.

It was created for focused language learning: looking up **words, inflections, phrases, and full sentences** side by side with bilingual structured senses, document/photo reading, and strictly manual-only AI analysis.

- **Out-of-the-Box Open Dictionaries & Multi-Format Engine (`hy-core`)**: ships with a bundled **45k MIT English-Chinese starter dictionary** (auto-registered on first launch), a **1-click Open Dictionary Pack Center** (CS, Math & Stats, AI/ML, Medicine, Finance, Law, Russian-Chinese Core, German-Chinese Core, plus ECDICT Full 770k, CC-CEDICT 125k, and HanDeDict 161k), and user-owned `.mdx`/`.mdd`/`.css`, `.hydict.tsv.gz`, StarDict, ABBYY Lingvo `.dsl`/`.dsl.dz`, and CSV dictionaries.
- **Full-Stack Multilingual Lookup & Translation (EN / ZH / RU / DE)**: performs lemmatization and exact-phrase-first matching across English, Chinese, Russian, and German; renders multi-line passages as **sentence-by-sentence bilingual cards** (`Bilingual | Merged`) with click/drag selection preview and multi-tab lookup (`Open in Tab ↗`).
- **Photo Translate & Document / PDF Bilingual Reader**:
  - **Photo Translate**: native offline OCR (Apple Vision on macOS & iOS; WinRT OCR on Windows) with interactive bounding-box overlays and VLM translation.
  - **Document & PDF Reader**: layout-preserving Markdown / TXT / HTML bilingual reader and synchronized split-view text-PDF reader with native drag-and-drop and click/touch word lookup.
- **Offline-First & Manual-Only AI**: local dictionaries and local translation (Argos offline `EN ↔ ZH`, `RU ↔ EN`, `DE ↔ EN`, or local Ollama / LM Studio) run first; desktop online translation starts disabled; streaming **Ask AI** runs only after explicit user action, with API keys stored in native OS secret storage.
- **Desktop Productivity & Hybrid Browser Extension**: Copy Popup (`2× Copy` or `Single Copy`), System Tray residency, dual global shortcuts (`⌥⇧C` / `⌥⇧D`), Clipboard Watch (`📋`), Search History (`🕒`), plus a Chrome/Edge/Brave/Safari extension with loopback desktop bridge, immersive bilingual page translation (`Aa` floating ball), and Side Panel photo translation.

## Downloads (`v0.3.1`)

This patch repairs repeated CC-CEDICT installs from the mutable official MDBG export. The other 12 downloadable packs keep fixed SHA-256 verification.

Download prebuilt packages and `SHA256SUMS.txt` from **[GitHub Releases](https://github.com/LHYubiquitous/Hy-dictionary/releases)** (or see [README.zh-CN.md](README.zh-CN.md) for a step-by-step Chinese setup guide):

- **Windows (x64)**: `Hy-dictionary_0.3.1_x64-setup.exe` (per-user NSIS installer) or `Hy-dictionary_0.3.1_x64_en-US.msi`.
- **macOS (Apple Silicon M1–M4, recommended one-line install — verifies SHA-256 and avoids browser Gatekeeper quarantine):**
  ```bash
  curl -fsSL https://raw.githubusercontent.com/LHYubiquitous/Hy-dictionary/main/scripts/install-macos.sh | sh
  ```
  If you download `Hy-dictionary_0.3.1_aarch64.dmg` via a browser instead, drag `Hy-dictionary.app` to `Applications` and run `xattr -cr /Applications/Hy-dictionary.app` once (unnotarized preview builds trigger macOS Sequoia's `"is damaged"` Gatekeeper prompt when quarantined by a browser).
- **Linux (x64)**: `Hy-dictionary_0.3.1_amd64.deb`, `Hy-dictionary-0.3.1-1.x86_64.rpm`, or `Hy-dictionary_0.3.1_amd64.AppImage`.
- **Browser Extension (Chrome / Edge / Brave)**: download and unzip `hy-dictionary-chromium-v0.3.1.zip` and load via `chrome://extensions` → **Developer mode** → **Load unpacked** (Safari wrapper guide: [extension/safari/README.md](extension/safari/README.md)).
- **Mobile**:
  - **Android (`arm64-v8a`)**: `Hy-dictionary-0.3.1-android-arm64-*.apk` (SAF file import, camera capture, Share Sheet export, Android Keystore, system text selection lookup).
  - **iOS (`arm64`, unsigned)**: `Hy-dictionary-0.3.1-ios-arm64-unsigned.ipa` (install via SideStore or Sideloadly; Apple Vision OCR, iOS Keychain, Files import).
- **WeChat Mini Program**: CloudBase (no-domain) edition in [miniprogram/README.md](miniprogram/README.md).

Project docs: [PRD.md](PRD.md) · [STATUS.md](STATUS.md) · [DECISIONS.md](DECISIONS.md) · [ROADMAP.md](ROADMAP.md) · [LICENSE_AUDIT.md](LICENSE_AUDIT.md) · [Extension Plan](docs/PLAN_BROWSER_EXTENSION.md) · [Mobile Plan](docs/PLAN_MOBILE.md) · [Mini Program](miniprogram/README.md).

## Platform Support & Prerequisites

| Feature | macOS | Windows | Linux | iOS / Android |
| --- | --- | --- | --- | --- |
| Dictionary core (`hy-core`) | MDX/MDD, HyDict, StarDict, DSL, CSV | MDX/MDD, HyDict, StarDict, DSL, CSV | MDX/MDD, HyDict, StarDict, DSL, CSV | MDX/MDD, HyDict, StarDict, DSL, CSV |
| Resource protocol | `hyres://localhost/...` | `http://hyres.localhost/...` (WebView2) | `hyres://localhost/...` (WebKitGTK) | `hyres://` (iOS) / `http://hyres.localhost/` (Android) |
| Secure API key storage | macOS Keychain (`security`) | Windows Credential Manager (`advapi32`) | FreeDesktop Secret Service (`secret-tool`) | iOS Keychain / Android Keystore |
| Offline OCR (Photo Translate) | Apple Vision (`en`/`zh`/`ru`/`de`) | Windows WinRT OCR | VLM / AI Profile | Apple Vision (iOS) / VLM (Android) |
| Clipboard Watch & Copy | `pbpaste` / `pbcopy` | Native Win32 `CF_UNICODETEXT` | Wayland (`wl-clipboard`) / X11 (`xclip`) | Clipboard plugin / foreground paste |
| Offline Argos Python | Python 3.10–3.12 (`brew install python@3.12`) | Python 3.10–3.12 (`winget install Python.Python.3.12`) | Python 3.10–3.12 + `python3-venv` | Online / VLM / AI Profile |
| Installers / Packages | `.app`, `.dmg` | `.exe` (NSIS), `.msi` (WiX) | `.deb`, `.rpm`, `.AppImage` | unsigned `.ipa` / `.apk` |

### Build from Source

Requires Rust `1.97.1` (or `>= 1.92`, Edition 2024) and Node.js `20+`.

- **Linux build dependencies (Debian/Ubuntu):**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev libgtk-3-dev libxdo-dev
  # Optional runtime packages for Clipboard Watch and Keyring:
  sudo apt-get install -y libsecret-tools wl-clipboard xclip
  ```
- **Windows build dependencies:** Microsoft C++ Build Tools (MSVC) and WebView2 Runtime (preinstalled on Windows 10/11).
- **Run tests & build:**
  ```bash
  # Rust core & desktop backend tests
  cargo test --locked --manifest-path core/Cargo.toml
  cargo test --locked --manifest-path app/src-tauri/Cargo.toml --lib

  # Frontend UI & desktop build
  cd app && npm ci && npm test
  node scripts/test_open_dict_ui.mjs && node scripts/test_photo_doc_drop.mjs
  npx tauri build

  # Browser extension tests & MV3/Safari packaging (from repo root)
  node --test extension/scripts/test.mjs
  node extension/scripts/build.mjs
  ```

Commercial dictionaries (`.mdx`/`.mdd`) are user-supplied, ignored by Git, and never bundled or uploaded to CI.
