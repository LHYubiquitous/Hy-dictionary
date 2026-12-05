# Hy-dictionary Mobile (iOS & Android via Tauri 2 Mobile)

This directory holds version-controlled native overlays applied on top of Tauri 2's generated `app/src-tauri/gen/android/` and `app/src-tauri/gen/apple/` projects.

## Android (API 24+, `arm64-v8a`)

Prerequisites: JDK 21, Android SDK (`platforms;android-35`, `build-tools;35.0.0`), NDK 27 (`NDK_HOME` / `ANDROID_NDK_HOME`), Rust `1.97.1` with `aarch64-linux-android`.

```bash
cd app
npm ci
npx tauri android init --ci
node scripts/apply_mobile_overlays.mjs --android
npx tauri icon ../assets/brand/logo_a2/png/logo_a2_1024.png
npx tauri android build --apk --target aarch64 --debug
```

Included native integrations:
- **`HyMobilePlugin.kt`:** Hardware-backed `AndroidKeyStore` (`AES/GCM/NoPadding`, 256-bit) encrypted `SharedPreferences` for AI & DeepL API keys (zero third-party Gradle libraries).
- **`MainActivity.kt` + `AndroidManifest.xml`:**
  - `ACTION_PROCESS_TEXT` ("Look up in Hy-dictionary" directly from any Android app's text selection menu).
  - `ACTION_SEND` (`text/plain` share sheet lookup).
  - `hydict://lookup?q=...` deep link (`singleTask` launch mode).
  - `usesCleartextTraffic="true"` for Android WebView `http://hyres.localhost/<source_id>/...` custom protocol and optional LAN Ollama/LM Studio endpoints.

## iOS (iOS 15+, arm64 Simulator / Device)

Prerequisites: macOS with full Xcode.app active (`xcode-select -p`), Rust `1.97.1` with `aarch64-apple-ios-sim` and `aarch64-apple-ios`.

```bash
cd app
npm ci
npx tauri ios init --ci
node scripts/apply_mobile_overlays.mjs --ios
npx tauri icon ../assets/brand/logo_a2/png/logo_a2_1024.png
```

Build unsigned iOS Simulator `.app`:

```bash
cd app/src-tauri/gen/apple
xcodebuild \
  -scheme hy-dictionary-app_iOS \
  -configuration Debug \
  -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' \
  CODE_SIGNING_ALLOWED=NO \
  build
```

Included native integrations:
- **iOS Keychain (`app/src-tauri/src/secrets.rs`):** Direct FFI to Apple `Security.framework` and `CoreFoundation.framework` (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, zero subprocesses, zero iCloud sync).
- **`Info.plist`:** Registers `hydict://` URL scheme (`hydict://lookup?q=...`), `.mdx` and `.mdd` document types, `UIFileSharingEnabled` / `LSSupportsOpeningDocumentsInPlace`, and `NSAllowsLocalNetworking` for optional LAN LLM servers.
- **`ios/ShareExtension/`:** Minimal Swift Share Extension template forwarding selected text from any iOS app to `hydict://lookup?q=...` (attach as an Xcode Share Extension target when signing for physical devices).

## Dictionary Import on Mobile

On iOS and Android, picked `.mdx` files and optional companion `.mdd`/`.css`/font files are stream-copied into private `app_data_dir/dictionaries/<slug>/` storage, validated with `hy_core::catalog::inspect`, and indexed into persistent `.aaidx` sidecars under `app_data_dir/indexes/`. Removing a managed dictionary deletes its private copy cleanly.
