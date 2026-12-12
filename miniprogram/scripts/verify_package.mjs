#!/usr/bin/env node
/**
 * Automated guardrail & package integrity verifier for Hy-dictionary WeChat Mini Program.
 * Checks:
 *  1. project.config.json, app.json, sitemap.json validity & required pages/icons exist
 *  2. Main package (miniprogram/miniprogram/) total size <= 2 MB
 *  3. starter_sample.json size <= 150 KB
 *  4. Zero bundled .mdx / .mdd commercial dictionary files
 *  5. Zero direct client wx.request calls (Route A CloudBase guardrail)
 *  6. Zero hardcoded API keys / secrets
 *  7. Syntax check (`node --check`) across all .js / .mjs files
 */

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, '..');
const MP_DIR = path.join(ROOT, 'miniprogram');

const MAX_MAIN_PKG_BYTES = 2 * 1024 * 1024;
const MAX_STARTER_BYTES = 150 * 1024;

const failures = [];
const checks = [];

function pass(msg) {
  checks.push(`PASS: ${msg}`);
}
function fail(msg) {
  failures.push(`FAIL: ${msg}`);
}

function walkFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === 'node_modules' || entry.name === '.git') continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(full));
    else out.push(full);
  }
  return out;
}

// 1. Validate JSON configs & referenced pages/icons
const projectConfig = JSON.parse(fs.readFileSync(path.join(ROOT, 'project.config.json'), 'utf8'));
if (projectConfig.miniprogramRoot === 'miniprogram/' && projectConfig.cloudfunctionRoot === 'cloudfunctions/') {
  pass('project.config.json roots valid');
} else {
  fail('project.config.json missing miniprogramRoot or cloudfunctionRoot');
}

const appJson = JSON.parse(fs.readFileSync(path.join(MP_DIR, 'app.json'), 'utf8'));
JSON.parse(fs.readFileSync(path.join(MP_DIR, 'sitemap.json'), 'utf8'));

for (const page of appJson.pages || []) {
  for (const ext of ['.js', '.json', '.wxml', '.wxss']) {
    const p = path.join(MP_DIR, `${page}${ext}`);
    if (!fs.existsSync(p)) fail(`Missing page file: ${path.relative(ROOT, p)}`);
  }
}
pass(`All ${(appJson.pages || []).length} pages have .js/.json/.wxml/.wxss`);

for (const tab of (appJson.tabBar && appJson.tabBar.list) || []) {
  for (const field of ['iconPath', 'selectedIconPath']) {
    if (tab[field]) {
      const iconFull = path.join(MP_DIR, tab[field]);
      if (!fs.existsSync(iconFull)) fail(`Missing tabBar icon: ${tab[field]}`);
    }
  }
}
pass(`All ${((appJson.tabBar && appJson.tabBar.list) || []).length} tabBar items & icons verified`);

// 2. Main package size budget (<= 2 MB)
const mpFiles = walkFiles(MP_DIR);
const totalMpBytes = mpFiles.reduce((sum, f) => sum + fs.statSync(f).size, 0);
if (totalMpBytes <= MAX_MAIN_PKG_BYTES) {
  pass(`Main package size ${(totalMpBytes / 1024).toFixed(1)} KB <= 2048 KB`);
} else {
  fail(`Main package size ${(totalMpBytes / 1024).toFixed(1)} KB exceeds 2048 KB budget`);
}

// 3. starter_sample.json budget (<= 150 KB)
const starterPath = path.join(MP_DIR, 'data', 'starter_sample.json');
const starterSize = fs.statSync(starterPath).size;
const starterParsed = JSON.parse(fs.readFileSync(starterPath, 'utf8'));
if (starterSize <= MAX_STARTER_BYTES && Array.isArray(starterParsed.entries) && starterParsed.entries.length > 0) {
  pass(`starter_sample.json ${(starterSize / 1024).toFixed(1)} KB <= 150 KB (${starterParsed.entries.length} entries)`);
} else {
  fail(`starter_sample.json invalid or exceeds 150 KB (${starterSize} bytes)`);
}

