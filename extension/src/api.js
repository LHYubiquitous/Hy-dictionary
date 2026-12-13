/**
 * Unified Hybrid API client for the Hy-dictionary browser extension.
 *
 * Priority order:
 *   1. Local desktop loopback bridge (`http://127.0.0.1:<port>`) when enabled and reachable.
 *   2. Standalone fallback when desktop is closed or bridge is disabled:
 *      - Multi-provider translation (MyMemory default ON, DeepL, Custom HTTP; reorderable).
 *      - Opt-in Standalone AI with multiple reorderable OpenAI-compatible models.
 *      - Unified default service selection across all standalone providers & AI models.
 *      - Dictionary entry AI supplements remain strictly manual-only (`explicitUserAction === true`, D-03).
 */

export const DEFAULT_BRIDGE_URL = "http://127.0.0.1:18423";

/**
 * True on iPhone / iPad Safari. iPadOS reports a desktop-class "Macintosh" user agent,
 * hence the touch-point check.
 */
export function isIOSDevice(nav = globalThis.navigator) {
  if (!nav) return false;
  const ua = String(nav.userAgent || "");
  if (/iPhone|iPad|iPod/i.test(ua)) return true;
  return /Macintosh/i.test(ua) && Number(nav.maxTouchPoints) > 1;
}

/**
 * True on mobile browsers (iOS/iPadOS Safari and Android browsers such as Firefox Android,
 * Kiwi, Edge Android). A mobile browser extension cannot reach the desktop loopback bridge
 * (the desktop app is not running on the phone/tablet), so mobile always runs standalone:
 * bridge settings are forced off and no 127.0.0.1 request is made. Desktop macOS, Windows
 * (including touch laptops), and Linux remain unaffected.
 */
export function isMobileDevice(nav = globalThis.navigator) {
  if (!nav) return false;
  if (isIOSDevice(nav)) return true;
  const ua = String(nav.userAgent || "");
  if (/Android/i.test(ua)) return true;
  return nav.userAgentData?.mobile === true;
}
export const DEFAULT_HEALTH_TIMEOUT_MS = 1200;
export const DEFAULT_REQUEST_TIMEOUT_MS = 15000;
export const DEFAULT_AI_TIMEOUT_MS = 60000;
export const MAX_QUERY_CHARS = 12000;

export const TARGET_LANGUAGES = Object.freeze([
  Object.freeze({ id: "auto", label: "Auto 自动" }),
  Object.freeze({ id: "zh", label: "中文 (简体)" }),
  Object.freeze({ id: "zh-TW", label: "中文 (繁體)" }),
  Object.freeze({ id: "en", label: "English 英语" }),
  Object.freeze({ id: "de", label: "Deutsch 德语" }),
  Object.freeze({ id: "ru", label: "Русский 俄语" }),
  Object.freeze({ id: "ja", label: "日本語 日语" }),
  Object.freeze({ id: "ko", label: "한국어 韩语" }),
  Object.freeze({ id: "fr", label: "Français 法语" }),
  Object.freeze({ id: "es", label: "Español 西班牙语" }),
  Object.freeze({ id: "it", label: "Italiano 意大利语" }),
  Object.freeze({ id: "pt", label: "Português 葡萄牙语" }),
  Object.freeze({ id: "ar", label: "العربية 阿拉伯语" }),
]);

const SUPPORTED_TARGET_LANGS = new Set(TARGET_LANGUAGES.map((l) => l.id));

export function isSupportedTargetLang(code) {
  return SUPPORTED_TARGET_LANGS.has(String(code || ""));
}

export const DEFAULT_TRANSLATION_PROVIDERS = Object.freeze([
  Object.freeze({ id: "mymemory", type: "mymemory", name: "MyMemory (Free)", enabled: true }),
  Object.freeze({ id: "deepl", type: "deepl", name: "DeepL API", enabled: false, apiKey: "" }),
  Object.freeze({ id: "custom-http", type: "custom-http", name: "Custom HTTP", enabled: false, endpoint: "" }),
]);

