/**
 * Hy-dictionary Side Panel workspace (EXT-04).
 * Full bilingual dictionary + sentence + manual multi-task AI panel.
 */
(function () {
  "use strict";

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    getExt,
    sendMessage,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const ext = getExt();
  const HISTORY_KEY = "hy_extension_recent_queries";
  const PENDING_QUERY_KEY = "hy_sidepanel_pending_query";

  const bridgeBadge = document.getElementById("bridge-badge");
  const bridgeDot = document.getElementById("bridge-dot");
  const bridgeLabel = document.getElementById("bridge-label");
  const openDesktopBtn = document.getElementById("open-desktop");
  const openOptionsBtn = document.getElementById("open-options");
  const queryMode = document.getElementById("query-mode");
  const queryInput = document.getElementById("query-input");
  const searchBtn = document.getElementById("search-btn");
  const clearBtn = document.getElementById("clear-btn");
  const historyStrip = document.getElementById("history-strip");
  const statusLine = document.getElementById("status-line");
  const resultsEl = document.getElementById("results");
  const aiPanel = document.getElementById("ai-panel");
  const aiChips = document.getElementById("ai-chips");
  const askAiBtn = document.getElementById("ask-ai-btn");
  const aiResult = document.getElementById("ai-result");

  let currentQuery = "";
  let lookupSeq = 0;
  let aiSeq = 0;
  let isComposing = false;
  let recentQueries = [];

  function autoGrow() {
    queryInput.style.height = "auto";
    const next = Math.min(140, Math.max(44, queryInput.scrollHeight));
    queryInput.style.height = `${next}px`;
    queryInput.style.overflowY = queryInput.scrollHeight > 140 ? "auto" : "hidden";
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

  function renderHistory() {
    historyStrip.replaceChildren();
    if (!recentQueries.length) {
      historyStrip.classList.add("hy-hidden");
      return;
    }
    historyStrip.classList.remove("hy-hidden");
    for (const item of recentQueries) {
      const chip = el(document, "button", "history-chip", item);
      chip.type = "button";
      chip.title = item;
      chip.addEventListener("click", () => {
        queryInput.value = item;
        autoGrow();
        runLookup();
      });
      historyStrip.appendChild(chip);
    }
  }

  async function loadHistory() {
    try {
      const res = await ext?.storage?.local?.get?.(HISTORY_KEY);
      if (Array.isArray(res?.[HISTORY_KEY])) {
        recentQueries = res[HISTORY_KEY].slice(0, 12);
        renderHistory();
      }
    } catch {
      // Ignore storage errors
    }
  }

  async function recordRecent(q) {
    recentQueries = [q, ...recentQueries.filter((x) => x !== q)].slice(0, 12);
    renderHistory();
    try {
      await ext?.storage?.local?.set?.({ [HISTORY_KEY]: recentQueries });
    } catch {
      // Ignore
    }
  }

  function getSelectedAiTasks() {
    const checked = [...aiChips.querySelectorAll('input[type="checkbox"]:checked')].map(
      (cb) => cb.value
    );
    return checked.length > 0 ? checked : ["term"];
  }

  async function runLookup() {
    const q = queryInput.value.trim();
    if (!q) return;
    currentQuery = q;
    recordRecent(q);

    const seq = ++lookupSeq;
    aiSeq += 1;

    resultsEl.replaceChildren();
    aiResult.replaceChildren();
    aiResult.classList.add("hy-hidden");
    aiPanel.classList.remove("hy-hidden");
    openDesktopBtn.classList.add("hy-hidden");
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
    openDesktopBtn.classList.toggle("hy-hidden", !res.bridgeOnline);

    if (res.status === "auth_error" || res.status === "origin_forbidden") {
      statusLine.textContent = res.message || "Desktop bridge authentication failed.";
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
      resultsEl.appendChild(renderHitCard(document, hit, { collapsed: idx > 0, senseLimit: 8 }));
    });

    if (hits.length > 0) {
      const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : "";
      statusLine.textContent = `${hits.length} dictionary result${hits.length === 1 ? "" : "s"}${hidden}`;
    } else if (res.translation) {
      statusLine.textContent = res.mode === "bridge" ? "Desktop translation" : "Standalone mode";
    } else {
      statusLine.textContent = res.message || `No dictionary result for “${q}”.`;
    }
  }

  function clearAll() {
    lookupSeq += 1;
    aiSeq += 1;
    currentQuery = "";
    queryInput.value = "";
    autoGrow();
    resultsEl.replaceChildren();
    aiResult.replaceChildren();
    aiResult.classList.add("hy-hidden");
    aiPanel.classList.add("hy-hidden");
    openDesktopBtn.classList.add("hy-hidden");
    statusLine.textContent = "Cleared.";
    queryInput.focus();
  }

  async function consumePendingQuery() {
    try {
      const res = await ext?.storage?.local?.get?.(PENDING_QUERY_KEY);
      const pending = String(res?.[PENDING_QUERY_KEY] || "").trim();
      if (pending) {
        await ext?.storage?.local?.remove?.(PENDING_QUERY_KEY);
        queryInput.value = pending;
        autoGrow();
        runLookup();
      }
    } catch {
      // Ignore
    }
  }

  bridgeBadge.addEventListener("click", () => refreshHealth(true));
  openOptionsBtn.addEventListener("click", () => sendMessage({ type: "HY_OPEN_OPTIONS" }));
  openDesktopBtn.addEventListener("click", async () => {
    if (!currentQuery) return;
    openDesktopBtn.disabled = true;
    const r = await sendMessage({ type: "HY_OPEN_DESKTOP", query: currentQuery });
    openDesktopBtn.textContent = r?.ok ? "Opened ✓" : "Offline";
    setTimeout(() => {
      openDesktopBtn.textContent = "Desktop ↗";
      openDesktopBtn.disabled = false;
    }, 1500);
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
      tasks: getSelectedAiTasks(),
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
  clearBtn.addEventListener("click", clearAll);
  queryInput.addEventListener("input", autoGrow);
  queryInput.addEventListener("compositionstart", () => { isComposing = true; });
  queryInput.addEventListener("compositionend", () => { isComposing = false; });
  queryInput.addEventListener("keydown", (ev) => {
    if (ev.isComposing || isComposing || ev.keyCode === 229) return;
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      runLookup();
    } else if (ev.key === "Escape") {
      clearAll();
    }
  });

  if (ext?.storage?.onChanged) {
    ext.storage.onChanged.addListener((changes) => {
      if (changes?.[PENDING_QUERY_KEY]?.newValue) {
        consumePendingQuery();
      }
    });
  }

  refreshHealth(false);
  loadHistory();
  consumePendingQuery();
  queryInput.focus();
})();
