import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

import { buildAll, buildSafariManifest, bundleSafariBackground } from "./build.mjs";
import {
  buildCodesignArgs,
  buildConverterArgs,
  buildMacosEntitlementsPlist,
  buildXcodeBuildArgs,
  customizeSafariXcodeProject,
  parseArgs,
} from "./build_safari.mjs";

import {
  DEFAULT_IMMERSIVE_STYLE,
  DEFAULT_SETTINGS,
  TARGET_LANGUAGES,
  checkBridgeHealth,
  detectScriptLang,
  fetchStandaloneAiModels,
  isIOSDevice,
  isMobileDevice,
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

test("Safari classic bundled background.js executes under Safari browser.* API with iOS/macOS fallbacks", async () => {
  const tmpDist = fs.mkdtempSync(path.join(os.tmpdir(), "hy-safari-bg-"));
  try {
    const res = buildAll({ distDir: tmpDist });
    const safariMf = JSON.parse(fs.readFileSync(path.join(res.safariDir, "manifest.json"), "utf8"));

    // 1. Manifest compatibility checks
    assert.equal(safariMf.background?.service_worker, "src/background.js");
    assert.equal("type" in (safariMf.background || {}), false);
    assert.equal("side_panel" in safariMf, false);
    assert.equal(safariMf.permissions.includes("sidePanel"), false);
    assert.equal("optional_host_permissions" in safariMf, false);
    assert.ok(safariMf.host_permissions.includes("http://127.0.0.1/*"));
    assert.ok(safariMf.host_permissions.includes("http://localhost/*"));
    assert.ok(safariMf.host_permissions.includes("https://*/*"));

    // 2. Classic bundle artifact & zero ES import/export syntax checks
    assert.equal(fs.existsSync(path.join(res.safariDir, "src", "api.js")), false);
    const bgPath = path.join(res.safariDir, "src", "background.js");
    const bgCode = fs.readFileSync(bgPath, "utf8");
    assert.equal(/^\s*(?:import|export)\s+/m.test(bgCode), false);
    new vm.Script(bgCode, { filename: "safari-webext/src/background.js" });

    // Confirm bundleSafariBackground validates and strips module syntax directly
    const directBundle = bundleSafariBackground(
      fs.readFileSync(path.join(EXT_ROOT, "src", "api.js"), "utf8"),
      fs.readFileSync(path.join(EXT_ROOT, "src", "background.js"), "utf8")
    );
    assert.ok(directBundle.includes("createBackgroundController"));

    // 3. Live VM execution of bundled safari-webext/src/background.js with Safari `browser` (no `chrome`)
    const store = {};
    const createdTabs = [];
    const sentTabMessages = [];
    let messageListener = null;

    const mockBrowser = {
      runtime: {
        id: "safari-bundle-id",
        getURL: (p) => `safari-web-extension://safari-bundle-id/${p}`,
        openOptionsPage: async () => {
          throw new Error("openOptionsPage unsupported in iOS Safari");
        },
        onMessage: { addListener: (fn) => { messageListener = fn; } },
        onInstalled: { addListener: () => {} },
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
        create: () => {},
        onClicked: { addListener: () => {} },
      },
      windows: {
        create: async () => {
          throw new Error("windows.create unsupported on iOS Safari");
        },
      },
      tabs: {
        create: async (cfg) => {
          createdTabs.push(cfg);
          return { id: createdTabs.length, url: cfg.url };
        },
        sendMessage: async (tabId, payload, opts) => {
          sentTabMessages.push({ tabId, payload, opts });
          if (opts && "frameId" in opts) {
            throw new Error("frameId option not supported");
          }
          return { ok: true };
        },
      },
      action: {
        setBadgeText: async () => {},
        setBadgeBackgroundColor: async () => {},
      },
    };

    const fetchMock = async (url) => {
      if (url.startsWith("http://127.0.0.1:")) {
        throw new TypeError("ECONNREFUSED");
      }
      if (url.startsWith("https://api.mymemory.translated.net/get?")) {
        return jsonResponse({ responseData: { translatedText: "测试译文" } });
      }
      throw new Error(`Unexpected URL in Safari VM test: ${url}`);
    };

    const sandbox = {
      browser: mockBrowser,
      fetch: fetchMock,
      URL,
      URLSearchParams,
      Response,
      AbortController,
      setTimeout,
      clearTimeout,
      Date,
      console,
    };
    sandbox.globalThis = sandbox;
    vm.runInNewContext(bgCode, sandbox, { filename: "safari-webext/src/background.js" });
    assert.equal(typeof messageListener, "function");

    const webSender = { id: "safari-bundle-id", url: "https://example.org/article", tab: { id: 9 } };
    const extSender = {
      id: "safari-bundle-id",
      url: "safari-web-extension://safari-bundle-id/src/popup/popup.html",
    };

    const healthResp = await messageListener({ type: "HY_HEALTH", force: true }, extSender);
    assert.equal(healthResp.ok, true);
    assert.equal(healthResp.health.online, false);

    const lookupResp = await messageListener({ type: "HY_LOOKUP", query: "hello world" }, webSender);
    assert.equal(lookupResp.ok, true);
    assert.equal(lookupResp.result.mode, "standalone");
    assert.equal(lookupResp.result.translation.translation, "测试译文");

    // HY_OPEN_OPTIONS falls back to browser.tabs.create when openOptionsPage() rejects
    const optResp = await messageListener({ type: "HY_OPEN_OPTIONS" }, webSender);
    assert.equal(optResp.ok, true);
    assert.equal(createdTabs[0].url, "safari-web-extension://safari-bundle-id/src/options/options.html");

    // HY_OPEN_SIDEPANEL falls back to browser.tabs.create when windows.create() rejects (iOS)
    const panelResp = await messageListener({ type: "HY_OPEN_SIDEPANEL", query: "safari" }, extSender);
    assert.equal(panelResp.ok, true);
    assert.equal(store.hy_sidepanel_pending_query, "safari");
    assert.equal(createdTabs[1].url, "safari-web-extension://safari-bundle-id/src/sidepanel/sidepanel.html");

    // HY_TOGGLE_TAB_TRANSLATION retries without { frameId: 0 } when options overload rejects
    const toggleResp = await messageListener({ type: "HY_TOGGLE_TAB_TRANSLATION" }, webSender);
    assert.equal(toggleResp.ok, true);
    assert.equal(sentTabMessages.length, 2);
    assert.equal(sentTabMessages[0].opts?.frameId, 0);
    assert.equal(sentTabMessages[1].opts, undefined);
  } finally {
    fs.rmSync(tmpDist, { recursive: true, force: true });
  }
});

test("Safari content.js Promise listener & multi-frame isolation (top frame vs iframe)", async () => {
  const sharedSrc = fs.readFileSync(path.join(EXT_ROOT, "src", "shared.js"), "utf8");
  const contentSrc = fs.readFileSync(path.join(EXT_ROOT, "src", "content.js"), "utf8");

  function createContentSandbox({ isTopFrame }) {
    const doc = makeMockDocument();
    const origCreate = doc.createElement.bind(doc);
    doc.createElement = (tag) => {
      const node = origCreate(tag);
      node.style = {};
      node.isConnected = true;
      node.getBoundingClientRect = () => ({ left: 0, top: 100, right: 40, bottom: 140, width: 40, height: 40 });
      node.attachShadow = () => ({ appendChild() {} });
      return node;
    };
    doc.documentElement = doc.createElement("html");
    doc.body = doc.createElement("body");
    doc.addEventListener = () => {};

    let onMessageListener = null;
    const mockBrowser = {
      runtime: {
        getURL: (p) => `safari-web-extension://uuid/${p}`,
        sendMessage: async (msg) => {
          if (msg?.type === "HY_GET_PUBLIC_CONFIG") {
            return { ok: true, config: {} };
          }
          return { ok: true };
        },
        onMessage: { addListener: (fn) => { onMessageListener = fn; } },
      },
      storage: {
        onChanged: { addListener: () => {} },
      },
    };

    const topWindow = { location: { hostname: "example.com" } };
    const win = isTopFrame ? topWindow : { location: { hostname: "embed.example.com" } };
    win.self = win;
    win.top = topWindow;
    win.innerWidth = 1280;
    win.innerHeight = 800;
    win.getComputedStyle = () => ({ backgroundColor: "rgb(255, 255, 255)" });
    win.matchMedia = () => ({ matches: false });
    win.getSelection = () => ({ isCollapsed: true, rangeCount: 0 });

    const sandbox = {
      browser: mockBrowser,
      window: win,
      document: doc,
      navigator: { platform: "MacIntel", userAgent: "Mozilla/5.0 Safari" },
      Element: class {},
      Set,
      Map,
      WeakSet,
      WeakMap,
      Date,
      setTimeout,
      clearTimeout,
      console,
    };
    sandbox.globalThis = sandbox;
    vm.runInNewContext(sharedSrc, sandbox, { filename: "shared.js" });
    vm.runInNewContext(contentSrc, sandbox, { filename: "content.js" });
    return { onMessageListener };
  }

  const topFrame = createContentSandbox({ isTopFrame: true });
  assert.equal(typeof topFrame.onMessageListener, "function");

  const statePromise = topFrame.onMessageListener({ type: "HY_GET_PAGE_TRANSLATE_STATE" }, null);
  assert.ok(statePromise && typeof statePromise.then === "function");
  const stateResp = await statePromise;
  assert.equal(stateResp.ok, true);
  assert.equal(stateResp.fabState, "visible");

  const showFabPromise = topFrame.onMessageListener({ type: "HY_SHOW_FAB" }, null);
  assert.ok(showFabPromise && typeof showFabPromise.then === "function");
  const showFabResp = await showFabPromise;
  assert.equal(showFabResp.ok, true);
  assert.equal(showFabResp.fabState, "visible");

  // Iframe listener must return undefined (never false) so Safari does not short-circuit top frame
  const subFrame = createContentSandbox({ isTopFrame: false });
  assert.equal(typeof subFrame.onMessageListener, "function");
  assert.equal(subFrame.onMessageListener({ type: "HY_GET_PAGE_TRANSLATE_STATE" }, null), undefined);
  assert.equal(subFrame.onMessageListener({ type: "HY_TOGGLE_PAGE_TRANSLATE" }, null), undefined);
  assert.equal(subFrame.onMessageListener({ type: "HY_SHOW_FAB" }, null), undefined);
  assert.equal(subFrame.onMessageListener({ type: "HY_UNKNOWN_MESSAGE" }, null), undefined);
});

test("build_safari.mjs parses CLI options, builds Xcode args, and brands generated Xcode project", () => {
  const parsed = parseArgs(["--package-macos", "--package-ios-unsigned", "--dist-dir", "/tmp/d"]);
  assert.equal(parsed.packageMacos, true);
  assert.equal(parsed.packageIosUnsigned, true);
  assert.equal(parsed.distDir, path.resolve("/tmp/d"));

  const macArgs = buildXcodeBuildArgs({
    xcodeproj: "/tmp/Hy.xcodeproj",
    platform: "macos",
    macosOnly: false,
  });
  assert.ok(macArgs.includes("DEVELOPMENT_TEAM="));
  assert.ok(macArgs.includes("CODE_SIGNING_ALLOWED=NO"));
  assert.ok(macArgs.includes("Hy-dictionary for Safari (macOS)"));

  const iosArgs = buildXcodeBuildArgs({
    xcodeproj: "/tmp/Hy.xcodeproj",
    platform: "ios",
  });
  assert.ok(iosArgs.includes("DEVELOPMENT_TEAM="));
  assert.ok(iosArgs.includes("CODE_SIGNING_ALLOWED=NO"));
  assert.ok(iosArgs.includes("-sdk"));
  assert.ok(iosArgs.includes("iphoneos"));
  assert.ok(iosArgs.includes("generic/platform=iOS"));

  const appEnt = buildMacosEntitlementsPlist({ isExtension: false });
  assert.ok(appEnt.includes("<key>com.apple.security.app-sandbox</key>"));
  assert.equal(appEnt.includes("network.client"), false);

  const appexEnt = buildMacosEntitlementsPlist({ isExtension: true });
  assert.ok(appexEnt.includes("<key>com.apple.security.app-sandbox</key>"));
  assert.ok(appexEnt.includes("<key>com.apple.security.network.client</key>"));

  const adhocSignArgs = buildCodesignArgs({
    targetPath: "/tmp/Ext.appex",
    entitlementsPath: "/tmp/appex.entitlements",
    signingIdentity: "-",
  });
  assert.deepEqual(adhocSignArgs, [
    "--force",
    "--sign",
    "-",
    "--entitlements",
    "/tmp/appex.entitlements",
    "/tmp/Ext.appex",
  ]);

  const devSignArgs = buildCodesignArgs({
    targetPath: "/tmp/App.app",
    entitlementsPath: "/tmp/app.entitlements",
    signingIdentity: "Developer ID Application: Example",
  });
  assert.ok(devSignArgs.includes("--options"));
  assert.ok(devSignArgs.includes("runtime"));
  assert.ok(devSignArgs.includes("--entitlements"));

  // Synthetic Xcode project fixture customized by customizeSafariXcodeProject
  const tmpProj = fs.mkdtempSync(path.join(os.tmpdir(), "hy-safari-xcode-"));
  try {
    const pbxDir = path.join(tmpProj, "Hy-dictionary for Safari.xcodeproj");
    const resDir = path.join(tmpProj, "Shared (App)", "Resources");
    const lprojDir = path.join(resDir, "Base.lproj");
    const iconsetDir = path.join(tmpProj, "Shared (App)", "Assets.xcassets", "AppIcon.appiconset");
    const extResDir = path.join(tmpProj, "Shared (Extension)", "Resources");
    fs.mkdirSync(pbxDir, { recursive: true });
    fs.mkdirSync(lprojDir, { recursive: true });
    fs.mkdirSync(iconsetDir, { recursive: true });
    fs.mkdirSync(extResDir, { recursive: true });

    fs.writeFileSync(
      path.join(pbxDir, "project.pbxproj"),
      "buildSettings = {\n  MARKETING_VERSION = 1.0;\n};\n",
      "utf8"
    );
    fs.writeFileSync(path.join(resDir, "Icon.png"), "placeholder", "utf8");
    fs.writeFileSync(path.join(extResDir, "Icon.png"), "ext-icon-keep", "utf8");
    fs.writeFileSync(path.join(lprojDir, "Main.html"), "<html>old</html>", "utf8");
    fs.writeFileSync(path.join(resDir, "Style.css"), "body {}", "utf8");
    fs.writeFileSync(
      path.join(iconsetDir, "Contents.json"),
      JSON.stringify({
        images: [
          { idiom: "mac", size: "128x128", scale: "1x" },
          { idiom: "ios-marketing", size: "1024x1024", scale: "1x", filename: "AppIcon1024.png" },
        ],
      }),
      "utf8"
    );

    const repoRoot = path.resolve(EXT_ROOT, "..");
    const report = customizeSafariXcodeProject({
      projectDir: tmpProj,
      repoRoot,
      version: "0.1.1",
    });
    assert.equal(report.versionUpdated, true);
    assert.equal(report.hostIconsReplaced, 1);
    assert.equal(report.appIconSlotsUpdated, 2);
    assert.equal(report.mainHtmlUpdated, true);
    assert.equal(report.styleCssUpdated, true);

    const updatedPbx = fs.readFileSync(path.join(pbxDir, "project.pbxproj"), "utf8");
    assert.ok(updatedPbx.includes("MARKETING_VERSION = 0.1.1;"));

    const expectedHostIcon = fs.readFileSync(
      path.join(repoRoot, "assets", "brand", "logo_a2", "png", "logo_a2_256.png")
    );
    assert.deepEqual(fs.readFileSync(path.join(resDir, "Icon.png")), expectedHostIcon);
    assert.equal(fs.readFileSync(path.join(extResDir, "Icon.png"), "utf8"), "ext-icon-keep");

    const updatedContents = JSON.parse(fs.readFileSync(path.join(iconsetDir, "Contents.json"), "utf8"));
    for (const img of updatedContents.images) {
      assert.ok(img.filename);
      const pngBytes = fs.readFileSync(path.join(iconsetDir, img.filename));
      assert.equal(pngBytes.subarray(0, 4).toString("hex"), "89504e47");
    }

    const html = fs.readFileSync(path.join(lprojDir, "Main.html"), "utf8");
    for (const token of [
      "open-preferences",
      "platform-mac",
      "platform-ios",
      "state-on",
      "state-off",
      "state-unknown",
      "v0.1.1",
    ]) {
      assert.ok(html.includes(token), `Main.html missing expected token: ${token}`);
    }
  } finally {
    fs.rmSync(tmpProj, { recursive: true, force: true });
  }
});

test("Multi-language dropdown (DE/JA/KO/FR/ZH-TW/...) across api, shared, options, sidepanel, and background", async () => {
  const shared = loadSharedModule();
  assert.ok(Array.isArray(TARGET_LANGUAGES) && TARGET_LANGUAGES.length >= 10);
  assert.deepEqual(
    [...shared.TARGET_LANGUAGES.map((l) => l.id)],
    TARGET_LANGUAGES.map((l) => l.id)
  );

  // Script detection & direction routing
  assert.equal(detectScriptLang("Das ist eine große Übung für uns."), "de");
  assert.equal(detectScriptLang("今日はいい天気ですね。"), "ja");
  assert.equal(detectScriptLang("오늘 날씨가 정말 좋네요."), "ko");
  assert.equal(detectScriptLang("مرحبا بالعالم"), "ar");

  assert.deepEqual(resolveTranslationDirection("Das ist eine große Übung für uns.", "auto"), {
    source: "de",
    target: "zh",
  });
  assert.deepEqual(resolveTranslationDirection("今天天气很好", "de"), { source: "zh", target: "de" });
  assert.deepEqual(resolveTranslationDirection("Hello world", "ja"), { source: "en", target: "ja" });
  assert.deepEqual(resolveTranslationDirection("今天天气很好", "zh-TW"), { source: "zh", target: "zh-TW" });

  // shared.js paragraph filtering
  assert.equal(shared.isTranslatableParagraph("Das ist eine große Übung für uns.", "auto"), true);
  assert.equal(shared.isTranslatableParagraph("Das ist eine große Übung für uns.", "de"), false);
  assert.equal(shared.isTranslatableParagraph("Das ist eine große Übung für uns.", "zh"), true);
  assert.equal(shared.isTranslatableParagraph("今日はいい天気ですね。", "ja"), false);
  assert.equal(shared.isTranslatableParagraph("今日はいい天気ですね。", "zh"), true);

  // MyMemory & DeepL routing for German & Traditional Chinese
  const mmUrls = [];
  const mmDeZh = await translateStandalone("Das ist eine große Übung für uns.", DEFAULT_SETTINGS, {
    targetLang: "auto",
    fetchImpl: async (url) => {
      mmUrls.push(url);
      return jsonResponse({ responseData: { translatedText: "这对我们来说是一个很好的练习。" } });
    },
  });
  assert.equal(mmDeZh.status, "translated");
  assert.ok(mmUrls[0].includes("langpair=de%7Czh-CN"));

  const dlTw = await translateStandalone(
    "Hello world",
    {
      ...DEFAULT_SETTINGS,
      standaloneDefaultService: "provider:deepl",
      standaloneProviders: [
        { id: "deepl", type: "deepl", name: "DeepL", enabled: true, apiKey: "k:fx" },
      ],
    },
    {
      targetLang: "zh-TW",
      fetchImpl: async (_url, init) => {
        assert.ok(String(init.body).includes("target_lang=ZH-HANT"));
        return jsonResponse({ translations: [{ text: "你好世界" }] });
      },
    }
  );
  assert.equal(dlTw.status, "translated");

  // Options & Side Panel HTML dropdowns include every language ID
  const optionsHtml = fs.readFileSync(path.join(EXT_ROOT, "src", "options", "options.html"), "utf8");
  const sidepanelHtml = fs.readFileSync(path.join(EXT_ROOT, "src", "sidepanel", "sidepanel.html"), "utf8");
  for (const lang of TARGET_LANGUAGES) {
    assert.ok(optionsHtml.includes(`value="${lang.id}"`), `options.html missing ${lang.id}`);
    assert.ok(sidepanelHtml.includes(`value="${lang.id}"`), `sidepanel.html missing ${lang.id}`);
  }

  // Background HY_UPDATE_UI_PREFS accepts new target language codes such as "de" and "ja"
  let stored = { ...DEFAULT_SETTINGS };
  const ctrl = createBackgroundController({
    loadSettings: async () => stored,
    saveSettings: async (next) => { stored = next; },
  });
  const rDe = await ctrl.handleMessage(
    { type: "HY_UPDATE_UI_PREFS", patch: { immersiveTargetLang: "de" } },
    { url: "https://example.de/" }
  );
  assert.equal(rDe.ok, true);
  assert.equal(rDe.config.immersiveTargetLang, "de");
});

// ---------------------------------------------------------------------------
// iOS Safari: standalone only (no desktop bridge), mobile viewport & touch UI
// ---------------------------------------------------------------------------

const IPHONE_UA =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const IPADOS_DESKTOP_UA =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15";
const MAC_UA = IPADOS_DESKTOP_UA;

function withNavigator(nav, fn) {
  const desc = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", { value: nav, configurable: true, writable: true });
  return Promise.resolve()
    .then(fn)
    .finally(() => {
      if (desc) Object.defineProperty(globalThis, "navigator", desc);
      else delete globalThis.navigator;
    });
}

test("isIOSDevice detects iPhone and iPadOS desktop-class UA but not macOS", () => {
  assert.equal(isIOSDevice({ userAgent: IPHONE_UA, maxTouchPoints: 5 }), true);
  assert.equal(isIOSDevice({ userAgent: IPADOS_DESKTOP_UA, maxTouchPoints: 5 }), true);
  assert.equal(isIOSDevice({ userAgent: MAC_UA, maxTouchPoints: 0 }), false);
  assert.equal(isIOSDevice({ userAgent: "Mozilla/5.0 (Windows NT 10.0) Chrome/120", maxTouchPoints: 0 }), false);
});

test("iOS forces desktop bridge off and never contacts 127.0.0.1; desktop keeps it on", async () => {
  const saved = { bridgeEnabled: true, bridgeToken: "a".repeat(64), standaloneOnlineEnabled: false };
  await withNavigator({ userAgent: IPHONE_UA, maxTouchPoints: 5 }, async () => {
    assert.equal(normalizeSettings(saved).bridgeEnabled, false);
    assert.equal(normalizeSettings({}).bridgeEnabled, false);
    const calls = [];
    const fetchImpl = async (url) => {
      calls.push(String(url));
      throw new Error("network must not be used");
    };
    const health = await checkBridgeHealth(saved, { fetchImpl });
    assert.equal(health.online, false);
    assert.equal(health.reason, "disabled");
    const opened = await openInDesktop("hello", saved, { fetchImpl });
    assert.equal(opened.ok, false);
    assert.deepEqual(calls.filter((u) => u.includes("127.0.0.1")), []);
  });
  await withNavigator({ userAgent: MAC_UA, maxTouchPoints: 0 }, async () => {
    assert.equal(normalizeSettings(saved).bridgeEnabled, true);
    assert.equal(normalizeSettings({}).bridgeEnabled, true);
  });
});

test("extension pages declare a mobile viewport and tag desktop-bridge UI as desktop-only", () => {
  const read = (rel) => fs.readFileSync(path.join(EXT_ROOT, "src", rel), "utf8");
  for (const rel of ["popup/popup.html", "options/options.html", "sidepanel/sidepanel.html"]) {
    assert.match(read(rel), /<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">/, rel);
  }
  assert.match(read("popup/popup.html"), /id="bridge-badge" data-desktop-only/);
  assert.match(read("popup/popup.html"), /id="desktop-bar" data-desktop-only/);
  assert.match(read("popup/popup.html"), /id="open-sidepanel" data-desktop-only/);
  assert.match(read("sidepanel/sidepanel.html"), /id="bridge-badge" data-desktop-only/);
  assert.match(read("sidepanel/sidepanel.html"), /id="open-desktop" data-desktop-only/);
  assert.match(read("options/options.html"), /<section class="card-group" data-desktop-only>/);
  const css = read("ui.css");
  assert.match(css, /\.hy-mobile \[data-desktop-only\],[\s\S]*\.hy-ios \[data-desktop-only\][^}]*display: none !important/);
  const narrowOptionsCss = css.slice(
    css.indexOf("@media (max-width: 480px)"),
    css.indexOf("@media (pointer: coarse)", css.indexOf("@media (max-width: 480px)")),
  );
  assert.ok(narrowOptionsCss.length > 0, "narrow options media query exists");
  assert.match(narrowOptionsCss, /\.options-wrap\s*\{[^}]*max-width:\s*100%[^}]*padding-left:\s*12px[^}]*padding-right:\s*12px/);
  assert.match(narrowOptionsCss, /body\.page-options \.form-row\s*\{[^}]*flex-wrap:\s*wrap/);
  assert.match(narrowOptionsCss, /body\.page-options \.form-row\s*\{[^}]*gap:\s*6px 12px/);
  const wideControlRule = narrowOptionsCss.match(
    /body\.page-options \.form-row > \.form-control\.input-wide,\s*body\.page-options \.form-row > \.input-inline,\s*body\.page-options \.form-row > \.style-range-wrap,\s*body\.page-options \.form-row > \.style-color-controls\s*\{([^}]*)\}/,
  );
  assert.ok(wideControlRule, "all wide options controls share the stacking rule");
  assert.match(wideControlRule[1], /flex:\s*1 1 100%/);
  assert.match(wideControlRule[1], /width:\s*100%/);
  assert.match(wideControlRule[1], /max-width:\s*100%/);
  assert.match(wideControlRule[1], /min-width:\s*0/);
  assert.match(narrowOptionsCss, /body\.page-options \.input-inline\s*\{[^}]*flex-wrap:\s*wrap/);
  assert.match(narrowOptionsCss, /body\.page-options \.trigger-grid\s*\{[^}]*grid-template-columns:\s*1fr/);
  assert.match(css, /@media \(pointer: coarse\)[\s\S]*min-height: 44px/);
  assert.match(css, /env\(safe-area-inset-bottom\)/);
});