export const DEFAULT_SHORTCUTS = Object.freeze({
  lookupSelection: Object.freeze({ altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyD" }),
  translatePage: Object.freeze({ altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" }),
  translateSelection: Object.freeze({ altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyS" }),
});

const LEGACY_COLOR_MAP = Object.freeze({
  crimson: "rosewood",
  blue: "steel",
  green: "sage",
  amber: "taupe",
  muted: "ash",
});

const VALID_STYLE_COLORS = new Set([
  "auto",
  "ink",
  "slate",
  "ash",
  "mist",
  "sage",
  "steel",
  "taupe",
  "rosewood",
  "custom",
]);

export const DEFAULT_IMMERSIVE_STYLE = Object.freeze({
  preset: "left-bar", // "left-bar" | "plain" | "card" | "underline" | "blur-hover"
  fontFamily: "inherit", // "inherit" | "sans" | "serif" | "mono"
  fontSize: 95, // 80..130 (%)
  color: "slate", // neutral grays ("auto" | "ink" | "slate" | "ash" | "mist") + low-sat ("sage" | "steel" | "taupe" | "rosewood") | "custom"
  customColor: "#64748b",
  opacity: 92, // 60..100 (%)
});

export const DEFAULT_SETTINGS = Object.freeze({
  bridgeEnabled: true,
  bridgeUrl: DEFAULT_BRIDGE_URL,
  bridgeToken: "",

  // Standalone translation (default ON -> MyMemory in browser extension, user-confirmed 2026-12-06)
  standaloneOnlineEnabled: true,
  standaloneProviders: DEFAULT_TRANSLATION_PROVIDERS,

  // Standalone AI (opt-in toggle, addable & reorderable models)
  standaloneAiEnabled: false,
  standaloneAiModels: [],

  // Unified default standalone service: "provider:<id>" | "ai:<id>"
  standaloneDefaultService: "provider:mymemory",

  // Multi-select lookup triggers (can enable any combination)
  triggers: Object.freeze({ icon: true, shortcut: true, instant: false }),
  blockedSites: Object.freeze([]),

  // Editable keyboard shortcuts
  shortcuts: DEFAULT_SHORTCUTS,

  // Immersive full-page & single-paragraph translation
  immersiveFabState: "visible", // "visible" | "minimized" | "hidden"
  immersiveFabAutoShrink: false,
  immersiveFabEnabled: true,
  immersiveDisplayMode: "bilingual", // "bilingual" | "translated"
  immersiveTargetLang: "auto", // "auto" | "zh" | "zh-TW" | "en" | "de" | "ru" | "ja" | "ko" | "fr" | "es" | "it" | "pt" | "ar"
  immersiveStyle: DEFAULT_IMMERSIVE_STYLE,
  selectionTranslateDisplay: "inline", // "inline" | "popover"
  popoverMaxHits: 1, // 1 = first dict only (no collapsed cards); 0 = all dicts
});

export function normalizeImmersiveStyle(raw) {
  const src = raw && typeof raw === "object" ? raw : {};
  const preset = ["left-bar", "plain", "card", "underline", "blur-hover"].includes(src.preset)
    ? src.preset
    : DEFAULT_IMMERSIVE_STYLE.preset;
  const fontFamily = ["inherit", "sans", "serif", "mono"].includes(src.fontFamily)
    ? src.fontFamily
    : DEFAULT_IMMERSIVE_STYLE.fontFamily;
  const rawSize = Number(src.fontSize);
  const fontSize = Number.isFinite(rawSize)
    ? Math.max(80, Math.min(130, Math.round(rawSize)))
    : DEFAULT_IMMERSIVE_STYLE.fontSize;
  const mappedColor = LEGACY_COLOR_MAP[src.color] || src.color;
  const color = VALID_STYLE_COLORS.has(mappedColor)
    ? mappedColor
    : DEFAULT_IMMERSIVE_STYLE.color;
  const customRaw = String(src.customColor || "").trim();
  const customColor = /^#[0-9a-fA-F]{6}$/.test(customRaw)
    ? customRaw.toLowerCase()
    : DEFAULT_IMMERSIVE_STYLE.customColor;
  const rawOpacity = Number(src.opacity);
  const opacity = Number.isFinite(rawOpacity)
    ? Math.max(60, Math.min(100, Math.round(rawOpacity)))
    : DEFAULT_IMMERSIVE_STYLE.opacity;
  return { preset, fontFamily, fontSize, color, customColor, opacity };
}

function normalizeShortcut(raw, fallback) {
  if (!raw || typeof raw !== "object" || !raw.code) {
    return { ...fallback };
  }
  return {
    altKey: Boolean(raw.altKey),
    ctrlKey: Boolean(raw.ctrlKey),
    shiftKey: Boolean(raw.shiftKey),
    metaKey: Boolean(raw.metaKey),
    code: String(raw.code).trim() || fallback.code,
  };
}

function normalizeProviders(raw) {
  if (Array.isArray(raw?.standaloneProviders) && raw.standaloneProviders.length > 0) {
    const out = [];
    const seen = new Set();
    for (const p of raw.standaloneProviders) {
      if (!p || typeof p !== "object") continue;
      const type = ["mymemory", "deepl", "custom-http"].includes(p.type) ? p.type : "custom-http";
      const id = String(p.id || type).trim();
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const item = {
        id,
        type,
        name: String(p.name || id).trim(),
        enabled: Boolean(p.enabled),
      };
      if (type === "deepl") item.apiKey = String(p.apiKey || "").trim();
      if (type === "custom-http") item.endpoint = String(p.endpoint || "").trim();
      out.push(item);
    }
    if (out.length > 0) return out;
  }

  // Backward-compatibility migration from legacy single-provider settings
  const legacyProv = String(raw?.standaloneProvider || "mymemory");
  const legacyDeepl = String(raw?.standaloneDeeplKey || "").trim();
  return [
    { id: "mymemory", type: "mymemory", name: "MyMemory (Free)", enabled: true },
    {
      id: "deepl",
      type: "deepl",
      name: "DeepL API",
      enabled: legacyProv === "deepl" || Boolean(legacyDeepl),
      apiKey: legacyDeepl,
    },
    { id: "custom-http", type: "custom-http", name: "Custom HTTP", enabled: false, endpoint: "" },
  ];
}

function normalizeAiModels(raw) {
  if (Array.isArray(raw?.standaloneAiModels)) {
    const out = [];
    const seen = new Set();
    for (const m of raw.standaloneAiModels) {
      if (!m || typeof m !== "object") continue;
      const id = String(m.id || "").trim();
      if (!id || seen.has(id)) continue;
      seen.add(id);
      out.push({
        id,
        name: String(m.name || m.model || "Custom AI").trim(),
        baseUrl: String(m.baseUrl || "https://api.openai.com/v1").trim().replace(/\/+$/, ""),
        model: String(m.model || "").trim(),
        apiKey: String(m.apiKey || "").trim(),
      });
    }
    return out;
  }

  // Legacy single standalone AI migration
  if (raw?.standaloneAiModel && String(raw.standaloneAiModel).trim()) {
    return [
      {
        id: "legacy-ai",
        name: String(raw.standaloneAiModel).trim(),
        baseUrl: String(raw.standaloneAiBaseUrl || "https://api.openai.com/v1").trim().replace(/\/+$/, ""),
        model: String(raw.standaloneAiModel).trim(),
        apiKey: String(raw.standaloneAiApiKey || "").trim(),
      },
    ];
  }
  return [];
}

function normalizeTriggers(raw) {
  if (raw?.triggers && typeof raw.triggers === "object") {
    return {
      icon: Boolean(raw.triggers.icon),
      shortcut: Boolean(raw.triggers.shortcut),
      instant: Boolean(raw.triggers.instant),
    };
  }
  // Legacy single triggerMode migration
  const mode = String(raw?.triggerMode || "icon");
  if (mode === "shortcut") return { icon: false, shortcut: true, instant: false };
  if (mode === "instant") return { icon: false, shortcut: true, instant: true };
  return { icon: true, shortcut: true, instant: false };
}

export function normalizeSettings(raw = {}) {
  const src = raw || {};
  const providers = normalizeProviders(src);
  const aiModels = normalizeAiModels(src);
  const triggers = normalizeTriggers(src);

  const standaloneOnlineEnabled =
    src.standaloneOnlineEnabled === undefined
      ? DEFAULT_SETTINGS.standaloneOnlineEnabled
      : Boolean(src.standaloneOnlineEnabled);

  const standaloneAiEnabled =
    src.standaloneAiEnabled === undefined
      ? aiModels.length > 0 && Boolean(src.standaloneAiModel)
      : Boolean(src.standaloneAiEnabled);

  let defaultService = String(src.standaloneDefaultService || "").trim();
  if (!defaultService) {
    if (src.standaloneProvider === "deepl") defaultService = "provider:deepl";
    else if (src.standaloneProvider === "openai-compat" && aiModels[0]) defaultService = `ai:${aiModels[0].id}`;
    else defaultService = `provider:${providers[0]?.id || "mymemory"}`;
  }
  // Ensure defaultService points to an existing provider or AI model
  const validService =
    (defaultService.startsWith("provider:") &&
      providers.some((p) => `provider:${p.id}` === defaultService)) ||
    (defaultService.startsWith("ai:") &&
      standaloneAiEnabled &&
      aiModels.some((m) => `ai:${m.id}` === defaultService));
  if (!validService) {
    const firstEnabled = providers.find((p) => p.enabled) || providers[0];
    defaultService = firstEnabled ? `provider:${firstEnabled.id}` : "provider:mymemory";
  }

  let fabState = String(src.immersiveFabState || "").trim();
  if (!["visible", "minimized", "hidden"].includes(fabState)) {
    fabState = src.immersiveFabEnabled === false ? "hidden" : "visible";
  }

  return {
    bridgeEnabled: isMobileDevice()
      ? false
      : src.bridgeEnabled === undefined
        ? true
        : Boolean(src.bridgeEnabled),
    bridgeUrl: String(src.bridgeUrl || DEFAULT_BRIDGE_URL).trim(),
    bridgeToken: String(src.bridgeToken || "").trim(),

    standaloneOnlineEnabled,
    standaloneProviders: providers,
    standaloneAiEnabled,
    standaloneAiModels: aiModels,
    standaloneDefaultService: defaultService,

    triggers,
    // Keep legacy scalar in sync for any older caller
    triggerMode: triggers.instant ? "instant" : triggers.icon ? "icon" : "shortcut",
    blockedSites: Array.isArray(src.blockedSites)
      ? src.blockedSites.map((s) => String(s).trim().toLowerCase()).filter(Boolean)
      : [],

    shortcuts: {
      lookupSelection: normalizeShortcut(src.shortcuts?.lookupSelection, DEFAULT_SHORTCUTS.lookupSelection),
      translatePage: normalizeShortcut(src.shortcuts?.translatePage, DEFAULT_SHORTCUTS.translatePage),
      translateSelection: normalizeShortcut(src.shortcuts?.translateSelection, DEFAULT_SHORTCUTS.translateSelection),
    },

    immersiveFabState: fabState,
    immersiveFabAutoShrink:
      src.immersiveFabAutoShrink === undefined
        ? fabState === "minimized"
        : Boolean(src.immersiveFabAutoShrink),
    immersiveFabEnabled: fabState !== "hidden",
    immersiveDisplayMode: ["bilingual", "translated"].includes(src.immersiveDisplayMode)
      ? src.immersiveDisplayMode
      : "bilingual",
    immersiveTargetLang: isSupportedTargetLang(src.immersiveTargetLang)
      ? src.immersiveTargetLang
      : "auto",
    immersiveStyle: normalizeImmersiveStyle(src.immersiveStyle),
    selectionTranslateDisplay: ["inline", "popover"].includes(src.selectionTranslateDisplay)
      ? src.selectionTranslateDisplay
      : "inline",
    popoverMaxHits:
      src.popoverMaxHits === undefined || src.popoverMaxHits === null
        ? 1
        : Math.max(0, Math.min(20, Math.trunc(Number(src.popoverMaxHits) || 0))),
  };
}

/**
 * Ensures the bridge URL is strictly HTTP on `127.0.0.1` so pairing Bearer tokens
 * can never be transmitted to remote hosts or non-loopback interfaces.
 */
export function sanitizeBridgeUrl(rawUrl) {
  let parsed;
  try {
    parsed = new URL(String(rawUrl || DEFAULT_BRIDGE_URL).trim());
  } catch {
    return null;
  }
  if (parsed.protocol !== "http:") return null;
  if (parsed.hostname !== "127.0.0.1") return null;
  if (parsed.username || parsed.password) return null;
  const port = parsed.port ? Number(parsed.port) : 80;
  if (!Number.isInteger(port) || port < 1024 || port > 65535) return null;
  return `http://127.0.0.1:${port}`;
}

export function isLocalEndpointUrl(rawUrl) {
  try {
    const u = new URL(String(rawUrl || "").trim());
    if (u.protocol !== "http:" && u.protocol !== "https:") return false;
    const h = u.hostname.toLowerCase();
    return h === "127.0.0.1" || h === "localhost" || h === "::1" || h === "[::1]";
  } catch {
    return false;
  }
}

const GERMAN_STRONG_WORDS = new Set([
  "der", "das", "und", "ist", "sind", "nicht", "mit", "auf", "für", "von", "zu", "den", "dem",
  "des", "ein", "eine", "einen", "einem", "einer", "ich", "wir", "sie", "auch", "aber", "oder",
  "wenn", "dass", "wird", "werden", "haben", "habe", "sein", "kann", "muss", "wurde", "sehr",
  "noch", "schon", "hier", "heute", "diese", "dieser", "dieses", "durch", "unter", "zwischen",
  "wie", "weil", "nach", "bei", "aus", "über", "vor", "zum", "zur", "kein", "keine", "keinen",
  "keinem", "keiner", "mein", "meine", "meinen", "dein", "deine", "gibt", "geht", "machen",
  "bitte", "danke", "hallo", "guten", "morgen", "abend", "würde", "können", "müssen", "möchte",
  "immer", "wieder", "etwas", "nichts", "alles", "viele", "mehr", "sondern", "jedoch", "obwohl",
  "damit", "sodass", "während", "gegen", "ohne", "seit", "bis", "warum", "woher", "wohin",
  "buch", "straße", "übung", "größe",
]);

const GERMAN_SOFT_WORDS = new Set([
  "die", "was", "war", "hat", "bin", "du", "er", "es", "ihr", "als", "um", "im", "am", "ins",
  "vom", "beim", "mir", "mich", "dir", "dich", "uns", "euch", "ihm", "ihn", "tag", "alle",
]);

const ENGLISH_STOPWORDS = new Set([
  "the", "and", "is", "are", "that", "with", "this", "from", "have", "has", "had", "for", "not",
  "you", "your", "they", "their", "them", "would", "could", "should", "about", "into", "which",
  "there", "where", "what", "when", "while", "because", "through", "before", "after", "between",
  "these", "those", "been", "being", "were", "will", "does", "did", "we", "she", "he", "his",
  "her", "our", "its", "of", "to", "it", "but", "or", "if", "very", "just", "only", "also",
  "more", "most", "some", "many", "other", "than", "then", "him", "out", "over", "under",
  "again", "here", "how", "why", "who", "all", "any", "both", "each", "few", "such", "own",
  "same", "too", "can", "may", "might", "must", "don't", "doesn't", "didn't", "won't", "can't",
  "isn't", "aren't", "i'm", "it's", "we're", "they're", "hello", "please", "thank", "thanks",
]);

function isGermanLatin(text) {
  const words = (String(text || "").match(/[A-Za-z\u00C0-\u024F]+(?:['’][A-Za-z\u00C0-\u024F]+)*/g) || [])
    .map((w) => w.replace(/’/g, "'").toLowerCase());
  if (!words.length) return false;
  if (words.length === 1 && (words[0] === "über" || words[0] === "naïve" || words[0] === "café" || words[0] === "résumé")) {
    return false;
  }
  let deScore = 0;
  let enScore = 0;
  for (const w of words) {
    if (w.includes("ß")) deScore += 4;
    else if (w !== "über" && /[äöü]/.test(w)) deScore += 2;
    if (GERMAN_STRONG_WORDS.has(w)) deScore += 2;
    else if (GERMAN_SOFT_WORDS.has(w)) deScore += 1;
    if (ENGLISH_STOPWORDS.has(w)) enScore += 2;
    if (
      (w.length >= 7 && w.endsWith("ung")) ||
      (w.length >= 6 && (w.endsWith("heit") || w.endsWith("keit") || w.endsWith("schaft")))
    ) {
      deScore += 2;
    }
  }
  return deScore >= 2 && deScore > enScore;
}

export function detectScriptLang(text) {
  let cjk = 0;
  let kana = 0;
  let hangul = 0;
  let cyrillic = 0;
  let arabic = 0;
  let latin = 0;
  for (const ch of String(text || "")) {
    const code = ch.codePointAt(0);
    if ((code >= 0x3040 && code <= 0x30ff) || (code >= 0x31f0 && code <= 0x31ff)) kana += 1;
    else if ((code >= 0xac00 && code <= 0xd7af) || (code >= 0x1100 && code <= 0x11ff)) hangul += 1;
    else if (code >= 0x4e00 && code <= 0x9fff) cjk += 1;
    else if (code >= 0x0400 && code <= 0x04ff) cyrillic += 1;
    else if (code >= 0x0600 && code <= 0x06ff) arabic += 1;
    else if (
      (code >= 65 && code <= 90) ||
      (code >= 97 && code <= 122) ||
      (code >= 0x00c0 && code <= 0x024f)
    ) {
      latin += 1;
    }
  }
  if (kana > 0 && kana + cjk >= latin) return "ja";
  if (hangul > 0 && hangul >= latin) return "ko";
  if (cjk > 0 && cjk * 2 >= latin + cyrillic) return "zh";
  if (cyrillic > 0 && cyrillic >= latin) return "ru";
  if (arabic > 0 && arabic >= latin) return "ar";
  if (latin > 0) return isGermanLatin(text) ? "de" : "en";
  return "en";
}

export function isPrimarilyChinese(text) {
  return detectScriptLang(text) === "zh";
}

export function resolveTranslationDirection(text, targetLang = "auto") {
  const detected = detectScriptLang(text);
  const tgt = isSupportedTargetLang(targetLang) ? targetLang : "auto";
  if (tgt !== "auto") {
    if (tgt === "zh") {
      return { source: detected === "zh" ? "en" : detected, target: "zh" };
    }
    if (tgt === "en") {
      return { source: detected === "en" ? "zh" : detected, target: "en" };
    }
    return { source: detected === tgt ? "zh" : detected, target: tgt };
  }
  // auto: ZH -> EN; all other detected languages (EN/DE/RU/JA/KO/AR/...) -> ZH
  if (detected === "zh") return { source: "zh", target: "en" };
  return { source: detected, target: "zh" };
}

const LANG_DISPLAY_NAMES = Object.freeze({
  zh: "Simplified Chinese (简体中文)",
  "zh-TW": "Traditional Chinese (繁體中文)",
  en: "English",
  de: "German (Deutsch)",
  ru: "Russian (Русский)",
  ja: "Japanese (日本語)",
  ko: "Korean (한국어)",
  fr: "French (Français)",
  es: "Spanish (Español)",
  it: "Italian (Italiano)",
  pt: "Portuguese (Português)",
  ar: "Arabic (العربية)",
});

function langDisplayName(code) {
  return LANG_DISPLAY_NAMES[code] || "English";
}

function toMyMemoryCode(code) {
  if (code === "zh") return "zh-CN";
  if (code === "zh-TW") return "zh-TW";
  return LANG_DISPLAY_NAMES[code] ? code : "en";
}

function toDeepLCode(code) {
  if (code === "zh") return "ZH";
  if (code === "zh-TW") return "ZH-HANT";
  if (code === "pt") return "PT-PT";
  return LANG_DISPLAY_NAMES[code] ? code.toUpperCase() : "EN";
}

export function isSentenceQuery(text) {
  const t = String(text || "").trim();
  if (!t) return false;
  if (t.includes("\n")) return true;
  if (/[.!?。！？;；]/.test(t) && t.length >= 12) return true;
  if (isPrimarilyChinese(t)) {
    return t.length >= 10;
  }
  const words = t.split(/\s+/).filter(Boolean);
  return words.length >= 5;
}

async function fetchWithTimeout(fetchImpl, url, init = {}, timeoutMs = DEFAULT_REQUEST_TIMEOUT_MS) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(new Error("Request timed out")), timeoutMs);
  try {
    return await fetchImpl(url, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

async function readJsonSafe(resp) {
  const text = await resp.text();
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return { rawText: text };
  }
}

export async function checkBridgeHealth(rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const fetchImpl = opts.fetchImpl || globalThis.fetch;
  const timeoutMs = opts.timeoutMs ?? DEFAULT_HEALTH_TIMEOUT_MS;

  if (!settings.bridgeEnabled) {
    return {
      online: false,
      reason: "disabled",
      url: settings.bridgeUrl,
      version: null,
      sources: 0,
    };
  }

  const baseUrl = sanitizeBridgeUrl(settings.bridgeUrl);
  if (!baseUrl) {
    return {
      online: false,
      reason: "invalid_url",
      url: settings.bridgeUrl,
      version: null,
      sources: 0,
      error: "Bridge URL must be http://127.0.0.1:<port> (1024–65535).",
    };
  }

  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${baseUrl}/v1/health`,
      { method: "GET" },
      timeoutMs
    );
    if (!resp.ok) {
      return {
        online: false,
        reason: "http_error",
        status: resp.status,
        url: baseUrl,
        version: null,
        sources: 0,
        error: `Bridge health returned HTTP ${resp.status}`,
      };
    }
    const data = await readJsonSafe(resp);
    if (!data || data.ok !== true) {
      return {
        online: false,
        reason: "invalid_response",
        url: baseUrl,
        version: null,
        sources: 0,
        error: "Unexpected /v1/health payload",
      };
    }
    const out = {
      online: true,
      reason: "ok",
      url: baseUrl,
      version: data.version || null,
      sources: Number(data.sources || 0),
    };
    if (data.vision !== undefined) out.vision = Boolean(data.vision);
    if (data.has_native_ocr !== undefined) out.hasNativeOcr = Boolean(data.has_native_ocr);
    return out;
  } catch (err) {
    const rawMsg = err?.message || "";
    const friendly =
      !rawMsg || /failed to fetch|load failed|econnrefused|networkerror/i.test(rawMsg)
        ? `Cannot reach ${baseUrl} · 请确认新版桌面端已开启 Settings → Browser Extension`
        : rawMsg;
    return {
      online: false,
      reason: "unreachable",
      url: baseUrl,
      version: null,
      sources: 0,
      error: friendly,
    };
  }
}

async function bridgePost(path, payload, settings, opts = {}) {
  const fetchImpl = opts.fetchImpl || globalThis.fetch;
  const timeoutMs = opts.timeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;
  const baseUrl = sanitizeBridgeUrl(settings.bridgeUrl);
  if (!baseUrl) {
    return { ok: false, kind: "invalid_url", error: "Bridge URL must be http://127.0.0.1:<port>." };
  }
  const headers = { "Content-Type": "application/json" };
  if (settings.bridgeToken) {
    headers.Authorization = `Bearer ${settings.bridgeToken}`;
  }
  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${baseUrl}${path}`,
      {
        method: "POST",
        headers,
        body: JSON.stringify(payload),
      },
      timeoutMs
    );
    const data = await readJsonSafe(resp);
    if (resp.status === 401) {
      return {
        ok: false,
        kind: "auth_error",
        status: 401,
        error: data?.error || "Token rejected (401) · 请核对配对密钥",
      };
    }
    if (resp.status === 403) {
      return {
        ok: false,
        kind: "origin_forbidden",
        status: 403,
        error: data?.error || "Origin rejected (403).",
      };
    }
    if (!resp.ok) {
      return {
        ok: false,
        kind: "http_error",
        status: resp.status,
        error: data?.error || `Bridge returned HTTP ${resp.status}`,
      };
    }
    return { ok: true, data };
  } catch (err) {
    return {
      ok: false,
      kind: "unreachable",
      error: err?.message || "Desktop bridge unreachable",
    };
  }
}

export async function testBridgeConnection(rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const health = await checkBridgeHealth(settings, opts);
  if (!health.online) {
    return { ok: false, stage: "health", health, error: health.error || "Desktop bridge offline" };
  }
  if (!settings.bridgeToken) {
    return {
      ok: false,
      stage: "auth",
      health,
      error: "Bridge running · 请粘贴配对密钥 Pairing token",
    };
  }
  const probe = await bridgePost("/v1/search", { query: "test" }, settings, opts);
  if (!probe.ok) {
    return { ok: false, stage: "auth", health, error: probe.error, kind: probe.kind };
  }
  return {
    ok: true,
    stage: "ready",
    health,
    sources: health.sources,
    version: health.version,
  };
}

async function callMyMemory(trimmed, dir, fetchImpl, timeoutMs) {
  const langpair = `${toMyMemoryCode(dir.source)}|${toMyMemoryCode(dir.target)}`;
  const url = `https://api.mymemory.translated.net/get?q=${encodeURIComponent(
    trimmed
  )}&langpair=${encodeURIComponent(langpair)}`;
  try {
    const resp = await fetchWithTimeout(fetchImpl, url, { method: "GET" }, timeoutMs);
    const data = await readJsonSafe(resp);
    const translated = String(data?.responseData?.translatedText || "").trim();
    if (!resp.ok || !translated) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "error",
        provider: "mymemory",
        provenance: "translation",
        network: "online",
        message: data?.responseDetails || `MyMemory HTTP ${resp.status}`,
      };
    }
    return {
      source: trimmed,
      translation: translated,
      segments: [{ prefix: "", source: trimmed, translation: translated, line_break: false }],
      status: "translated",
      provider: "mymemory",
      provenance: "translation",
      network: "online",
      message: null,
    };
  } catch (err) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "error",
      provider: "mymemory",
      provenance: "translation",
      network: "online",
      message: err?.message || "MyMemory request failed",
    };
  }
}

async function callDeepL(trimmed, dir, apiKey, fetchImpl, timeoutMs) {
  if (!apiKey) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "deepl",
      provenance: "translation",
      network: "offline",
      message: "DeepL API key missing.",
    };
  }
  const endpoint = apiKey.endsWith(":fx")
    ? "https://api-free.deepl.com/v2/translate"
    : "https://api.deepl.com/v2/translate";
  try {
    const body = new URLSearchParams({
      text: trimmed,
      target_lang: toDeepLCode(dir.target),
    }).toString();
    const resp = await fetchWithTimeout(
      fetchImpl,
      endpoint,
      {
        method: "POST",
        headers: {
          Authorization: `DeepL-Auth-Key ${apiKey}`,
          "Content-Type": "application/x-www-form-urlencoded",
        },
        body,
      },
      timeoutMs
    );
    const data = await readJsonSafe(resp);
    const translated = String(data?.translations?.[0]?.text || "").trim();
    if (!resp.ok || !translated) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "error",
        provider: "deepl",
        provenance: "translation",
        network: "online",
        message: data?.message || `DeepL HTTP ${resp.status}`,
      };
    }
    return {
      source: trimmed,
      translation: translated,
      segments: [{ prefix: "", source: trimmed, translation: translated, line_break: false }],
      status: "translated",
      provider: "deepl",
      provenance: "translation",
      network: "online",
      message: null,
    };
  } catch (err) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "error",
      provider: "deepl",
      provenance: "translation",
      network: "online",
      message: err?.message || "DeepL request failed",
    };
  }
}

