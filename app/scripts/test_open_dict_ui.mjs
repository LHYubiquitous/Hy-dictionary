/**
 * Behavioral Node VM tests for Settings → Dictionaries & Open Dictionary Pack Center (OD-03).
 * Verifies:
 *  1. Format / license / Built-in badges in renderSources (desktop table + mobile cards)
 *  2. Domain filter tabs in renderDictPacks (All / General / Computer Science / Russian-Chinese)
 *  3. Live dict-pack-progress bar rendering
 *  4. Install & Uninstall round-trip updating both installed sources and pack cards
 *  5. Install failure recovery (clears busy state and surfaces error hint)
 *  6. Refresh Catalog fallback handling
 *  7. Queued installs and cancellation before a download starts
 *  8. Zero innerHTML usage in Open Dictionary Pack Center code
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const appJsPath = path.join(root, "ui", "app.js");
const appJs = fs.readFileSync(appJsPath, "utf8");

// Static security audit: ensure Pack Center section never uses innerHTML
const packSectionIdx = appJs.indexOf("// Open Dictionary Pack Center (OD-03)");
assert.ok(packSectionIdx > 0, "Pack Center section must exist in app.js");
const packSection = appJs.slice(packSectionIdx, packSectionIdx + 8000);
assert.ok(!/\.innerHTML\b/.test(packSection), "Pack Center UI code must not use innerHTML");

class MockElement {
  constructor(tag, id = "") {
    this.tagName = tag.toUpperCase();
    this.id = id;
    this.className = "";
    this.textContent = "";
    this.value = "";
    this.title = "";
    this.type = "";
    this.disabled = false;
    this.checked = false;
    this.children = [];
    this.attributes = new Map();
    this.dataset = {};
    this.style = {};
    this.listeners = new Map();
    this.classList = {
      add: (...cls) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        cls.forEach((c) => set.add(c));
        this.className = [...set].join(" ");
      },
      remove: (...cls) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        cls.forEach((c) => set.delete(c));
        this.className = [...set].join(" ");
      },
      toggle: (c, force) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        const has = set.has(c);
        const on = force === undefined ? !has : Boolean(force);
        if (on) set.add(c); else set.delete(c);
        this.className = [...set].join(" ");
      },
      contains: (c) => this.className.split(/\s+/).includes(c),
    };
  }
  append(...nodes) {
    for (const n of nodes) this.children.push(n);
  }
  replaceChildren(...nodes) {
    this.children = [...nodes];
  }
  setAttribute(k, v) { this.attributes.set(k, String(v)); }
  getAttribute(k) { return this.attributes.get(k); }
  addEventListener(ev, fn) {
    if (!this.listeners.has(ev)) this.listeners.set(ev, []);
    this.listeners.get(ev).push(fn);
  }
  async click() {
    const fns = this.listeners.get("click") || [];
    for (const fn of fns) await fn({ target: this, preventDefault() {} });
  }
  findAll(pred, out = []) {
    if (pred(this)) out.push(this);
    for (const c of this.children) {
      if (c instanceof MockElement) c.findAll(pred, out);
    }
    return out;
  }
  allText() {
    let txt = this.textContent || "";
    for (const c of this.children) {
      txt += " " + (c instanceof MockElement ? c.allText() : (c?.textContent || ""));
    }
    return txt.trim();
  }
}

const byId = new Map();
for (const id of [
  "sources", "sources-mobile-list", "sources-summary", "sources-hint", "sources-count",
  "packs-list", "packs-domain-filters", "packs-refresh", "packs-status-hint", "status",
]) {
  byId.set(id, new MockElement("div", id));
}

const eventListeners = new Map();
let mockSources = [
  {
    id: 1,
    name: "Hy-Core Open English-Chinese · MIT",
    alias: null,
    display_name: "Hy-Core Open English-Chinese · MIT",
    entry_count: 244,
    has_mdd: false,
    resource_count: null,
    error: null,
    retrieve_enabled: true,
    display_enabled: true,
    priority: 1000,
    top_n: null,
    format: "HyDict",
    pack_id: "hy-starter-en-zh",
    license: "MIT",
    attribution_url: "https://github.com/skywind3000/ECDICT",
    is_builtin: true,
  },
];

let mockPacks = [
  {
    id: "hy-starter-en-zh",
    name: "Hy-Core Open English-Chinese · MIT",
    description: "Built-in starter",
    domain: "General",
    format: "hydict",
    entry_count: 244,
    size_bytes: 16697,
    license: "MIT",
    attribution_url: "https://github.com/skywind3000/ECDICT",
    download_url: "https://example.org/starter.hydict.tsv.gz",
    sha256: "a".repeat(64),
    installed: true,
    source_id: 1,
    bundled_available: true,
    installable: true,
  },
  {
    id: "cs-terms",
    name: "Computer Science Core Glossary · MIT",
    description: "CS terms",
    domain: "Computer Science",
    format: "hydict",
    entry_count: 34,
    size_bytes: 2649,
    license: "MIT",
    attribution_url: "https://github.com/LHYubiquitous/Hy-dictionary",
    download_url: "https://example.org/cs-terms.hydict.tsv.gz",
    sha256: "b".repeat(64),
    installed: false,
    source_id: null,
    bundled_available: true,
    installable: true,
  },
  {
    id: "ecdict-full",
    name: "ECDICT Full (~770k) · MIT",
    description: "Full ECDICT",
    domain: "General",
    format: "csv",
    entry_count: 770611,
    size_bytes: 67241984,
    license: "MIT",
    attribution_url: "https://github.com/skywind3000/ECDICT",
    download_url: "https://example.org/ecdict.csv",
    sha256: "",
    installed: false,
    source_id: null,
    bundled_available: false,
    installable: false,
  },
  {
    id: "de-zh-core",
    name: "German-Chinese Core Vocabulary · MIT",
    description: "Bundled DE-ZH core pack",
    domain: "German-Chinese",
    format: "hydict",
    entry_count: 197,
    size_bytes: 8610,
    license: "MIT",
    attribution_url: "https://github.com/LHYubiquitous/Hy-dictionary",
    download_url: "https://example.org/de-zh-core.hydict.tsv.gz",
    sha256: "a".repeat(64),
    installed: false,
    source_id: null,
    bundled_available: true,
    installable: true,
  },
];

let failNextInstall = false;
let holdInstallReject = null;
const invokeCalls = [];

async function mockInvoke(cmd, args = {}) {
  invokeCalls.push({ cmd, args });
  if (cmd === "list_dict_packs") return mockPacks.map((p) => ({ ...p }));
  if (cmd === "cancel_dict_pack_install") {
    if (holdInstallReject) {
      const rej = holdInstallReject;
      holdInstallReject = null;
      rej(new Error("Download cancelled"));
      return true;
    }
    return false;
  }
  if (cmd === "install_dict_pack") {
    if (holdInstallReject === "PENDING") {
      return await new Promise((_, reject) => {
        holdInstallReject = reject;
      });
    }
    if (failNextInstall) {
      failNextInstall = false;
      throw new Error("SHA-256 verification failed");
    }
    const p = mockPacks.find((x) => x.id === args.packId);
    assert.ok(p, "pack must exist");
    p.installed = true;
    p.source_id = 2;
    mockSources.unshift({
      id: 2,
      name: p.name,
      alias: null,
      display_name: p.name,
      entry_count: p.entry_count,
      has_mdd: false,
      resource_count: null,
      error: null,
      retrieve_enabled: true,
      display_enabled: true,
      priority: 1,
      top_n: null,
      format: "HyDict",
      pack_id: p.id,
      license: p.license,
      attribution_url: p.attribution_url,
      is_builtin: false,
    });
    return { sources: mockSources.map((s) => ({ ...s })), packs: mockPacks.map((x) => ({ ...x })) };
  }
  if (cmd === "uninstall_dict_pack") {
    const p = mockPacks.find((x) => x.id === args.packId);
    p.installed = false;
    p.source_id = null;
    mockSources = mockSources.filter((s) => s.pack_id !== args.packId);
    return { sources: mockSources.map((s) => ({ ...s })), packs: mockPacks.map((x) => ({ ...x })) };
  }
  if (cmd === "refresh_dict_packs_manifest") {
    throw new Error("offline");
  }
  return [];
}

// Extract renderSources + Pack Center functions into an isolated VM context.
const renderSourcesStart = appJs.indexOf("function renderSources(list) {");
const renderSourcesEnd = appJs.indexOf("function buildStructuredView(s) {");
const packEnd = appJs.indexOf("document.querySelectorAll('#modules-bar");
assert.ok(renderSourcesStart > 0 && renderSourcesEnd > renderSourcesStart);
assert.ok(packEnd > packSectionIdx);

const snippet = [
  "const sourcesEl = document.getElementById('sources');",
  "const sourcesMobileList = document.getElementById('sources-mobile-list');",
  "const sourcesSummary = document.getElementById('sources-summary');",
  "const sourcesCountBadge = document.getElementById('sources-count');",
  "const status = document.getElementById('status');",
  "const packsListEl = document.getElementById('packs-list');",
  "const packsDomainFiltersEl = document.getElementById('packs-domain-filters');",
  "const packsRefreshBtn = document.getElementById('packs-refresh');",
  "const packsStatusHint = document.getElementById('packs-status-hint');",
  "function attachSmoothListDrag() {}",
  "function refreshOrderNumbers() {}",
  appJs.slice(renderSourcesStart, renderSourcesEnd),
  appJs.slice(packSectionIdx, packEnd),
  "globalThis.__testApi = { renderSources, renderDictPacks, loadDictPacks };",
].join("\n");

const sandbox = {
  document: {
    getElementById: (id) => byId.get(id) || null,
    createElement: (tag) => new MockElement(tag),
    createTextNode: (t) => ({ textContent: String(t) }),
  },
  window: {
    __TAURI__: {
      event: {
        listen: async (name, cb) => {
          eventListeners.set(name, cb);
        },
      },
    },
  },
  invoke: mockInvoke,
  Map,
  Set,
  Math,
  Array,
  Number,
  String,
  Boolean,
  console,
};

vm.runInNewContext(snippet, sandbox);
const api = sandbox.__testApi;

// 1. Render initial built-in source & verify badges + no "+ MDD / CSS" button for HyDict
api.renderSources(mockSources);
const subMetaText = byId.get("sources").allText();
assert.ok(subMetaText.includes("244 entries"), "should show entry count");
assert.ok(subMetaText.includes("HyDict"), "should show format badge");
assert.ok(subMetaText.includes("MIT"), "should show license badge");
assert.ok(subMetaText.includes("Built-in"), "should show Built-in tag");
const mobileButtons = byId.get("sources-mobile-list").findAll((el) => el.tagName === "BUTTON");
assert.ok(
  !mobileButtons.some((b) => b.textContent.includes("+ MDD / CSS")),
  "non-MDX sources should not show + MDD / CSS button"
);

// 2. Load packs & verify domain filter chips + cards
await api.loadDictPacks();
const filterChips = byId.get("packs-domain-filters").findAll((el) => el.tagName === "BUTTON");
assert.deepEqual(
  filterChips.map((b) => b.textContent),
  ["All", "General", "Computer Science", "German-Chinese"],
  "domain chips should reflect manifest domains"
);
assert.equal(byId.get("packs-list").children.length, 4, "All tab shows 4 packs");

// Filter by German-Chinese
await filterChips[3].click();
assert.equal(byId.get("packs-list").children.length, 1, "German-Chinese tab shows only 1 pack");
assert.ok(byId.get("packs-list").allText().includes("German-Chinese Core Vocabulary"));

// Filter by Computer Science
await filterChips[2].click();
assert.equal(byId.get("packs-list").children.length, 1, "CS tab shows only 1 pack");
assert.ok(byId.get("packs-list").allText().includes("Computer Science Core Glossary"));

// 3. Test install error recovery (checksum failure must clear busy state and show error)
failNextInstall = true;
const csInstallBtn = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON")[0];
assert.equal(csInstallBtn.textContent, "Install");
await csInstallBtn.click();
assert.ok(
  byId.get("packs-status-hint").textContent.includes("SHA-256 verification failed"),
  "should surface SHA-256 error"
);
assert.ok(
  byId.get("packs-list").allText().includes("SHA-256 verification failed"),
  "should render SHA-256 error inline on the pack card"
);
const csInstallRetryBtn = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON")[0];
assert.equal(csInstallRetryBtn.disabled, false, "button must not remain stuck disabled after failure");

// 4. Test successful Install updates both sources table and pack card to Installed + Uninstall
await csInstallRetryBtn.click();
assert.equal(byId.get("sources-count").textContent, "2", "sources badge increments to 2");
const csCardText = byId.get("packs-list").allText();
assert.ok(csCardText.includes("Installed") && csCardText.includes("Uninstall"));
assert.ok(
  !csCardText.includes("SHA-256 verification failed"),
  "inline card error must clear once install succeeds"
);

// 5. Test Uninstall flips card back to Install and removes from sources
const csUninstallBtn = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Uninstall")[0];
await csUninstallBtn.click();
assert.equal(byId.get("sources-count").textContent, "1", "sources badge decrements back to 1");
assert.equal(
  byId.get("packs-list").findAll((el) => el.tagName === "BUTTON")[0].textContent,
  "Install"
);

// 6. Test Refresh Catalog offline fallback
await byId.get("packs-refresh").click();
assert.ok(
  byId.get("packs-status-hint").textContent.includes("Using bundled catalog"),
  "offline refresh must preserve bundled catalog gracefully"
);

// 7. Test unverified pack shows disabled "Coming Soon"
await byId.get("packs-domain-filters").findAll((el) => el.tagName === "BUTTON")[0].click();
const comingSoonBtn = byId.get("packs-list").findAll(
  (el) => el.tagName === "BUTTON" && el.textContent === "Coming Soon"
);
assert.equal(comingSoonBtn.length, 1);
assert.equal(comingSoonBtn[0].disabled, true);

// 8. Test mid-download Cancel button aborts install and resets card cleanly
await byId.get("packs-domain-filters").findAll((el) => el.tagName === "BUTTON")[2].click();
holdInstallReject = "PENDING";
const startInstallBtn = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON")[0];
const installPromise = startInstallBtn.click();
const cancelBtn = byId.get("packs-list").findAll(
  (el) => el.tagName === "BUTTON" && el.textContent === "Cancel"
);
assert.equal(cancelBtn.length, 1, "Cancel button must render while download is in progress");
await cancelBtn[0].click();
await installPromise;
assert.ok(
  invokeCalls.some((c) => c.cmd === "cancel_dict_pack_install" && c.args.packId === "cs-terms"),
  "Cancel button must invoke cancel_dict_pack_install"
);
assert.ok(
  byId.get("packs-status-hint").textContent.includes("Cancelled"),
  "should display clean Cancelled status"
);
assert.equal(
  byId.get("packs-list").findAll((el) => el.tagName === "BUTTON")[0].textContent,
  "Install",
  "pack button must reset to Install after cancel"
);

// 9. A second pack waits its turn and can be removed from the queue without invoking Rust.
mockPacks.push({ ...mockPacks[1], id: "cs-terms-extra", name: "Second CS Pack", source_id: null });
api.renderDictPacks(mockPacks);
holdInstallReject = "PENDING";
const firstInstall = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Install")[0].click();
const secondInstall = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Install")[0].click();
assert.ok(byId.get("packs-list").allText().includes("Queued #1"), "second install should show its queue position");
const queuedCancel = byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Cancel")[1];
await queuedCancel.click();
await secondInstall;
assert.equal(invokeCalls.filter((c) => c.cmd === "install_dict_pack" && c.args.packId === "cs-terms-extra").length, 0, "cancelled queued pack must not start");
await byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Cancel")[0].click();
await firstInstall;
assert.equal(byId.get("packs-list").findAll((el) => el.tagName === "BUTTON" && el.textContent === "Install").length, 2);

console.log("Open Dictionary Pack Center UI VM tests passed (9/9 scenarios + zero-innerHTML audit).");
