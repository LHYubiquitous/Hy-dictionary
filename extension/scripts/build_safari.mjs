#!/usr/bin/env node
/**
 * Safari Web Extension (macOS & iOS) Xcode wrapper & release packager (EXT-06).
 *
 * Requires full Xcode on macOS (or `macos-latest` GitHub Actions runner) for
 * `xcrun safari-web-extension-converter` and `xcodebuild`.
 *
 * Usage:
 *   node extension/scripts/build_safari.mjs [options]
 *
 * Options:
 *   --verify-xcodebuild      Run macOS Release xcodebuild verification (no packaging)
 *   --package-macos          Build, sign (Developer ID or ad-hoc), verify & pack macOS .zip + .dmg
 *   --package-ios-unsigned   Build unsigned iOS arm64 device archive & pack .ipa (SideStore/AltServer)
 *   --macos-only             Generate macOS-only Xcode wrapper
 *   --out <dir>              Output directory for generated Xcode project (default: extension/dist/safari-xcode)
 *   --dist-dir <dir>         Output directory for distributable archives (default: extension/dist)
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

import { EXT_ROOT, buildAll } from "./build.mjs";

export const APP_NAME = "Hy-dictionary for Safari";
export const BUNDLE_ID = "dev.hy.dictionary.safari";
const REPO_ROOT = path.resolve(EXT_ROOT, "..");

export function verifyDmg(dmgPath, run = spawnSync, wait = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms)) {
  for (let attempt = 1; attempt <= 5; attempt += 1) {
    const result = run("hdiutil", ["verify", dmgPath], { encoding: "utf8" });
    if (result.stdout) process.stdout.write(result.stdout);
    if (result.stderr) process.stderr.write(result.stderr);
    if (result.error) throw result.error;
    if (result.status === 0) return;
    const output = `${result.stdout || ""}\n${result.stderr || ""}`;
    if (attempt === 5 || !output.includes("Resource temporarily unavailable")) {
      throw new Error(`hdiutil verify failed with status ${result.status}: ${output.trim()}`);
    }
    wait(2000 * attempt);
  }
}

export function parseArgs(argv) {
  const opts = {
    verifyXcodebuild: false,
    packageMacos: false,
    packageIosUnsigned: false,
    macosOnly: false,
    outDir: path.join(EXT_ROOT, "dist", "safari-xcode"),
    distDir: path.join(EXT_ROOT, "dist"),
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--verify-xcodebuild") opts.verifyXcodebuild = true;
    else if (arg === "--package-macos") opts.packageMacos = true;
    else if (arg === "--package-ios-unsigned") opts.packageIosUnsigned = true;
    else if (arg === "--macos-only") opts.macosOnly = true;
    else if (arg === "--out" && argv[i + 1]) {
      opts.outDir = path.resolve(argv[++i]);
    } else if (arg === "--dist-dir" && argv[i + 1]) {
      opts.distDir = path.resolve(argv[++i]);
    }
  }
  return opts;
}

export function findSafariConverter() {
  if (process.platform !== "darwin") {
    return { available: false, reason: `Unsupported OS (${process.platform}); macOS + Xcode required.` };
  }
  const probe = spawnSync("xcrun", ["--find", "safari-web-extension-converter"], {
    encoding: "utf8",
  });
  if (probe.status !== 0) {
    return {
      available: false,
      reason:
        (probe.stderr || probe.stdout || "safari-web-extension-converter not found").trim() +
        " — install full Xcode and select it with `sudo xcode-select -s /Applications/Xcode.app/Contents/Developer`.",
    };
  }
  return { available: true, toolPath: probe.stdout.trim() };
}

export function buildConverterArgs({ safariWebExtDir, outDir, macosOnly = false }) {
  const args = [
    "safari-web-extension-converter",
    "--no-open",
    "--no-prompt",
    "--force",
    "--swift",
    "--app-name",
    APP_NAME,
    "--bundle-identifier",
    BUNDLE_ID,
    "--project-location",
    outDir,
  ];
  if (macosOnly) args.push("--macos-only");
  args.push(safariWebExtDir);
  return args;
}

export function buildXcodeBuildArgs({ xcodeproj, platform = "macos", macosOnly = false, derivedDataPath = null }) {
  if (platform === "ios") {
    const args = [
      "-project",
      xcodeproj,
      "-scheme",
      `${APP_NAME} (iOS)`,
      "-configuration",
      "Release",
      "-sdk",
      "iphoneos",
      "-destination",
      "generic/platform=iOS",
    ];
    if (derivedDataPath) args.push("-derivedDataPath", derivedDataPath);
    args.push(
      "CODE_SIGNING_ALLOWED=NO",
      "CODE_SIGNING_REQUIRED=NO",
      "CODE_SIGN_IDENTITY=",
      "DEVELOPMENT_TEAM=",
      "build"
    );
    return args;
  }

  const scheme = macosOnly ? APP_NAME : `${APP_NAME} (macOS)`;
  const args = [
    "-project",
    xcodeproj,
    "-scheme",
    scheme,
    "-configuration",
    "Release",
  ];
  if (derivedDataPath) args.push("-derivedDataPath", derivedDataPath);
  args.push("CODE_SIGNING_ALLOWED=NO", "DEVELOPMENT_TEAM=", "build");
  return args;
}

function walkFiles(dir, predicate, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      walkFiles(full, predicate, out);
    } else if (predicate(full, ent.name)) {
      out.push(full);
    }
  }
  return out;
}

function pickBrandIconForPixels(px, brandRoot) {
  const macIconset = path.join(brandRoot, "macos", "AppIcon.iconset");
  const pngDir = path.join(brandRoot, "png");
  const candidates = {
    16: [path.join(macIconset, "icon_16x16.png"), path.join(pngDir, "logo_a2_16.png")],
    32: [path.join(macIconset, "icon_32x32.png"), path.join(pngDir, "logo_a2_32.png")],
    64: [path.join(macIconset, "icon_32x32@2x.png"), path.join(pngDir, "logo_a2_64.png")],
    128: [path.join(macIconset, "icon_128x128.png"), path.join(pngDir, "logo_a2_128.png")],
    256: [path.join(macIconset, "icon_256x256.png"), path.join(pngDir, "logo_a2_256.png")],
    512: [path.join(macIconset, "icon_512x512.png"), path.join(pngDir, "logo_a2_512.png")],
    1024: [path.join(brandRoot, "macos", "AppIcon_1024.png"), path.join(pngDir, "logo_a2_1024.png")],
  };
  // Snap any non-power-of-two iOS size to the nearest available master PNG (>= target, capped at 1024).
  const sizes = [16, 32, 64, 128, 256, 512, 1024];
  const bucket = sizes.find((s) => s >= px) || 1024;
  for (const file of candidates[bucket] || []) {
    if (fs.existsSync(file)) return file;
  }
  const fallback = path.join(pngDir, "logo_a2_1024.png");
  return fs.existsSync(fallback) ? fallback : null;
}

export function buildHostMainHtml(version) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta http-equiv="Content-Type" content="text/html; charset=utf-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <link rel="stylesheet" href="../Style.css">
  <script src="../Script.js" defer></script>
  <title>Hy-dictionary for Safari</title>
</head>
<body>
  <div class="hy-shell">
    <img class="hy-logo" src="../Icon.png" width="96" height="96" alt="Hy-dictionary Icon">
    <h1 class="hy-title">Hy-dictionary for Safari</h1>
    <div class="hy-ver platform-ios">v${version} · Standalone Bilingual Translation &amp; Manual AI</div>
    <div class="hy-ver platform-mac">v${version} · Hybrid Local MDX &amp; Bilingual Translation</div>

    <p class="platform-ios">
      Enable <strong>Hy-dictionary</strong> in iOS <strong>Settings → Apps → Safari → Extensions</strong> and allow website access. Standalone translation &amp; manual AI work directly on iPhone and iPad.
    </p>
    <p class="platform-ios hy-zh">
      请在 iOS <strong>设置 → App → Safari 浏览器 → 扩展</strong> 中启用 <strong>Hy-dictionary</strong> 并允许访问网站（iOS 端自动使用独立翻译与手动 AI 模式）。
    </p>

    <p class="platform-mac state-unknown">
      Enable <strong>Hy-dictionary</strong> in Safari Settings → Extensions, then grant website access so webpage lookup, immersive bilingual translation, and Desktop Bridge work.
    </p>
    <p class="platform-mac state-on">
      <strong>Hy-dictionary</strong> is enabled in Safari. Grant <strong>Always Allow on Every Website</strong> in Safari Extensions settings, and optionally pair your local desktop token in Extension Options.
    </p>
    <p class="platform-mac state-off">
      <strong>Hy-dictionary</strong> is currently off. Click below to open Safari Extensions settings and turn it on.
    </p>

    <ol class="platform-mac hy-steps">
      <li>Open <strong>Safari → Settings → Extensions</strong> and enable <strong>Hy-dictionary</strong>.<br><span class="hy-zh">打开 Safari → 设置 → 扩展，勾选启用 Hy-dictionary。</span></li>
      <li>Allow website access (<strong>Always Allow on Every Website</strong>).<br><span class="hy-zh">授予网站访问权限（始终在所有网站上允许），以支持划词、整页翻译与独立翻译接口。</span></li>
      <li><em>Unsigned preview only:</em> Enable <strong>Safari → Settings → Advanced → Show features for web developers</strong>, then check <strong>Develop → Allow Unsigned Extensions</strong>.<br><span class="hy-zh">如使用未签名预览版：需先在 Safari 高级设置开启开发者功能，并在菜单栏勾选「开发 → 允许未签名扩展」。</span></li>
    </ol>

    <button class="platform-mac open-preferences" type="button">Open Safari Extensions Settings… 打开 Safari 扩展设置</button>
  </div>
</body>
</html>
`;
}

export function buildHostStyleCss() {
  return `* {
  box-sizing: border-box;
  -webkit-user-select: none;
  user-select: none;
}

:root {
  color-scheme: light dark;
  --hy-bg: #f8f6f5;
  --hy-card: #ffffff;
  --hy-border: rgba(126, 19, 34, 0.14);
  --hy-fg: #1d1d1f;
  --hy-muted: #5f6368;
  --hy-accent: #7e1322;
  --hy-accent-hover: #64101c;
}

@media (prefers-color-scheme: dark) {
  :root {
    --hy-bg: #161618;
    --hy-card: #202024;
    --hy-border: rgba(255, 255, 255, 0.12);
    --hy-fg: #f3f4f6;
    --hy-muted: #a1a1aa;
    --hy-accent: #b83244;
    --hy-accent-hover: #cf3d51;
  }
}

html, body {
  margin: 0;
  padding: 0;
  min-height: 100%;
  background: var(--hy-bg);
  color: var(--hy-fg);
  font: -apple-system-short-body;
  font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Helvetica Neue", sans-serif;
}

body {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: max(20px, env(safe-area-inset-top)) max(20px, env(safe-area-inset-right)) max(20px, env(safe-area-inset-bottom)) max(20px, env(safe-area-inset-left));
}

.hy-shell {
  width: 100%;
  max-width: 460px;
  background: var(--hy-card);
  border: 1px solid var(--hy-border);
  border-radius: 16px;
  padding: 24px 22px;
  text-align: center;
  box-shadow: 0 10px 30px rgba(0, 0, 0, 0.08);
}

.hy-logo {
  border-radius: 20px;
  margin-bottom: 10px;
}

.hy-title {
  margin: 0;
  font-size: 20px;
  font-weight: 700;
}

.hy-ver {
  margin: 4px 0 14px;
  font-size: 12px;
  color: var(--hy-muted);
}

p {
  margin: 8px 0;
  font-size: 13px;
  line-height: 1.5;
}

.hy-zh {
  color: var(--hy-muted);
  font-size: 12px;
}

.hy-steps {
  margin: 14px 0 18px;
  padding-left: 20px;
  text-align: left;
  font-size: 12.5px;
  line-height: 1.55;
}

.hy-steps li {
  margin-bottom: 8px;
}

button.open-preferences {
  appearance: none;
  border: none;
  border-radius: 9px;
  padding: 10px 16px;
  background: var(--hy-accent);
  color: #ffffff;
  font-size: 13.5px;
  font-weight: 600;
  cursor: pointer;
}

button.open-preferences:hover {
  background: var(--hy-accent-hover);
}

body:not(.platform-mac) .platform-mac,
body:not(.platform-ios) .platform-ios {
  display: none;
}

body.platform-mac .state-on,
body.platform-mac .state-off,
body.platform-mac .state-unknown {
  display: none;
}

body.platform-mac.state-on .state-on,
body.platform-mac.state-off .state-off,
body.platform-mac.state-unknown .state-unknown {
  display: block;
}
`;
}

/**
 * Post-processes the converter-generated Xcode project to apply Hy-dictionary branding,
 * real logo_a2 AppIcon PNGs, bilingual setup instructions, and manifest version sync.
 */
