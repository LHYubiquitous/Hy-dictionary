import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const htmlPath = path.join(root, "ui", "index.html");
const cssPath = path.join(root, "ui", "style.css");
const jsFiles = [
  path.join(root, "ui", "app.js"),
  path.join(root, "ui", "photo_doc.js"),
  path.join(root, "ui", "pdf_reader.js"),
  path.join(root, "ui", "voice.js"),
];
const popupJsPath = path.join(root, "ui", "popup.js");

for (const jsPath of [...jsFiles, popupJsPath]) {
  execFileSync(process.execPath, ["--check", jsPath], { stdio: "inherit" });
}

const html = fs.readFileSync(htmlPath, "utf8");
const css = fs.readFileSync(cssPath, "utf8");

if (!html.includes("viewport-fit=cover") || !html.includes("user-scalable=no")) {
  console.error("index.html is missing viewport-fit=cover or user-scalable=no meta attributes for mobile.");
  process.exit(1);
}
for (const token of ["safe-area-inset-top", "safe-area-inset-bottom", "@media (max-width: 720px)", "height: 90dvh", "hySheetUp", "--content-scale", "min-height: 0"]) {
  if (!css.includes(token)) {
    console.error(`style.css is missing required responsive mobile token: ${token}`);
    process.exit(1);
  }
}

const htmlIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]));

const allIds = new Set();
const missing = [];
for (const jsPath of jsFiles) {
  const js = fs.readFileSync(jsPath, "utf8");
  const ids = [...js.matchAll(/getElementById\(["']([^"']+)["']\)/g)].map((m) => m[1]);
  for (const id of ids) {
    allIds.add(id);
    if (!htmlIds.has(id)) {
      missing.push(`${path.basename(jsPath)}:#${id}`);
    }
  }
  if (/\.innerHTML\b/.test(js)) {
    console.error(`Security audit failed: ${path.basename(jsPath)} must not use innerHTML`);
    process.exit(1);
  }
}
if (/\.innerHTML\b/.test(fs.readFileSync(popupJsPath, "utf8"))) {
  console.error("Security audit failed: popup.js must not use innerHTML");
  process.exit(1);
}

if (missing.length > 0) {
  console.error("Missing DOM IDs referenced by UI scripts:", missing);
  process.exit(1);
}

const appJs = fs.readFileSync(path.join(root, "ui", "app.js"), "utf8");
const photoDocJs = fs.readFileSync(path.join(root, "ui", "photo_doc.js"), "utf8");
const voiceJs = fs.readFileSync(path.join(root, "ui", "voice.js"), "utf8");

if (!/getPlatformInfo:\s*\(\)\s*=>\s*platformInfo/.test(appJs)) {
  console.error("app.js must expose getPlatformInfo: () => platformInfo on window.__hyUi to avoid startup race.");
  process.exit(1);
}
if (!appJs.includes("has_native_ocr: Boolean(info.has_native_ocr)") || !appJs.includes("native_ocr_label: info.native_ocr_label || ''")) {
  console.error("app.js applyPlatformInfo must preserve has_native_ocr and native_ocr_label in platformInfo.");
  process.exit(1);
}
if (!appJs.includes("supports_offline_voice: Boolean(info.supports_offline_voice)")) {
  console.error("app.js applyPlatformInfo must preserve supports_offline_voice in platformInfo.");
  process.exit(1);
}
if (!/ui\.getPlatformInfo\?\.\(\)/.test(photoDocJs) || !/if\s*\(\s*info\s*&&\s*info\.os\s*\)\s*syncPlatformInfo\(info\)/.test(photoDocJs)) {
  console.error("photo_doc.js must pull ui.getPlatformInfo?.() on init and call syncPlatformInfo(info) when info.os is set.");
  process.exit(1);
}
if (!/ui\.getPlatformInfo\?\.\(\)/.test(voiceJs)) {
  console.error("voice.js must pull ui.getPlatformInfo?.() on init to avoid startup race.");
  process.exit(1);
}
for (const banned of ["Sherpa-ONNX · Argos Offline", "argos-ct2-android", "Read Aloud", "Copy Translation", "Copy Source", "检测到人声"]) {
  if (voiceJs.includes(banned)) {
    console.error(`voice.js must keep minimalist UI without verbose/redundant label: ${banned}`);
    process.exit(1);
  }
}
if (html.includes('id="voice-swap-dir"') || html.includes('id="voice-engine-badge"')) {
  console.error("index.html must not reintroduce redundant voice-swap-dir or voice-engine-badge elements.");
  process.exit(1);
}
for (const selector of [".group-footer", ".ai-card-foot"]) {
  const re = new RegExp(`\\${selector}\\s*\\{[^}]*flex-wrap:\\s*wrap`, "s");
  if (!re.test(css)) {
    console.error(`style.css ${selector} must allow flex-wrap: wrap so Save buttons never clip on long messages.`);
    process.exit(1);
  }
}
if (!css.includes("overflow-wrap: anywhere")) {
  console.error("style.css must set overflow-wrap: anywhere on footer status messages.");
  process.exit(1);
}
for (const uxToken of [":focus-visible", ".status-pill.ok", ".status-pill.warn", ".status-pill.err", ".settings-disclosure", ".empty-recovery-card", ".tr-error-card", ".icon-copy-btn", "--btn-shadow", ".header-collapsed", ".ws-options-card", "--select-bg"]) {
  if (!css.includes(uxToken)) {
    console.error(`style.css is missing required UX/readability/guidance token: ${uxToken}`);
    process.exit(1);
  }
}
for (const uxId of ["home-guide", "home-readiness-pills", "home-setup-callout", "tr-advanced-offline"]) {
  if (!htmlIds.has(uxId)) {
    console.error(`index.html is missing required UX guidance element: #${uxId}`);
    process.exit(1);
  }
}

console.log(`UI syntax OK; verified ${allIds.size} DOM ID bindings across ${jsFiles.length} scripts, zero-innerHTML, and UX/mobile tokens.`);
