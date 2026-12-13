# Hy-dictionary Safari Web Extension (macOS & iOS)

The Safari Web Extension wraps the shared Manifest V3 bundle generated in `extension/dist/safari-webext/` using Apple's `xcrun safari-web-extension-converter` and `extension/scripts/build_safari.mjs`.

## Compatibility handled automatically

- **Classic bundled background script:** `extension/scripts/build.mjs` inlines `src/api.js` into a classic (non-module) `extension/dist/safari-webext/src/background.js` and strips `"type": "module"` from `background`, avoiding Safari MV3 ES-module service worker loading issues across macOS and iOS.
- **Manifest & host permissions:** Strips Chromium-only `sidePanel` / `side_panel` and `match_origin_as_fallback`, and hoists `optional_host_permissions` into `host_permissions` so Safari Website Access covers `http://127.0.0.1/*`, `http://localhost/*`, and `https://*/*`.
- **`browser.*` Promise API & multi-frame messaging:** `background.js`, `shared.js`, `content.js`, and `popup.js` detect `globalThis.browser` and use Promise-returning listeners (returning `undefined` for ignored iframe messages), Promise-based `storage.local` / `contextMenus.removeAll()`, and automatic fallback when `{ frameId: 0 }` is unsupported.
- **macOS & iOS Safari UI fallbacks:** Side Panel falls back to a popup window on macOS Safari or a browser tab on iOS Safari; Options falls back to `tabs.create` when `openOptionsPage()` is unavailable; `content.js` handles iOS/iPadOS touch selection (`touchstart`/`touchend`/`selectionchange`) and pointer-ID floating ball drag (`touch-action: none`).
- **Desktop bridge & branding:** The desktop loopback bridge (`app/src-tauri/src/bridge.rs`) explicitly allowlists `safari-web-extension://*` origins on macOS (macOS only). **Mobile browsers (iOS / iPadOS Safari & Android) run standalone:** a mobile browser extension cannot reach the desktop app, so the extension detects mobile devices at runtime (`isMobileDevice` / `isIOSDevice` in `src/api.js` / `src/shared.js`), forces `bridgeEnabled` off, never issues a `127.0.0.1` request, and hides every desktop-bridge control (`[data-desktop-only]`: bridge status badge, "Open in Desktop", Options → Desktop Bridge, desktop-only Local OCR option). Touch layout uses a mobile viewport, `visualViewport` bounds, safe-area insets and 44 pt targets; the floating ball opens its settings panel with a long press. `build_safari.mjs` applies `assets/brand/logo_a2` icons, syncs `MARKETING_VERSION`, and writes platform-specific bilingual setup instructions into the host container app.

## Option 1: Download prebuilt CI / Release packages (no Xcode needed)

1. Download artifacts from the **Browser Extension CI** workflow (`.github/workflows/extension.yml`) or **GitHub Releases**:
   - **macOS:** `hy-dictionary-safari-macos` (`hy-dictionary-safari-macos-v*.dmg` or `.zip`)
   - **iOS / iPadOS:** `hy-dictionary-safari-ios-unsigned-ipa` (`hy-dictionary-safari-ios-v*-unsigned.ipa`)
2. **macOS setup (ad-hoc / unsigned preview):**
   1. Drag **Hy-dictionary for Safari.app** into `/Applications`.
   2. If downloaded via a browser, clear quarantine once in Terminal:
      ```bash
      xattr -cr "/Applications/Hy-dictionary for Safari.app"
      ```
   3. Launch **Hy-dictionary for Safari.app** once.
   4. In Safari, open **Settings → Advanced** and enable **Show features for web developers**, then check **Develop → Allow Unsigned Extensions**.
   5. Open **Safari → Settings → Extensions**, enable **Hy-dictionary**, and grant **Always Allow on Every Website** (Website Access is required for webpage lookup, immersive page translation, and `127.0.0.1` desktop bridge requests).
3. **iOS / iPadOS setup:**
   - Sideload `hy-dictionary-safari-ios-v*-unsigned.ipa` with **SideStore** or **AltServer**, then enable **Hy-dictionary** in **Settings → Apps → Safari → Extensions** and allow website access.

> **Unsigned vs. Signed behavior:** macOS Safari resets **Develop → Allow Unsigned Extensions** whenever Safari restarts, so ad-hoc signed previews require re-checking that menu item after restarting Safari. Builds signed with an Apple Developer ID certificate (in Xcode locally, or in CI when `APPLE_CERTIFICATE` and `APPLE_SIGNING_IDENTITY` secrets are configured) stay enabled across restarts automatically.

## Option 2: Build locally on macOS

Requires full **Xcode** (not just Command Line Tools):

```bash
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer

# Verify Xcode wrapper build only:
node extension/scripts/build_safari.mjs --verify-xcodebuild

# Build & package macOS .zip + .dmg and unsigned iOS .ipa:
node extension/scripts/build_safari.mjs --package-macos --package-ios-unsigned
```

Generated Xcode projects are written to `extension/dist/safari-xcode/` (ignored by Git so signing identities and derived artifacts are never committed).