export function customizeSafariXcodeProject({ projectDir, repoRoot = REPO_ROOT, version = "0.1.1" }) {
  const report = {
    versionUpdated: false,
    hostIconsReplaced: 0,
    appIconSlotsUpdated: 0,
    mainHtmlUpdated: false,
    styleCssUpdated: false,
  };

  // 1. Sync MARKETING_VERSION in project.pbxproj
  const pbxFiles = walkFiles(projectDir, (_full, name) => name === "project.pbxproj");
  for (const pbx of pbxFiles) {
    const raw = fs.readFileSync(pbx, "utf8");
    const next = raw.replace(/MARKETING_VERSION = [^;]+;/g, `MARKETING_VERSION = ${version};`);
    if (next !== raw) {
      fs.writeFileSync(pbx, next, "utf8");
      report.versionUpdated = true;
    }
  }

  // 2. Replace host App Icon.png and Assets.xcassets AppIcon.appiconset PNGs with logo_a2
  const brandRoot = path.join(repoRoot, "assets", "brand", "logo_a2");
  const icon256 = path.join(brandRoot, "png", "logo_a2_256.png");
  if (fs.existsSync(icon256)) {
    const hostIcons = walkFiles(projectDir, (full, name) => {
      return name === "Icon.png" && !full.includes("Extension");
    });
    for (const target of hostIcons) {
      fs.copyFileSync(icon256, target);
      report.hostIconsReplaced += 1;
    }
  }

  const appIconContents = walkFiles(projectDir, (full, name) => {
    return name === "Contents.json" && full.includes("AppIcon.appiconset");
  });
  for (const contentsPath of appIconContents) {
    try {
      const iconDir = path.dirname(contentsPath);
      const data = JSON.parse(fs.readFileSync(contentsPath, "utf8"));
      let changed = false;
      if (Array.isArray(data.images)) {
        for (let i = 0; i < data.images.length; i += 1) {
          const entry = data.images[i];
          const sizeMatch = String(entry.size || "").match(/^(\d+(?:\.\d+)?)x/);
          const scaleMatch = String(entry.scale || "1x").match(/^(\d+)x$/);
          const basePx = sizeMatch ? Number(sizeMatch[1]) : 1024;
          const scale = scaleMatch ? Number(scaleMatch[1]) : 1;
          const px = Math.round(basePx * scale);
          const srcIcon = pickBrandIconForPixels(px, brandRoot);
          if (!srcIcon) continue;
          const outName = entry.filename || `AppIcon_${entry.idiom || "universal"}_${px}_${i}.png`;
          fs.copyFileSync(srcIcon, path.join(iconDir, outName));
          if (entry.filename !== outName) {
            entry.filename = outName;
            changed = true;
          }
          report.appIconSlotsUpdated += 1;
        }
      }
      if (changed) {
        fs.writeFileSync(contentsPath, `${JSON.stringify(data, null, 2)}\n`, "utf8");
      }
    } catch {
      // Leave converter asset catalog intact if unexpected format
    }
  }

  // 3. Customize Shared (App) Main.html & Style.css (keeping native Script.js intact)
  const mainHtmlFiles = walkFiles(projectDir, (full, name) => {
    return name === "Main.html" && !full.includes("Extension");
  });
  for (const htmlFile of mainHtmlFiles) {
    fs.writeFileSync(htmlFile, buildHostMainHtml(version), "utf8");
    report.mainHtmlUpdated = true;
  }

  const styleFiles = walkFiles(projectDir, (full, name) => {
    return name === "Style.css" && !full.includes("Extension");
  });
  for (const cssFile of styleFiles) {
    fs.writeFileSync(cssFile, buildHostStyleCss(), "utf8");
    report.styleCssUpdated = true;
  }

  return report;
}