async function callCustomHttp(trimmed, dir, endpoint, fetchImpl, timeoutMs) {
  const url = String(endpoint || "").trim();
  if (!url.startsWith("http://") && !url.startsWith("https://")) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "custom-http",
      provenance: "translation",
      network: "offline",
      message: "Custom HTTP endpoint missing.",
    };
  }
  const local = isLocalEndpointUrl(url);
  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      url,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          q: trimmed,
          source: dir.source,
          target: dir.target,
          format: "text",
        }),
      },
      timeoutMs
    );
    const data = await readJsonSafe(resp);
    const translated = String(data?.translatedText || data?.translation || "").trim();
    if (!resp.ok || !translated) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "error",
        provider: "custom-http",
        provenance: "translation",
        network: local ? "offline" : "online",
        message: data?.error || `Custom HTTP ${resp.status}`,
      };
    }
    return {
      source: trimmed,
      translation: translated,
      segments: [{ prefix: "", source: trimmed, translation: translated, line_break: false }],
      status: "translated",
      provider: "custom-http",
      provenance: "translation",
      network: local ? "offline" : "online",
      message: null,
    };
  } catch (err) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "error",
      provider: "custom-http",
      provenance: "translation",
      network: local ? "offline" : "online",
      message: err?.message || "Custom HTTP request failed",
    };
  }
}

