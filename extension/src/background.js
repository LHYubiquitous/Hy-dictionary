/**
 * Hy-dictionary MV3 Service Worker (Chromium + Safari Web Extension compatible).
 *
 * All network requests (`127.0.0.1` loopback bridge or opt-in standalone APIs)
 * are executed strictly here — never directly from webpage content scripts.
 * Pairing tokens and standalone API keys are never returned to page content scripts.
 */

import {
  DEFAULT_SETTINGS,
  checkBridgeHealth,
  fetchStandaloneAiModels,
  hybridAskAi,
  hybridLookup,
  hybridTranslate,
  hybridTranslateBatch,
  hybridTranslatePhoto,
  isSupportedTargetLang,
  normalizeImmersiveStyle,
  normalizeSettings,
  openInDesktop,
  testBridgeConnection,
} from "./api.js";

const SETTINGS_STORAGE_KEY = "hy_extension_settings";
const PENDING_SIDEPANEL_QUERY_KEY = "hy_sidepanel_pending_query";
const CONTEXT_MENU_ID = "hy-lookup-selection";
const HEALTH_CACHE_TTL_MS = 5000;

export function getExtensionApi() {
  return globalThis.browser ?? globalThis.chrome ?? null;
}

export function isPrivilegedExtensionSender(sender, extRuntimeId = null) {
  if (!sender) return false;
  // Messages from popup, sidepanel, or options page do not carry a web `sender.tab`
  // or carry an extension-scheme URL matching this extension's ID.
  const url = String(sender.url || "");
  const isExtScheme =
    url.startsWith("chrome-extension://") ||
    url.startsWith("safari-web-extension://") ||
    url.startsWith("moz-extension://");
  if (!isExtScheme) return false;
  if (extRuntimeId && sender.id && sender.id !== extRuntimeId) return false;
  return true;
}

export function pickPublicConfig(settings) {
  const s = normalizeSettings(settings);
  return {
    bridgeEnabled: s.bridgeEnabled,
    standaloneOnlineEnabled: s.standaloneOnlineEnabled,
    triggers: s.triggers,
    triggerMode: s.triggerMode,
    blockedSites: s.blockedSites,
    shortcuts: s.shortcuts,
    immersiveFabState: s.immersiveFabState,
    immersiveFabAutoShrink: s.immersiveFabAutoShrink,
    immersiveFabEnabled: s.immersiveFabEnabled,
    immersiveDisplayMode: s.immersiveDisplayMode,
    immersiveTargetLang: s.immersiveTargetLang,
    immersiveStyle: s.immersiveStyle,
    selectionTranslateDisplay: s.selectionTranslateDisplay,
    popoverMaxHits: s.popoverMaxHits,
  };
}