const ANDROID_FIREFOX_UA =
  "Mozilla/5.0 (Android 14; Mobile; rv:128.0) Gecko/128.0 Firefox/128.0";
const ANDROID_KIWI_UA =
  "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Mobile Safari/537.36";
const WINDOWS_TOUCH_UA =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36";

test("isMobileDevice detects iOS, iPadOS, and Android mobile browsers without matching desktop OSes", () => {
  assert.equal(isMobileDevice({ userAgent: IPHONE_UA, maxTouchPoints: 5 }), true);
  assert.equal(isMobileDevice({ userAgent: IPADOS_DESKTOP_UA, maxTouchPoints: 5 }), true);
  assert.equal(isMobileDevice({ userAgent: ANDROID_FIREFOX_UA, maxTouchPoints: 5 }), true);
  assert.equal(isMobileDevice({ userAgent: ANDROID_KIWI_UA, maxTouchPoints: 5 }), true);
  assert.equal(isMobileDevice({ userAgent: "CustomBrowser/1.0", userAgentData: { mobile: true } }), true);

  assert.equal(isMobileDevice({ userAgent: MAC_UA, maxTouchPoints: 0 }), false);
  assert.equal(isMobileDevice({ userAgent: WINDOWS_TOUCH_UA, maxTouchPoints: 10, userAgentData: { mobile: false } }), false);
  assert.equal(isMobileDevice({ userAgent: "Mozilla/5.0 (X11; Linux x86_64) Firefox/128.0", maxTouchPoints: 0 }), false);
});

