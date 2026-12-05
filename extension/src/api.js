/**
 * Unified Hybrid API client for the Hy-dictionary browser extension.
 *
 * Priority order:
 *   1. Local desktop loopback bridge (`http://127.0.0.1:<port>`) when enabled and reachable.
 *      Provides offline MDX/MDD structured entries + raw fallback, offline Argos/Ollama
 *      sentence translation, and desktop AI profiles without duplicating keys.
 *   2. Standalone fallback when desktop is closed or bridge is disabled.
 *      - Online translation is strictly opt-in (`standaloneOnlineEnabled: false` by default, D-003).
 *      - AI supplement is strictly manual-only (`explicitUserAction === true`, D-03).
 *      - Provenance is always preserved (`dictionary` vs `translation` vs `ai-supplement`).
 */

export const DEFAULT_BRIDGE_URL = "http://127.0.0.1:18423";
export const DEFAULT_HEALTH_TIMEOUT_MS = 1200;
export const DEFAULT_REQUEST_TIMEOUT_MS = 15000;
export const DEFAULT_AI_TIMEOUT_MS = 60000;
export const MAX_QUERY_CHARS = 12000;

export const DEFAULT_SETTINGS = Object.freeze({
  bridgeEnabled: true,
  bridgeUrl: DEFAULT_BRIDGE_URL,
  bridgeToken: "",
  // Standalone fallback (opt-in only per D-003)
  standaloneOnlineEnabled: false,
  standaloneProvider: "mymemory", // "mymemory" | "deepl" | "openai-compat"
  standaloneDeeplKey: "",
  standaloneAiBaseUrl: "https://api.openai.com/v1",
  standaloneAiApiKey: "",
  standaloneAiModel: "",
  // Interaction & site preferences
  triggerMode: "icon", // "icon" | "shortcut" | "instant"
  blockedSites: [],
  // Immersive full-page bilingual translation (EXT-08)
  immersiveFabEnabled: true,
  immersiveDisplayMode: "bilingual", // "bilingual" | "translated"
  immersiveTargetLang: "auto", // "auto" | "zh" | "en"
});