export function createBackgroundController({
  loadSettings,
  saveSettings,
  fetchImpl = globalThis.fetch,
  extRuntimeId = null,
  onHealthUpdate = null,
  onOpenOptions = null,
  onOpenSidePanel = null,
  onBroadcastTab = null,
  now = () => Date.now(),
}) {
  let cachedHealth = null;
  let cachedHealthAt = 0;

  async function getSettings() {
    const raw = await loadSettings();
    return normalizeSettings(raw);
  }

  async function getHealth(force = false) {
    const t = now();
    if (!force && cachedHealth && t - cachedHealthAt < HEALTH_CACHE_TTL_MS) {
      return cachedHealth;
    }
    const settings = await getSettings();
    const health = await checkBridgeHealth(settings, { fetchImpl });
    cachedHealth = health;
    cachedHealthAt = t;
    if (onHealthUpdate) {
      try {
        await onHealthUpdate(health);
      } catch {
        // Ignore badge/UI errors in headless or restricted contexts.
      }
    }
    return health;
  }

  async function handleMessage(message, sender = null) {
    if (!message || typeof message.type !== "string") {
      return { ok: false, error: "Invalid message payload" };
    }
    const privileged = isPrivilegedExtensionSender(sender, extRuntimeId);

    switch (message.type) {
      case "HY_HEALTH": {
        const health = await getHealth(Boolean(message.force));
        return { ok: true, health };
      }

      case "HY_GET_PUBLIC_CONFIG": {
        const settings = await getSettings();
        return { ok: true, config: pickPublicConfig(settings) };
      }

      case "HY_GET_SETTINGS": {
        if (!privileged) {
          return { ok: false, error: "Forbidden: settings access requires extension context" };
        }
        const settings = await getSettings();
        return { ok: true, settings };
      }

      case "HY_SAVE_SETTINGS": {
        if (!privileged) {
          return { ok: false, error: "Forbidden: saving settings requires extension context" };
        }
        const next = normalizeSettings(message.settings);
        await saveSettings(next);
        cachedHealth = null;
        cachedHealthAt = 0;
        const health = await getHealth(true);
        return { ok: true, settings: next, health };
      }

      case "HY_UPDATE_UI_PREFS": {
        // Safe non-secret UI preferences editable from webpage floating ball mini-popover
        // (e.g. display mode, target language, floating ball visible/minimized/hidden, site block).
        const current = await getSettings();
        const patch = message.patch || {};
        const next = { ...current };
        if (["visible", "minimized", "hidden"].includes(patch.immersiveFabState)) {
          next.immersiveFabState = patch.immersiveFabState;
          next.immersiveFabEnabled = patch.immersiveFabState !== "hidden";
        }
        if (typeof patch.immersiveFabAutoShrink === "boolean") {
          next.immersiveFabAutoShrink = patch.immersiveFabAutoShrink;
        }
        if (["bilingual", "translated"].includes(patch.immersiveDisplayMode)) {
          next.immersiveDisplayMode = patch.immersiveDisplayMode;
        }
        if (isSupportedTargetLang(patch.immersiveTargetLang)) {
          next.immersiveTargetLang = patch.immersiveTargetLang;
        }
        if (patch.immersiveStyle && typeof patch.immersiveStyle === "object") {
          next.immersiveStyle = normalizeImmersiveStyle({
            ...(current.immersiveStyle || {}),
            ...patch.immersiveStyle,
          });
        }
        if (["inline", "popover"].includes(patch.selectionTranslateDisplay)) {
          next.selectionTranslateDisplay = patch.selectionTranslateDisplay;
        }
        if (typeof patch.addBlockedHost === "string" && patch.addBlockedHost.trim()) {
          const h = patch.addBlockedHost.trim().toLowerCase();
          if (!next.blockedSites.includes(h)) {
            next.blockedSites = [...next.blockedSites, h];
          }
        }
        const saved = normalizeSettings(next);
        await saveSettings(saved);
        return { ok: true, config: pickPublicConfig(saved) };
      }

      case "HY_TEST_BRIDGE": {
        if (!privileged) {
          return { ok: false, error: "Forbidden: bridge test requires extension context" };
        }
        const current = await getSettings();
        const candidate = normalizeSettings({
          ...current,
          ...(message.override || {}),
        });
        const result = await testBridgeConnection(candidate, { fetchImpl });
        return result;
      }

      case "HY_FETCH_AI_MODELS": {
        if (!privileged) {
          return { ok: false, error: "Forbidden: model fetch requires extension context" };
        }
        return await fetchStandaloneAiModels(
          { baseUrl: message.baseUrl, apiKey: message.apiKey },
          { fetchImpl }
        );
      }

      case "HY_LOOKUP": {
        const settings = await getSettings();
        const result = await hybridLookup(message.query, settings, {
          fetchImpl,
          mode: message.mode || "auto",
          includeTranslation: message.includeTranslation !== false,
        });
        return { ok: true, result };
      }

      case "HY_TRANSLATE": {
        const settings = await getSettings();
        const result = await hybridTranslate(message.query, settings, {
          fetchImpl,
          forceSentence: message.forceSentence !== false,
          targetLang: message.targetLang || settings.immersiveTargetLang || "auto",
        });
        return { ok: true, result };
      }

      case "HY_TRANSLATE_BATCH": {
        const settings = await getSettings();
        const batch = await hybridTranslateBatch(message.items, settings, {
          fetchImpl,
          targetLang: message.targetLang || settings.immersiveTargetLang || "auto",
          concurrency: message.concurrency || 3,
        });
        return { ok: true, ...batch };
      }

      case "HY_ASK_AI": {
        const settings = await getSettings();
        const result = await hybridAskAi(
          {
            query: message.query,
            tasks: message.tasks,
            context: message.context,
            profileId: message.profileId ?? null,
            explicitUserAction: message.explicitUserAction === true,
          },
          settings,
          { fetchImpl }
        );
        return { ok: true, result };
      }

      case "HY_TRANSLATE_PHOTO": {
        const settings = await getSettings();
        const result = await hybridTranslatePhoto(
          {
            imageDataUrl: message.imageDataUrl,
            targetLang: message.targetLang || "auto",
            engine: message.engine || "auto",
            profileId: message.profileId ?? null,
            explicitUserAction: message.explicitUserAction === true,
          },
          settings,
          { fetchImpl }
        );
        return { ok: true, result };
      }

      case "HY_OPEN_DESKTOP": {
        const settings = await getSettings();
        return await openInDesktop(message.query, settings, { fetchImpl });
      }

      case "HY_SYNC_TAB_TRANSLATION": {
        const tabId = message.tabId ?? sender?.tab?.id;
        if (tabId != null && onBroadcastTab) {
          await onBroadcastTab(tabId, {
            type: "HY_SET_PAGE_TRANSLATE",
            active: Boolean(message.active),
          });
          return { ok: true, active: Boolean(message.active) };
        }
        return { ok: false, error: "Active tab unavailable" };
      }

      case "HY_TOGGLE_TAB_TRANSLATION": {
        const tabId = message.tabId ?? sender?.tab?.id;
        if (tabId != null && onBroadcastTab) {
          await onBroadcastTab(tabId, { type: "HY_TOGGLE_PAGE_TRANSLATE" }, { topFrameOnly: true });
          return { ok: true };
        }
        return { ok: false, error: "Active tab unavailable" };
      }

      case "HY_OPEN_OPTIONS": {
        if (onOpenOptions) {
          await onOpenOptions();
          return { ok: true };
        }
        return { ok: false, error: "Options page unavailable" };
      }

      case "HY_OPEN_SIDEPANEL": {
        if (onOpenSidePanel) {
          await onOpenSidePanel(String(message.query || "").trim(), sender);
          return { ok: true };
        }
        return { ok: false, error: "Side panel unavailable" };
      }

      default:
        return { ok: false, error: `Unknown message type: ${message.type}` };
    }
  }

  return {
    handleMessage,
    getHealth,
    invalidateHealthCache() {
      cachedHealth = null;
      cachedHealthAt = 0;
    },
  };
}

