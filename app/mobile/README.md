# Hy-dictionary Mobile (iOS & Android via Tauri 2 Mobile)

This directory holds version-controlled native overlays applied on top of Tauri 2's generated `app/src-tauri/gen/android/` and `app/src-tauri/gen/apple/` projects.

## Android (API 24+, `arm64-v8a`)

Prerequisites: JDK 21, Android SDK (`platforms;android-35`, `build-tools;35.0.0`), NDK 27 (`NDK_HOME` / `ANDROID_NDK_HOME`), CMake + Ninja (for native CTranslate2), Rust `1.97.1` with `aarch64-linux-android`.

```bash
cd app
npm ci
npx tauri android init --ci
node scripts/apply_mobile_overlays.mjs --android
bash scripts/build_android_ct2.sh   # builds & caches arm64-v8a libhy_ct2.so (CTranslate2 v4.5.0 + SentencePiece v0.2.0)
npx tauri icon ../assets/brand/logo_a2/png/logo_a2_1024.png
npx tauri android build --apk --target aarch64 --debug
```

Included native integrations:
- **`HyCt2Engine.kt` + `cpp/hy_ct2_jni.cpp` (`libhy_ct2.so`):**
  - Native on-device neural machine translation (CTranslate2 v4.5.0 + SentencePiece v0.2.0, ARM64 NEON via Ruy) with thread-safe 2-slot LRU translator cache so 2-hop `RU ↔ EN ↔ ZH` pivots stay warm in RAM.
  - Reuses standard Argos `.argosmodel` archives extracted by pure-Rust `argos_zip.rs` (skipping Python-only `stanza/` to save ~25 MB per pack).
  - Supports multi-mirror HTTPS download (optional custom mirror URL + official Argos hosts + GitHub release fallback) **and** 100% offline local `.argosmodel` import via Android SAF `content://` picker.
  - Gracefully degrades if `libhy_ct2.so` is absent in a local debug build without crashing.
- **`HyMobilePlugin.kt`:**
  - Hardware-backed `AndroidKeyStore` (`AES/GCM/NoPadding`, 256-bit) encrypted `SharedPreferences` for AI, Yandex Cloud, & DeepL API keys (zero third-party Gradle libraries).
  - `ct2Status`, `ct2TranslateBatch`, `ct2ClearCache`: JNI bridge commands executed on a dedicated background thread (`ct2Executor`).
  - `resolveDisplayName`: Queries `ContentResolver` (`OpenableColumns.DISPLAY_NAME`) for opaque Android SAF `content://` URIs (e.g. MIUI / HyperOS File Manager numeric URIs).
  - `shareExportFile`: Writes exported bilingual `.md`/`.html` files into cache (`exports/`) and launches Android's native Share Sheet via `FileProvider`.
