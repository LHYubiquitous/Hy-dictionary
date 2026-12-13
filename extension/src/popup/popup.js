/**
 * Hy-dictionary Toolbar Popup script.
 * - Calls `sidePanel.open({ windowId })` synchronously inside the user click gesture (Chrome MV3 rule).
 * - Provides 1-click floating ball restore/toggle + full-page bilingual translation toggle.
 */
(function () {
  "use strict";

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    getExt,
    sendMessage,
    isMobileDevice,
    formatShortcut,
    isHostBlocked,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const isMobile = typeof isMobileDevice === "function" && isMobileDevice();

  const ext = getExt();
  const PENDING_SIDEPANEL_QUERY_KEY = "hy_sidepanel_pending_query";

  const bridgeBadge = document.getElementById("bridge-badge");
  const bridgeDot = document.getElementById("bridge-dot");
  const bridgeLabel = document.getElementById("bridge-label");
  const openSidepanelBtn = document.getElementById("open-sidepanel");
  const openOptionsBtn = document.getElementById("open-options");
  const queryMode = document.getElementById("query-mode");
  const queryInput = document.getElementById("query-input");
  const searchBtn = document.getElementById("search-btn");
  const translatePageBtn = document.getElementById("translate-page-btn");
  const fabToggleBtn = document.getElementById("fab-toggle-btn");
  const siteToggleBtn = document.getElementById("site-toggle");
  const statusLine = document.getElementById("status-line");
  const desktopBar = document.getElementById("desktop-bar");
  const openDesktopBtn = document.getElementById("open-desktop");
  const resultsEl = document.getElementById("results");
  const aiPanel = document.getElementById("ai-panel");
  const aiTask = document.getElementById("ai-task");
  const askAiBtn = document.getElementById("ask-ai-btn");
  const aiResult = document.getElementById("ai-result");

  let settings = null;
  let currentHost = "";
  let activeTabId = null;
  let activeWindowId = null;
  let currentFabState = "visible";
  let currentQuery = "";
  let lookupSeq = 0;
  let aiSeq = 0;
  let isComposing = false;

  function autoGrow() {
    const baseMin = isMobile ? 44 : 34;
    queryInput.style.height = "auto";
    const h = Math.min(110, Math.max(baseMin, queryInput.scrollHeight));
    queryInput.style.height = `${h}px`;
    queryInput.style.overflowY = h >= 110 ? "auto" : "hidden";
  }

  function renderHealth(health) {
    const online = Boolean(health?.online);
    bridgeDot.classList.toggle("online", online);
    if (online) {
      const n = Number(health.sources || 0);
      bridgeLabel.textContent = `Desktop · ${n}`;
    } else if (health?.reason === "disabled") {
      bridgeLabel.textContent = "Standalone";
    } else {
      bridgeLabel.textContent = "Desktop Offline";
    }
  }

  async function refreshHealth(force = false) {
    bridgeLabel.textContent = "Checking…";
    const resp = await sendMessage({ type: "HY_HEALTH", force });
    if (resp?.ok) renderHealth(resp.health);
    else bridgeLabel.textContent = "Offline";
  }

  function renderSiteToggle() {
    if (!currentHost || !settings) {
      siteToggleBtn.classList.add("hy-hidden");
      return;
    }
    const blocked = isHostBlocked(currentHost, settings.blockedSites);
    siteToggleBtn.classList.remove("hy-hidden");
    siteToggleBtn.textContent = blocked ? `Resume ${currentHost}` : `Pause ${currentHost}`;
  }

  function renderPageTranslateBtn(active) {
    if (!translatePageBtn) return;
    if (isMobile) {
      translatePageBtn.title = active ? "Restore original" : "Translate full page";
      translatePageBtn.textContent = active ? "Restore 还原原文" : "Translate 整页翻译";
      translatePageBtn.classList.toggle("hy-btn-primary", !active);
      return;
    }
    const sc = settings?.shortcuts?.translatePage
      ? formatShortcut(settings.shortcuts.translatePage)
      : formatShortcut({ altKey: true, code: "KeyT" });
    translatePageBtn.title = sc;
    translatePageBtn.textContent = active ? "Restore 还原原文" : `Translate 整页 (${sc})`;
    translatePageBtn.classList.toggle("hy-btn-primary", !active);
  }

  function renderFabToggleBtn() {
    if (!fabToggleBtn) return;
    fabToggleBtn.textContent = currentFabState === "hidden" ? "悬浮球隐藏" : "悬浮球显示";
  }

  async function sendToActiveTab(payload, opts = { frameId: 0 }) {
    if (!activeTabId || !ext?.tabs?.sendMessage) return null;
    try {
      if (globalThis.browser?.tabs?.sendMessage) {
        try {
          return await globalThis.browser.tabs.sendMessage(activeTabId, payload, opts);
        } catch {
          if (opts && Object.keys(opts).length > 0) {
            return await globalThis.browser.tabs.sendMessage(activeTabId, payload);
          }
          return null;
        }
      }
      return await new Promise((resolve) => {
        ext.tabs.sendMessage(activeTabId, payload, opts, (resp) => {
          if (ext.runtime?.lastError) resolve(null);
          else resolve(resp || null);
        });
      });
    } catch {
      return null;
    }
  }

  async function detectActiveTab() {
    try {
      const tabs = await ext?.tabs?.query?.({ active: true, currentWindow: true });
      const tab = Array.isArray(tabs) ? tabs[0] : null;
      if (tab) {
        activeTabId = tab.id ?? null;
        activeWindowId = tab.windowId ?? null;
      }
      if (!activeWindowId && ext?.windows?.getCurrent) {
        const win = await ext.windows.getCurrent();
        activeWindowId = win?.id ?? null;
      }
      if (!tab?.url) return;
      const u = new URL(tab.url);
      if (u.protocol === "http:" || u.protocol === "https:") {
        currentHost = u.hostname.toLowerCase();
        renderSiteToggle();
        const st = await sendToActiveTab({ type: "HY_GET_PAGE_TRANSLATE_STATE" });
        if (st?.ok) {
          renderPageTranslateBtn(Boolean(st.active));
          if (st.fabState) {
            currentFabState = st.fabState;
            renderFabToggleBtn();
          }
        }
      } else {
        translatePageBtn.disabled = true;
      }
    } catch {
      // Ignore restricted tab URLs
    }
  }

  async function loadSettings() {
    const resp = await sendMessage({ type: "HY_GET_SETTINGS" });
    if (resp?.ok && resp.settings) {
      settings = resp.settings;
      currentFabState = settings.immersiveFabState || "visible";
      renderSiteToggle();
      renderPageTranslateBtn(false);
      renderFabToggleBtn();
    }
  }

  async function runLookup() {
    const q = queryInput.value.trim();
    if (!q) return;
    currentQuery = q;
    const seq = ++lookupSeq;
    aiSeq += 1;

    resultsEl.replaceChildren();
    aiResult.replaceChildren();
    aiResult.classList.add("hy-hidden");
    aiPanel.classList.remove("hy-hidden");
    desktopBar.classList.add("hy-hidden");
    statusLine.textContent = "Looking up…";

    const resp = await sendMessage({
      type: "HY_LOOKUP",
      query: q,
      mode: queryMode.value || "auto",
    });
    if (seq !== lookupSeq) return;

    if (!resp?.ok || !resp.result) {
      statusLine.textContent = resp?.error || "Lookup failed.";
      return;
    }

    const res = resp.result;
    if (res.bridgeOnline) desktopBar.classList.remove("hy-hidden");

    if (res.status === "auth_error" || res.status === "origin_forbidden") {
      statusLine.textContent = res.message || "Authentication failed.";
      const optBtn = el(document, "button", "hy-btn hy-btn-sm", "Options 设置");
      optBtn.type = "button";
      optBtn.addEventListener("click", () => sendMessage({ type: "HY_OPEN_OPTIONS" }));
      resultsEl.appendChild(optBtn);
      return;
    }

    if (res.translation) {
      const trEl = renderTranslationBlock(document, res.translation, {
        bilingual: true,
        onOpenOptions: () => sendMessage({ type: "HY_OPEN_OPTIONS" }),
      });
      if (trEl) resultsEl.appendChild(trEl);
    }

    const hits = Array.isArray(res.hits) ? res.hits : [];
    hits.forEach((hit, idx) => {
      resultsEl.appendChild(renderHitCard(document, hit, { collapsed: idx > 0, senseLimit: 4 }));
    });

    if (hits.length > 0) {
      const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : "";
      statusLine.textContent = `${hits.length} result${hits.length === 1 ? "" : "s"}${hidden}`;
    } else if (res.translation) {
      statusLine.textContent = res.mode === "bridge" ? "Desktop" : "Standalone";
    } else {
      statusLine.textContent = res.message || `No result for “${q}”.`;
    }
  }

  bridgeBadge.addEventListener("click", () => refreshHealth(true));
  openOptionsBtn.addEventListener("click", () => {
    const req = sendMessage({ type: "HY_OPEN_OPTIONS" });
    if (isMobile) {
      req.finally(() => window.close());
    }
  });

  // CRITICAL: Call `ext.sidePanel.open({ windowId })` synchronously inside the user gesture!
  openSidepanelBtn.addEventListener("click", () => {
    const q = queryInput.value.trim() || currentQuery;
    if (q && ext?.storage?.local?.set) {
      try {
        ext.storage.local.set({ [PENDING_SIDEPANEL_QUERY_KEY]: q })?.catch?.(() => {});
      } catch {
        // Ignore storage write errors on restricted contexts
      }
    }
    if (!isMobile && ext?.sidePanel?.open && activeWindowId != null) {
      try {
        const opened = ext.sidePanel.open({ windowId: activeWindowId });
        if (opened && typeof opened.then === "function") {
          opened
            .then(() => window.close())
            .catch(() => {
              sendMessage({ type: "HY_OPEN_SIDEPANEL", query: q }).finally(() => window.close());
            });
          return;
        }
        window.close();
        return;
      } catch {
        // Fall through to background window/tab fallback
      }
    }
    sendMessage({ type: "HY_OPEN_SIDEPANEL", query: q }).finally(() => window.close());
  });

  openDesktopBtn.addEventListener("click", async () => {
    if (!currentQuery) return;
    openDesktopBtn.disabled = true;
    const r = await sendMessage({ type: "HY_OPEN_DESKTOP", query: currentQuery });
    openDesktopBtn.textContent = r?.ok ? "Opened ✓" : "Desktop Offline";
    setTimeout(() => {
      openDesktopBtn.textContent = "Open in Desktop ↗";
      openDesktopBtn.disabled = false;
    }, 1500);
  });

  translatePageBtn.addEventListener("click", async () => {
    const resp = await sendToActiveTab({ type: "HY_TOGGLE_PAGE_TRANSLATE" });
    if (resp?.ok) {
      renderPageTranslateBtn(Boolean(resp.active));
      statusLine.textContent = resp.active ? "Translating 翻译中…" : "Restored 已还原";
    } else {
      statusLine.textContent = "Allow site access & refresh 请授权网页访问或刷新";
    }
  });

  // One-click floating ball show / hide toggle right from Popup
  fabToggleBtn.addEventListener("click", async () => {
    const nextState = currentFabState === "hidden" ? "visible" : "hidden";
    const res = await sendMessage({
      type: "HY_UPDATE_UI_PREFS",
      patch: { immersiveFabState: nextState },
    });
    if (res?.ok && res.config) {
      currentFabState = res.config.immersiveFabState;
      if (settings) settings.immersiveFabState = currentFabState;
    } else {
      currentFabState = nextState;
    }
    if (nextState === "visible") {
      await sendToActiveTab({ type: "HY_SHOW_FAB" });
      statusLine.textContent = "悬浮球已显示";
    } else {
      statusLine.textContent = "悬浮球已隐藏";
    }
    renderFabToggleBtn();
  });

  siteToggleBtn.addEventListener("click", async () => {
    if (!settings || !currentHost) return;
    const blocked = isHostBlocked(currentHost, settings.blockedSites);
    const nextSites = blocked
      ? (settings.blockedSites || []).filter((rule) => !isHostBlocked(currentHost, [rule]))
      : [...(settings.blockedSites || []), currentHost];
    const resp = await sendMessage({
      type: "HY_SAVE_SETTINGS",
      settings: { ...settings, blockedSites: nextSites },
    });
    if (resp?.ok && resp.settings) {
      settings = resp.settings;
      renderSiteToggle();
    }
  });

  askAiBtn.addEventListener("click", async () => {
    if (!currentQuery) return;
    const cur = ++aiSeq;
    askAiBtn.disabled = true;
    askAiBtn.textContent = "Thinking…";
    aiResult.classList.remove("hy-hidden");
    aiResult.replaceChildren(el(document, "div", "hy-muted-msg", "Requesting AI…"));

    const resp = await sendMessage({
      type: "HY_ASK_AI",
      query: currentQuery,
      tasks: [aiTask.value || "term"],
      context: null,
      explicitUserAction: true,
    });
    if (cur !== aiSeq) return;
    askAiBtn.disabled = false;
    askAiBtn.textContent = "Ask AI";
    aiResult.replaceChildren();
    if (resp?.ok && resp.result) {
      aiResult.appendChild(renderAiBlock(document, resp.result));
    } else {
      aiResult.appendChild(el(document, "div", "hy-muted-msg", resp?.error || "AI request failed."));
    }
  });

  searchBtn.addEventListener("click", runLookup);
  queryInput.addEventListener("input", autoGrow);
  queryInput.addEventListener("compositionstart", () => { isComposing = true; });
  queryInput.addEventListener("compositionend", () => { isComposing = false; });
  queryInput.addEventListener("keydown", (ev) => {
    if (ev.isComposing || isComposing || ev.keyCode === 229) return;
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      runLookup();
    }
  });

  if (!isMobile) {
    refreshHealth(false);
  }
  loadSettings();
  detectActiveTab();
  if (!isMobile) {
    queryInput.focus();
  }
})();
