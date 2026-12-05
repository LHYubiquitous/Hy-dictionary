# Hy-dictionary

**English** | [简体中文](README.zh-CN.md)

> **Why Hy-dictionary?**
>
> I couldn't find a single clean, fast desktop dictionary that explores **both words and full sentences with all their nuances** for genuinely learning vocabulary, idioms, and syntax—without ads, bloated feeds, clunky raw-HTML walls, or hallucinating auto-AI.
>
> So I built **Hy-dictionary** with **Tauri 2 + Rust (`hy-core` / `mdictlib`)** for **macOS, Windows, and Linux**:
> - **One input box for words, phrases, and paragraphs**: handles inflections (`went` → `go`), prefers exact phrases (`back out of`), and turns multi-line sentences into **sentence-by-sentence bilingual cards** where any word or dragged phrase opens an instant preview popover or a new tab (`Open in Tab ↗`).
> - **Clean structured cards with lossless original fallback**: import your own `.mdx`/`.mdd`/`.css` dictionaries with millisecond persistent indexing, POS-grouped bilingual cards (`Structured`), sandboxed original styling (`Rendered`), and unmodified source (`Raw`).
> - **Offline-first & manual-only AI**: local dictionaries and local translation (Argos / Ollama) come first; online translation starts off; streaming **Ask AI** runs only when you click it—even continuing in the background across tabs—with keys stored in native OS credential storage.

Download prebuilt installers from **[GitHub Releases (v0.1.0)](https://github.com/LHYubiquitous/Hy-dictionary/releases/tag/v0.1.0)** (Windows `.exe`/`.msi`, macOS `.dmg`, Linux `.deb`/`.rpm`/`.AppImage`), or see [README.zh-CN.md](README.zh-CN.md) for a step-by-step Chinese setup guide.

Project docs: [PRD.md](PRD.md) · [STATUS.md](STATUS.md) · [DECISIONS.md](DECISIONS.md) · [ROADMAP.md](ROADMAP.md) · [Browser Extension Plan](docs/PLAN_BROWSER_EXTENSION.md) · [Mobile Plan](docs/PLAN_MOBILE.md).

## Platform Support & Prerequisites

| Feature | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Dictionary core (MDX/MDD) | Rust `hy-core` | Rust `hy-core` | Rust `hy-core` |
| Resource protocol | `hyres://localhost/...` | `http://hyres.localhost/...` (WebView2) | `hyres://localhost/...` (WebKitGTK) |
| Secure API key storage | macOS Keychain (`security`) | Windows Credential Manager (`advapi32`) | FreeDesktop Secret Service (`secret-tool` / `libsecret-tools`) |
| Clipboard Watch & Copy | `pbpaste` / `pbcopy` | Native Win32 `CF_UNICODETEXT` | Wayland (`wl-clipboard`) or X11 (`xclip` / `xsel`) |
| Offline Argos Python | Python 3.10–3.12 (`brew install python@3.12`) | Python 3.10–3.12 (`py -3.12` / `winget install Python.Python.3.12`) | Python 3.10–3.12 + `python3-venv` |
| Installers | `.app`, `.dmg` | `.exe` (NSIS), `.msi` (WiX) | `.deb`, `.rpm`, `.AppImage` |

### Build from Source

Requires Rust `1.97.1` (or `>= 1.92`) and Node.js `20+`.

- **Linux build dependencies (Debian/Ubuntu):**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev libgtk-3-dev libxdo-dev
  # Optional runtime packages for Clipboard Watch and Keyring:
  sudo apt-get install -y libsecret-tools wl-clipboard xclip
  ```
- **Windows build dependencies:** Microsoft C++ Build Tools (MSVC) and WebView2 Runtime (preinstalled on Windows 10/11).
- **Run tests & build:**
  ```bash
  cargo test --locked --manifest-path core/Cargo.toml
  cargo test --locked --manifest-path app/src-tauri/Cargo.toml --lib
  cd app && npm ci && npm test && npx tauri build
  ```

Commercial dictionaries (`.mdx`/`.mdd`) are user-supplied, ignored by Git, and never bundled or uploaded to CI.
