import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  applyAndroidOverlay,
  applyIosOverlay,
  patchAndroidBuildGradle,
  patchAndroidFilePaths,
  patchAndroidManifest,
  patchIosInfoPlist,
} from "./apply_mobile_overlays.mjs";

const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "hy-mobile-overlays-"));

try {
  // 1. Test Android overlay + idempotency
  const genAndroid = path.join(tmpRoot, "android");
  const manifestDir = path.join(genAndroid, "app", "src", "main");
  fs.mkdirSync(manifestDir, { recursive: true });
  const sampleManifest = `<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <application android:label="Hy-dictionary">
        <activity android:name=".MainActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
`;
  fs.writeFileSync(path.join(manifestDir, "AndroidManifest.xml"), sampleManifest, "utf8");
  const sampleGradle = `dependencies {
    implementation("androidx.appcompat:appcompat:1.7.0")
}
`;
  fs.writeFileSync(path.join(genAndroid, "app", "build.gradle.kts"), sampleGradle, "utf8");

  const a1 = applyAndroidOverlay(genAndroid);
  const patched1 = fs.readFileSync(a1.manifestPath, "utf8");
  assert.match(patched1, /android\.permission\.CAMERA/);
  assert.match(patched1, /android\.hardware\.camera/);
  assert.match(patched1, /android\.permission\.RECORD_AUDIO/);
  assert.match(patched1, /android\.hardware\.microphone/);
  assert.match(patched1, /android\.media\.action\.IMAGE_CAPTURE/);
  assert.match(patched1, /android\.intent\.action\.TTS_SERVICE/);
  assert.doesNotMatch(patched1, /usesCleartextTraffic="true"/);
  assert.match(patched1, /android:networkSecurityConfig="@xml\/network_security_config"/);
  const patchedGradle1 = fs.readFileSync(a1.buildGradlePath, "utf8");
  assert.match(patchedGradle1, /fileTree\(mapOf\("dir" to "libs", "include" to listOf\("\*\.jar"\)\)\)/);
  assert.equal(patchAndroidBuildGradle(patchedGradle1), patchedGradle1);
  const nsc = fs.readFileSync(path.join(path.dirname(a1.filePathsXml), "network_security_config.xml"), "utf8");
  assert.match(nsc, /<base-config cleartextTrafficPermitted="false">/);
  assert.match(nsc, /<domain includeSubdomains="true">localhost<\/domain>/);
  assert.match(nsc, /<domain includeSubdomains="false">127\.0\.0\.1<\/domain>/);
  // Every <domain> entry must declare includeSubdomains to pass Android lintVitalRelease.
  assert.doesNotMatch(nsc, /<domain(?=[\s>])(?![^>]*includeSubdomains=)[^>]*>/);
  assert.doesNotMatch(nsc, /cleartextTrafficPermitted="true"[\s\S]*(<domain[^>]*>\*|10\.|192\.168)/);
  assert.doesNotMatch(nsc, /<certificates src="user"/);
  const proguard = fs.readFileSync(a1.proguardPath, "utf8");
  assert.match(proguard, /-keep class dev\.hy\.dictionary\.HyCt2Engine/);
  assert.match(proguard, /-keep class dev\.hy\.dictionary\.HyVoiceEngine/);
  assert.match(proguard, /-keep class dev\.hy\.dictionary\.VoiceEventQueue/);
  assert.match(proguard, /-keep class com\.k2fsa\.sherpa\.onnx\.\*\*/);
  assert.match(proguard, /@app\.tauri\.annotation\.TauriPlugin/);
  assert.match(proguard, /@app\.tauri\.annotation\.Command/);
  assert.match(proguard, /@app\.tauri\.annotation\.InvokeArg/);
  // A Tauri-generated manifest that already carries a blanket cleartext flag is tightened.
  const legacy = patchAndroidManifest(sampleManifest.replace("<application", '<application android:usesCleartextTraffic="true"'));
  assert.doesNotMatch(legacy, /usesCleartextTraffic="true"/);
  assert.match(legacy, /android:networkSecurityConfig/);
  assert.match(patched1, /android:launchMode="singleTask"/);
  assert.match(patched1, /android\.intent\.action\.PROCESS_TEXT/);
  assert.match(patched1, /android\.intent\.action\.SEND/);
  assert.match(patched1, /android:scheme="hydict"/);
  assert.ok(fs.existsSync(path.join(a1.pkgDir, "HyCt2Engine.kt")));
  assert.ok(fs.existsSync(path.join(a1.pkgDir, "VoiceAudioUtils.kt")));
  assert.ok(fs.existsSync(path.join(a1.pkgDir, "HyVoiceEngine.kt")));
  assert.ok(fs.existsSync(path.join(a1.pkgDir, "HyMobilePlugin.kt")));
  assert.ok(fs.existsSync(path.join(a1.pkgDir, "MainActivity.kt")));
  assert.ok(fs.existsSync(path.join(genAndroid, "app", "src", "test", "java", "dev", "hy", "dictionary", "VoiceAudioUtilsTest.kt")));
  const pluginKt = fs.readFileSync(path.join(a1.pkgDir, "HyMobilePlugin.kt"), "utf8");
  assert.match(pluginKt, /@InvokeArg\s+class KeepScreenOnArgs/);
  assert.match(pluginKt, /@Command\s+fun setKeepScreenOn\(invoke: Invoke\)/);
  assert.match(pluginKt, /@Command\s+fun voiceStartListening\(invoke: Invoke\)/);
  assert.match(pluginKt, /@Command\s+fun voiceDrainEvents\(invoke: Invoke\)/);
  assert.match(pluginKt, /object VoiceEventQueue/);
  assert.match(pluginKt, /@Command\s+fun voiceInjectWav\(invoke: Invoke\)/);
  assert.match(pluginKt, /if \(!isDebuggableBuild\(\)\)/);
  assert.match(pluginKt, /@Command\s+fun voiceSpeakText\(invoke: Invoke\)/);
  assert.match(pluginKt, /FLAG_KEEP_SCREEN_ON/);
  assert.match(pluginKt, /object KeepScreenOnStore/);
  assert.match(pluginKt, /AtomicReference<WeakReference<Activity>\?>\(null\)/);
  assert.match(pluginKt, /KeepScreenOnStore\.update\(args\.enabled, activity\)/);
  assert.doesNotMatch(pluginKt, /private val keepScreenOnRefs/);
  assert.match(pluginKt, /KeepScreenOnStore\.current\(activity\)/);
  assert.match(pluginKt, /Intent\.FLAG_ACTIVITY_NEW_TASK/);
  const mainActivityKt = fs.readFileSync(path.join(a1.pkgDir, "MainActivity.kt"), "utf8");
  assert.match(mainActivityKt, /super\.onCreate\(savedInstanceState\)[\s\S]*KeepScreenOnStore\.attach\(this\)/);
  assert.match(mainActivityKt, /super\.onResume\(\)[\s\S]*KeepScreenOnStore\.attach\(this\)/);
  assert.match(mainActivityKt, /KeepScreenOnStore\.detach\(this\)[\s\S]*super\.onDestroy\(\)/);
  assert.match(mainActivityKt, /override fun onRequestPermissionsResult/);
  assert.match(mainActivityKt, /HyVoiceEngine\.shutdown\(\)/);
  const fp1 = fs.readFileSync(a1.filePathsXml, "utf8");
  assert.match(fp1, /name="hy_exports"/);
  assert.equal(patchAndroidFilePaths(fp1), fp1);

  // Re-applying must be idempotent
  const patched2 = patchAndroidManifest(patched1);
  assert.equal(patched2, patched1);

  // 2. Test iOS overlay + idempotency
  const genApple = path.join(tmpRoot, "apple");
  const iosDir = path.join(genApple, "hy-dictionary-app_iOS");
  fs.mkdirSync(iosDir, { recursive: true });
  const samplePlist = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>Hy-dictionary</string>
</dict>
</plist>
`;
  fs.writeFileSync(path.join(iosDir, "Info.plist"), samplePlist, "utf8");

  const i1 = applyIosOverlay(genApple);
  const plist1 = fs.readFileSync(i1.plistPath, "utf8");
  assert.match(plist1, /<string>hydict<\/string>/);
  assert.match(plist1, /<key>UISupportedInterfaceOrientations~ipad<\/key>/);
  assert.match(plist1, /<string>UIInterfaceOrientationLandscapeRight<\/string>/);
  assert.match(plist1, /<key>UIFileSharingEnabled<\/key>/);
  assert.match(plist1, /<string>dev\.hy\.dictionary\.mdx<\/string>/);
  assert.match(plist1, /<string>dev\.hy\.dictionary\.mdd<\/string>/);
  assert.match(plist1, /<key>NSAllowsLocalNetworking<\/key>/);
  // ATS must not be disabled wholesale.
  assert.doesNotMatch(plist1, /NSAllowsArbitraryLoads/);

  const plist2 = patchIosInfoPlist(plist1);
  assert.equal(plist2, plist1);

  console.log("Mobile overlay tests passed (Android + iOS idempotent patching OK).");
} finally {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
}
