import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const appRoot = path.resolve(scriptDir, "..");

const ANDROID_CAMERA_PERMISSIONS = `
    <!-- Hy-dictionary: optional camera permission for Photo Translate capture -->
    <uses-permission android:name="android.permission.CAMERA" />
    <uses-feature android:name="android.hardware.camera" android:required="false" />
    <!-- Hy-dictionary: optional microphone permission for offline Android voice translation -->
    <uses-permission android:name="android.permission.RECORD_AUDIO" />
    <uses-feature android:name="android.hardware.microphone" android:required="false" />
    <queries>
        <intent>
            <action android:name="android.media.action.IMAGE_CAPTURE" />
        </intent>
        <intent>
            <action android:name="android.intent.action.TTS_SERVICE" />
        </intent>
    </queries>`;

// Cleartext HTTP is limited to loopback names used by the WebView custom protocols
// (`http://hyres.localhost`, `http://tauri.localhost`). Everything else, including every
// dictionary/AI/translation endpoint reached by the pure-Rust client, is HTTPS-only for the
// platform stack, and user-installed CAs are not trusted.
export const ANDROID_NETWORK_SECURITY_CONFIG = `<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
    <base-config cleartextTrafficPermitted="false">
        <trust-anchors>
            <certificates src="system" />
        </trust-anchors>
    </base-config>
    <domain-config cleartextTrafficPermitted="true">
        <domain includeSubdomains="true">localhost</domain>
        <domain includeSubdomains="false">127.0.0.1</domain>
    </domain-config>
</network-security-config>
`;

const ANDROID_EXPORT_CACHE_PATH = `    <cache-path name="hy_exports" path="exports/" />`;

const ANDROID_PROCESS_TEXT_FILTER = `
            <!-- Hy-dictionary: system-wide text selection lookup (MOB-06) -->
            <intent-filter android:label="Look up in Hy-dictionary">
                <action android:name="android.intent.action.PROCESS_TEXT" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="text/plain" />
            </intent-filter>
            <intent-filter android:label="Look up in Hy-dictionary">
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="text/plain" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.VIEW" />
                <category android:name="android.intent.category.DEFAULT" />
                <category android:name="android.intent.category.BROWSABLE" />
                <data android:scheme="hydict" />
            </intent-filter>`;

const IOS_IPAD_ORIENTATIONS = `
	<key>UISupportedInterfaceOrientations~ipad</key>
	<array>
		<string>UIInterfaceOrientationPortrait</string>
		<string>UIInterfaceOrientationPortraitUpsideDown</string>
		<string>UIInterfaceOrientationLandscapeLeft</string>
		<string>UIInterfaceOrientationLandscapeRight</string>
	</array>`;

const IOS_INFO_PLIST_ADDITIONS = `
	<!-- Hy-dictionary: hydict:// URL scheme, MDX/MDD document types, Files sharing & LAN networking (MOB-05 / MOB-06) -->
	<key>UIFileSharingEnabled</key>
	<true/>
	<key>LSSupportsOpeningDocumentsInPlace</key>
	<true/>
	<key>NSCameraUsageDescription</key>
	<string>Take photos of text, books, or menus for offline Apple Vision OCR or AI translation.</string>
	<key>NSPhotoLibraryUsageDescription</key>
	<string>Select screenshots or photos from your library for text recognition and translation.</string>
	<key>NSLocalNetworkUsageDescription</key>
	<string>Allow optional connections to local network Ollama, LM Studio, or translation servers.</string>
	<key>NSAppTransportSecurity</key>
	<dict>
		<key>NSAllowsLocalNetworking</key>
		<true/>
	</dict>
	<key>CFBundleURLTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeRole</key>
			<string>Viewer</string>
			<key>CFBundleURLName</key>
			<string>dev.hy.dictionary</string>
			<key>CFBundleURLSchemes</key>
			<array>
				<string>hydict</string>
			</array>
		</dict>
	</array>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>MDict Dictionary (.mdx)</string>
			<key>LSHandlerRank</key>
			<string>Alternate</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>dev.hy.dictionary.mdx</string>
			</array>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>MDict Resource Archive (.mdd)</string>
			<key>LSHandlerRank</key>
			<string>Alternate</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>dev.hy.dictionary.mdd</string>
			</array>
		</dict>
	</array>
	<key>UTImportedTypeDeclarations</key>
	<array>
		<dict>
			<key>UTTypeConformsTo</key>
			<array>
				<string>public.data</string>
			</array>
			<key>UTTypeDescription</key>
			<string>MDict Dictionary</string>
			<key>UTTypeIdentifier</key>
			<string>dev.hy.dictionary.mdx</string>
			<key>UTTypeTagSpecification</key>
			<dict>
				<key>public.filename-extension</key>
				<array>
					<string>mdx</string>
				</array>
			</dict>
		</dict>
		<dict>
			<key>UTTypeConformsTo</key>
			<array>
				<string>public.data</string>
			</array>
			<key>UTTypeDescription</key>
			<string>MDict Resource Archive</string>
			<key>UTTypeIdentifier</key>
			<string>dev.hy.dictionary.mdd</string>
			<key>UTTypeTagSpecification</key>
			<dict>
				<key>public.filename-extension</key>
				<array>
					<string>mdd</string>
				</array>
			</dict>
		</dict>
	</array>`;