async function callAiModelTranslate(trimmed, dir, aiModel, fetchImpl, timeoutMs) {
  if (!aiModel?.baseUrl || !aiModel?.model) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "openai-compat",
      provenance: "translation",
      network: "offline",
      message: "AI model base URL or model ID missing.",
    };
  }
  const local = isLocalEndpointUrl(aiModel.baseUrl);
  if (!local && !aiModel.apiKey) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "openai-compat",
      provenance: "translation",
      network: "offline",
      message: "AI model API key missing.",
    };
  }
  const headers = { "Content-Type": "application/json" };
  if (aiModel.apiKey) headers.Authorization = `Bearer ${aiModel.apiKey}`;
  const sourceLabel = langDisplayName(dir.source);
  const targetLabel = langDisplayName(dir.target);
  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${aiModel.baseUrl}/chat/completions`,
      {
        method: "POST",
        headers,
        body: JSON.stringify({
          model: aiModel.model,
          temperature: 0.1,
          messages: [
            {
              role: "system",
              content: `Translate the user's ${sourceLabel} text naturally into ${targetLabel}. Return ONLY the translation.`,
            },
            { role: "user", content: trimmed },
          ],
        }),
      },
      timeoutMs ?? DEFAULT_AI_TIMEOUT_MS
    );
    const data = await readJsonSafe(resp);
    const translated = stripThinkBlocks(data?.choices?.[0]?.message?.content || "").trim();
    if (!resp.ok || !translated) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "error",
        provider: aiModel.name || "openai-compat",
        provenance: "translation",
        network: local ? "offline" : "online",
        message: data?.error?.message || `AI endpoint HTTP ${resp.status}`,
      };
    }
    return {
      source: trimmed,
      translation: translated,
      segments: [{ prefix: "", source: trimmed, translation: translated, line_break: false }],
      status: "translated",
      provider: aiModel.name || "openai-compat",
      provenance: "translation",
      network: local ? "offline" : "online",
      message: null,
    };
  } catch (err) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "error",
      provider: aiModel.name || "openai-compat",
      provenance: "translation",
      network: local ? "offline" : "online",
      message: err?.message || "AI translation failed",
    };
  }
}

