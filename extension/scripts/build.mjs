#!/usr/bin/env node
/**
 * Zero-dependency MV3 build & packaging script for Hy-dictionary browser extension.
 *
 * Outputs:
 *   extension/dist/chromium/                        Loadable unpacked Chromium MV3 bundle
 *   extension/dist/hy-dictionary-chromium-vX.Y.Z.zip  Distributable Chrome/Edge/Brave ZIP
 *   extension/dist/safari-webext/                   Safari Web Extension compatible MV3 bundle
 */

import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
export const EXT_ROOT = path.resolve(__dirname, "..");

const RUNTIME_DIRS = ["assets", "src"];

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC32_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function copyTree(srcDir, dstDir) {
  fs.mkdirSync(dstDir, { recursive: true });
  for (const ent of fs.readdirSync(srcDir, { withFileTypes: true })) {
    if (ent.name === ".DS_Store" || ent.name.startsWith(".")) continue;
    const from = path.join(srcDir, ent.name);
    const to = path.join(dstDir, ent.name);
    if (ent.isDirectory()) {
      copyTree(from, to);
    } else if (ent.isFile()) {
      fs.copyFileSync(from, to);
    }
  }
}

function listFilesSorted(baseDir, relPrefix = "") {
  const results = [];
  const entries = fs
    .readdirSync(path.join(baseDir, relPrefix), { withFileTypes: true })
    .sort((a, b) => a.name.localeCompare(b.name));
  for (const ent of entries) {
    if (ent.name === ".DS_Store") continue;
    const rel = relPrefix ? `${relPrefix}/${ent.name}` : ent.name;
    if (ent.isDirectory()) {
      results.push(...listFilesSorted(baseDir, rel));
    } else if (ent.isFile()) {
      results.push(rel);
    }
  }
  return results;
}

/**
 * Pure-Node deterministic ZIP archive writer (DEFLATE + IEEE CRC32, POSIX `/` paths).
 * Works identically on macOS, Linux, and Windows with zero external tools.
 */
export function writeZipFromDir(sourceDir, outZipPath) {
  const files = listFilesSorted(sourceDir);
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  // Fixed DOS timestamp (2026-01-01 00:00:00) for reproducible archive builds.
  const dosTime = 0;
  const dosDate = ((2026 - 1980) << 9) | (1 << 5) | 1;

  for (const relPosix of files) {
    const abs = path.join(sourceDir, ...relPosix.split("/"));
    const raw = fs.readFileSync(abs);
    const compressed = zlib.deflateRawSync(raw, { level: 9 });
    const useDeflate = compressed.length < raw.length;
    const data = useDeflate ? compressed : raw;
    const method = useDeflate ? 8 : 0;
    const checksum = crc32(raw);
    const nameBuf = Buffer.from(relPosix, "utf8");

    const localHeader = Buffer.alloc(30);
    localHeader.writeUInt32LE(0x04034b50, 0); // Local file header signature
    localHeader.writeUInt16LE(20, 4); // Version needed to extract (2.0)
    localHeader.writeUInt16LE(0x0800, 6); // UTF-8 filename flag
    localHeader.writeUInt16LE(method, 8);
    localHeader.writeUInt16LE(dosTime, 10);
    localHeader.writeUInt16LE(dosDate, 12);
    localHeader.writeUInt32LE(checksum, 14);
    localHeader.writeUInt32LE(data.length, 18);
    localHeader.writeUInt32LE(raw.length, 22);
    localHeader.writeUInt16LE(nameBuf.length, 26);
    localHeader.writeUInt16LE(0, 28); // Extra field length

    localParts.push(localHeader, nameBuf, data);

    const centralHeader = Buffer.alloc(46);
    centralHeader.writeUInt32LE(0x02014b50, 0); // Central directory signature
    centralHeader.writeUInt16LE(20, 4); // Version made by
    centralHeader.writeUInt16LE(20, 6); // Version needed
    centralHeader.writeUInt16LE(0x0800, 8); // UTF-8 flag
    centralHeader.writeUInt16LE(method, 10);
    centralHeader.writeUInt16LE(dosTime, 12);
    centralHeader.writeUInt16LE(dosDate, 14);
    centralHeader.writeUInt32LE(checksum, 16);
    centralHeader.writeUInt32LE(data.length, 20);
    centralHeader.writeUInt32LE(raw.length, 24);
    centralHeader.writeUInt16LE(nameBuf.length, 28);
    centralHeader.writeUInt16LE(0, 30); // Extra length
    centralHeader.writeUInt16LE(0, 32); // Comment length
    centralHeader.writeUInt16LE(0, 34); // Disk number start
    centralHeader.writeUInt16LE(0, 36); // Internal attrs
    centralHeader.writeUInt32LE(0, 38); // External attrs
    centralHeader.writeUInt32LE(offset, 42); // Relative offset of local header

    centralParts.push(centralHeader, nameBuf);
    offset += localHeader.length + nameBuf.length + data.length;
  }

  const centralDir = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0); // End of central directory signature
  eocd.writeUInt16LE(0, 4); // Disk number
  eocd.writeUInt16LE(0, 6); // Start disk
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralDir.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20); // Comment length

  fs.mkdirSync(path.dirname(outZipPath), { recursive: true });
  fs.writeFileSync(outZipPath, Buffer.concat([...localParts, centralDir, eocd]));
  return { fileCount: files.length, bytes: fs.statSync(outZipPath).size };
}