export function normalizeSettings(raw = {}) {
  const merged = { ...DEFAULT_SETTINGS, ...(raw || {}) };
  merged.bridgeEnabled = Boolean(merged.bridgeEnabled);
  merged.bridgeUrl = String(merged.bridgeUrl || DEFAULT_BRIDGE_URL).trim();
  merged.bridgeToken = String(merged.bridgeToken || "").trim();
  merged.standaloneOnlineEnabled = Boolean(merged.standaloneOnlineEnabled);
  if (!["mymemory", "deepl", "openai-compat"].includes(merged.standaloneProvider)) {
    merged.standaloneProvider = "mymemory";
  }
  merged.standaloneDeeplKey = String(merged.standaloneDeeplKey || "").trim();
  merged.standaloneAiBaseUrl = String(
    merged.standaloneAiBaseUrl || DEFAULT_SETTINGS.standaloneAiBaseUrl
  )
    .trim()
    .replace(/\/+$/, "");
  merged.standaloneAiApiKey = String(merged.standaloneAiApiKey || "").trim();
  merged.standaloneAiModel = String(merged.standaloneAiModel || "").trim();
  if (!["icon", "shortcut", "instant"].includes(merged.triggerMode)) {
    merged.triggerMode = "icon";
  }
  merged.blockedSites = Array.isArray(merged.blockedSites)
    ? merged.blockedSites.map((s) => String(s).trim().toLowerCase()).filter(Boolean)
    : [];
  merged.immersiveFabEnabled = merged.immersiveFabEnabled !== false;
  if (!["bilingual", "translated"].includes(merged.immersiveDisplayMode)) {
    merged.immersiveDisplayMode = "bilingual";
  }
  if (!["auto", "zh", "en"].includes(merged.immersiveTargetLang)) {
    merged.immersiveTargetLang = "auto";
  }
  return merged;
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

export function isPrimarilyChinese(text) {
  let cjk = 0;
  let alpha = 0;
  for (const ch of String(text || "")) {
    const code = ch.codePointAt(0);
    if (code >= 0x4e00 && code <= 0x9fff) cjk += 1;
    else if ((code >= 65 && code <= 90) || (code >= 97 && code <= 122)) alpha += 1;
  }
  return cjk > 0 && cjk * 2 >= alpha;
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

/**
 * Checks whether the local desktop Hy-dictionary bridge is running.
 * Calls unauthenticated `GET /v1/health` with a short timeout.
 */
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
      error: "Bridge URL must be http://127.0.0.1:<port> (port 1024–65535).",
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
    return {
      online: true,
      reason: "ok",
      url: baseUrl,
      version: data.version || null,
      sources: Number(data.sources || 0),
    };
  } catch (err) {
    const rawMsg = err?.message || "";
    const friendly =
      !rawMsg || /failed to fetch|load failed|econnrefused|networkerror/i.test(rawMsg)
        ? `Could not connect to ${baseUrl} — ensure the latest Hy-dictionary desktop app is running and Settings → Browser Extension is enabled.`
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
        error: data?.error || "Desktop bridge rejected pairing token (401).",
      };
    }
    if (resp.status === 403) {
      return {
        ok: false,
        kind: "origin_forbidden",
        status: 403,
        error: data?.error || "Desktop bridge rejected request origin (403).",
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

/**
 * Verifies both reachability and token authentication against the desktop bridge.
 */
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
      error: "Desktop bridge is running, but no pairing token is configured.",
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

/**
 * Standalone online translation fallback (used only when desktop bridge is offline/disabled
 * AND the user has explicitly opted in via `standaloneOnlineEnabled`).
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

  if (!settings.standaloneOnlineEnabled) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "online_disabled",
      provider: "none",
      provenance: "translation",
      network: "offline",
      message:
        "Desktop Hy-dictionary is offline and standalone online translation is disabled (opt-in required in Options).",
    };
  }

  const targetOverride = opts.targetLang;
  const zhToEn =
    targetOverride === "en"
      ? true
      : targetOverride === "zh"
        ? false
        : isPrimarilyChinese(trimmed);
  const sourceLang = zhToEn ? "zh" : "en";
  const targetLang = zhToEn ? "en" : "zh";

  if (settings.standaloneProvider === "mymemory") {
    const langpair = zhToEn ? "zh-CN|en" : "en|zh-CN";
    const url = `https://api.mymemory.translated.net/get?q=${encodeURIComponent(
      trimmed
    )}&langpair=${encodeURIComponent(langpair)}`;
    try {
      const resp = await fetchWithTimeout(fetchImpl, url, { method: "GET" }, opts.timeoutMs);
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
          message: data?.responseDetails || `MyMemory returned HTTP ${resp.status}`,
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

  if (settings.standaloneProvider === "deepl") {
    if (!settings.standaloneDeeplKey) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "not_configured",
        provider: "deepl",
        provenance: "translation",
        network: "offline",
        message: "DeepL API key is not configured in extension Options.",
      };
    }
    const endpoint = settings.standaloneDeeplKey.endsWith(":fx")
      ? "https://api-free.deepl.com/v2/translate"
      : "https://api.deepl.com/v2/translate";
    try {
      const body = new URLSearchParams({
        text: trimmed,
        target_lang: zhToEn ? "EN" : "ZH",
      }).toString();
      const resp = await fetchWithTimeout(
        fetchImpl,
        endpoint,
        {
          method: "POST",
          headers: {
            Authorization: `DeepL-Auth-Key ${settings.standaloneDeeplKey}`,
            "Content-Type": "application/x-www-form-urlencoded",
          },
          body,
        },
        opts.timeoutMs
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
          message: data?.message || `DeepL returned HTTP ${resp.status}`,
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

  // OpenAI-compatible standalone translation
  if (!settings.standaloneAiBaseUrl || !settings.standaloneAiModel) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "openai-compat",
      provenance: "translation",
      network: "offline",
      message: "Configure Standalone OpenAI-compatible Base URL and Model in extension Options.",
    };
  }
  const local = isLocalEndpointUrl(settings.standaloneAiBaseUrl);
  if (!local && !settings.standaloneAiApiKey) {
    return {
      source: trimmed,
      translation: "",
      segments: [],
      status: "not_configured",
      provider: "openai-compat",
      provenance: "translation",
      network: "offline",
      message: "API key is required for non-local OpenAI-compatible endpoints.",
    };
  }
  const headers = { "Content-Type": "application/json" };
  if (settings.standaloneAiApiKey) {
    headers.Authorization = `Bearer ${settings.standaloneAiApiKey}`;
  }
  const targetLabel = targetLang === "zh" ? "Simplified Chinese" : "English";
  const sourceLabel = sourceLang === "zh" ? "Chinese" : "English";
  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${settings.standaloneAiBaseUrl}/chat/completions`,
      {
        method: "POST",
        headers,
        body: JSON.stringify({
          model: settings.standaloneAiModel,
          temperature: 0.1,
          messages: [
            {
              role: "system",
              content: `Translate the user's ${sourceLabel} text accurately and naturally into ${targetLabel}. Return ONLY the translation with no extra commentary.`,
            },
            { role: "user", content: trimmed },
          ],
        }),
      },
      opts.timeoutMs ?? DEFAULT_AI_TIMEOUT_MS
    );
    const data = await readJsonSafe(resp);
    const translated = stripThinkBlocks(data?.choices?.[0]?.message?.content || "").trim();
    if (!resp.ok || !translated) {
      return {
        source: trimmed,
        translation: "",
        segments: [],
        status: "error",
        provider: "openai-compat",
        provenance: "translation",
        network: local ? "offline" : "online",
        message: data?.error?.message || `Translation endpoint returned HTTP ${resp.status}`,
      };
    }
    return {
      source: trimmed,
      translation: translated,
      segments: [{ prefix: "", source: trimmed, translation: translated, line_break: false }],
      status: "translated",
      provider: "openai-compat",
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
      provider: "openai-compat",
      provenance: "translation",
      network: local ? "offline" : "online",
      message: err?.message || "Standalone translation failed",
    };
  }
}

/**
 * Unified Hybrid Lookup:
 * - Tries desktop loopback bridge first (`/v1/search`, plus `/v1/translate` for sentences or
 *   multi-word phrases without direct dictionary hits).
 * - Falls back cleanly to standalone translation when desktop is offline/disabled.
 * - NEVER invokes AI automatically (D-03).
 */
export async function hybridLookup(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const trimmed = String(query || "").trim();
  const mode = opts.mode || "auto"; // "auto" | "word" | "sentence"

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
      // unreachable -> fall through to standalone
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
      // unreachable or invalid_url -> fall through to standalone
    }
  }

  // Standalone fallback (desktop offline or bridge disabled)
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

/**
 * Unified Hybrid Translation:
 * - Tries desktop loopback bridge (`/v1/translate`) first when enabled.
 * - Falls back cleanly to standalone translation when desktop is offline/disabled.
 */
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

/**
 * Translates a batch of page paragraphs with bounded concurrency for EXT-08 immersive translation.
 * Aborts remaining items immediately on fatal config/auth errors (`online_disabled`, `auth_error`,
 * `origin_forbidden`, `not_configured`) so the user sees one clear notice instead of repeated errors.
 */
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

/**
 * Manual-only AI supplement (D-03).
 * Refuses to execute unless `params.explicitUserAction === true`.
 * Prefers desktop bridge (`/v1/ai`) when online; falls back to standalone OpenAI-compatible API.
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
      message: "AI supplement can only run after an explicit user click (D-03).",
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
    // unreachable -> fall through to standalone
  }

  // Standalone AI fallback
  if (!settings.standaloneAiBaseUrl || !settings.standaloneAiModel) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "ai-supplement",
      profile_name: "Standalone AI",
      model: "",
      tasks,
      output: null,
      message:
        "Desktop bridge is offline and no Standalone AI model is configured in extension Options.",
      cached: false,
    };
  }

  const local = isLocalEndpointUrl(settings.standaloneAiBaseUrl);
  if (!local && !settings.standaloneAiApiKey) {
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "not_configured",
      provenance: "ai-supplement",
      profile_name: "Standalone AI",
      model: settings.standaloneAiModel,
      tasks,
      output: null,
      message: "Standalone AI API key is missing in extension Options.",
      cached: false,
    };
  }

  const headers = { "Content-Type": "application/json" };
  if (settings.standaloneAiApiKey) {
    headers.Authorization = `Bearer ${settings.standaloneAiApiKey}`;
  }
  const userPrompt = context
    ? `Target: ${query}\nContext: ${context}\nTasks: ${tasks.join(", ")}`
    : `Target: ${query}\nTasks: ${tasks.join(", ")}`;

  try {
    const resp = await fetchWithTimeout(
      fetchImpl,
      `${settings.standaloneAiBaseUrl}/chat/completions`,
      {
        method: "POST",
        headers,
        body: JSON.stringify({
          model: settings.standaloneAiModel,
          temperature: 0.2,
          messages: [
            {
              role: "system",
              content:
                "You are a concise bilingual (English/Chinese) dictionary supplement assistant. Output short Markdown sections (## Heading, concise summary line, and 2-4 bullet points). Clearly note this is AI-generated explanation, not dictionary authority.",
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
        profile_name: "Standalone AI",
        model: settings.standaloneAiModel,
        tasks,
        output: null,
        message: data?.error?.message || `AI endpoint returned HTTP ${resp.status}`,
        cached: false,
      };
    }
    const sections = parseAiMarkdownSections(content, tasks[0]);
    return {
      mode: "standalone",
      bridgeOnline: false,
      status: "ok",
      provenance: "ai-supplement",
      profile_name: "Standalone AI",
      model: settings.standaloneAiModel,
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
      profile_name: "Standalone AI",
      model: settings.standaloneAiModel,
      tasks,
      output: null,
      message: err?.message || "Standalone AI request failed",
      cached: false,
    };
  }
}

/**
 * Focuses the desktop Hy-dictionary app and opens `query` in a new desktop tab.
 */
export async function openInDesktop(query, rawSettings, opts = {}) {
  const settings = normalizeSettings(rawSettings);
  const trimmed = String(query || "").trim();
  if (!trimmed) {
    return { ok: false, error: "Query is empty." };
  }
  if (!settings.bridgeEnabled) {
    return { ok: false, error: "Desktop bridge is disabled in extension Options." };
  }
  const res = await bridgePost("/v1/open", { query: trimmed }, settings, opts);
  if (!res.ok) {
    return { ok: false, kind: res.kind, error: res.error };
  }
  return { ok: true };
}