test("Android mobile browsers force bridge off, skip 127.0.0.1, and omit desktop-app prompts", async () => {
  const saved = { bridgeEnabled: true, bridgeToken: "a".repeat(64), standaloneOnlineEnabled: false };
  await withNavigator({ userAgent: ANDROID_FIREFOX_UA, maxTouchPoints: 5 }, async () => {
    assert.equal(normalizeSettings(saved).bridgeEnabled, false);
    assert.equal(normalizeSettings({}).bridgeEnabled, false);

    const calls = [];
    const fetchImpl = async (url) => {
      calls.push(String(url));
      throw new Error("must not call 127.0.0.1 on Android");
    };
    const health = await checkBridgeHealth(saved, { fetchImpl });
    assert.equal(health.online, false);
    assert.equal(health.reason, "disabled");

    const lookup = await hybridLookup("hello", saved, { fetchImpl });
    assert.equal(lookup.mode, "standalone");
    assert.equal(lookup.bridgeOnline, false);
    assert.equal(lookup.status, "online_disabled");

    const opened = await openInDesktop("hello", saved, { fetchImpl });
    assert.equal(opened.ok, false);
    assert.deepEqual(calls.filter((u) => u.includes("127.0.0.1")), []);

    const photo = await hybridTranslatePhoto(
      { imageDataUrl: "data:image/png;base64,AAAA", explicitUserAction: true },
      saved,
      { fetchImpl }
    );
    assert.equal(photo.status, "not_configured");
    assert.doesNotMatch(photo.message, /Desktop App/i);
  });
});