- **`MainActivity.kt` + `AndroidManifest.xml` + `file_paths.xml`:**
  - Native `WindowInsetsCompat` (`systemBars | displayCutout | ime`) padding so Android 15 / HyperOS edge-to-edge mode never overlaps WebView UI.
  - Optional `CAMERA` permission + Android 11+ `IMAGE_CAPTURE` `<queries>` for Photo Translate capture.
  - `ACTION_PROCESS_TEXT` ("Look up in Hy-dictionary" directly from any Android app's text selection menu).
  - `ACTION_SEND` (`text/plain` share sheet lookup, including `text/plain; charset=utf-8`).
  - `hydict://lookup?q=...` deep link (`singleTask` launch mode).
  - A scoped `network_security_config.xml` (cleartext only for `localhost`/`127.0.0.1`, which covers the `http://hyres.localhost/<source_id>/...` WebView protocol; system CAs only). LAN Ollama/LM Studio endpoints are reached by the pure-Rust client, which is not subject to the platform cleartext policy.

### Offline Translation & Russia-Region Network Resilience (Android)

1. **100% Offline Mode (Recommended before travel):** Open **Settings → Translation → Offline Engine**, install `EN ↔ ZH` (~138 MB) and `Russian Pack (RU ↔ EN)` (~117 MB), or tap **Import .argosmodel…** to load `.argosmodel` files transferred over USB/WeChat with zero internet. Once installed, sentence, photo OCR, and PDF/document translation for `RU ↔ EN`, `EN ↔ ZH`, and 2-hop `RU ↔ ZH` run completely offline on-device.
2. **Custom Model Mirror:** If official Argos hosts are slow or blocked in your region, set **Settings → Translation → Model Mirror URL** to any HTTPS directory mirroring the `.argosmodel` files; Hy-dictionary tries it first before falling back across 4 official hosts.
3. **Online Auto-Failover & Yandex Cloud:** Enable **Online Fallback** and order providers in **Settings → Translation → Online Providers**. **Yandex Cloud Translate** (`translate.api.cloud.yandex.net`) works natively inside Russia without a VPN (supports optional custom reverse-proxy Endpoint and `folderId`). If the active online provider fails (timeout, geo-block, HTTP 403/429, or quota exhaustion), Hy-dictionary automatically fails over through remaining configured providers in list order.

### Signed Release APK (Xiaomi / Redmi & General Android Sideloading)

To produce a signed `arm64-v8a` Release APK (without the `.debug` applicationId suffix) in GitHub Actions `Mobile CI`, generate a local upload keystore once and add 4 repository secrets:

```bash
keytool -genkey -v -keystore hy-release.keystore -alias hy-release -keyalg RSA -keysize 2048 -validity 10000
base64 -i hy-release.keystore | pbcopy   # paste into ANDROID_KEYSTORE_BASE64
```

Required GitHub Actions Secrets: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`. Never commit `.keystore` files or passwords to Git.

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
cd app
npx tauri ios build --target aarch64-sim --debug --no-sign --ci
```

Build unsigned real-device `arm64` `.ipa` (for SideStore / AltStore / Sideloadly / TrollStore):

```bash
cd app
npx tauri ios build --target aarch64 --no-sign --archive-only --ci
# Then zip Payload/<App>.app into Hy-dictionary-0.1.0-ios-arm64-unsigned.ipa
```

### Installing Unsigned `.ipa` on iPhone with SideStore (Free Apple ID, \$0)

1. Download `hy-dictionary-ios-arm64-unsigned-ipa` from GitHub Actions (`Mobile CI`) and unzip to obtain `Hy-dictionary-0.1.0-ios-arm64-unsigned.ipa`.
2. On iPhone, enable **Settings → Privacy & Security → Developer Mode**.
3. Install **SideStore** once from a Mac/PC (using AltServer + StosVPN/WireGuard pairing file per [sidestore.io](https://sidestore.io)).
4. AirDrop or save `Hy-dictionary-0.1.0-ios-arm64-unsigned.ipa` to iPhone Files, open **SideStore → My Apps → `+`**, and select the `.ipa` to sign & install with your free Apple ID.
5. Refresh on-device over Wi-Fi within 7 days (can be automated with an iOS Shortcut).

Included native integrations:
- **iOS Keychain (`app/src-tauri/src/secrets.rs`):** Direct FFI to Apple `Security.framework` and `CoreFoundation.framework` (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, zero subprocesses, zero iCloud sync).
- **`Info.plist`:** Registers `hydict://` URL scheme (`hydict://lookup?q=...`), `.mdx` and `.mdd` document types, `UIFileSharingEnabled` / `LSSupportsOpeningDocumentsInPlace`, and `NSAllowsLocalNetworking` for optional LAN LLM servers.
- **`ios/ShareExtension/`:** Minimal Swift Share Extension template forwarding selected text from any iOS app to `hydict://lookup?q=...` (attach as an Xcode Share Extension target when signing for physical devices).

## Dictionary Import on Mobile

On iOS and Android, picked `.mdx` files and optional companion `.mdd`/`.css`/font files are stream-copied into private `app_data_dir/dictionaries/<slug>/` storage, validated with `hy_core::catalog::inspect`, and indexed into persistent `.aaidx` sidecars under `app_data_dir/indexes/`. Removing a managed dictionary deletes its private copy cleanly.
