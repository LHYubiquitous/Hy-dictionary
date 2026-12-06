# Hy-dictionary Safari Web Extension (macOS & iOS)

The Safari Web Extension wraps the shared Manifest V3 bundle generated in `extension/dist/safari-webext/` using Apple's `xcrun safari-web-extension-converter`.

## Differences handled automatically

- **Manifest compatibility:** `extension/scripts/build.mjs` strips Chromium-only `sidePanel` permission and `side_panel` key when writing `extension/dist/safari-webext/manifest.json`.
- **`browser.*` Promise API:** `extension/src/background.js` and `extension/src/shared.js` detect `globalThis.browser` and use Promise-returning `runtime.onMessage` listeners, Promise-based `storage.local`, and Promise-safe `contextMenus.removeAll()`.
- **Side Panel fallback:** When `sidePanel.open()` is unavailable in Safari, clicking **Panel** opens `src/sidepanel/sidepanel.html` in a compact popup window (or tab on iOS Safari).
- **Desktop bridge origin:** The desktop loopback bridge (`app/src-tauri/src/bridge.rs`) explicitly allowlists `safari-web-extension://*` origins on macOS. On iOS Safari (where no desktop loopback bridge exists), the extension falls back cleanly to standalone mode (opt-in online translation & manual-only AI).

## Building locally on macOS

Requires full **Xcode** (not just Command Line Tools):

```bash
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
node extension/scripts/build_safari.mjs --verify-xcodebuild
```

The generated Xcode project is written to `extension/dist/safari-xcode/` (ignored by Git so signing identities and derived artifacts are never committed).

To test an unsigned build locally in Safari on macOS:
1. Open the generated `.xcodeproj` in Xcode and run the **Hy-dictionary for Safari (macOS)** scheme.
2. In Safari, enable **Settings → Advanced → Show features for web developers**, then enable **Develop → Allow Unsigned Extensions**.
3. Enable **Hy-dictionary** in **Safari → Settings → Extensions** and pair it with the desktop bridge token from Desktop **Settings → Browser Extension**.
