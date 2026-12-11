import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

import { buildAll, buildSafariManifest } from "./build.mjs";
import { buildConverterArgs } from "./build_safari.mjs";

import {
  DEFAULT_IMMERSIVE_STYLE,
  DEFAULT_SETTINGS,
  checkBridgeHealth,
  detectScriptLang,
  fetchStandaloneAiModels,
  hybridAskAi,
  hybridLookup,
  hybridTranslate,
  hybridTranslateBatch,
  hybridTranslatePhoto,
  normalizeImmersiveStyle,
  normalizeSettings,
  openInDesktop,
  parseAiMarkdownSections,
  resolveStandaloneServiceOrder,
  resolveTranslationDirection,
  sanitizeBridgeUrl,
  testBridgeConnection,
  translateStandalone,
} from "../src/api.js";
import {
  createBackgroundController,
  isPrivilegedExtensionSender,
} from "../src/background.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const EXT_ROOT = path.resolve(__dirname, "..");

function jsonResponse(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

test("manifest.json is valid MV3 and all referenced assets/scripts exist", () => {
  const manifestPath = path.join(EXT_ROOT, "manifest.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  assert.equal(manifest.manifest_version, 3);
  assert.equal(manifest.name, "Hy-dictionary");
  assert.equal(manifest.background.type, "module");

  const referenced = [
    ...Object.values(manifest.icons || {}),
    ...Object.values(manifest.action?.default_icon || {}),
    manifest.action?.default_popup,
    manifest.background?.service_worker,
    manifest.options_ui?.page,
    manifest.side_panel?.default_path,
    ...(manifest.content_scripts || []).flatMap((cs) => [...(cs.js || []), ...(cs.css || [])]),
    ...(manifest.web_accessible_resources || []).flatMap((war) => war.resources || []),
  ].filter(Boolean);

  for (const rel of referenced) {
    const abs = path.join(EXT_ROOT, rel);
    assert.ok(fs.existsSync(abs), `Missing file referenced in manifest.json: ${rel}`);
  }
});

test("sanitizeBridgeUrl strictly permits http://127.0.0.1:<1024..65535> only", () => {
  assert.equal(sanitizeBridgeUrl("http://127.0.0.1:18423"), "http://127.0.0.1:18423");
  assert.equal(sanitizeBridgeUrl("http://127.0.0.1:18423/"), "http://127.0.0.1:18423");
  assert.equal(sanitizeBridgeUrl("http://0.0.0.0:18423"), null);
  assert.equal(sanitizeBridgeUrl("https://evil.com:18423"), null);
  assert.equal(sanitizeBridgeUrl("http://localhost:18423"), null);
  assert.equal(sanitizeBridgeUrl("http://127.0.0.1:80"), null);
  assert.equal(sanitizeBridgeUrl("https://127.0.0.1:18423"), null);
  assert.equal(sanitizeBridgeUrl("http://user:pass@127.0.0.1:18423"), null);
});

test("checkBridgeHealth detects online bridge, disabled bridge, and offline bridge", async () => {
  const onlineFetch = async (url, init) => {
    assert.equal(url, "http://127.0.0.1:18423/v1/health");
    assert.equal(init.method, "GET");
    return jsonResponse({ ok: true, version: "0.1.0", sources: 3 });
  };
  const h1 = await checkBridgeHealth(DEFAULT_SETTINGS, { fetchImpl: onlineFetch });
  assert.deepEqual(h1, {
    online: true,
    reason: "ok",
    url: "http://127.0.0.1:18423",
    version: "0.1.0",
    sources: 3,
  });

  const hDisabled = await checkBridgeHealth(
    { ...DEFAULT_SETTINGS, bridgeEnabled: false },
    { fetchImpl: () => { throw new Error("must not call fetch when disabled"); } }
  );
  assert.equal(hDisabled.online, false);
  assert.equal(hDisabled.reason, "disabled");

  const offlineFetch = async () => {
    throw new TypeError("fetch failed: ECONNREFUSED");
  };
  const hOffline = await checkBridgeHealth(DEFAULT_SETTINGS, { fetchImpl: offlineFetch });
  assert.equal(hOffline.online, false);
  assert.equal(hOffline.reason, "unreachable");
});

test("hybridLookup routes word & multi-word queries through desktop bridge with Bearer token", async () => {
  const calls = [];
  const fetchImpl = async (url, init) => {
    calls.push({ url, headers: init.headers, body: init.body ? JSON.parse(init.body) : null });
    if (url.endsWith("/v1/search")) {
      return jsonResponse({
        hits: [
          {
            source_id: 1,
            source_name: "Synthetic Dict",
            headword: "back out",
            raw: "<entry>back out</entry>",
            structured: { status: "structured", senses: [] },
            redirect: "none",
            redirected_from: null,
            match_kind: "phrase_fallback",
            matched_via: "back out",
          },
        ],
        hidden_hits: 0,
        source_errors: [],
      });
    }
    if (url.endsWith("/v1/translate")) {
      return jsonResponse({
        is_sentence: true,
        tokens: [],
        translation: {
          source: "back out of",
          translation: "退出",
          segments: [],
          status: "translated",
          provider: "argos-local",
          provenance: "translation",
          network: "offline",
          message: null,
        },
      });
    }
    throw new Error(`Unexpected URL: ${url}`);
  };

  const settings = { ...DEFAULT_SETTINGS, bridgeToken: "a".repeat(64) };
  const res = await hybridLookup("back out of", settings, { fetchImpl });

  assert.equal(res.mode, "bridge");
  assert.equal(res.status, "ok");
  assert.equal(res.bridgeOnline, true);
  assert.equal(res.hits.length, 1);
  assert.equal(res.hits[0].match_kind, "phrase_fallback");
  // Multi-word without exact/inflection hit also fetched whole-phrase translation via bridge
  assert.equal(res.translation.translation, "退出");
  assert.equal(calls.length, 2);
  assert.equal(calls[0].headers.Authorization, `Bearer ${"a".repeat(64)}`);
  // Never invokes /v1/ai automatically (D-03)
  assert.ok(calls.every((c) => !c.url.endsWith("/v1/ai")));
});

test("hybridLookup surfaces 401 auth errors instead of silently faking offline", async () => {
  const fetchImpl = async () => jsonResponse({ error: "missing or invalid bearer token" }, 401);
  const res = await hybridLookup("run", { ...DEFAULT_SETTINGS, bridgeToken: "bad" }, { fetchImpl });
  assert.equal(res.mode, "bridge");
  assert.equal(res.status, "auth_error");
  assert.equal(res.bridgeOnline, true);
});

test("hybridLookup falls back cleanly when desktop is closed (online toggle + MyMemory + DeepL + AI default)", async () => {
  // 1. When standaloneOnlineEnabled=false, must NOT hit external network
  const callsDisabled = [];
  const offlineOnlyFetch = async (url) => {
    callsDisabled.push(url);
    if (url.startsWith("http://127.0.0.1:")) {
      throw new TypeError("ECONNREFUSED");
    }
    throw new Error(`Unexpected external network call: ${url}`);
  };
  const rOff = await hybridLookup(
    "hello world",
    { ...DEFAULT_SETTINGS, standaloneOnlineEnabled: false },
    { fetchImpl: offlineOnlyFetch }
  );
  assert.equal(rOff.mode, "standalone");
  assert.equal(rOff.bridgeOnline, false);
  assert.equal(rOff.status, "online_disabled");
  assert.equal(rOff.hits.length, 0);
  assert.equal(rOff.translation.network, "offline");
  assert.equal(callsDisabled.length, 1);

  // 2. Default standaloneOnlineEnabled=true uses MyMemory cleanly
  const myMemoryFetch = async (url) => {
    if (url.startsWith("http://127.0.0.1:")) throw new TypeError("ECONNREFUSED");
    assert.ok(url.startsWith("https://api.mymemory.translated.net/get?"));
    return jsonResponse({ responseData: { translatedText: "你好世界" } });
  };
  const rMm = await hybridLookup("hello world", DEFAULT_SETTINGS, { fetchImpl: myMemoryFetch });
  assert.equal(rMm.mode, "standalone");
  assert.equal(rMm.status, "ok");
  assert.equal(rMm.translation.provider, "mymemory");
  assert.equal(rMm.translation.network, "online");
  assert.equal(rMm.translation.provenance, "translation");
  assert.equal(rMm.translation.translation, "你好世界");

  // 3. DeepL Free (:fx) auto-routes to api-free.deepl.com
  const deeplFetch = async (url, init) => {
    if (url.startsWith("http://127.0.0.1:")) throw new TypeError("ECONNREFUSED");
    assert.equal(url, "https://api-free.deepl.com/v2/translate");
    assert.equal(init.headers.Authorization, "DeepL-Auth-Key test-key:fx");
    return jsonResponse({ translations: [{ text: "她决定退出这笔交易。" }] });
  };
  const rDl = await hybridTranslate(
    "She decided to back out of the deal.",
    {
      ...DEFAULT_SETTINGS,
      standaloneOnlineEnabled: true,
      standaloneProviders: [
        { id: "deepl", type: "deepl", name: "DeepL API", enabled: true, apiKey: "test-key:fx" },
        { id: "mymemory", type: "mymemory", name: "MyMemory (Free)", enabled: true },
      ],
      standaloneDefaultService: "provider:deepl",
    },
    { fetchImpl: deeplFetch }
  );
  assert.equal(rDl.mode, "standalone");
  assert.equal(rDl.translation.status, "translated");
  assert.equal(rDl.translation.provider, "deepl");
  assert.equal(rDl.translation.translation, "她决定退出这笔交易。");

  // 4. Choosing an added Standalone AI model as default service translates via that AI model
  const aiTrFetch = async (url, init) => {
    if (url.startsWith("http://127.0.0.1:18423/")) throw new TypeError("ECONNREFUSED");
    assert.equal(url, "http://127.0.0.1:11434/v1/chat/completions");
    const body = JSON.parse(init.body);
    assert.equal(body.model, "qwen2.5:7b");
    return jsonResponse({ choices: [{ message: { content: "本地模型译文" } }] });
  };
  const rAiTr = await hybridTranslate(
    "Hello from local model.",
    {
      ...DEFAULT_SETTINGS,
      standaloneAiEnabled: true,
      standaloneAiModels: [
        { id: "m1", name: "Local Qwen", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5:7b", apiKey: "" },
      ],
      standaloneDefaultService: "ai:m1",
    },
    { fetchImpl: aiTrFetch }
  );
  assert.equal(rAiTr.translation.status, "translated");
  assert.equal(rAiTr.translation.translation, "本地模型译文");
});

test("hybridAskAi enforces D-03 explicitUserAction and supports bridge + standalone fallback", async () => {
  // 1. Automatic call without explicitUserAction is blocked before any network call
  const blocked = await hybridAskAi(
    { query: "run", tasks: ["term"], explicitUserAction: false },
    DEFAULT_SETTINGS,
    { fetchImpl: () => { throw new Error("must not fetch"); } }
  );
  assert.equal(blocked.status, "blocked_auto_ai");
  assert.equal(blocked.provenance, "ai-supplement");

  // 2. Explicit click routes through desktop bridge when online
  const bridgeAi = await hybridAskAi(
    { query: "run", tasks: ["term"], explicitUserAction: true },
    { ...DEFAULT_SETTINGS, bridgeToken: "b".repeat(64) },
    {
      fetchImpl: async (url, init) => {
        assert.equal(url, "http://127.0.0.1:18423/v1/ai");
        assert.equal(init.headers.Authorization, `Bearer ${"b".repeat(64)}`);
        return jsonResponse({
          status: "ok",
          provenance: "ai-supplement",
          profile_name: "Desktop Gemini",
          model: "gemini-2.5-flash",
          tasks: ["term"],
          output: { sections: [{ task: "term", title: "Term", summary: "跑", items: [], notes: "" }] },
          message: null,
          cached: false,
        });
      },
    }
  );
  assert.equal(bridgeAi.mode, "bridge");
  assert.equal(bridgeAi.status, "ok");
  assert.equal(bridgeAi.profile_name, "Desktop Gemini");

  // 3. Explicit click falls back to standalone OpenAI-compatible when desktop is closed & Standalone AI enabled
  const standaloneAi = await hybridAskAi(
    { query: "back out of", tasks: ["term"], explicitUserAction: true },
    {
      ...DEFAULT_SETTINGS,
      standaloneAiEnabled: true,
      standaloneAiModels: [
        { id: "ollama1", name: "Ollama", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5:7b", apiKey: "" },
      ],
    },
    {
      fetchImpl: async (url) => {
        if (url.startsWith("http://127.0.0.1:18423/")) throw new TypeError("ECONNREFUSED");
        assert.equal(url, "http://127.0.0.1:11434/v1/chat/completions");
        return jsonResponse({
          choices: [
            {
              message: {
                content: "<think>internal</think>\n## Term\nWithdraw from an agreement.\n- 退出协议\n- 食言",
              },
            },
          ],
        });
      },
    }
  );
  assert.equal(standaloneAi.mode, "standalone");
  assert.equal(standaloneAi.status, "ok");
  assert.equal(standaloneAi.provenance, "ai-supplement");
  assert.equal(standaloneAi.output.sections.length, 1);
  assert.equal(standaloneAi.output.sections[0].title, "Term");
  assert.equal(standaloneAi.output.sections[0].summary, "Withdraw from an agreement.");
  assert.deepEqual(standaloneAi.output.sections[0].items, ["退出协议", "食言"]);
});

test("parseAiMarkdownSections strips think blocks and parses headings/bullets", () => {
  const sections = parseAiMarkdownSections(
    "<think>reasoning</think>\n## Synonyms\nCommon alternatives.\n- **withdraw**\n- pull out",
    "synonyms"
  );
  assert.equal(sections.length, 1);
  assert.equal(sections[0].title, "Synonyms");
  assert.equal(sections[0].summary, "Common alternatives.");
  assert.deepEqual(sections[0].items, ["withdraw", "pull out"]);
});

test("openInDesktop and testBridgeConnection verify bridge contract", async () => {
  const settings = { ...DEFAULT_SETTINGS, bridgeToken: "c".repeat(64) };
  const fetchImpl = async (url, init) => {
    if (url.endsWith("/v1/health")) {
      return jsonResponse({ ok: true, version: "0.1.0", sources: 5 });
    }
    if (url.endsWith("/v1/search")) {
      assert.equal(init.headers.Authorization, `Bearer ${"c".repeat(64)}`);
      return jsonResponse({ hits: [], hidden_hits: 0, source_errors: [] });
    }
    if (url.endsWith("/v1/open")) {
      assert.deepEqual(JSON.parse(init.body), { query: "ephemeral" });
      return jsonResponse({ ok: true });
    }
    throw new Error(`Unexpected ${url}`);
  };

  const conn = await testBridgeConnection(settings, { fetchImpl });
  assert.equal(conn.ok, true);
  assert.equal(conn.sources, 5);

  const opened = await openInDesktop("ephemeral", settings, { fetchImpl });
  assert.equal(opened.ok, true);
});

test("background controller isolates secrets from webpage content scripts and routes messages", async () => {
  let stored = {
    ...DEFAULT_SETTINGS,
    bridgeToken: "f".repeat(64),
    standaloneDeeplKey: "secret-deepl-key:fx",
    standaloneAiApiKey: "sk-secret",
  };
  let nowMs = 1000;
  let healthFetches = 0;

  const ctrl = createBackgroundController({
    loadSettings: async () => stored,
    saveSettings: async (next) => { stored = next; },
    extRuntimeId: "ext-id-1",
    now: () => nowMs,
    fetchImpl: async (url) => {
      if (url.endsWith("/v1/health")) {
        healthFetches += 1;
        return jsonResponse({ ok: true, version: "0.1.0", sources: 2 });
      }
      if (url.endsWith("/v1/search")) {
        return jsonResponse({ hits: [], hidden_hits: 0, source_errors: [] });
      }
      throw new TypeError("ECONNREFUSED");
    },
  });

  const webSender = { id: "ext-id-1", url: "https://example.com/article", tab: { id: 42 } };
  const optionsSender = { id: "ext-id-1", url: "chrome-extension://ext-id-1/src/options/options.html" };
  const safariSender = { id: "ext-id-1", url: "safari-web-extension://UUID-1234/src/options/options.html" };

  assert.equal(isPrivilegedExtensionSender(webSender, "ext-id-1"), false);
  assert.equal(isPrivilegedExtensionSender(optionsSender, "ext-id-1"), true);
  assert.equal(isPrivilegedExtensionSender(safariSender, "ext-id-1"), true);

  // Content script CANNOT read tokens/API keys
  const denied = await ctrl.handleMessage({ type: "HY_GET_SETTINGS" }, webSender);
  assert.equal(denied.ok, false);

  // Content script CAN read sanitized public config (no tokens/keys)
  const pub = await ctrl.handleMessage({ type: "HY_GET_PUBLIC_CONFIG" }, webSender);
  assert.equal(pub.ok, true);
  assert.equal("bridgeToken" in pub.config, false);
  assert.equal("standaloneAiApiKey" in pub.config, false);

  // Options page CAN read full settings
  const allowed = await ctrl.handleMessage({ type: "HY_GET_SETTINGS" }, optionsSender);
  assert.equal(allowed.ok, true);
  assert.equal(allowed.settings.bridgeToken, "f".repeat(64));

  // Health cache hits within TTL and refreshes after TTL or force=true
  await ctrl.handleMessage({ type: "HY_HEALTH" }, webSender);
  await ctrl.handleMessage({ type: "HY_HEALTH" }, webSender);
  assert.equal(healthFetches, 1);
  nowMs += 6000;
  await ctrl.handleMessage({ type: "HY_HEALTH" }, webSender);
  assert.equal(healthFetches, 2);

  // Content script lookup runs inside background service worker cleanly
  const lookup = await ctrl.handleMessage({ type: "HY_LOOKUP", query: "run" }, webSender);
  assert.equal(lookup.ok, true);
  assert.equal(lookup.result.mode, "bridge");
});

function loadSharedModule() {
  const src = fs.readFileSync(path.join(EXT_ROOT, "src", "shared.js"), "utf8");
  const sandbox = { globalThis: {} };
  sandbox.globalThis = sandbox;
  vm.runInNewContext(src, sandbox);
  return sandbox.__HY_SHARED__;
}

function makeMockDocument() {
  class MockNode {
    constructor(tag) {
      this.tagName = tag.toUpperCase();
      this.className = "";
      this.textContent = "";
      this.children = [];
      this.listeners = new Map();
      this.attributes = new Map();
      this.classList = {
        _set: () => new Set(this.className.split(/\s+/).filter(Boolean)),
        add: (...cls) => {
          const s = this.classList._set();
          for (const c of cls) s.add(c);
          this.className = [...s].join(" ");
        },
        remove: (...cls) => {
          const s = this.classList._set();
          for (const c of cls) s.delete(c);
          this.className = [...s].join(" ");
        },
        toggle: (c, force) => {
          const s = this.classList._set();
          const has = s.has(c);
          const next = force === undefined ? !has : Boolean(force);
          if (next) s.add(c);
          else s.delete(c);
          this.className = [...s].join(" ");
          return next;
        },
        contains: (c) => this.classList._set().has(c),
      };
    }
    appendChild(child) {
      this.children.push(child);
      return child;
    }
    replaceChildren(...nodes) {
      this.children = [...nodes];
    }
    addEventListener(ev, fn) {
      this.listeners.set(ev, fn);
    }
    setAttribute(k, v) {
      this.attributes.set(k, String(v));
    }
    click() {
      const fn = this.listeners.get("click");
      if (fn) fn({ stopPropagation() {}, preventDefault() {} });
    }
  }
  return {
    createElement(tag) {
      return new MockNode(tag);
    },
  };
}

function collectNodes(root, predicate, out = []) {
  if (predicate(root)) out.push(root);
  for (const child of root.children || []) {
    collectNodes(child, predicate, out);
  }
  return out;
}

test("security audit: zero innerHTML in extension/src and closed Shadow DOM without direct fetch in content.js", () => {
  const walk = (dir) => {
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    let files = [];
    for (const ent of entries) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) files = files.concat(walk(full));
      else if (ent.name.endsWith(".js")) files.push(full);
    }
    return files;
  };
  const jsFiles = walk(path.join(EXT_ROOT, "src"));
  assert.ok(jsFiles.length >= 3);
  for (const file of jsFiles) {
    const src = fs.readFileSync(file, "utf8");
    assert.ok(!/\.innerHTML\b|\.outerHTML\b|insertAdjacentHTML|document\.write\s*\(/.test(src), `Unsafe HTML injection pattern found in ${file}`);
  }
  const contentSrc = fs.readFileSync(path.join(EXT_ROOT, "src", "content.js"), "utf8");
  const contentCodeOnly = contentSrc.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
  assert.ok(contentCodeOnly.includes('attachShadow({ mode: "closed" })'), "content.js must use closed Shadow DOM");
  assert.ok(!/\bfetch\s*\(/.test(contentCodeOnly), "content.js must never call fetch() directly");
});

test("shared helpers: selection normalization, site blocklist matching, and viewport clamping", () => {
  const shared = loadSharedModule();
  assert.equal(shared.normalizeSelectionText("  back   out   of  "), "back out of");
  assert.equal(shared.normalizeSelectionText("   "), "");
  assert.equal(shared.normalizeSelectionText("a".repeat(1501)), "");

  assert.equal(shared.isHostBlocked("github.com", ["github.com"]), true);
  assert.equal(shared.isHostBlocked("gist.github.com", ["github.com"]), true);
  assert.equal(shared.isHostBlocked("sub.example.com", ["*.example.com"]), true);
  assert.equal(shared.isHostBlocked("docs.internal.org", ["https://internal.org/path"]), true);
  assert.equal(shared.isHostBlocked("notgithub.com", ["github.com"]), false);
  assert.equal(shared.isHostBlocked("example.com", []), false);

  // Clamps right edge and flips above anchor when bottom overflows
  const pos = shared.clampPopoverPosition(
    { left: 900, top: 680, bottom: 700 },
    { width: 390, height: 300 },
    { width: 1024, height: 768 },
    10,
    8
  );
  assert.equal(pos.left, 1024 - 390 - 10);
  assert.equal(pos.top, 680 - 300 - 8);
});

test("shared DOM renderers safely display hostile dictionary strings via textContent and preserve all senses", () => {
  const shared = loadSharedModule();
  const doc = makeMockDocument();
  const xss = '<img src=x onerror="alert(1)">';
  const hit = {
    source_id: 1,
    source_name: "Test Dict",
    headword: `run ${xss}`,
    raw: `<entry><script>alert(1)</script>${xss}</entry>`,
    redirect: "none",
    redirected_from: null,
    match_kind: "exact",
    matched_via: null,
    structured: {
      status: "structured",
      provenance: "dictionary-authored",
      phonetics: [{ label: "BrE", ipa: "/rʌn/", sound: null }],
      groups: [
        {
          pos: "verb",
          senses: [
            { definition_en: `sense 1 ${xss}`, definition_zh: "跑1", examples: [{ en: "Run fast.", zh: "快跑。" }] },
            { definition_en: "sense 2", definition_zh: "跑2", examples: [] },
            { definition_en: "sense 3", definition_zh: "跑3", examples: [] },
            { definition_en: "sense 4", definition_zh: "跑4", examples: [] },
          ],
        },
      ],
      total_senses: 4,
      synonyms: ["sprint"],
      etymology: ["Old English rinnan"],
      phrases: ["run out of"],
    },
  };

  const card = shared.renderHitCard(doc, hit, { collapsed: false, senseLimit: 3 });
  const senseItems = collectNodes(card, (n) => n.classList.contains("hy-sense-item"));
  assert.equal(senseItems.length, 4, "Must preserve all 4 senses without silent truncation");
  assert.equal(senseItems[3].classList.contains("hy-hidden"), true);

  // Clicking "Show all 4 senses" reveals the 4th sense
  const moreBtns = collectNodes(card, (n) => n.classList.contains("hy-more-btn"));
  assert.equal(moreBtns.length, 1);
  moreBtns[0].click();
  assert.equal(senseItems[3].classList.contains("hy-hidden"), false);

  // Clicking "Raw" toggles complete raw text inside <pre> via textContent
  const rawBtns = collectNodes(card, (n) => n.tagName === "BUTTON" && n.textContent === "Raw");
  assert.equal(rawBtns.length, 1);
  rawBtns[0].click();
  const pres = collectNodes(card, (n) => n.tagName === "PRE");
  assert.equal(pres.length, 1);
  assert.equal(pres[0].textContent, hit.raw);
});

test("EXT-04 UI pages (popup, sidepanel, options): all DOM ID bindings match their HTML and scripts pass syntax checks", () => {
  const pages = [
    { html: "src/popup/popup.html", js: "src/popup/popup.js" },
    { html: "src/sidepanel/sidepanel.html", js: "src/sidepanel/sidepanel.js" },
    { html: "src/options/options.html", js: "src/options/options.js" },
  ];
  for (const p of pages) {
    const html = fs.readFileSync(path.join(EXT_ROOT, p.html), "utf8");
    const js = fs.readFileSync(path.join(EXT_ROOT, p.js), "utf8");
    const htmlIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]));
    const jsIds = [...js.matchAll(/getElementById\(["']([^"']+)["']\)/g)].map((m) => m[1]);
    assert.ok(jsIds.length >= 5, `Expected DOM bindings in ${p.js}`);
    const missing = [...new Set(jsIds)].filter((id) => !htmlIds.has(id));
    assert.deepEqual(missing, [], `Missing DOM IDs in ${p.html} referenced by ${p.js}`);
    // Verify linked stylesheets and local scripts exist
    for (const m of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
      const target = m[1];
      if (/^https?:\/\//.test(target)) continue;
      const resolved = path.resolve(path.dirname(path.join(EXT_ROOT, p.html)), target);
      assert.ok(fs.existsSync(resolved), `Broken asset link ${target} in ${p.html}`);
    }
  }
});

test("background controller routes HY_OPEN_OPTIONS and HY_OPEN_SIDEPANEL", async () => {
  let optionsOpened = false;
  let sidePanelQuery = null;
  const ctrl = createBackgroundController({
    loadSettings: async () => DEFAULT_SETTINGS,
    saveSettings: async () => {},
    onOpenOptions: async () => { optionsOpened = true; },
    onOpenSidePanel: async (q) => { sidePanelQuery = q; },
  });

  const r1 = await ctrl.handleMessage({ type: "HY_OPEN_OPTIONS" });
  assert.equal(r1.ok, true);
  assert.equal(optionsOpened, true);

  const r2 = await ctrl.handleMessage({ type: "HY_OPEN_SIDEPANEL", query: "back out of" });
  assert.equal(r2.ok, true);
  assert.equal(sidePanelQuery, "back out of");
});

test("EXT-05 build.mjs produces valid Chromium unpacked dir, ZIP archive, and Safari-compatible MV3 bundle", () => {
  const tmpDist = fs.mkdtempSync(path.join(os.tmpdir(), "hy-ext-build-"));
  try {
    const res = buildAll({ distDir: tmpDist });
    assert.ok(fs.existsSync(path.join(res.chromiumDir, "manifest.json")));
    assert.ok(fs.existsSync(path.join(res.safariDir, "manifest.json")));
    assert.ok(fs.existsSync(res.zipPath));
    assert.equal(res.zipInfo.fileCount, 17);

    // Verify ZIP magic bytes (local header PK\x03\x04 and EOCD PK\x05\x06)
    const zipBuf = fs.readFileSync(res.zipPath);
    assert.equal(zipBuf.readUInt32LE(0), 0x04034b50);
    assert.equal(zipBuf.readUInt32LE(zipBuf.length - 22), 0x06054b50);
    assert.equal(zipBuf.readUInt16LE(zipBuf.length - 12), 17);

    // Chromium manifest keeps sidePanel; Safari manifest strips it
    const chromeMf = JSON.parse(fs.readFileSync(path.join(res.chromiumDir, "manifest.json"), "utf8"));
    const safariMf = JSON.parse(fs.readFileSync(path.join(res.safariDir, "manifest.json"), "utf8"));
    assert.ok(chromeMf.permissions.includes("sidePanel"));
    assert.equal(chromeMf.side_panel.default_path, "src/sidepanel/sidepanel.html");
    assert.ok(!safariMf.permissions.includes("sidePanel"));
    assert.equal("side_panel" in safariMf, false);
    assert.deepEqual(safariMf, buildSafariManifest(chromeMf));
  } finally {
    fs.rmSync(tmpDist, { recursive: true, force: true });
  }
});

test("EXT-06 Safari Web Extension browser.* Promise API compatibility (messaging, storage, sidepanel fallback)", async () => {
  // 1. Verify shared.js sendMessage works with Safari Promise-based browser.runtime.sendMessage (chrome absent)
  const sharedSrc = fs.readFileSync(path.join(EXT_ROOT, "src", "shared.js"), "utf8");
  const sentPayloads = [];
  const safariSandbox = {
    browser: {
      runtime: {
        sendMessage: async (payload) => {
          sentPayloads.push(payload);
          return { ok: true, echoed: payload.type };
        },
      },
    },
  };
  safariSandbox.globalThis = safariSandbox;
  vm.runInNewContext(sharedSrc, safariSandbox);
  const sharedResp = await safariSandbox.__HY_SHARED__.sendMessage({ type: "HY_HEALTH" });
  assert.deepEqual(sharedResp, { ok: true, echoed: "HY_HEALTH" });
  assert.equal(sentPayloads.length, 1);

  // 2. Verify background.js Promise listener + storage.local + windows.create fallback when sidePanel is absent
  const store = {};
  let messageListener = null;
  let installedListener = null;
  let createdWindow = null;
  let menuCreated = null;
  const prevBrowser = globalThis.browser;
  const prevChrome = globalThis.chrome;
  try {
    delete globalThis.chrome;
    globalThis.browser = {
      runtime: {
        id: "safari-uuid-ext",
        getURL: (p) => `safari-web-extension://safari-uuid-ext/${p}`,
        openOptionsPage: async () => {},
        onMessage: { addListener: (fn) => { messageListener = fn; } },
        onInstalled: { addListener: (fn) => { installedListener = fn; } },
        onStartup: { addListener: () => {} },
      },
      storage: {
        local: {
          get: async (key) => ({ [key]: store[key] }),
          set: async (obj) => { Object.assign(store, obj); },
        },
      },
      contextMenus: {
        removeAll: () => Promise.resolve(),
        create: (cfg) => { menuCreated = cfg; },
        onClicked: { addListener: () => {} },
      },
      windows: {
        create: async (cfg) => { createdWindow = cfg; },
      },
      action: {
        setBadgeText: async () => {},
        setBadgeBackgroundColor: async () => {},
      },
      // sidePanel intentionally undefined (Safari does not implement chrome.sidePanel)
    };

    // Re-import background.js with cache-busting query so attachBrowserRuntime() binds to mock Safari `browser`
    await import(`../src/background.js?safari_test=${Date.now()}`);
    assert.equal(typeof messageListener, "function");
    assert.equal(typeof installedListener, "function");

    // Listener must return a Promise directly in Safari `browser.*` mode
    const safariSender = {
      id: "safari-uuid-ext",
      url: "safari-web-extension://safari-uuid-ext/src/popup/popup.html",
    };
    const maybePromise = messageListener(
      { type: "HY_OPEN_SIDEPANEL", query: "serendipity" },
      safariSender,
      () => { throw new Error("Safari Promise mode should resolve returned Promise, not callback"); }
    );
    assert.ok(maybePromise && typeof maybePromise.then === "function");
    const panelRes = await maybePromise;
    assert.equal(panelRes.ok, true);
    assert.equal(store.hy_sidepanel_pending_query, "serendipity");
    assert.equal(createdWindow?.url, "safari-web-extension://safari-uuid-ext/src/sidepanel/sidepanel.html");

    // Context menu setup handles Promise-returning removeAll() without callback
    installedListener();
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(menuCreated?.id, "hy-lookup-selection");
  } finally {
    if (prevBrowser === undefined) delete globalThis.browser;
    else globalThis.browser = prevBrowser;
    if (prevChrome === undefined) delete globalThis.chrome;
    else globalThis.chrome = prevChrome;
  }

  // 3. Verify Safari converter CLI arguments builder
  const args = buildConverterArgs({
    safariWebExtDir: "/tmp/safari-webext",
    outDir: "/tmp/safari-xcode",
    macosOnly: false,
  });
  assert.ok(args.includes("safari-web-extension-converter"));
  assert.ok(args.includes("--bundle-identifier"));
  assert.ok(args.includes("dev.hy.dictionary.safari"));
  assert.equal(args[args.length - 1], "/tmp/safari-webext");
});

test("EXT-08 hybridTranslateBatch, background routing, and paragraph filter (EN <-> ZH)", async () => {
  const shared = loadSharedModule();
  // Paragraph filtering: prose accepted, code/URLs/numbers/same-target skipped
  assert.equal(shared.isTranslatableParagraph("She decided to back out of the deal.", "auto"), true);
  assert.equal(shared.isTranslatableParagraph("她决定退出这笔交易。", "auto"), true);
  assert.equal(shared.isTranslatableParagraph("https://github.com/LHYubiquitous/Hy-dictionary", "auto"), false);
  assert.equal(shared.isTranslatableParagraph("/usr/local/bin/node", "auto"), false);
  assert.equal(shared.isTranslatableParagraph("2026", "auto"), false);
  assert.equal(shared.isTranslatableParagraph("{ a: 1, b: [2, 3] }", "auto"), false);
  assert.equal(shared.isTranslatableParagraph("这是纯中文段落。", "zh"), false);
  assert.equal(shared.isTranslatableParagraph("Pure English paragraph.", "en"), false);

  // Batch translation via bridge (both EN->ZH and ZH->EN)
  const seen = [];
  const bridgeBatch = await hybridTranslateBatch(
    [
      { id: "p1", text: "Hello world from browser." },
      { id: "p2", text: "这是一段中文测试文本。" },
    ],
    { ...DEFAULT_SETTINGS, bridgeToken: "d".repeat(64) },
    {
      fetchImpl: async (url, init) => {
        const body = JSON.parse(init.body);
        seen.push(body.query);
        const tr = /[\u4e00-\u9fff]/.test(body.query)
          ? "This is a Chinese test paragraph."
          : "来自浏览器的你好世界。";
        return jsonResponse({
          is_sentence: true,
          tokens: [],
          translation: {
            source: body.query,
            translation: tr,
            segments: [],
            status: "translated",
            provider: "argos-local",
            provenance: "translation",
            network: "offline",
            message: null,
          },
        });
      },
      concurrency: 2,
    }
  );
  assert.equal(bridgeBatch.fatalError, null);
  assert.equal(bridgeBatch.results.length, 2);
  assert.equal(bridgeBatch.results[0].translation, "来自浏览器的你好世界。");
  assert.equal(bridgeBatch.results[1].translation, "This is a Chinese test paragraph.");
  assert.equal(seen.length, 2);

  // Fatal D-003 online_disabled aborts batch immediately without spamming network
  let calls = 0;
  const aborted = await hybridTranslateBatch(
    [
      { id: "p1", text: "Paragraph one." },
      { id: "p2", text: "Paragraph two." },
      { id: "p3", text: "Paragraph three." },
    ],
    { ...DEFAULT_SETTINGS, bridgeEnabled: false, standaloneOnlineEnabled: false },
    {
      fetchImpl: async () => {
        calls += 1;
        throw new Error("must not call network when disabled");
      },
      concurrency: 1,
    }
  );
  assert.equal(calls, 0);
  assert.equal(aborted.fatalError?.status, "online_disabled");
  assert.equal(aborted.results.length, 1);

  // Background controller exposes immersive public config & routes HY_TRANSLATE_BATCH
  const ctrl = createBackgroundController({
    loadSettings: async () => ({ ...DEFAULT_SETTINGS, bridgeToken: "e".repeat(64) }),
    saveSettings: async () => {},
    fetchImpl: async () =>
      jsonResponse({
        is_sentence: true,
        tokens: [],
        translation: {
          source: "Hello",
          translation: "你好",
          segments: [],
          status: "translated",
          provider: "argos-local",
          provenance: "translation",
          network: "offline",
          message: null,
        },
      }),
  });
  const pub = await ctrl.handleMessage({ type: "HY_GET_PUBLIC_CONFIG" }, { url: "https://example.com" });
  assert.equal(pub.config.immersiveFabEnabled, true);
  assert.equal(pub.config.immersiveDisplayMode, "bilingual");
  assert.equal(pub.config.immersiveTargetLang, "auto");
  assert.equal("bridgeToken" in pub.config, false);

  const bResp = await ctrl.handleMessage(
    { type: "HY_TRANSLATE_BATCH", items: [{ id: "1", text: "Hello world." }] },
    { url: "https://example.com" }
  );
  assert.equal(bResp.ok, true);
  assert.equal(bResp.results[0].translation, "你好");
});

test("OS-aware shortcuts, multi-select triggers, provider priority order, and HY_UPDATE_UI_PREFS", async () => {
  const shared = loadSharedModule();
  const sc = { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" };
  assert.equal(shared.formatShortcut(sc, true), "⌥T");
  assert.equal(shared.formatShortcut(sc, false), "Alt+T");
  assert.equal(shared.matchesShortcut({ altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" }, sc), true);
  assert.equal(shared.matchesShortcut({ altKey: false, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" }, sc), false);
  assert.equal(shared.shortcutFromKeyEvent({ altKey: false, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyA" }), null);
  assert.deepEqual(
    { ...shared.shortcutFromKeyEvent({ altKey: true, ctrlKey: false, shiftKey: true, metaKey: false, code: "KeyS" }) },
    { altKey: true, ctrlKey: false, shiftKey: true, metaKey: false, code: "KeyS" }
  );

  // Legacy migration preserves DeepL key & single triggerMode cleanly
  const migrated = normalizeSettings({
    standaloneProvider: "deepl",
    standaloneDeeplKey: "legacy:fx",
    triggerMode: "instant",
  });
  assert.equal(migrated.standaloneDefaultService, "provider:deepl");
  assert.equal(migrated.triggers.instant, true);
  assert.equal(migrated.triggers.shortcut, true);
  const order = resolveStandaloneServiceOrder(migrated);
  assert.equal(order[0].item.id, "deepl");
  assert.equal(order[1].item.id, "mymemory");

  // HY_UPDATE_UI_PREFS updates fabState without exposing secrets
  let stored = { ...DEFAULT_SETTINGS, bridgeToken: "a".repeat(64) };
  const ctrl = createBackgroundController({
    loadSettings: async () => stored,
    saveSettings: async (next) => { stored = next; },
  });
  const updated = await ctrl.handleMessage(
    { type: "HY_UPDATE_UI_PREFS", patch: { immersiveFabState: "minimized", immersiveDisplayMode: "translated" } },
    { url: "https://example.com" }
  );
  assert.equal(updated.ok, true);
  assert.equal(updated.config.immersiveFabState, "minimized");
  assert.equal(updated.config.immersiveDisplayMode, "translated");
  assert.equal(updated.config.popoverMaxHits, 1);
  assert.equal(normalizeSettings({ popoverMaxHits: 0 }).popoverMaxHits, 0);
  assert.equal(normalizeSettings({ popoverMaxHits: 3 }).popoverMaxHits, 3);
  assert.equal("bridgeToken" in updated.config, false);

  // fetchStandaloneAiModels: Gemini models/ stripping, Ollama /api/tags fallback, and privilege guard
  const gemRes = await fetchStandaloneAiModels(
    { baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai/", apiKey: "gk-1" },
    {
      fetchImpl: async (url, init) => {
        assert.equal(url, "https://generativelanguage.googleapis.com/v1beta/openai/models");
        assert.equal(init.headers.Authorization, "Bearer gk-1");
        return jsonResponse({ data: [{ id: "models/gemini-2.5-flash" }, { id: "models/gemini-2.5-pro" }] });
      },
    }
  );
  assert.equal(gemRes.ok, true);
  assert.deepEqual(gemRes.models, ["gemini-2.5-flash", "gemini-2.5-pro"]);

  const ollamaRes = await fetchStandaloneAiModels(
    { baseUrl: "http://127.0.0.1:11434/v1", apiKey: "" },
    {
      fetchImpl: async (url) => {
        if (url.endsWith("/models")) return jsonResponse({}, 404);
        assert.equal(url, "http://127.0.0.1:11434/api/tags");
        return jsonResponse({ models: [{ name: "qwen2.5:7b" }, { name: "llama3.2:latest" }] });
      },
    }
  );
  assert.equal(ollamaRes.ok, true);
  assert.deepEqual(ollamaRes.models, ["llama3.2:latest", "qwen2.5:7b"]);

  const denied = await ctrl.handleMessage(
    { type: "HY_FETCH_AI_MODELS", baseUrl: "http://127.0.0.1:11434/v1" },
    { tab: { id: 1 }, url: "https://example.com" }
  );
  assert.equal(denied.ok, false);
});

test("Side Panel hybridTranslatePhoto: D-03 guard, desktop /v1/vision, and Standalone VLM fallback", async () => {
  const sampleImg = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=";

  // 1. D-03: blocked without explicitUserAction
  const blocked = await hybridTranslatePhoto(
    { imageDataUrl: sampleImg, explicitUserAction: false },
    DEFAULT_SETTINGS,
    { fetchImpl: () => { throw new Error("must not fetch without explicit user action"); } }
  );
  assert.equal(blocked.status, "blocked");

  // 2. Desktop bridge online -> POST /v1/vision with Bearer token
  const bridgeRes = await hybridTranslatePhoto(
    { imageDataUrl: sampleImg, targetLang: "zh", engine: "apple-vision", explicitUserAction: true },
    { ...DEFAULT_SETTINGS, bridgeEnabled: true, bridgeToken: "b".repeat(64) },
    {
      fetchImpl: async (url, init) => {
        assert.equal(url, "http://127.0.0.1:18423/v1/vision");
        assert.equal(init.headers.Authorization, `Bearer ${"b".repeat(64)}`);
        const body = JSON.parse(init.body);
        assert.equal(body.image_data_url, sampleImg);
        assert.equal(body.target_lang, "zh");
        assert.equal(body.engine, "apple-vision");
        return jsonResponse({
          status: "ok",
          provenance: "ocr-apple-vision",
          profile_name: "Apple Vision (Offline)",
          model: "argos",
          detected_lang: "en",
          segments: [{ prefix: "", source: "Hello world", translation: "你好世界", line_break: true, kind: "paragraph", bbox: null }],
          source_text: "Hello world",
          translation_text: "你好世界",
          message: null,
          cached: false,
        });
      },
    }
  );
  assert.equal(bridgeRes.status, "ok");
  assert.equal(bridgeRes.mode, "bridge");
  assert.equal(bridgeRes.segments[0].translation, "你好世界");

  // 3. Desktop offline -> falls back to Standalone Multimodal AI
  const vlmSettings = {
    ...DEFAULT_SETTINGS,
    bridgeEnabled: true,
    standaloneAiEnabled: true,
    standaloneAiModels: [
      { id: "m1", name: "Gemini Vision", baseUrl: "https://api.example.com/v1", model: "gemini-2.5-flash", apiKey: "sk-vlm" },
    ],
  };
  const vlmRes = await hybridTranslatePhoto(
    { imageDataUrl: sampleImg, targetLang: "zh", explicitUserAction: true },
    vlmSettings,
    {
      fetchImpl: async (url, init) => {
        if (url.startsWith("http://127.0.0.1:")) throw new TypeError("ECONNREFUSED");
        assert.equal(url, "https://api.example.com/v1/chat/completions");
        const body = JSON.parse(init.body);
        assert.equal(body.messages[1].content[1].image_url.url, sampleImg);
        return jsonResponse({
          choices: [{
            message: {
              content: '```json\n{"detected_lang":"en","segments":[{"source":"Exit","translation":"出口","kind":"heading"}]}\n```',
            },
          }],
        });
      },
    }
  );
  assert.equal(vlmRes.status, "ok");
  assert.equal(vlmRes.mode, "standalone");
  assert.equal(vlmRes.segments[0].translation, "出口");
});

test("EX-01..03: all_frames manifest, multi-frame broadcast, live bilingual styles, and RU <-> ZH translation", async () => {
  const mf = JSON.parse(fs.readFileSync(path.join(EXT_ROOT, "manifest.json"), "utf8"));
  assert.equal(mf.content_scripts[0].all_frames, true);
  assert.equal(mf.content_scripts[0].match_about_blank, true);
  const safariMf = buildSafariManifest(mf);
  assert.equal(safariMf.content_scripts[0].all_frames, true);

  // 1. Multi-frame broadcast & immersiveStyle / RU target prefs via background controller
  let stored = { ...DEFAULT_SETTINGS };
  const broadcasts = [];
  const ctrl = createBackgroundController({
    loadSettings: async () => stored,
    saveSettings: async (next) => { stored = next; },
    onBroadcastTab: async (tabId, payload, opts) => {
      broadcasts.push({ tabId, payload, opts });
    },
  });

  const syncResp = await ctrl.handleMessage(
    { type: "HY_SYNC_TAB_TRANSLATION", active: true },
    { tab: { id: 42 }, url: "https://edstem.org/au/dashboard" }
  );
  assert.equal(syncResp.ok, true);
  assert.equal(broadcasts.length, 1);
  assert.equal(broadcasts[0].tabId, 42);
  assert.deepEqual(broadcasts[0].payload, { type: "HY_SET_PAGE_TRANSLATE", active: true });

  const toggleFromIframe = await ctrl.handleMessage(
    { type: "HY_TOGGLE_TAB_TRANSLATION" },
    { tab: { id: 42 }, url: "https://edstem.org/au/embed" }
  );
  assert.equal(toggleFromIframe.ok, true);
  assert.equal(broadcasts[1].opts?.topFrameOnly, true);

  const styleResp = await ctrl.handleMessage(
    {
      type: "HY_UPDATE_UI_PREFS",
      patch: {
        immersiveTargetLang: "ru",
        immersiveStyle: { preset: "blur-hover", fontFamily: "serif", fontSize: 110, color: "blue", opacity: 88 },
      },
    },
    { url: "https://edstem.org/au/dashboard" }
  );
  assert.equal(styleResp.ok, true);
  assert.equal(styleResp.config.immersiveTargetLang, "ru");
  assert.deepEqual(styleResp.config.immersiveStyle, {
    preset: "blur-hover",
    fontFamily: "serif",
    fontSize: 110,
    color: "steel",
    customColor: DEFAULT_IMMERSIVE_STYLE.customColor,
    opacity: 88,
  });

  // 2. Shared applyImmersiveBlockStyle tokens across presets
  const shared = loadSharedModule();
  const fakeAttrs = new Map();
  const fakeNode = {
    style: {},
    setAttribute(k, v) { fakeAttrs.set(k, String(v)); },
    getAttribute(k) { return fakeAttrs.get(k) ?? null; },
    removeAttribute(k) { fakeAttrs.delete(k); },
  };
  shared.applyImmersiveBlockStyle(
    fakeNode,
    { preset: "blur-hover", fontFamily: "serif", fontSize: 115, color: "custom", customColor: "#123456", opacity: 85 },
    { displayMode: "bilingual", theme: "light" }
  );
  assert.equal(fakeNode.style.fontSize, "1.15em");
  assert.equal(fakeNode.style.color, "#123456");
  assert.equal(fakeNode.style.filter, "blur(4.5px)");
  assert.equal(fakeAttrs.get("data-hy-blur-hover"), "1");
  assert.ok(fakeNode.style.fontFamily.includes("Georgia"));

  shared.applyImmersiveBlockStyle(
    fakeNode,
    { preset: "card", fontFamily: "mono", fontSize: 90, color: "sage", opacity: 95 },
    { displayMode: "bilingual", theme: "dark" }
  );
  assert.equal(fakeNode.style.filter, "none");
  assert.equal(fakeNode.style.borderRadius, "6px");
  assert.equal(fakeNode.style.color, "#9db8a8");
  assert.equal(fakeAttrs.has("data-hy-blur-hover"), false);

  shared.applyImmersiveBlockStyle(
    fakeNode,
    normalizeImmersiveStyle({ preset: "plain", fontSize: 200, customColor: "not-a-hex" }),
    { displayMode: "bilingual", theme: "light" }
  );
  assert.equal(fakeNode.style.fontSize, "1.30em");
  assert.equal(fakeNode.style.borderLeft, "none");

  // 3. Russian <-> Chinese script detection, paragraph filter & standalone providers
  assert.equal(detectScriptLang("Привет, как дела сегодня?"), "ru");
  assert.equal(detectScriptLang("你好，今天天气很好。"), "zh");
  assert.equal(detectScriptLang("Regular expressions over binary strings."), "en");

  assert.deepEqual(resolveTranslationDirection("Привет, мир!", "auto"), { source: "ru", target: "zh" });
  assert.deepEqual(resolveTranslationDirection("今天天气很好", "ru"), { source: "zh", target: "ru" });
  assert.deepEqual(resolveTranslationDirection("Привет, мир!", "en"), { source: "ru", target: "en" });

  assert.equal(shared.isTranslatableParagraph("Регулярное выражение для языка L.", "auto"), true);
  assert.equal(shared.isTranslatableParagraph("Регулярное выражение для языка L.", "zh"), true);
  assert.equal(shared.isTranslatableParagraph("Регулярное выражение для языка L.", "ru"), false);
  assert.equal(shared.isTranslatableParagraph("今天天气很好，适合散步。", "ru"), true);

  // MyMemory RU -> ZH and ZH -> RU
  const mmUrls = [];
  const mmRuZh = await translateStandalone("Привет, мир!", DEFAULT_SETTINGS, {
    targetLang: "auto",
    fetchImpl: async (url) => {
      mmUrls.push(url);
      return jsonResponse({ responseData: { translatedText: "你好，世界！" } });
    },
  });
  assert.equal(mmRuZh.status, "translated");
  assert.equal(mmRuZh.translation, "你好，世界！");
  assert.ok(mmUrls[0].includes("langpair=ru%7Czh-CN"));

  const mmZhRu = await translateStandalone("你好，世界！", DEFAULT_SETTINGS, {
    targetLang: "ru",
    fetchImpl: async (url) => {
      mmUrls.push(url);
      return jsonResponse({ responseData: { translatedText: "Привет, мир!" } });
    },
  });
  assert.equal(mmZhRu.status, "translated");
  assert.ok(mmUrls[1].includes("langpair=zh-CN%7Cru"));

  // DeepL ZH -> RU
  const dlRes = await translateStandalone(
    "你好，世界！",
    {
      ...DEFAULT_SETTINGS,
      standaloneDefaultService: "provider:deepl",
      standaloneProviders: [
        { id: "deepl", type: "deepl", name: "DeepL", enabled: true, apiKey: "k:fx" },
      ],
    },
    {
      targetLang: "ru",
      fetchImpl: async (_url, init) => {
        assert.ok(String(init.body).includes("target_lang=RU"));
        return jsonResponse({ translations: [{ text: "Привет, мир!" }] });
      },
    }
  );
  assert.equal(dlRes.status, "translated");
  assert.equal(dlRes.translation, "Привет, мир!");

  // 4. German <-> Chinese / English detection, guardrails, paragraph filter & standalone providers
  assert.equal(detectScriptLang("Größe, Übung und Straße in München."), "de");
  assert.equal(detectScriptLang("Ich habe das Buch nicht gelesen."), "de");
  assert.equal(detectScriptLang("Geschwindigkeitsbegrenzung"), "de");
  assert.equal(detectScriptLang("naïve"), "en");
  assert.equal(detectScriptLang("über"), "en");
  assert.equal(detectScriptLang("We visited München and Berlin last summer."), "en");

  assert.deepEqual(resolveTranslationDirection("Ich habe das Buch nicht gelesen.", "auto"), {
    source: "de",
    target: "zh",
  });
  assert.deepEqual(resolveTranslationDirection("今天天气很好", "de"), {
    source: "zh",
    target: "de",
  });
  assert.deepEqual(resolveTranslationDirection("Ich habe das Buch nicht gelesen.", "en"), {
    source: "de",
    target: "en",
  });
  assert.deepEqual(resolveTranslationDirection("Hello world!", "de"), {
    source: "en",
    target: "de",
  });

  assert.equal(shared.isTranslatableParagraph("Ich habe das Buch nicht gelesen.", "auto"), true);
  assert.equal(shared.isTranslatableParagraph("Ich habe das Buch nicht gelesen.", "zh"), true);
  assert.equal(shared.isTranslatableParagraph("Ich habe das Buch nicht gelesen.", "en"), true);
  assert.equal(shared.isTranslatableParagraph("Ich habe das Buch nicht gelesen.", "de"), false);
  assert.equal(shared.isTranslatableParagraph("今天天气很好，适合散步。", "de"), true);
  assert.equal(shared.isTranslatableParagraph("Pure English paragraph.", "de"), true);

  const mmDeUrls = [];
  const mmDeZh = await translateStandalone("Ich habe das Buch nicht gelesen.", DEFAULT_SETTINGS, {
    targetLang: "auto",
    fetchImpl: async (url) => {
      mmDeUrls.push(url);
      return jsonResponse({ responseData: { translatedText: "我没有读过这本书。" } });
    },
  });
  assert.equal(mmDeZh.status, "translated");
  assert.equal(mmDeZh.translation, "我没有读过这本书。");
  assert.ok(mmDeUrls[0].includes("langpair=de%7Czh-CN"));

  const mmZhDe = await translateStandalone("你好，世界！", DEFAULT_SETTINGS, {
    targetLang: "de",
    fetchImpl: async (url) => {
      mmDeUrls.push(url);
      return jsonResponse({ responseData: { translatedText: "Hallo, Welt!" } });
    },
  });
  assert.equal(mmZhDe.status, "translated");
  assert.ok(mmDeUrls[1].includes("langpair=zh-CN%7Cde"));

  const dlDeRes = await translateStandalone(
    "你好，世界！",
    {
      ...DEFAULT_SETTINGS,
      standaloneDefaultService: "provider:deepl",
      standaloneProviders: [
        { id: "deepl", type: "deepl", name: "DeepL", enabled: true, apiKey: "k:fx" },
      ],
    },
    {
      targetLang: "de",
      fetchImpl: async (_url, init) => {
        assert.ok(String(init.body).includes("target_lang=DE"));
        return jsonResponse({ translations: [{ text: "Hallo, Welt!" }] });
      },
    }
  );
  assert.equal(dlDeRes.status, "translated");
  assert.equal(dlDeRes.translation, "Hallo, Welt!");
});