test("shared.js tags hy-mobile on Android, hy-mobile+hy-ios on iOS, and clamps within visualViewport offsets", () => {
  function loadSharedWithEnv(nav) {
    const classes = new Set();
    const src = fs.readFileSync(path.join(EXT_ROOT, "src", "shared.js"), "utf8");
    const sandbox = {
      navigator: nav,
      document: {
        documentElement: {
          classList: {
            add: (c) => classes.add(c),
            has: (c) => classes.has(c),
          },
        },
      },
      globalThis: null,
    };
    sandbox.globalThis = sandbox;
    vm.runInNewContext(src, sandbox);
    return { shared: sandbox.__HY_SHARED__, classes };
  }

  const android = loadSharedWithEnv({ userAgent: ANDROID_KIWI_UA, maxTouchPoints: 5 });
  assert.equal(android.shared.isMobileDevice(), true);
  assert.equal(android.shared.isIOSDevice(), false);
  assert.equal(android.classes.has("hy-mobile"), true);
  assert.equal(android.classes.has("hy-ios"), false);

  const ios = loadSharedWithEnv({ userAgent: IPHONE_UA, maxTouchPoints: 5 });
  assert.equal(ios.shared.isMobileDevice(), true);
  assert.equal(ios.shared.isIOSDevice(), true);
  assert.equal(ios.classes.has("hy-mobile"), true);
  assert.equal(ios.classes.has("hy-ios"), true);

  const mac = loadSharedWithEnv({ userAgent: MAC_UA, maxTouchPoints: 0 });
  assert.equal(mac.shared.isMobileDevice(), false);
  assert.equal(mac.classes.size, 0);

  // visualViewport zoom offset clamping keeps popover inside [offsetLeft..offsetLeft+width]
  const clamped = ios.shared.clampPopoverPosition(
    { left: 500, top: 600, bottom: 620 },
    { width: 320, height: 240 },
    { width: 375, height: 500, offsetLeft: 100, offsetTop: 150 },
    10,
    8
  );
  assert.ok(clamped.left >= 110 && clamped.left + 320 <= 100 + 375 - 10, `left out of visualViewport: ${clamped.left}`);
  assert.ok(clamped.top >= 160 && clamped.top + 240 <= 150 + 500 - 10, `top out of visualViewport: ${clamped.top}`);
});