export function patchAndroidManifest(xml) {
  let out = xml;

  // Ensure optional CAMERA & RECORD_AUDIO permissions and Android 11+ IMAGE_CAPTURE / TTS_SERVICE queries.
  if (!out.includes("android.permission.CAMERA")) {
    const appIdx = out.indexOf("<application");
    if (appIdx === -1) {
      throw new Error("AndroidManifest.xml missing <application> tag");
    }
    out = `${out.slice(0, appIdx)}${ANDROID_CAMERA_PERMISSIONS}\n    ${out.slice(appIdx)}`;
  } else if (!out.includes("android.permission.RECORD_AUDIO")) {
    const appIdx = out.indexOf("<application");
    if (appIdx === -1) {
      throw new Error("AndroidManifest.xml missing <application> tag");
    }
    const voicePermSnippet = `    <!-- Hy-dictionary: optional microphone permission for offline Android voice translation -->
    <uses-permission android:name="android.permission.RECORD_AUDIO" />
    <uses-feature android:name="android.hardware.microphone" android:required="false" />
`;
    out = `${out.slice(0, appIdx)}${voicePermSnippet}    ${out.slice(appIdx)}`;
  }
  if (!out.includes("android.intent.action.TTS_SERVICE")) {
    const queriesCloseIdx = out.indexOf("</queries>");
    if (queriesCloseIdx !== -1) {
      const ttsQuery = `        <intent>\n            <action android:name="android.intent.action.TTS_SERVICE" />\n        </intent>\n    `;
      out = `${out.slice(0, queriesCloseIdx)}${ttsQuery}${out.slice(queriesCloseIdx)}`;
    }
  }

  // Replace blanket `usesCleartextTraffic="true"` with a scoped network-security-config.
  out = out.replace(/\s*android:usesCleartextTraffic="true"/g, "");
  if (!out.includes("android:networkSecurityConfig")) {
    out = out.replace(
      /<application\b/,
      '<application\n        android:networkSecurityConfig="@xml/network_security_config"'
    );
  }

  // Ensure singleTask launchMode on MainActivity so ACTION_PROCESS_TEXT / deep links reuse the running app.
  if (!out.includes("android:launchMode")) {
    out = out.replace(
      /(<activity\b[^>]*android:name="\.MainActivity"[^>]*)(>)/,
      '$1\n            android:launchMode="singleTask"$2'
    );
  }

  // Inject ACTION_PROCESS_TEXT, ACTION_SEND, and hydict:// intent filters idempotently.
  if (!out.includes("android.intent.action.PROCESS_TEXT")) {
    const idx = out.indexOf("</activity>");
    if (idx === -1) {
      throw new Error("AndroidManifest.xml missing </activity> closing tag");
    }
    out = `${out.slice(0, idx)}${ANDROID_PROCESS_TEXT_FILTER}\n        ${out.slice(idx)}`;
  }

  return out;
}