/**
 * Resolves the ordered list of candidate standalone translation services:
 * chosen `standaloneDefaultService` first, then remaining enabled providers in user priority order.
 */
export function resolveStandaloneServiceOrder(settings) {
  const s = normalizeSettings(settings);
  const byKey = new Map();
  for (const p of s.standaloneProviders) {
    byKey.set(`provider:${p.id}`, { kind: "provider", item: p });
  }
  if (s.standaloneAiEnabled) {
    for (const m of s.standaloneAiModels) {
      byKey.set(`ai:${m.id}`, { kind: "ai", item: m });
    }
  }

  const ordered = [];
  const used = new Set();
  const def = byKey.get(s.standaloneDefaultService);
  if (def) {
    ordered.push(def);
    used.add(s.standaloneDefaultService);
  }
  for (const p of s.standaloneProviders) {
    const k = `provider:${p.id}`;
    if (p.enabled && !used.has(k)) {
      ordered.push({ kind: "provider", item: p });
      used.add(k);
    }
  }
  return ordered;
}

/**
 * Standalone translation fallback using configured default service + ordered fallbacks.
 */
export async function translateStandalone(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const fetchImpl = opts.fetchImpl || globalThis.fetch;
  const trimmed = String(query || "").trim();

  if (!trimmed || trimmed.length > MAX_QUERY_CHARS) {
    return {
      source: String(query || ""),
      translation: "",
      segments: [],
      status: "invalid_input",
      provider: "none",
      provenance: "translation",
      network: "offline",
      message: "Query is empty or exceeds length limit.",
    };
  }

  const dir = resolveTranslationDirection(trimmed, opts.targetLang || "auto");

  const candidates = resolveStandaloneServiceOrder(settings);
  if (candidates.length === 0) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "none",
      provenance: "translation",
      network: "offline",
      message: "No standalone translation service configured.",
    };
  }

  // Respect standaloneOnlineEnabled: allow local-only endpoints even when online is OFF
  const filtered = settings.standaloneOnlineEnabled
    ? candidates
    : candidates.filter(
        (c) =>
          (c.kind === "ai" && isLocalEndpointUrl(c.item.baseUrl)) ||
          (c.kind === "provider" && c.item.type === "custom-http" && isLocalEndpointUrl(c.item.endpoint))
      );

  if (filtered.length === 0) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "online_disabled",
      provider: "none",
      provenance: "translation",
      network: "offline",
      message: "Desktop offline · Online translation off 桌面端未连接，在线翻译未开启",
    };
  }

  let lastResult = null;
  for (const svc of filtered) {
    let res;
    if (svc.kind === "ai") {
      res = await callAiModelTranslate(trimmed, dir, svc.item, fetchImpl, opts.timeoutMs);
    } else if (svc.item.type === "deepl") {
      res = await callDeepL(trimmed, dir, svc.item.apiKey, fetchImpl, opts.timeoutMs);
    } else if (svc.item.type === "custom-http") {
      res = await callCustomHttp(trimmed, dir, svc.item.endpoint, fetchImpl, opts.timeoutMs);
    } else {
      res = await callMyMemory(trimmed, dir, fetchImpl, opts.timeoutMs);
    }
    if (res.status === "translated") return res;
    lastResult = res;
  }

  return (
    lastResult || {
      source: trimmed,
      translation: "",
      segments: [],
      status: "error",
      provider: "none",
      provenance: "translation",
      network: "offline",
      message: "Standalone translation failed.",
    }
  );
}

