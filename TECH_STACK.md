# Technology selection — provisional

Status: **Tauri 2 + Rust selected by the user on 2026-12-02** (see D-002; provisional until Windows smoke build). Flutter remains the fallback; it was not built. Table below is the original comparison.

| Criterion | Tauri 2 + Rust + Web UI | Flutter + isolated dictionary core |
| --- | --- | --- |
| Windows/macOS/iOS | Official targets; Windows WebView2, Apple WKWebView | Official desktop and iOS targets |
| Dictionary engine | Rust parser can share core with future mobile app | Dart parser or Rust FFI adds integration work |
| Raw HTML | Webview is natural but untrusted entries need separate origin, strict CSP and resource mediation | Desktop HTML rendering requires a webview bridge and isolation review |
| UI | Web stack helps dense entry layouts | Consistent native-like widgets and one UI stack |
| Packaging | System webview reduces bundled engine size; OS behavior differs | Bundled Flutter engine; predictable UI rendering |
| Current host | Node and project-local Rust 1.97.1 available; Windows Tauri smoke build `NOT_RUN` | Flutter SDK absent; smoke build `NOT_RUN` |

**Working hypothesis:** Tauri 2 with a Rust dictionary core is promising for HTML-heavy MDX entries. This is a research hypothesis, not an approved stack decision. A parser's MIT license alone does not prove format coverage or safety. Compare with Flutter after actual smoke tests and weigh iOS reuse, accessibility, maintenance, and security.

On this Windows host, a project-local Rust 1.97.1 GNU probe built and read the local dictionary pair. This does not establish a Tauri build: [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/) require Microsoft C++ Build Tools and WebView2, and neither `cl.exe` in PATH nor the standard `vswhere.exe` location was found. WebView2 state is unknown. Windows Tauri smoke build is `NOT_RUN`; macOS real-machine smoke build is `NOT_RUN` because no Mac is currently available. The stack decision remains open.

Sources: [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Tauri capabilities](https://v2.tauri.app/security/capabilities/), [Flutter supported platforms](https://docs.flutter.dev/reference/supported-platforms), [Flutter desktop](https://docs.flutter.dev/platform-integration/desktop).

## Selection experiments

1. Pin toolchain versions and build a blank search window on each OS; record startup, packaged size and keyboard behavior.
2. Open an independently licensed HTML fixture containing CSS, links, media and hostile scripts under a deny-by-default bridge. Verify no script or file access.
3. Run exact lookup and MDD retrieval using the same local sample and parser on both OSes; time cold open, warm open and 100 queries.
4. Record test machines, OS, versions, failures, licenses and implementation cost in `RESEARCH.md`; then accept a stack in `DECISIONS.md`.