export function patchAndroidFilePaths(xml) {
  if (!xml || !xml.includes("<paths")) {
    return `<?xml version="1.0" encoding="utf-8"?>\n<paths xmlns:android="http://schemas.android.com/apk/res/android">\n${ANDROID_EXPORT_CACHE_PATH}\n</paths>\n`;
  }
  if (xml.includes('name="hy_exports"')) {
    return xml;
  }
  const idx = xml.lastIndexOf("</paths>");
  if (idx === -1) {
    throw new Error("file_paths.xml missing </paths> closing tag");
  }
  return `${xml.slice(0, idx)}${ANDROID_EXPORT_CACHE_PATH}\n${xml.slice(idx)}`;
}

export function patchIosInfoPlist(plist) {
  let out = plist;
  const insertBeforeEndDict = (doc, snippet) => {
    const endDictIdx = doc.lastIndexOf("</dict>");
    if (endDictIdx === -1) {
      throw new Error("Info.plist missing root </dict> closing tag");
    }
    return `${doc.slice(0, endDictIdx)}${snippet}\n${doc.slice(endDictIdx)}`;
  };

  if (!out.includes("UISupportedInterfaceOrientations~ipad")) {
    out = insertBeforeEndDict(out, IOS_IPAD_ORIENTATIONS);
  }
  if (!out.includes("<string>hydict</string>") || !out.includes("dev.hy.dictionary.mdx")) {
    out = insertBeforeEndDict(out, IOS_INFO_PLIST_ADDITIONS);
  }
  return out;
}

export const ANDROID_PROGUARD_RULES = `# Hy-dictionary Android release R8/ProGuard keep rules (belt-and-suspenders alongside Tauri consumer rules)
-keep class dev.hy.dictionary.HyCt2Engine {
  *;
}

-keep class dev.hy.dictionary.HyVoiceEngine {
  *;
}

-keep class dev.hy.dictionary.VoiceAudioUtils {
  *;
}

-keep class dev.hy.dictionary.VoicePermissionStore {
  *;
}

-keep class dev.hy.dictionary.VoiceEventQueue {
  *;
}

-keep class com.k2fsa.sherpa.onnx.** {
  *;
}

-keep @app.tauri.annotation.TauriPlugin class dev.hy.dictionary.** {
  @app.tauri.annotation.Command <methods>;
  public <init>(...);
}

-keep @app.tauri.annotation.InvokeArg class dev.hy.dictionary.** {
  *;
}

-keep class dev.hy.dictionary.PendingLookupStore {
  *;
}

-keep class dev.hy.dictionary.KeepScreenOnStore {
  *;
}
`;

export function patchAndroidBuildGradle(gradleKts) {
  let out = gradleKts;
  const jarDep = 'implementation(fileTree(mapOf("dir" to "libs", "include" to listOf("*.jar"))))';
  if (!out.includes('fileTree(mapOf("dir" to "libs"')) {
    const depsIdx = out.indexOf("dependencies {");
    if (depsIdx === -1) {
      throw new Error("app/build.gradle.kts missing dependencies { block");
    }
    const insertAt = depsIdx + "dependencies {".length;
    out = `${out.slice(0, insertAt)}\n    ${jarDep}${out.slice(insertAt)}`;
  }
  return out;
}