/**
 * Unified Hybrid Lookup (never invokes AI automatically for dictionary supplements, D-03).
 */
export async function hybridLookup(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const trimmed = String(query || "").trim();
  const mode = opts.mode || "auto";

  if (!trimmed) {
    return {
      mode: "none",
      status: "invalid_input",
      bridgeOnline: false,
      query: "",
      hits: [],
      hidden_hits: 0,
      source_errors: [],
      translation: null,
      message: "Query is empty.",
    };
  }

  if (settings.bridgeEnabled) {
    const wantSentenceOnly = mode === "sentence" || (mode === "auto" && isSentenceQuery(trimmed));

    if (wantSentenceOnly) {
      const trRes = await bridgePost(
        "/v1/translate",
        { query: trimmed, force_sentence: true },
        settings,
        opts
      );
      if (trRes.ok) {
        return {
          mode: "bridge",
          status: "ok",
          bridgeOnline: true,
          query: trimmed,
          hits: [],
          hidden_hits: 0,
          source_errors: [],
          translation: trRes.data?.translation || null,
          tokens: trRes.data?.tokens || [],
        };
      }
      if (trRes.kind === "auth_error" || trRes.kind === "origin_forbidden") {
        return {
          mode: "bridge",
          status: trRes.kind,
          bridgeOnline: true,
          query: trimmed,
          hits: [],
          hidden_hits: 0,
          source_errors: [],
          translation: null,
          message: trRes.error,
        };
      }
    } else {
      const searchRes = await bridgePost("/v1/search", { query: trimmed }, settings, opts);
      if (searchRes.ok) {
        const hits = Array.isArray(searchRes.data?.hits) ? searchRes.data.hits : [];
        const hidden_hits = Number(searchRes.data?.hidden_hits || 0);
        const source_errors = Array.isArray(searchRes.data?.source_errors)
          ? searchRes.data.source_errors
          : [];

        let translation = null;
        let tokens = [];
        const hasDirectHit = hits.some(
          (h) => h.match_kind === "exact" || h.match_kind === "inflection"
        );
        const isMultiWord = trimmed.split(/\s+/).length >= 2;
        if (mode === "auto" && isMultiWord && !hasDirectHit && opts.includeTranslation !== false) {
          const trRes = await bridgePost(
            "/v1/translate",
            { query: trimmed, force_sentence: true },
            settings,
            opts
          );
          if (trRes.ok) {
            translation = trRes.data?.translation || null;
            tokens = trRes.data?.tokens || [];
          }
        }
        return {
          mode: "bridge",
          status: "ok",
          bridgeOnline: true,
          query: trimmed,
          hits,
          hidden_hits,
          source_errors,
          translation,
          tokens,
        };
      }
      if (searchRes.kind === "auth_error" || searchRes.kind === "origin_forbidden") {
        return {
          mode: "bridge",
          status: searchRes.kind,
          bridgeOnline: true,
          query: trimmed,
          hits: [],
          hidden_hits: 0,
          source_errors: [],
          translation: null,
          message: searchRes.error,
        };
      }
    }
  }

  const tr = await translateStandalone(trimmed, settings, opts);
  return {
    mode: "standalone",
    status: tr.status === "translated" ? "ok" : tr.status,
    bridgeOnline: false,
    query: trimmed,
    hits: [],
    hidden_hits: 0,
    source_errors: [],
    translation: tr,
    tokens: [],
    message: tr.message,
  };
}

export async function hybridTranslate(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const trimmed = String(query || "").trim();
  const forceSentence = opts.forceSentence !== false;

  if (settings.bridgeEnabled) {
    const res = await bridgePost(
      "/v1/translate",
      { query: trimmed, force_sentence: forceSentence },
      settings,
      opts
    );
    if (res.ok) {
      return {
        mode: "bridge",
        bridgeOnline: true,
        is_sentence: Boolean(res.data?.is_sentence),
        tokens: res.data?.tokens || [],
        translation: res.data?.translation || null,
      };
    }
    if (res.kind === "auth_error" || res.kind === "origin_forbidden") {
      return {
        mode: "bridge",
        bridgeOnline: true,
        status: res.kind,
        translation: null,
        message: res.error,
      };
    }
  }

  const tr = await translateStandalone(trimmed, settings, opts);
  return {
    mode: "standalone",
    bridgeOnline: false,
    is_sentence: true,
    tokens: [],
    translation: tr,
  };
}

export async function hybridTranslateBatch(items, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const concurrency = Math.max(1, Math.min(4, Number(opts.concurrency || 3)));
  const list = Array.isArray(items) ? items : [];
  const results = new Array(list.length);
  let cursor = 0;
  let fatalError = null;

  async function worker() {
    while (true) {
      if (fatalError) return;
      const idx = cursor++;
      if (idx >= list.length) return;
      const item = list[idx];
      const text = String(item?.text || "").trim();
      if (!text) {
        results[idx] = { id: item?.id, ok: false, status: "invalid_input", translation: "" };
        continue;
      }
      const res = await hybridTranslate(text, settings, {
        ...opts,
        forceSentence: true,
      });
      if (res.status === "auth_error" || res.status === "origin_forbidden") {
        fatalError = {
          status: res.status,
          message: res.message || "Desktop bridge authentication failed.",
        };
        results[idx] = {
          id: item?.id,
          ok: false,
          status: res.status,
          message: fatalError.message,
          translation: "",
        };
        return;
      }
      const tr = res.translation;
      if (tr?.status === "translated" && tr.translation) {
        results[idx] = {
          id: item?.id,
          ok: true,
          status: "translated",
          translation: tr.translation,
          provider: tr.provider,
          network: tr.network,
          mode: res.mode,
        };
      } else {
        const st = tr?.status || "error";
        const msg = tr?.message || `Translation failed (${st})`;
        if (st === "online_disabled" || st === "not_configured" || st === "offline_unavailable") {
          fatalError = { status: st, message: msg };
        }
        results[idx] = {
          id: item?.id,
          ok: false,
          status: st,
          message: msg,
          translation: "",
          provider: tr?.provider || "none",
          network: tr?.network || "offline",
          mode: res.mode,
        };
      }
    }
  }

  const workerCount = Math.min(concurrency, list.length);
  await Promise.all(Array.from({ length: workerCount }, () => worker()));

  return {
    results: results.filter(Boolean),
    fatalError,
  };
}

function stripThinkBlocks(text) {
  return String(text || "").replace(/<think>[\s\S]*?<\/think>/gi, "");
}

export function parseAiMarkdownSections(text, fallbackTask = "term") {
  const cleaned = stripThinkBlocks(text).trim();
  if (!cleaned) return [];
  const sections = [];
  let title = "";
  let summary = "";
  let items = [];

  const flush = () => {
    if (summary || items.length > 0) {
      sections.push({
        task: fallbackTask,
        title: title || "AI Supplement",
        summary,
        items,
        notes: "",
      });
    }
    title = "";
    summary = "";
    items = [];
  };

  for (const rawLine of cleaned.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line === "---") continue;
    const heading = line.match(/^#{1,3}\s+(.+)$/);
    if (heading) {
      flush();
      title = heading[1].trim().replace(/^\*+|\*+$/g, "");
      continue;
    }
    const bullet = line.match(/^[-*•]\s+(.+)$/);
    if (bullet) {
      const item = bullet[1].trim().replace(/\*\*/g, "");
      if (item) items.push(item);
      continue;
    }
    const plain = line.replace(/\*\*/g, "");
    if (!summary) summary = plain;
    else items.push(plain);
  }
  flush();
  return sections;
}