test("Safari host Main.html separates iOS standalone copy from macOS MDX copy and uses safe-area viewport", () => {
  const tmpProj = fs.mkdtempSync(path.join(os.tmpdir(), "hy-safari-ios-copy-"));
  try {
    const lprojDir = path.join(tmpProj, "Shared (App)", "Resources", "Base.lproj");
    const resDir = path.join(tmpProj, "Shared (App)", "Resources");
    fs.mkdirSync(lprojDir, { recursive: true });
    fs.writeFileSync(path.join(lprojDir, "Main.html"), "<html></html>", "utf8");
    fs.writeFileSync(path.join(resDir, "Style.css"), "", "utf8");

    customizeSafariXcodeProject({
      projectDir: tmpProj,
      repoRoot: path.resolve(EXT_ROOT, ".."),
      version: "0.3.6",
    });

    const html = fs.readFileSync(path.join(lprojDir, "Main.html"), "utf8");
    const css = fs.readFileSync(path.join(resDir, "Style.css"), "utf8");
    assert.match(html, /viewport-fit=cover/);
    assert.doesNotMatch(html, /user-scalable=no/);
    assert.match(html, /class="hy-ver platform-ios">v0\.3\.6 · Standalone Bilingual Translation/);
    assert.match(html, /class="hy-ver platform-mac">v0\.3\.6 · Hybrid Local MDX/);
    assert.match(css, /env\(safe-area-inset-bottom\)/);
  } finally {
    fs.rmSync(tmpProj, { recursive: true, force: true });
  }
});

