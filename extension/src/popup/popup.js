/**
 * Hy-dictionary Toolbar Popup script (EXT-04).
 * Uses `background.js` for all network requests and `shared.js` for safe textContent-only rendering.
 */
(function () {
  "use strict";

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    getExt,
    sendMessage,
    isHostBlocked,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const ext = getExt();

  const bridgeBadge = document.getElementById("bridge-badge");
  const bridgeDot = document.getElementById("bridge-dot");
  const bridgeLabel = document.getElementById("bridge-label");
  const openSidepanelBtn = document.getElementById("open-sidepanel");
  const openOptionsBtn = document.getElementById("open-options");
  const queryMode = document.getElementById("query-mode");
  const queryInput = document.getElementById("query-input");
  const searchBtn = document.getElementById("search-btn");
  const translatePageBtn = document.getElementById("translate-page-btn");
  const quickTrigger = document.getElementById("quick-trigger");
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
  let currentQuery = "";
  let lookupSeq = 0;
  let aiSeq = 0;
  let isComposing = false;

  function autoGrow() {
    queryInput.style.height = "34px";
    const h = Math.min(110, Math.max(34, queryInput.scrollHeight));
    queryInput.style.height = `${h}px`;
    queryInput.style.overflowY = h >= 110 ? "auto" : "hidden";
  }

  function renderHealth(health) {
    const online = Boolean(health?.online);
    bridgeDot.classList.toggle("online", online);
    if (online) {
      const n = Number(health.sources || 0);
      bridgeLabel.textContent = `Desktop · ${n} dict${n === 1 ? "" : "s"}`;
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
    siteToggleBtn.textContent = blocked ? `Resume on ${currentHost}` : `Pause on ${currentHost}`;
    siteToggleBtn.title = blocked
      ? `${currentHost} is excluded from selection lookup`
      : `Exclude ${currentHost} from webpage selection lookup`;
  }

  function renderPageTranslateBtn(active) {
    if (!translatePageBtn) return;
    translatePageBtn.textContent = active ? "Restore Original" : "Translate Page";
    translatePageBtn.classList.toggle("hy-btn-primary", !active);
  }

  async function sendToActiveTab(payload) {
    if (!activeTabId || !ext?.tabs?.sendMessage) return null;
    try {
      if (globalThis.browser?.tabs?.sendMessage) {
        return await globalThis.browser.tabs.sendMessage(activeTabId, payload);
      }
      return await new Promise((resolve) => {
        ext.tabs.sendMessage(activeTabId, payload, (resp) => {
          if (ext.runtime?.lastError) resolve(null);
          else resolve(resp || null);
        });
      });
    } catch {
      return null;
    }
  }

  async function detectActiveTabHost() {
    try {
      const tabs = await ext?.tabs?.query?.({ active: true, currentWindow: true });
      const tab = Array.isArray(tabs) ? tabs[0] : null;
      if (!tab?.url) return;
      activeTabId = tab.id ?? null;
      const u = new URL(tab.url);
      if (u.protocol === "http:" || u.protocol === "https:") {
        currentHost = u.hostname.toLowerCase();
        renderSiteToggle();
        const st = await sendToActiveTab({ type: "HY_GET_PAGE_TRANSLATE_STATE" });
        if (st?.ok) renderPageTranslateBtn(Boolean(st.active));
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
      quickTrigger.value = settings.triggerMode || "icon";
      renderSiteToggle();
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
    if (res.bridgeOnline) {
      desktopBar.classList.remove("hy-hidden");
    }

    if (res.status === "auth_error" || res.status === "origin_forbidden") {
      statusLine.textContent = res.message || "Bridge authentication failed. Check Options.";
      const optBtn = el(document, "button", "hy-btn hy-btn-sm", "Open Extension Options");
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
      statusLine.textContent = `${hits.length} dictionary result${hits.length === 1 ? "" : "s"}${hidden}`;
    } else if (res.translation) {
      statusLine.textContent = res.mode === "bridge" ? "Desktop translation" : "Standalone mode";
    } else {
      statusLine.textContent = res.message || `No result for “${q}”.`;
    }
  }

  bridgeBadge.addEventListener("click", () => refreshHealth(true));
  openOptionsBtn.addEventListener("click", () => sendMessage({ type: "HY_OPEN_OPTIONS" }));

  openSidepanelBtn.addEventListener("click", async () => {
    const q = queryInput.value.trim() || currentQuery;
    await sendMessage({ type: "HY_OPEN_SIDEPANEL", query: q });
    window.close();
  });

  openDesktopBtn.addEventListener("click", async () => {
    if (!currentQuery) return;
    openDesktopBtn.disabled = true;
    const r = await sendMessage({ type: "HY_OPEN_DESKTOP", query: currentQuery });
    openDesktopBtn.textContent = r?.ok ? "Opened in Desktop ✓" : "Desktop Offline";
    setTimeout(() => {
      openDesktopBtn.textContent = "Open in Desktop ↗";
      openDesktopBtn.disabled = false;
    }, 1500);
  });

  translatePageBtn.addEventListener("click", async () => {
    const resp = await sendToActiveTab({ type: "HY_TOGGLE_PAGE_TRANSLATE" });
    if (resp?.ok) {
      renderPageTranslateBtn(Boolean(resp.active));
      statusLine.textContent = resp.active
        ? "Translating page (bilingual EN ↔ ZH)…"
        : "Original webpage restored.";
    } else {
      statusLine.textContent = "Reload the webpage to enable page translation on this tab.";
    }
  });

  quickTrigger.addEventListener("change", async () => {
    if (!settings) return;
    const next = { ...settings, triggerMode: quickTrigger.value };
    const resp = await sendMessage({ type: "HY_SAVE_SETTINGS", settings: next });
    if (resp?.ok && resp.settings) {
      settings = resp.settings;
    }
  });

  siteToggleBtn.addEventListener("click", async () => {
    if (!settings || !currentHost) return;
    const blocked = isHostBlocked(currentHost, settings.blockedSites);
    let nextSites;
    if (blocked) {
      nextSites = (settings.blockedSites || []).filter(
        (rule) => !isHostBlocked(currentHost, [rule])
      );
    } else {
      nextSites = [...(settings.blockedSites || []), currentHost];
    }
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
    aiResult.replaceChildren(el(document, "div", "hy-muted-msg", "Requesting manual AI supplement…"));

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

  refreshHealth(false);
  loadSettings();
  detectActiveTabHost();
  queryInput.focus();
})();