function pickStandaloneAiModel(settings, profileId = null) {
  const models = settings.standaloneAiModels || [];
  if (!settings.standaloneAiEnabled || models.length === 0) return null;
  if (profileId) {
    const direct = models.find((m) => m.id === profileId);
    if (direct) return direct;
  }
  if (settings.standaloneDefaultService?.startsWith("ai:")) {
    const defId = settings.standaloneDefaultService.slice(3);
    const defModel = models.find((m) => m.id === defId);
    if (defModel) return defModel;
  }
  return models[0];
}

/**
 * Manual-only AI supplement (D-03). Refuses to execute unless `params.explicitUserAction === true`.
 */
export async function hybridAskAi(params, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const fetchImpl = opts.fetchImpl || globalThis.fetch;
  const query = String(params?.query || "").trim();
  const tasks =
    Array.isArray(params?.tasks) && params.tasks.length > 0 ? params.tasks : ["term"];
  const context = params?.context ? String(params.context).trim() : null;
  const profileId = params?.profileId ?? null;

  if (params?.explicitUserAction !== true) {
    return {
      mode: "blocked",
      status: "blocked_auto_ai",
      provenance: "ai-supplement",
      profile_name: "",
      model: "",
      tasks,
      output: null,
      message: "AI supplement requires explicit user click (D-03).",
      cached: false,
    };
  }

  if (!query) {
    return {
      mode: "none",
      status: "invalid_input",
      provenance: "ai-supplement",
      profile_name: "",
      model: "",
      tasks,
      output: null,
      message: "Query is empty.",
      cached: false,
    };
  }

  if (settings.bridgeEnabled) {
    const res = await bridgePost(
      "/v1/ai",
      { tasks, query, context, profile_id: profileId },
      settings,
      { ...opts, timeoutMs: opts.timeoutMs ?? DEFAULT_AI_TIMEOUT_MS }
    );
    if (res.ok && res.data) {
      return { mode: "bridge", bridgeOnline: true, ...res.data };
    }
    if (res.kind === "auth_error" || res.kind === "origin_forbidden") {
      return {
        mode: "bridge",
        bridgeOnline: true,
        status: res.kind,
        provenance: "ai-supplement",
        profile_name: "Desktop Bridge",
        model: "",
        tasks,
        output: null,
        message: res.error,
        cached: false,
      };
    }
  }

  const aiModel = pickStandaloneAiModel(settings, profileId);
  if (!aiModel || !aiModel.baseUrl || !aiModel.model) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "ai-supplement",
      profile_name: "Standalone AI",
      model: "",
      tasks,
      output: null,
      message: "Enable Standalone AI and add a model in Options.",
      cached: false,
    };
  }

  const local = isLocalEndpointUrl(aiModel.baseUrl);
  if (!local && !aiModel.apiKey) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "ai-supplement",
      profile_name: aiModel.name || "Standalone AI",
      model: aiModel.model,
      tasks,
      output: null,
      message: "Standalone AI API key missing.",
      cached: false,
    };
  }

  const headers = { "Content-Type": "application/json" };
  if (aiModel.apiKey) headers.Authorization = `Bearer ${aiModel.apiKey}`;
  const userPrompt = context
    ? `Target: ${query}\nContext: ${context}\nTasks: ${tasks.join(", ")}`
    : `Target: ${query}\nTasks: ${tasks.join(", ")}`;

  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${aiModel.baseUrl}/chat/completions`,
      {
        method: "POST",
        headers,
        body: JSON.stringify({
          model: aiModel.model,
          temperature: 0.2,
          messages: [
            {
              role: "system",
              content:
                "You are a concise bilingual (English/Chinese) dictionary supplement assistant. Output short Markdown sections (## Heading, concise summary line, and 2-4 bullet points).",
            },
            { role: "user", content: userPrompt },
          ],
        }),
      },
      opts.timeoutMs ?? DEFAULT_AI_TIMEOUT_MS
    );
    const data = await readJsonSafe(resp);
    const content = data?.choices?.[0]?.message?.content || "";
    if (!resp.ok || !content.trim()) {
      return {
        mode: "standalone",
        bridgeOnline: false,
        status: "error",
        provenance: "ai-supplement",
        profile_name: aiModel.name || "Standalone AI",
        model: aiModel.model,
        tasks,
        output: null,
        message: data?.error?.message || `AI endpoint HTTP ${resp.status}`,
        cached: false,
      };
    }
    const sections = parseAiMarkdownSections(content, tasks[0]);
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "ok",
      provenance: "ai-supplement",
      profile_name: aiModel.name || "Standalone AI",
      model: aiModel.model,
      tasks,
      output: { sections },
      message: null,
      cached: false,
    };
  } catch (err) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "error",
      provenance: "ai-supplement",
      profile_name: aiModel.name || "Standalone AI",
      model: aiModel.model,
      tasks,
      output: null,
      message: err?.message || "Standalone AI request failed",
      cached: false,
    };
  }
}

export async function fetchStandaloneAiModels({ baseUrl, apiKey = "" } = {}, opts = {}) {
  const fetchImpl = opts.fetchImpl ?? globalThis.fetch;
  const trimmedUrl = String(baseUrl || "").trim().replace(/\/+$/, "");
  if (!trimmedUrl) {
    return { ok: false, error: "Base URL is required." };
  }
  let parsed;
  try {
    parsed = new URL(trimmedUrl);
  } catch {
    return { ok: false, error: "Invalid Base URL." };
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return { ok: false, error: "Base URL must use http:// or https://." };
  }

  const key = String(apiKey || "").trim();
  const isLocal = isLocalEndpointUrl(trimmedUrl);
  if (!key && !isLocal) {
    return { ok: false, error: "API Key is required for remote endpoints." };
  }

  const headers = { Accept: "application/json" };
  if (key) headers.Authorization = `Bearer ${key}`;

  function extractIds(data) {
    const rawList = Array.isArray(data)
      ? data
      : Array.isArray(data?.data)
        ? data.data
        : Array.isArray(data?.models)
          ? data.models
          : [];
    const seen = new Set();
    const out = [];
    for (const item of rawList) {
      let id = typeof item === "string" ? item : String(item?.id || item?.name || "").trim();
      if (!id) continue;
      if (id.startsWith("models/")) id = id.slice("models/".length);
      if (!seen.has(id)) {
        seen.add(id);
        out.push(id);
      }
    }
    return out.sort((a, b) => a.localeCompare(b));
  }

  let primaryError = "";
  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${trimmedUrl}/models`,
      { method: "GET", headers },
      opts.timeoutMs ?? 12000
    );
    const data = await readJsonSafe(resp);
    if (resp.ok) {
      const models = extractIds(data);
      if (models.length > 0 || !isLocal) {
        return { ok: true, models };
      }
    } else {
      const apiMsg =
        data?.error?.message ||
        (Array.isArray(data) && data[0]?.error?.message) ||
        `HTTP ${resp.status}`;
      primaryError = apiMsg;
    }
  } catch (err) {
    primaryError = err?.message || "Network error";
  }

  // Local Ollama fallback: GET <origin>/api/tags
  if (isLocal) {
    try {
      const resp = await fetchWithTimeout(
        fetchImpl,
        `${parsed.origin}/api/tags`,
        { method: "GET", headers: { Accept: "application/json" } },
        opts.timeoutMs ?? 6000
      );
      const data = await readJsonSafe(resp);
      if (resp.ok) {
        const models = extractIds(data);
        if (models.length > 0) return { ok: true, models };
      }
    } catch {
      // Fall through to primaryError
    }
  }

  return { ok: false, error: primaryError || "No models returned." };
}