test("mobile extension UI avoids inline touch overrides, dead desktop controls, and touch races", () => {
  const read = (rel) => fs.readFileSync(path.join(EXT_ROOT, "src", rel), "utf8");
  const popupHtml = read("popup/popup.html");
  const popupJs = read("popup/popup.js");
  const sidepanelHtml = read("sidepanel/sidepanel.html");
  const sidepanelJs = read("sidepanel/sidepanel.js");
  const optionsJs = read("options/options.js");
  const contentJs = read("content.js");
  const contentCss = read("content.css");
  const backgroundJs = read("background.js");

  assert.equal(DEFAULT_SETTINGS.immersiveFabState, "visible");
  assert.match(popupJs, /patch:\s*\{\s*immersiveFabState:\s*nextState/);
  assert.match(popupJs, /if\s*\(nextState === "visible"\)[\s\S]*HY_SHOW_FAB/);
  assert.match(contentJs, /document\.addEventListener\("touchend"/);
  assert.match(contentJs, /document\.addEventListener\("selectionchange"/);

  // No inline height/font-size on #ai-task or dynamic options inputs (allows 44pt / 16px touch CSS)
  assert.doesNotMatch(popupHtml, /id="ai-task"[^>]*style=/);
  assert.doesNotMatch(popupHtml, /autofocus/);
  assert.doesNotMatch(sidepanelHtml, /autofocus/);
  assert.doesNotMatch(optionsJs, /\.style\.height\s*=\s*["']30px["']/);

  // Popup guards synchronous sidePanel.open throws and skips shortcut text on mobile
  assert.match(popupJs, /if\s*\(!isMobile\s*&&\s*ext\?\.sidePanel\?\.open/);
  assert.match(popupJs, /try\s*\{\s*const opened = ext\.sidePanel\.open/);

  // Sidepanel removes desktop-only apple-vision OCR option on mobile
  assert.match(sidepanelJs, /option\[value="apple-vision"\]/);

  // Background clears offline badge when bridge is intentionally disabled / mobile standalone
  assert.match(backgroundJs, /health\?\.online\s*\|\|\s*health\?\.reason\s*===\s*"disabled"/);

  // Content script uses visualViewport, guards contextmenu vs long-press, and enforces scrollable fab panel
  assert.match(contentJs, /window\.visualViewport/);
  assert.match(contentJs, /clearFabLongPress\(\)/);
  assert.match(contentJs, /if\s*\(fabLongPressed\)\s*\{\s*return;\s*\}/);
  assert.match(contentJs, /dismissedOnTouchStart/);
  assert.match(contentCss, /\.hy-fab-panel\s*\{[\s\S]*overflow-y:\s*auto/);
  assert.match(contentCss, /@media \(hover: none\) and \(pointer: coarse\)[\s\S]*\.hy-trigger\s*\{[\s\S]*width:\s*44px/);
  assert.match(contentCss, /@media \(hover: none\) and \(pointer: coarse\)[\s\S]*\.hy-fab\.hy-fab-minimized\s*\{[\s\S]*width:\s*44px/);
  assert.match(contentJs, /if \(sel\.text === suppressedSelectionText\) return/);
});

test("extension manifest version aligns with app version and release.yml mobile packaging ships iOS Safari IPA only", () => {
  const repoRoot = path.resolve(EXT_ROOT, "..");
  const extManifest = JSON.parse(fs.readFileSync(path.join(EXT_ROOT, "manifest.json"), "utf8"));
  const tauriConf = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "app", "src-tauri", "tauri.conf.json"), "utf8")
  );
  assert.equal(extManifest.version, tauriConf.version);

  const releaseYml = fs.readFileSync(path.join(repoRoot, ".github", "workflows", "release.yml"), "utf8");
  // Mobile-only tags still reject source_run_id and require mobile_run_id, but accept extension_run_id
  assert.match(
    releaseYml,
    /if \[ "\$VERSION" != "\$ASSET_VERSION" \]; then[\s\S]*if \[ -n "\$\{\{ inputs\.source_run_id \}\}" \] \|\| \[ -z "\$\{\{ inputs\.mobile_run_id \}\}" \]; then/
  );
  assert.doesNotMatch(
    releaseYml,
    /if \[ -n "\$\{\{ inputs\.source_run_id \}\}" \] \|\| \[ -n "\$\{\{ inputs\.extension_run_id \}\}" \]/
  );
  assert.match(
    releaseYml,
    /if \[\[ "\$TAG" == \*-mobile \]\]; then[\s\S]*LATEST_FLAG="--latest=false"/
  );
  assert.match(releaseYml, /gh release edit "\$TAG"[^\n]*\$LATEST_FLAG/);
  assert.match(releaseYml, /gh release create "\$TAG"[\s\S]*\$LATEST_FLAG/);
  assert.match(
    releaseYml,
    /desktop \[v0\.3\.1\]\(https:\/\/github\.com\/LHYubiquitous\/Hy-dictionary\/releases\/tag\/v0\.3\.1\) is unchanged/
  );
  // Mobile-only extension copy selects only hy-dictionary-safari-ios-*.ipa (not desktop Chromium/macOS Safari)
  assert.match(
    releaseYml,
    /if \[ "\$IS_MOBILE_ONLY" = "true" \]; then[\s\S]*-name 'hy-dictionary-safari-ios-\*\.ipa'[\s\S]*else[\s\S]*hy-dictionary-chromium-\*\.zip/
  );
  const verEsc = extManifest.version.replace(/\./g, "\\.");
  assert.match(releaseYml, new RegExp(`hy-dictionary-safari-ios-v${verEsc}-unsigned\\.ipa`));
});