function findBuiltApp(rootDir) {
  if (!fs.existsSync(rootDir)) return null;
  const stack = [rootDir];
  while (stack.length > 0) {
    const cur = stack.pop();
    for (const ent of fs.readdirSync(cur, { withFileTypes: true })) {
      if (!ent.isDirectory()) continue;
      const full = path.join(cur, ent.name);
      if (ent.name === `${APP_NAME}.app`) return full;
      if (!ent.name.endsWith(".app") && !ent.name.endsWith(".appex") && !ent.name.endsWith(".dSYM")) {
        stack.push(full);
      }
    }
  }
  return null;
}

export function buildMacosEntitlementsPlist({ isExtension = false } = {}) {
  const extra = isExtension
    ? "  <key>com.apple.security.network.client</key>\n  <true/>\n"
    : "";
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.app-sandbox</key>
  <true/>
${extra}</dict>
</plist>
`;
}

export function buildCodesignArgs({ targetPath, entitlementsPath = null, signingIdentity = "-" }) {
  const id = String(signingIdentity || "").trim();
  const useDeveloperId = Boolean(id && id !== "-");
  const args = ["--force"];
  if (useDeveloperId) {
    args.push("--options", "runtime", "--timestamp", "--sign", id);
  } else {
    args.push("--sign", "-");
  }
  if (entitlementsPath) {
    args.push("--entitlements", entitlementsPath);
  }
  args.push(targetPath);
  return args;
}

function packageMacosBuild({ xcodeproj, version, macosOnly, outDir, distDir }) {
  const derivedDataPath = path.join(outDir, "DerivedData-macOS");
  fs.rmSync(derivedDataPath, { recursive: true, force: true });

  const buildArgs = buildXcodeBuildArgs({
    xcodeproj,
    platform: "macos",
    macosOnly,
    derivedDataPath,
  });
  console.log(`Running: xcodebuild ${buildArgs.join(" ")}`);
  execFileSync("xcodebuild", buildArgs, { stdio: "inherit" });

  const productsDir = path.join(derivedDataPath, "Build", "Products", "Release");
  const builtApp = findBuiltApp(productsDir);
  if (!builtApp) {
    throw new Error(`Expected built macOS app "${APP_NAME}.app" under ${productsDir}`);
  }

  // Write App Sandbox entitlements required by macOS PlugInKit (pkd) to register .appex
  const appEntitlementsPath = path.join(outDir, "macos-app.entitlements");
  const appexEntitlementsPath = path.join(outDir, "macos-appex.entitlements");
  fs.writeFileSync(appEntitlementsPath, buildMacosEntitlementsPlist({ isExtension: false }), "utf8");
  fs.writeFileSync(appexEntitlementsPath, buildMacosEntitlementsPlist({ isExtension: true }), "utf8");

  // Sign nested .appex bundles first, then sign the outer .app (Apple Developer ID when configured, else ad-hoc).
  const signingIdentity = String(process.env.APPLE_SIGNING_IDENTITY || "").trim();
  const useDeveloperId = Boolean(signingIdentity && signingIdentity !== "-");
  const plugInsDir = path.join(builtApp, "Contents", "PlugIns");
  const appexTargets = fs.existsSync(plugInsDir)
    ? fs
        .readdirSync(plugInsDir, { withFileTypes: true })
        .filter((ent) => ent.isDirectory() && ent.name.endsWith(".appex"))
        .map((ent) => path.join(plugInsDir, ent.name))
    : [];

  console.log(
    useDeveloperId
      ? `Signing macOS Safari app and ${appexTargets.length} extension bundle(s) with Developer ID...`
      : `Ad-hoc signing macOS Safari app and ${appexTargets.length} extension bundle(s) with App Sandbox entitlements...`
  );
  for (const appex of appexTargets) {
    execFileSync(
      "codesign",
      buildCodesignArgs({ targetPath: appex, entitlementsPath: appexEntitlementsPath, signingIdentity }),
      { stdio: "inherit" }
    );
  }
  execFileSync(
    "codesign",
    buildCodesignArgs({ targetPath: builtApp, entitlementsPath: appEntitlementsPath, signingIdentity }),
    { stdio: "inherit" }
  );

  execFileSync("codesign", ["--verify", "--deep", "--strict", "--verbose=2", builtApp], {
    stdio: "inherit",
  });
  for (const appex of appexTargets) {
    const entOut = execFileSync("codesign", ["-d", "--entitlements", "-", appex], {
      encoding: "utf8",
    });
    if (!entOut.includes("com.apple.security.app-sandbox")) {
      throw new Error(`Signed Safari .appex is missing com.apple.security.app-sandbox entitlement: ${appex}`);
    }
  }

  fs.mkdirSync(distDir, { recursive: true });
  const zipPath = path.join(distDir, `hy-dictionary-safari-macos-v${version}.zip`);
  fs.rmSync(zipPath, { force: true });
  execFileSync("ditto", ["-c", "-k", "--sequesterRsrc", "--keepParent", builtApp, zipPath], {
    stdio: "inherit",
  });

  const dmgStaging = path.join(outDir, "dmg-staging");
  fs.rmSync(dmgStaging, { recursive: true, force: true });
  fs.mkdirSync(dmgStaging, { recursive: true });
  execFileSync("ditto", [builtApp, path.join(dmgStaging, `${APP_NAME}.app`)], { stdio: "inherit" });
  fs.symlinkSync("/Applications", path.join(dmgStaging, "Applications"));

  const dmgPath = path.join(distDir, `hy-dictionary-safari-macos-v${version}.dmg`);
  fs.rmSync(dmgPath, { force: true });
  execFileSync(
    "hdiutil",
    ["create", "-volname", APP_NAME, "-srcfolder", dmgStaging, "-ov", "-format", "UDZO", dmgPath],
    { stdio: "inherit" }
  );
  verifyDmg(dmgPath);

  console.log(`Packaged macOS Safari Web Extension:`);
  console.log(`  - ZIP: ${path.relative(process.cwd(), zipPath)} (${fs.statSync(zipPath).size} bytes)`);
  console.log(`  - DMG: ${path.relative(process.cwd(), dmgPath)} (${fs.statSync(dmgPath).size} bytes)`);
  return { zipPath, dmgPath };
}

function packageIosUnsignedBuild({ xcodeproj, version, outDir, distDir }) {
  const derivedDataPath = path.join(outDir, "DerivedData-iOS");
  fs.rmSync(derivedDataPath, { recursive: true, force: true });

  const buildArgs = buildXcodeBuildArgs({
    xcodeproj,
    platform: "ios",
    derivedDataPath,
  });
  console.log(`Running: xcodebuild ${buildArgs.join(" ")}`);
  execFileSync("xcodebuild", buildArgs, { stdio: "inherit" });

  const productsDir = path.join(derivedDataPath, "Build", "Products", "Release-iphoneos");
  const builtApp = findBuiltApp(productsDir);
  if (!builtApp) {
    throw new Error(`Expected built iOS app "${APP_NAME}.app" under ${productsDir}`);
  }

  const plugInsDir = path.join(builtApp, "PlugIns");
  const appexList = fs.existsSync(plugInsDir)
    ? fs.readdirSync(plugInsDir).filter((n) => n.endsWith(".appex"))
    : [];
  if (appexList.length === 0) {
    throw new Error(`Expected embedded Safari Web Extension .appex inside ${plugInsDir}`);
  }

  let exeName = APP_NAME;
  try {
    const readName = execFileSync(
      "defaults",
      ["read", path.resolve(builtApp, "Info.plist"), "CFBundleExecutable"],
      { encoding: "utf8" }
    ).trim();
    if (readName) exeName = readName;
  } catch {
    // Fall back to APP_NAME if Info.plist lookup fails
  }
  const exePath = path.join(builtApp, exeName);
  if (!fs.existsSync(exePath)) {
    throw new Error(`Expected built iOS executable at ${exePath}`);
  }
  const lipoOut = execFileSync("lipo", ["-info", exePath], { encoding: "utf8" }).trim();
  console.log(lipoOut);
  if (!/\barm64\b/.test(lipoOut)) {
    throw new Error(`Expected arm64 architecture in iOS binary (${exePath}), got: ${lipoOut}`);
  }

  const ipaStaging = path.join(outDir, "ios-ipa-staging");
  const payloadDir = path.join(ipaStaging, "Payload");
  fs.rmSync(ipaStaging, { recursive: true, force: true });
  fs.mkdirSync(payloadDir, { recursive: true });
  execFileSync("ditto", [builtApp, path.join(payloadDir, `${APP_NAME}.app`)], { stdio: "inherit" });

  fs.mkdirSync(distDir, { recursive: true });
  const ipaPath = path.join(distDir, `hy-dictionary-safari-ios-v${version}-unsigned.ipa`);
  fs.rmSync(ipaPath, { force: true });
  execFileSync("zip", ["-qry", ipaPath, "Payload"], { cwd: ipaStaging, stdio: "inherit" });

  console.log(
    `Packaged unsigned iOS Safari Web Extension IPA: ${path.relative(process.cwd(), ipaPath)} (${fs.statSync(ipaPath).size} bytes)`
  );
  return { ipaPath };
}

function run() {
  const opts = parseArgs(process.argv.slice(2));
  const built = buildAll({ distDir: opts.distDir });

  const converter = findSafariConverter();
  if (!converter.available) {
    console.error(`Safari Web Extension conversion skipped: ${converter.reason}`);
    console.error(
      `Safari-compatible MV3 bundle is ready at: ${path.relative(process.cwd(), built.safariDir)}`
    );
    process.exit(2);
  }

  fs.rmSync(opts.outDir, { recursive: true, force: true });
  fs.mkdirSync(opts.outDir, { recursive: true });

  const converterArgs = buildConverterArgs({
    safariWebExtDir: built.safariDir,
    outDir: opts.outDir,
    macosOnly: opts.macosOnly,
  });
  console.log(`Running: xcrun ${converterArgs.join(" ")}`);
  execFileSync("xcrun", converterArgs, { stdio: "inherit" });

  const projectDir = path.join(opts.outDir, APP_NAME);
  const xcodeproj = path.join(projectDir, `${APP_NAME}.xcodeproj`);
  if (!fs.existsSync(xcodeproj)) {
    throw new Error(`Expected generated Xcode project at ${xcodeproj}`);
  }

  const customReport = customizeSafariXcodeProject({
    projectDir,
    repoRoot: REPO_ROOT,
    version: built.version,
  });
  console.log(
    `Customized Safari Xcode project (${path.relative(process.cwd(), xcodeproj)}): ` +
      `version=${customReport.versionUpdated}, hostIcons=${customReport.hostIconsReplaced}, ` +
      `appIconSlots=${customReport.appIconSlotsUpdated}, mainHtml=${customReport.mainHtmlUpdated}`
  );

  if (opts.packageMacos) {
    packageMacosBuild({
      xcodeproj,
      version: built.version,
      macosOnly: opts.macosOnly,
      outDir: opts.outDir,
      distDir: opts.distDir,
    });
  } else if (opts.verifyXcodebuild) {
    const buildArgs = buildXcodeBuildArgs({
      xcodeproj,
      platform: "macos",
      macosOnly: opts.macosOnly,
    });
    console.log(`Running: xcodebuild ${buildArgs.join(" ")}`);
    execFileSync("xcodebuild", buildArgs, { stdio: "inherit" });
    console.log("xcodebuild verified cleanly for macOS Safari Web Extension.");
  }

  if (opts.packageIosUnsigned) {
    if (opts.macosOnly) {
      throw new Error("--package-ios-unsigned cannot be combined with --macos-only");
    }
    packageIosUnsignedBuild({
      xcodeproj,
      version: built.version,
      outDir: opts.outDir,
      distDir: opts.distDir,
    });
  }
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isDirectRun) {
  run();
}