const MAX_PHOTO_DATA_URL_BYTES = 6 * 1024 * 1024;

function parseVlmPhotoOutput(rawText) {
  const cleaned = stripThinkBlocks(String(rawText || "")).trim();
  if (!cleaned) return { detected_lang: "", segments: [] };

  // Strip optional ```json ... ``` markdown fences
  const fenceMatch = cleaned.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenceMatch ? fenceMatch[1].trim() : cleaned;
  const start = candidate.indexOf("{");
  const end = candidate.lastIndexOf("}");
  if (start >= 0 && end > start) {
    try {
      const parsed = JSON.parse(candidate.slice(start, end + 1));
      if (Array.isArray(parsed?.segments) && parsed.segments.length > 0) {
        const segments = parsed.segments
          .map((seg) => ({
            prefix: String(seg?.prefix || ""),
            source: String(seg?.source || "").trim(),
            translation: String(seg?.translation || "").trim(),
            line_break: seg?.line_break !== false,
            kind: String(seg?.kind || "paragraph"),
            bbox: Array.isArray(seg?.bbox) && seg.bbox.length === 4 ? seg.bbox : null,
          }))
          .filter((s) => s.source || s.translation);
        if (segments.length > 0) {
          return {
            detected_lang: String(parsed.detected_lang || ""),
            segments,
          };
        }
      }
    } catch {
      // Fall through to plain-text fallback
    }
  }

  return {
    detected_lang: "",
    segments: [
      {
        prefix: "",
        source: "",
        translation: cleaned,
        line_break: true,
        kind: "paragraph",
        bbox: null,
      },
    ],
  };
}

export async function hybridTranslatePhoto(params, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const fetchImpl = opts.fetchImpl || globalThis.fetch;

  if (!params || params.explicitUserAction !== true) {
    return {
      mode: "blocked",
      bridgeOnline: false,
      status: "blocked",
      provenance: "vision-blocked",
      profile_name: "",
      model: "",
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: "Photo translation requires an explicit user click (D-03).",
      cached: false,
    };
  }

  const imageDataUrl = String(params.imageDataUrl || "").trim();
  if (!imageDataUrl.startsWith("data:image/")) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "error",
      provenance: "vision-error",
      profile_name: "",
      model: "",
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: "Invalid image data URL.",
      cached: false,
    };
  }
  if (imageDataUrl.length > MAX_PHOTO_DATA_URL_BYTES) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "error",
      provenance: "vision-error",
      profile_name: "",
      model: "",
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: "Image exceeds 6 MiB limit.",
      cached: false,
    };
  }

  const targetLang = isSupportedTargetLang(params.targetLang)
    ? params.targetLang
    : "auto";
  const engine = params.engine && params.engine !== "auto" ? String(params.engine) : null;

  // 1. Prefer Desktop Bridge POST /v1/vision when enabled & online
  if (settings.bridgeEnabled) {
    const res = await bridgePost(
      "/v1/vision",
      {
        image_data_url: imageDataUrl,
        target_lang: targetLang,
        engine,
        profile_id: params.profileId ?? null,
      },
      settings,
      { ...opts, timeoutMs: opts.timeoutMs ?? DEFAULT_AI_TIMEOUT_MS }
    );
    if (res.ok && res.data) {
      return {
        mode: "bridge",
        bridgeOnline: true,
        ...res.data,
      };
    }
    if (res.kind === "auth_error" || res.kind === "origin_forbidden") {
      return {
        mode: "bridge",
        bridgeOnline: false,
        status: res.kind,
        provenance: "bridge-error",
        profile_name: "",
        model: "",
        detected_lang: "",
        segments: [],
        source_text: "",
        translation_text: "",
        message: res.error,
        cached: false,
      };
    }
  }

  // 2. Standalone Multimodal AI fallback
  const aiModel = pickStandaloneAiModel(settings, params.profileId ?? null);
  if (!aiModel || !aiModel.baseUrl || !aiModel.model) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "vlm",
      profile_name: "Standalone VLM",
      model: "",
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: isMobileDevice()
        ? "Enable a Standalone AI vision model in Options."
        : "Connect Desktop App or enable a Standalone AI vision model in Options.",
      cached: false,
    };
  }

  const local = isLocalEndpointUrl(aiModel.baseUrl);
  if (!local && !aiModel.apiKey) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "vlm",
      profile_name: aiModel.name || "Standalone VLM",
      model: aiModel.model,
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: "Standalone AI API key missing.",
      cached: false,
    };
  }

  const targetHint =
    targetLang !== "auto"
      ? langDisplayName(targetLang)
      : "auto (translate foreign text such as English/German/Russian/Japanese/Korean to Simplified Chinese, or Chinese to English)";

  const headers = { "Content-Type": "application/json" };
  if (aiModel.apiKey) headers.Authorization = `Bearer ${aiModel.apiKey}`;

  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${aiModel.baseUrl}/chat/completions`,
      {
        method: "POST",
        headers,
        body: JSON.stringify({
          model: aiModel.model,
          temperature: 0.1,
          messages: [
            {
              role: "system",
              content:
                'You are a precise OCR and multilingual (EN / RU / ZH) photo translator. Extract all visible text blocks in natural reading order and translate each block into the target language. Output ONLY valid JSON with schema: {"detected_lang":"en|ru|zh","segments":[{"source":"...","translation":"...","kind":"heading|paragraph|list|caption|code"}]}',
            },
            {
              role: "user",
              content: [
                { type: "text", text: `Extract and translate all text in this image. Target language: ${targetHint}.` },
                { type: "image_url", image_url: { url: imageDataUrl } },
              ],
            },
          ],
        }),
      },
      opts.timeoutMs ?? DEFAULT_AI_TIMEOUT_MS
    );
    const data = await readJsonSafe(resp);
    const content = data?.choices?.[0]?.message?.content || "";
    if (!resp.ok || !content.trim()) {
      return {
        mode: "standalone",
        bridgeOnline: false,
        status: "error",
        provenance: "vlm",
        profile_name: aiModel.name || "Standalone VLM",
        model: aiModel.model,
        detected_lang: "",
        segments: [],
        source_text: "",
        translation_text: "",
        message: data?.error?.message || `Vision AI HTTP ${resp.status}`,
        cached: false,
      };
    }

    const parsed = parseVlmPhotoOutput(content);
    const source_text = parsed.segments.map((s) => s.source).filter(Boolean).join("\n");
    const translation_text = parsed.segments.map((s) => s.translation).filter(Boolean).join("\n");
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "ok",
      provenance: "vlm",
      profile_name: aiModel.name || "Standalone VLM",
      model: aiModel.model,
      detected_lang: parsed.detected_lang,
      segments: parsed.segments,
      source_text,
      translation_text,
      message: null,
      cached: false,
    };
  } catch (err) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "error",
      provenance: "vlm",
      profile_name: aiModel.name || "Standalone VLM",
      model: aiModel.model,
      detected_lang: "",
      segments: [],
      source_text: "",
      translation_text: "",
      message: err?.message || "Standalone Vision AI request failed.",
      cached: false,
    };
  }
}

export async function openInDesktop(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const trimmed = String(query || "").trim();
  if (!trimmed) {
    return { ok: false, error: "Query is empty." };
  }
  if (!settings.bridgeEnabled) {
    return { ok: false, error: "Desktop bridge is disabled." };
  }
  const res = await bridgePost("/v1/open", { query: trimmed }, settings, opts);
  if (!res.ok) {
    return { ok: false, kind: res.kind, error: res.error };
  }
  return { ok: true };
}