// 4. Zero commercial MDX/MDD files
const allFiles = walkFiles(ROOT);
const forbiddenDictFiles = allFiles.filter((f) => /\.(mdx|mdd)$/i.test(f));
if (forbiddenDictFiles.length === 0) {
  pass('Zero commercial .mdx/.mdd files in miniprogram/');
} else {
  fail(`Found forbidden dictionary binaries: ${forbiddenDictFiles.join(', ')}`);
}

// 5. Zero direct client wx.request calls
const clientJsFiles = mpFiles.filter((f) => f.endsWith('.js'));
const directRequestViolations = [];
for (const f of clientJsFiles) {
  const src = fs.readFileSync(f, 'utf8');
  if (/\bwx\.request\s*\(/.test(src)) {
    directRequestViolations.push(path.relative(ROOT, f));
  }
}
if (directRequestViolations.length === 0) {
  pass('Zero direct client wx.request() calls (CloudBase-only network boundary)');
} else {
  fail(`Direct wx.request() found in client files: ${directRequestViolations.join(', ')}`);
}

// 6. Secret scan (no committed API keys)
const secretPatterns = [
  /sk-[A-Za-z0-9]{20,}/,
  /DeepL-Auth-Key\s+[0-9a-f]{8}-[0-9a-f]{4}-/i,
  /AIza[0-9A-Za-z\-_]{35}/,
];
const secretHits = [];
for (const f of allFiles) {
  if (/\.(png|jpg|jpeg|webp|ico)$/i.test(f)) continue;
  if (f.includes(`${path.sep}tests${path.sep}`)) continue;
  const txt = fs.readFileSync(f, 'utf8');
  for (const pat of secretPatterns) {
    if (pat.test(txt)) secretHits.push(path.relative(ROOT, f));
  }
}
if (secretHits.length === 0) {
  pass('Zero hardcoded API key patterns detected');
} else {
  fail(`Potential hardcoded secret in: ${secretHits.join(', ')}`);
}

// 7. WXML static checks (no wx:key="index", no user-select on <view>)
const wxmlFiles = mpFiles.filter((f) => f.endsWith('.wxml'));
const wxmlIssues = [];
for (const f of wxmlFiles) {
  const src = fs.readFileSync(f, 'utf8');
  if (/wx:key=["']index["']/.test(src)) {
    wxmlIssues.push(`${path.relative(ROOT, f)}: uses wx:key="index" (use unique item property)`);
  }
  if (/<view\b[^>]*\buser-select=/.test(src)) {
    wxmlIssues.push(`${path.relative(ROOT, f)}: user-select placed on <view> (must be on <text>)`);
  }
}
if (wxmlIssues.length === 0) {
  pass(`WXML static checks passed on ${wxmlFiles.length} templates`);
} else {
  fail(`WXML issues: ${wxmlIssues.join('; ')}`);
}

// 8. Cloud function self-containment check (no require escaping function directory)
const cfRoot = path.join(ROOT, 'cloudfunctions');
const cfFiles = walkFiles(cfRoot).filter((f) => f.endsWith('.js'));
const cfEscapeIssues = [];
for (const f of cfFiles) {
  const src = fs.readFileSync(f, 'utf8');
  if (/require\(\s*['"]\.\.\/\.\./.test(src)) {
    cfEscapeIssues.push(path.relative(ROOT, f));
  }
}
if (cfEscapeIssues.length === 0) {
  pass(`All ${cfFiles.length} cloud function JS files are self-contained`);
} else {
  fail(`Cloud function requires escape folder: ${cfEscapeIssues.join(', ')}`);
}

// 9. Syntax check all .js and .mjs files
const jsFiles = allFiles.filter((f) => /\.(js|mjs)$/.test(f));
for (const f of jsFiles) {
  try {
    execFileSync(process.execPath, ['--check', f], { stdio: 'pipe' });
  } catch (err) {
    fail(`Syntax check failed in ${path.relative(ROOT, f)}: ${err.stderr?.toString() || err.message}`);
  }
}
pass(`Syntax check passed on ${jsFiles.length} JS/MJS files`);

for (const c of checks) console.log(c);
if (failures.length > 0) {
  for (const f of failures) console.error(f);
  process.exit(1);
}
console.log('\nAll Mini Program verification checks passed.');