function attachBrowserRuntime() {
  const ext = getExtensionApi();
  if (!ext?.runtime?.onMessage) return;

  async function loadSettings() {
    const res = await ext.storage.local.get(SETTINGS_STORAGE_KEY);
    return normalizeSettings(res?.[SETTINGS_STORAGE_KEY] || DEFAULT_SETTINGS);
  }

  async function saveSettings(next) {
    await ext.storage.local.set({ [SETTINGS_STORAGE_KEY]: normalizeSettings(next) });
  }

  async function updateActionBadge(health) {
    if (!ext.action?.setBadgeText) return;
    try {
      if (health?.online || health?.reason === "disabled") {
        await ext.action.setBadgeText({ text: "" });
      } else {
        await ext.action.setBadgeBackgroundColor?.({ color: "#6b7280" });
        await ext.action.setBadgeText({ text: "·" });
      }
    } catch {
      // Badge APIs may be restricted on iOS Safari.
    }
  }

  const controller = createBackgroundController({
    loadSettings,
    saveSettings,
    extRuntimeId: ext.runtime.id || null,
    onHealthUpdate: updateActionBadge,
    onOpenOptions: async () => {
      if (ext.runtime?.openOptionsPage) {
        try {
          await ext.runtime.openOptionsPage();
          return;
        } catch {
          // Fall through to tab fallback (e.g. iOS Safari)
        }
      }
      if (ext.tabs?.create && ext.runtime?.getURL) {
        await ext.tabs.create({ url: ext.runtime.getURL("src/options/options.html") });
      }
    },
    onBroadcastTab: async (tabId, payload, opts = {}) => {
      if (!ext.tabs?.sendMessage) return;
      try {
        if (opts.topFrameOnly) {
          try {
            await ext.tabs.sendMessage(tabId, payload, { frameId: 0 });
            return;
          } catch {
            // Safari / restricted contexts may reject the frameId options overload;
            // non-top frames ignore top-frame-only messages cleanly.
          }
        }
        await ext.tabs.sendMessage(tabId, payload);
      } catch {
        // Ignore frames that do not host a content script
      }
    },
    onOpenSidePanel: async (query, sender) => {
      if (query) {
        await ext.storage.local.set({ [PENDING_SIDEPANEL_QUERY_KEY]: query });
      }
      if (ext.sidePanel?.open) {
        let windowId = sender?.tab?.windowId;
        if (!windowId && ext.windows?.getLastFocused) {
          try {
            const win = await ext.windows.getLastFocused();
            windowId = win?.id;
          } catch {
            // Fall through
          }
        }
        if (windowId) {
          try {
            await ext.sidePanel.open({ windowId });
            return;
          } catch {
            // Fall through to window/tab fallback
          }
        }
      }
      // Fallback window/tab for Safari (macOS popup window -> iOS Safari tab)
      const url = ext.runtime.getURL("src/sidepanel/sidepanel.html");
      if (ext.windows?.create) {
        try {
          await ext.windows.create({ url, type: "popup", width: 440, height: 700 });
          return;
        } catch {
          // iOS Safari does not support popup windows; fall back to opening a tab.
        }
      }
      if (ext.tabs?.create) {
        await ext.tabs.create({ url });
      }
    },
  });

  const isPromiseBrowser = Boolean(globalThis.browser?.runtime?.onMessage);
  ext.runtime.onMessage.addListener((message, sender, sendResponse) => {
    const promise = controller
      .handleMessage(message, sender)
      .catch((err) => ({ ok: false, error: err?.message || String(err) }));
    if (isPromiseBrowser) {
      return promise;
    }
    promise.then((res) => sendResponse(res));
    return true;
  });

  const setupContextMenu = async () => {
    if (!ext.contextMenus?.create) return;
    try {
      if (ext.contextMenus.removeAll) {
        await new Promise((resolve) => {
          let settled = false;
          const done = () => {
            if (!settled) {
              settled = true;
              resolve();
            }
          };
          const maybePromise = ext.contextMenus.removeAll(done);
          if (maybePromise && typeof maybePromise.then === "function") {
            maybePromise.then(done, done);
          }
        });
      }
      ext.contextMenus.create({
        id: CONTEXT_MENU_ID,
        title: 'Look up "%s" in Hy-dictionary',
        contexts: ["selection"],
      });
    } catch {
      // Context menus may be restricted on some mobile Safari contexts.
    }
  };

  ext.runtime.onInstalled?.addListener(() => {
    setupContextMenu();
    controller.getHealth(true).catch(() => {});
  });

  ext.runtime.onStartup?.addListener(() => {
    controller.getHealth(true).catch(() => {});
  });

  ext.contextMenus?.onClicked?.addListener((info, tab) => {
    if (info.menuItemId !== CONTEXT_MENU_ID) return;
    const text = String(info.selectionText || "").trim();
    if (!text || !tab?.id) return;
    ext.tabs?.sendMessage?.(tab.id, { type: "HY_SHOW_LOOKUP", query: text }).catch?.(() => {});
  });
}

attachBrowserRuntime();