export function applyAndroidOverlay(genAndroidDir, mobileSrcDir = path.join(appRoot, "mobile", "android")) {
  const manifestPath = path.join(genAndroidDir, "app", "src", "main", "AndroidManifest.xml");
  if (!fs.existsSync(manifestPath)) {
    throw new Error(`Android manifest not found: ${manifestPath}`);
  }
  const patched = patchAndroidManifest(fs.readFileSync(manifestPath, "utf8"));
  fs.writeFileSync(manifestPath, patched, "utf8");

  const xmlDir = path.join(genAndroidDir, "app", "src", "main", "res", "xml");
  fs.mkdirSync(xmlDir, { recursive: true });
  fs.writeFileSync(path.join(xmlDir, "network_security_config.xml"), ANDROID_NETWORK_SECURITY_CONFIG, "utf8");
  const filePathsXml = path.join(xmlDir, "file_paths.xml");
  const existingFilePaths = fs.existsSync(filePathsXml) ? fs.readFileSync(filePathsXml, "utf8") : "";
  fs.writeFileSync(filePathsXml, patchAndroidFilePaths(existingFilePaths), "utf8");

  const proguardPath = path.join(genAndroidDir, "app", "proguard-hy-mobile.pro");
  fs.writeFileSync(proguardPath, ANDROID_PROGUARD_RULES, "utf8");

  const buildGradlePath = path.join(genAndroidDir, "app", "build.gradle.kts");
  if (fs.existsSync(buildGradlePath)) {
    const patchedGradle = patchAndroidBuildGradle(fs.readFileSync(buildGradlePath, "utf8"));
    fs.writeFileSync(buildGradlePath, patchedGradle, "utf8");
  }

  const pkgDir = path.join(genAndroidDir, "app", "src", "main", "java", "dev", "hy", "dictionary");
  fs.mkdirSync(pkgDir, { recursive: true });
  for (const kt of ["HyCt2Engine.kt", "VoiceAudioUtils.kt", "HyVoiceEngine.kt", "HyMobilePlugin.kt", "MainActivity.kt"]) {
    fs.copyFileSync(path.join(mobileSrcDir, kt), path.join(pkgDir, kt));
  }

  const testSrcDir = path.join(mobileSrcDir, "test");
  if (fs.existsSync(testSrcDir)) {
    const testDestDir = path.join(genAndroidDir, "app", "src", "test", "java", "dev", "hy", "dictionary");
    fs.mkdirSync(testDestDir, { recursive: true });
    for (const entry of fs.readdirSync(testSrcDir)) {
      if (entry.endsWith(".kt")) {
        fs.copyFileSync(path.join(testSrcDir, entry), path.join(testDestDir, entry));
      }
    }
  }
  return { manifestPath, filePathsXml, proguardPath, buildGradlePath, pkgDir };
}

export function findIosInfoPlist(genAppleDir) {
  const candidates = [];
  const walk = (dir, depth = 0) => {
    if (depth > 3 || !fs.existsSync(dir)) return;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name.endsWith(".xcodeproj") || entry.name === "Assets.xcassets") continue;
        walk(full, depth + 1);
      } else if (entry.name === "Info.plist" && !full.includes("ShareExtension")) {
        candidates.push(full);
      }
    }
  };
  walk(genAppleDir);
  if (candidates.length === 0) {
    throw new Error(`No iOS Info.plist found under ${genAppleDir}`);
  }
  // Prefer `*_iOS/Info.plist` when multiple targets exist.
  return candidates.find((p) => p.includes("_iOS")) || candidates[0];
}

export function applyIosOverlay(genAppleDir) {
  const plistPath = findIosInfoPlist(genAppleDir);
  const patched = patchIosInfoPlist(fs.readFileSync(plistPath, "utf8"));
  fs.writeFileSync(plistPath, patched, "utf8");
  return { plistPath };
}

// CLI entry point
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = new Set(process.argv.slice(2));
  const doAndroid = args.has("--android") || args.size === 0;
  const doIos = args.has("--ios") || args.size === 0;

  if (doAndroid) {
    const dir = path.join(appRoot, "src-tauri", "gen", "android");
    if (fs.existsSync(dir)) {
      const res = applyAndroidOverlay(dir);
      console.log(`Applied Android overlay: ${res.manifestPath} & ${res.pkgDir}`);
    } else if (args.has("--android")) {
      console.error(`Android project not initialized at ${dir}. Run "npx tauri android init" first.`);
      process.exit(1);
    }
  }
  if (doIos) {
    const dir = path.join(appRoot, "src-tauri", "gen", "apple");
    if (fs.existsSync(dir)) {
      const res = applyIosOverlay(dir);
      console.log(`Applied iOS overlay: ${res.plistPath}`);
    } else if (args.has("--ios")) {
      console.error(`iOS project not initialized at ${dir}. Run "npx tauri ios init" first.`);
      process.exit(1);
    }
  }
}