/**
 * Bundles `src/api.js` + `src/background.js` into a single classic (non-module) script
 * for `extension/dist/safari-webext/src/background.js`.
 *
 * Safari's MV3 background runtime executes classic service worker / event page scripts
 * far more reliably across macOS & iOS versions than `"type": "module"`.
 */
export function bundleSafariBackground(apiSrc, bgSrc) {
  if (/^\s*import\s+/m.test(apiSrc)) {
    throw new Error("[safari-webext] Unexpected import statement inside src/api.js");
  }
  const apiBody = apiSrc.replace(
    /^export\s+(?=(?:async\s+)?(?:function|const|let|var|class)\b)/gm,
    ""
  );
  const importPattern = /^\s*import\s*\{[\s\S]*?\}\s*from\s*["']\.\/api\.js["'];?\s*$/m;
  if (!importPattern.test(bgSrc)) {
    throw new Error("[safari-webext] Expected `import { ... } from \"./api.js\"` in src/background.js");
  }
  const bgBody = bgSrc
    .replace(importPattern, () => `// --- Inlined src/api.js ---\n${apiBody}\n// --- End src/api.js ---`)
    .replace(/^export\s+(?=(?:async\s+)?(?:function|const|let|var|class)\b)/gm, "");

  if (/^\s*(?:import|export)\s+/m.test(bgBody)) {
    throw new Error("[safari-webext] Remaining ES module import/export detected in bundled Safari background.js");
  }

  const bundled =
    "/**\n" +
    " * Hy-dictionary Safari Web Extension background script (classic bundle, auto-generated).\n" +
    " * Do not edit directly; edit extension/src/api.js and extension/src/background.js instead.\n" +
    " */\n" +
    "(function () {\n" +
    '  "use strict";\n\n' +
    `${bgBody}\n` +
    "})();\n";

  // Verify classic non-module JS syntax immediately at build time.
  new vm.Script(bundled, { filename: "safari-webext/src/background.js" });
  return bundled;
}

export function buildSafariManifest(baseManifest) {
  const safari = structuredClone(baseManifest);
  if (Array.isArray(safari.permissions)) {
    safari.permissions = safari.permissions.filter((p) => p !== "sidePanel");
  }
  delete safari.side_panel;
  if (safari.background && typeof safari.background === "object") {
    delete safari.background.type;
  }
  // Hoist optional_host_permissions into host_permissions for Safari so Website Access
  // covers desktop bridge (127.0.0.1), local Ollama (localhost), and standalone HTTPS APIs.
  const mergedHosts = new Set([
    ...(Array.isArray(safari.host_permissions) ? safari.host_permissions : []),
    ...(Array.isArray(safari.optional_host_permissions) ? safari.optional_host_permissions : []),
  ]);
  if (mergedHosts.size > 0) {
    safari.host_permissions = [...mergedHosts];
  }
  delete safari.optional_host_permissions;
  if (Array.isArray(safari.content_scripts)) {
    for (const cs of safari.content_scripts) {
      delete cs.match_origin_as_fallback;
    }
  }
  return safari;
}

export function validateBundle(bundleDir, { target }) {
  const manifestPath = path.join(bundleDir, "manifest.json");
  if (!fs.existsSync(manifestPath)) {
    throw new Error(`[${target}] Missing manifest.json in ${bundleDir}`);
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  if (manifest.manifest_version !== 3) {
    throw new Error(`[${target}] Expected manifest_version 3, got ${manifest.manifest_version}`);
  }
  if (!/^\d+\.\d+\.\d+$/.test(String(manifest.version || ""))) {
    throw new Error(`[${target}] Invalid extension version: ${manifest.version}`);
  }
  if (target === "safari-webext") {
    if (manifest.side_panel) {
      throw new Error("[safari-webext] Chromium-only side_panel key must be stripped for Safari");
    }
    if ((manifest.permissions || []).includes("sidePanel")) {
      throw new Error("[safari-webext] Chromium-only sidePanel permission must be stripped for Safari");
    }
    if (manifest.background?.type === "module") {
      throw new Error("[safari-webext] Safari background must be classic bundled script (no type: module)");
    }
    const bgPath = path.join(bundleDir, ...(manifest.background?.service_worker || "").split("/"));
    if (fs.existsSync(bgPath)) {
      const bgCode = fs.readFileSync(bgPath, "utf8");
      if (/^\s*(?:import|export)\s+/m.test(bgCode)) {
        throw new Error("[safari-webext] Bundled background script must not contain ES import/export");
      }
      new vm.Script(bgCode, { filename: bgPath });
    }
  }
  const refs = [
    ...Object.values(manifest.icons || {}),
    ...Object.values(manifest.action?.default_icon || {}),
    manifest.action?.default_popup,
    manifest.background?.service_worker,
    manifest.options_ui?.page,
    manifest.side_panel?.default_path,
    ...(manifest.content_scripts || []).flatMap((cs) => [...(cs.js || []), ...(cs.css || [])]),
    ...(manifest.web_accessible_resources || []).flatMap((war) => war.resources || []),
  ].filter(Boolean);

  for (const rel of refs) {
    const abs = path.join(bundleDir, ...rel.split("/"));
    if (!fs.existsSync(abs)) {
      throw new Error(`[${target}] Missing referenced file in bundle: ${rel}`);
    }
  }

  // Ensure no private dictionary or non-runtime artifacts leaked into bundle.
  for (const rel of listFilesSorted(bundleDir)) {
    if (/\.(mdx|mdd|env|key|pem|sqlite)$/i.test(rel)) {
      throw new Error(`[${target}] Forbidden file in extension bundle: ${rel}`);
    }
  }

  return manifest;
}

export function buildAll(opts = {}) {
  const extRoot = opts.extRoot || EXT_ROOT;
  const distDir = opts.distDir || path.join(extRoot, "dist");
  const baseManifest = JSON.parse(
    fs.readFileSync(path.join(extRoot, "manifest.json"), "utf8")
  );
  const version = baseManifest.version;

  const chromiumDir = path.join(distDir, "chromium");
  const safariDir = path.join(distDir, "safari-webext");

  fs.rmSync(chromiumDir, { recursive: true, force: true });
  fs.rmSync(safariDir, { recursive: true, force: true });
  fs.mkdirSync(chromiumDir, { recursive: true });
  fs.mkdirSync(safariDir, { recursive: true });

  for (const dirName of RUNTIME_DIRS) {
    copyTree(path.join(extRoot, dirName), path.join(chromiumDir, dirName));
    copyTree(path.join(extRoot, dirName), path.join(safariDir, dirName));
  }

  // Inline api.js + background.js into a single classic script for Safari Web Extension
  const apiSrc = fs.readFileSync(path.join(extRoot, "src", "api.js"), "utf8");
  const bgSrc = fs.readFileSync(path.join(extRoot, "src", "background.js"), "utf8");
  const safariBgBundle = bundleSafariBackground(apiSrc, bgSrc);
  fs.writeFileSync(path.join(safariDir, "src", "background.js"), safariBgBundle, "utf8");
  fs.rmSync(path.join(safariDir, "src", "api.js"), { force: true });

  fs.writeFileSync(
    path.join(chromiumDir, "manifest.json"),
    `${JSON.stringify(baseManifest, null, 2)}\n`,
    "utf8"
  );
  const safariManifest = buildSafariManifest(baseManifest);
  fs.writeFileSync(
    path.join(safariDir, "manifest.json"),
    `${JSON.stringify(safariManifest, null, 2)}\n`,
    "utf8"
  );

  validateBundle(chromiumDir, { target: "chromium" });
  validateBundle(safariDir, { target: "safari-webext" });

  const zipName = `hy-dictionary-chromium-v${version}.zip`;
  const zipPath = path.join(distDir, zipName);
  const zipInfo = writeZipFromDir(chromiumDir, zipPath);

  return {
    version,
    chromiumDir,
    safariDir,
    zipPath,
    zipInfo,
  };
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isDirectRun) {
  const result = buildAll();
  console.log(
    `Built Hy-dictionary extension v${result.version}:\n` +
      `  - Chromium unpacked: ${path.relative(process.cwd(), result.chromiumDir)}\n` +
      `  - Chromium archive:  ${path.relative(process.cwd(), result.zipPath)} (${result.zipInfo.fileCount} files, ${result.zipInfo.bytes} bytes)\n` +
      `  - Safari WebExt dir: ${path.relative(process.cwd(), result.safariDir)}`
  );
}
