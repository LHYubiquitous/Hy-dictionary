/**
 * Hy-dictionary Webpage Selection Popover (EXT-03).
 *
 * Security & Privacy Rules:
 * - Renders exclusively inside a CLOSED Shadow DOM (`attachShadow({ mode: "closed" })`).
 * - ZERO `innerHTML` anywhere — all dictionary, translation, and AI strings use `textContent`.
 * - ZERO direct `fetch()` calls — all bridge/standalone requests go through `background.js`.
 * - NEVER sends selected text over the network unless the user clicks the trigger icon,
 *   uses the shortcut/context menu, or explicitly enabled Instant mode in Options.
 * - NEVER invokes AI automatically (D-03); AI runs ONLY after clicking "Ask AI".
 */
(function () {
  "use strict";

  if (globalThis.__HY_CONTENT_LOADED__) return;
  globalThis.__HY_CONTENT_LOADED__ = true;

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    AI_TASKS,
    getExt,
    sendMessage,
    normalizeSelectionText,
    isTranslatableParagraph,
    isHostBlocked,
    clampPopoverPosition,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const ext = getExt();

  let publicConfig = {
    bridgeEnabled: true,
    standaloneOnlineEnabled: false,
    triggerMode: "icon",
    blockedSites: [],
    immersiveFabEnabled: true,
    immersiveDisplayMode: "bilingual",
    immersiveTargetLang: "auto",
  };

  let host = null;
  let shadow = null;
  let layer = null;
  let triggerBtn = null;
  let cardEl = null;
  let fabWrap = null;
  let fabBtn = null;
  let fabLabel = null;
  let fabCount = null;
  let fabModeBtn = null;
  let toastEl = null;
  let toastTimer = null;

  let pendingSelection = "";
  let pendingRect = null;
  let lookupSeq = 0;
  let aiSeq = 0;

  // EXT-08: Immersive page translation state (per-tab)
  const BLOCK_SELECTOR = "p, h1, h2, h3, h4, h5, h6, li, blockquote, dd, dt, figcaption, caption, td, th, summary";
  const SKIP_ANCESTOR_SELECTOR = "pre, code, kbd, samp, script, style, noscript, svg, math, textarea, input, select, button, nav, footer, [contenteditable='true'], [translate='no'], .notranslate, .katex, .MathJax, [data-hy-dict-root], [data-hy-tr-block]";
  const trCache = new Map();
  let pageTrActive = false;
  let pageTrSession = 0;
  let pageTrDisplayMode = "bilingual";
  let pageTrDone = 0;
  let pageTrTotal = 0;
  let pageTrInflight = 0;
  let fabDismissedForTab = false;
  let intersectionObs = null;
  let mutationObs = null;
  let pendingQueue = [];
  let queueFlushTimer = null;
  let mutationDebounceTimer = null;
  const trackedNodes = new Set();
  let translatedNodes = new WeakSet();
  let queuedNodes = new WeakSet();
  const savedOpacity = new WeakMap();

  async function refreshPublicConfig() {
    const resp = await sendMessage({ type: "HY_GET_PUBLIC_CONFIG" });
    if (resp?.ok && resp.config) {
      publicConfig = { ...publicConfig, ...resp.config };
      pageTrDisplayMode = publicConfig.immersiveDisplayMode || "bilingual";
      if (isCurrentSiteBlocked()) {
        stopPageTranslation();
        hideAll();
      }
      syncFabVisibility();
      if (pageTrActive) {
        applyDisplayModeToAll();
      }
    }
  }

  function isCurrentSiteBlocked() {
    return isHostBlocked(window.location?.hostname || "", publicConfig.blockedSites);
  }

  function detectPageTheme() {
    try {
      const candidates = [document.body, document.documentElement].filter(Boolean);
      for (const node of candidates) {
        const bg = window.getComputedStyle(node).backgroundColor;
        const m = bg && bg.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)(?:\s*,\s*([\d.]+))?\s*\)/);
        if (!m) continue;
        const alpha = m[4] === undefined ? 1 : Number(m[4]);
        if (alpha < 0.15) continue;
        const r = Number(m[1]);
        const g = Number(m[2]);
        const b = Number(m[3]);
        const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
        return luminance < 0.45 ? "dark" : "light";
      }
    } catch {
      // Fall back to media query
    }
    return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ? "dark" : "light";
  }

  function ensureMounted() {
    if (layer && host?.isConnected) {
      layer.setAttribute("data-theme", detectPageTheme());
      return;
    }
    host = document.createElement("div");
    host.setAttribute("data-hy-dict-root", "1");
    host.style.position = "fixed";
    host.style.top = "0";
    host.style.left = "0";
    host.style.width = "0";
    host.style.height = "0";
    host.style.zIndex = "2147483647";

    // Closed Shadow DOM prevents host page scripts from accessing popover UI or state.
    shadow = host.attachShadow({ mode: "closed" });

    const cssUrl = ext?.runtime?.getURL?.("src/content.css");
    if (cssUrl) {
      const link = document.createElement("link");
      link.rel = "stylesheet";
      link.href = cssUrl;
      shadow.appendChild(link);
    }

    layer = el(document, "div", "hy-layer");
    layer.setAttribute("data-theme", detectPageTheme());

    triggerBtn = el(document, "button", "hy-trigger hy-hidden");
    triggerBtn.type = "button";
    triggerBtn.title = "Look up in Hy-dictionary (Alt+D)";
    triggerBtn.setAttribute("aria-label", "Look up selection in Hy-dictionary");
    const iconUrl = ext?.runtime?.getURL?.("assets/icon-32.png");
    if (iconUrl) {
      const img = document.createElement("img");
      img.src = iconUrl;
      img.alt = "Hy";
      triggerBtn.appendChild(img);
    } else {
      triggerBtn.textContent = "典";
    }
    triggerBtn.addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
    });
    triggerBtn.addEventListener("click", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      const query = pendingSelection;
      const rect = pendingRect;
      hideTrigger();
      if (query) {
        openLookupCard(query, rect);
      }
    });

    cardEl = el(document, "div", "hy-card hy-hidden");
    cardEl.setAttribute("role", "dialog");
    cardEl.setAttribute("aria-label", "Hy-dictionary lookup");

    // EXT-08: Floating translate ball (docked on right edge, vertically draggable)
    fabWrap = el(document, "div", "hy-fab-wrap hy-hidden");
    const fabMenu = el(document, "div", "hy-fab-menu");
    fabModeBtn = el(document, "button", "hy-btn hy-btn-xs", "双语");
    fabModeBtn.type = "button";
    fabModeBtn.title = "Switch Bilingual / Translation Only";
    fabModeBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      pageTrDisplayMode = pageTrDisplayMode === "bilingual" ? "translated" : "bilingual";
      syncFabUi();
      applyDisplayModeToAll();
    });

    const fabHideBtn = el(document, "button", "hy-btn hy-btn-ghost hy-btn-xs", "✕");
    fabHideBtn.type = "button";
    fabHideBtn.title = "Hide floating button on this tab (Alt+T still works)";
    fabHideBtn.setAttribute("aria-label", "Hide floating button");
    fabHideBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      fabDismissedForTab = true;
      syncFabVisibility();
    });
    fabMenu.appendChild(fabModeBtn);
    fabMenu.appendChild(fabHideBtn);

    fabBtn = el(document, "button", "hy-fab");
    fabBtn.type = "button";
    fabBtn.title = "Translate page EN ↔ ZH (Alt+T)";
    fabBtn.setAttribute("aria-label", "Toggle bilingual page translation");
    fabLabel = el(document, "span", "", "译");
    fabCount = el(document, "span", "hy-fab-count hy-hidden", "");
    fabBtn.appendChild(fabLabel);
    fabBtn.appendChild(fabCount);

    // Vertical drag support without breaking click toggle
    let dragStartY = 0;
    let dragStartTop = 0;
    let dragged = false;
    fabBtn.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0) return;
      dragStartY = ev.clientY;
      dragStartTop = fabWrap.getBoundingClientRect().top;
      dragged = false;
      fabBtn.setPointerCapture?.(ev.pointerId);
    });
    fabBtn.addEventListener("pointermove", (ev) => {
      if (!ev.buttons) return;
      const dy = ev.clientY - dragStartY;
      if (Math.abs(dy) > 5) dragged = true;
      if (!dragged) return;
      const nextTop = Math.min(window.innerHeight - 54, Math.max(48, dragStartTop + dy));
      fabWrap.style.top = `${Math.round(nextTop)}px`;
    });
    fabBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (dragged) {
        dragged = false;
        return;
      }
      togglePageTranslation();
    });

    fabWrap.appendChild(fabMenu);
    fabWrap.appendChild(fabBtn);

    toastEl = el(document, "div", "hy-toast hy-hidden");
    toastEl.setAttribute("role", "status");

    layer.appendChild(triggerBtn);
    layer.appendChild(cardEl);
    layer.appendChild(fabWrap);
    layer.appendChild(toastEl);
    shadow.appendChild(layer);

    (document.documentElement || document.body).appendChild(host);
    syncFabUi();
  }

  function showToast(message, { showOptions = false, durationMs = 4500 } = {}) {
    ensureMounted();
    if (toastTimer) clearTimeout(toastTimer);
    toastEl.replaceChildren();
    toastEl.appendChild(el(document, "span", "hy-toast-msg", message));
    if (showOptions) {
      const btn = el(document, "button", "hy-btn hy-btn-primary hy-btn-xs", "Options");
      btn.type = "button";
      btn.addEventListener("click", openOptionsPage);
      toastEl.appendChild(btn);
    }
    const close = el(document, "button", "hy-btn hy-btn-ghost hy-btn-xs", "✕");
    close.type = "button";
    close.addEventListener("click", () => toastEl.classList.add("hy-hidden"));
    toastEl.appendChild(close);
    toastEl.classList.remove("hy-hidden");
    if (durationMs > 0) {
      toastTimer = setTimeout(() => toastEl?.classList.add("hy-hidden"), durationMs);
    }
  }

  function syncFabVisibility() {
    const shouldShow = Boolean(publicConfig.immersiveFabEnabled) && !fabDismissedForTab && !isCurrentSiteBlocked();
    if (shouldShow) {
      ensureMounted();
      fabWrap.classList.remove("hy-hidden");
      syncFabUi();
    } else if (fabWrap) {
      fabWrap.classList.add("hy-hidden");
    }
  }

  function syncFabUi() {
    if (!fabBtn) return;
    fabBtn.classList.toggle("hy-fab-active", pageTrActive);
    fabBtn.classList.toggle("hy-fab-busy", pageTrActive && pageTrInflight > 0);
    fabLabel.textContent = pageTrActive ? "原文" : "译";
    fabBtn.title = pageTrActive
      ? "Restore original page (Alt+T)"
      : "Translate page EN ↔ ZH (Alt+T)";
    if (fabModeBtn) {
      fabModeBtn.textContent = pageTrDisplayMode === "bilingual" ? "双语" : "仅译";
    }
    if (pageTrActive && pageTrTotal > 0) {
      fabCount.textContent = `${pageTrDone}/${pageTrTotal}`;
      fabCount.classList.remove("hy-hidden");
    } else {
      fabCount.classList.add("hy-hidden");
    }
  }

  function extractCleanBlockText(node) {
    // Exclude any previously injected translation block when reading original text.
    const clone = node.cloneNode(true);
    clone.querySelectorAll?.("[data-hy-tr-block]").forEach((n) => n.remove());
    return String(clone.textContent || "").replace(/\s+/g, " ").trim();
  }

  function isElementVisible(node) {
    if (!node || node.getAttribute?.("aria-hidden") === "true") return false;
    const rect = node.getBoundingClientRect?.();
    if (!rect || (rect.width === 0 && rect.height === 0)) return false;
    try {
      const style = window.getComputedStyle(node);
      if (style.display === "none" || style.visibility === "hidden") return false;
    } catch {
      // Ignore
    }
    return true;
  }

  function collectPageBlocks(rootEl = document.body) {
    if (!rootEl) return [];
    const targetLang = publicConfig.immersiveTargetLang || "auto";
    const rawCandidates = [...rootEl.querySelectorAll(BLOCK_SELECTOR)];
    const valid = [];

    for (const node of rawCandidates) {
      if (translatedNodes.has(node) || queuedNodes.has(node)) continue;
      if (node.closest?.(SKIP_ANCESTOR_SELECTOR)) continue;
      if (!isElementVisible(node)) continue;

      // Avoid double-translating container elements that wrap inner translatable leaf blocks
      const hasNestedBlock = node.querySelector?.("p, h1, h2, h3, h4, h5, h6, li, blockquote");
      if (hasNestedBlock) {
        const innerText = extractCleanBlockText(hasNestedBlock);
        if (isTranslatableParagraph(innerText, targetLang)) continue;
      }

      const text = extractCleanBlockText(node);
      if (!isTranslatableParagraph(text, targetLang)) continue;
      valid.push({ node, text });
    }
    return valid;
  }

  function injectTranslationNode(targetNode, translatedText) {
    if (!targetNode?.isConnected) return;
    let trEl = targetNode.querySelector?.(":scope > [data-hy-tr-block='1']");
    if (!trEl) {
      trEl = document.createElement("span");
      trEl.setAttribute("data-hy-tr-block", "1");
      trEl.setAttribute("translate", "no");
      trEl.style.display = "block";
      trEl.style.marginTop = "4px";
      trEl.style.paddingLeft = "8px";
      trEl.style.borderLeft = "2.5px solid #7e1322";
      trEl.style.fontWeight = "400";
      trEl.style.fontStyle = "normal";
      trEl.style.lineHeight = "1.55";
      trEl.style.fontSize = "0.95em";
      trEl.style.opacity = "0.9";
      trEl.style.whiteSpace = "pre-wrap";
      targetNode.appendChild(trEl);
    }
    trEl.textContent = translatedText;
    translatedNodes.add(targetNode);
    trackedNodes.add(targetNode);
    applyDisplayModeToNode(targetNode);
  }

  function applyDisplayModeToNode(targetNode) {
    if (!targetNode?.isConnected) return;
    const trEl = targetNode.querySelector?.(":scope > [data-hy-tr-block='1']");
    if (!trEl) return;
    if (pageTrDisplayMode === "translated") {
      if (!savedOpacity.has(targetNode)) {
        savedOpacity.set(targetNode, targetNode.style.color || "");
      }
      trEl.style.borderLeft = "none";
      trEl.style.paddingLeft = "0";
      trEl.style.opacity = "1";
      trEl.style.fontSize = "1em";
      // Dim original text subtly by wrapping non-tr child visibility via font-size/opacity without losing DOM
      for (const child of targetNode.childNodes) {
        if (child === trEl) continue;
        if (child.nodeType === 1) {
          child.setAttribute("data-hy-orig-hidden", "1");
          child.style.display = "none";
        }
      }
      // Also mute bare text nodes visually if present by setting parent font-size trick safely only when no nested trEl issue
      targetNode.setAttribute("data-hy-mode", "translated");
    } else {
      trEl.style.borderLeft = "2.5px solid #7e1322";
      trEl.style.paddingLeft = "8px";
      trEl.style.opacity = "0.9";
      trEl.style.fontSize = "0.95em";
      targetNode.querySelectorAll?.("[data-hy-orig-hidden='1']").forEach((child) => {
        child.style.display = "";
        child.removeAttribute("data-hy-orig-hidden");
      });
      targetNode.removeAttribute("data-hy-mode");
    }
  }

  function applyDisplayModeToAll() {
    for (const node of trackedNodes) {
      applyDisplayModeToNode(node);
    }
  }

  function scheduleQueueFlush(session) {
    if (queueFlushTimer) return;
    queueFlushTimer = setTimeout(() => {
      queueFlushTimer = null;
      flushTranslationQueue(session);
    }, 60);
  }

  async function flushTranslationQueue(session) {
    if (!pageTrActive || session !== pageTrSession) return;
    if (pendingQueue.length === 0) return;

    // Drain up to 6 paragraphs per batch for smooth progressive rendering
    const batch = pendingQueue.splice(0, 6);
    const toFetch = [];
    const byId = new Map();
    const targetLang = publicConfig.immersiveTargetLang || "auto";

    for (let i = 0; i < batch.length; i += 1) {
      const entry = batch[i];
      if (!entry.node.isConnected) continue;
      const cacheKey = `${targetLang}|${entry.text}`;
      if (trCache.has(cacheKey)) {
        injectTranslationNode(entry.node, trCache.get(cacheKey));
        pageTrDone += 1;
        continue;
      }
      const id = `b_${session}_${i}_${Date.now()}`;
      byId.set(id, { ...entry, cacheKey });
      toFetch.push({ id, text: entry.text });
    }
    syncFabUi();

    if (toFetch.length > 0) {
      pageTrInflight += 1;
      syncFabUi();
      const resp = await sendMessage({
        type: "HY_TRANSLATE_BATCH",
        items: toFetch,
        targetLang,
        concurrency: 3,
      });
      pageTrInflight = Math.max(0, pageTrInflight - 1);
      if (!pageTrActive || session !== pageTrSession) return;

      if (resp?.ok && Array.isArray(resp.results)) {
        for (const item of resp.results) {
          const meta = byId.get(item.id);
          if (!meta) continue;
          if (item.ok && item.translation) {
            trCache.set(meta.cacheKey, item.translation);
            injectTranslationNode(meta.node, item.translation);
            pageTrDone += 1;
          }
        }
      }
      if (resp?.fatalError) {
        const msg = resp.fatalError.message || "Page translation unavailable.";
        stopPageTranslation();
        showToast(msg, { showOptions: true, durationMs: 6500 });
        return;
      }
      syncFabUi();
    }

    if (pendingQueue.length > 0 && pageTrActive && session === pageTrSession) {
      scheduleQueueFlush(session);
    }
  }

  function observeBlocks(blocks, session) {
    if (blocks.length === 0) return;
    pageTrTotal += blocks.length;
    syncFabUi();

    if (typeof IntersectionObserver === "function") {
      if (!intersectionObs) {
        intersectionObs = new IntersectionObserver(
          (entries) => {
            if (!pageTrActive || session !== pageTrSession) return;
            for (const entry of entries) {
              if (!entry.isIntersecting) continue;
              const node = entry.target;
              intersectionObs.unobserve(node);
              const text = extractCleanBlockText(node);
              if (text) {
                pendingQueue.push({ node, text });
              }
            }
            if (pendingQueue.length > 0) {
              scheduleQueueFlush(session);
            }
          },
          { rootMargin: "320px 0px" }
        );
      }
      for (const b of blocks) {
        queuedNodes.add(b.node);
        intersectionObs.observe(b.node);
      }
    } else {
      for (const b of blocks) {
        queuedNodes.add(b.node);
        pendingQueue.push(b);
      }
      scheduleQueueFlush(session);
    }
  }

  function startPageTranslation() {
    if (isCurrentSiteBlocked()) {
      showToast("This site is in your excluded list.", { showOptions: true });
      return;
    }
    ensureMounted();
    pageTrActive = true;
    pageTrSession += 1;
    const session = pageTrSession;
    pageTrDone = 0;
    pageTrTotal = 0;
    pageTrInflight = 0;
    pendingQueue = [];

    const blocks = collectPageBlocks(document.body);
    if (blocks.length === 0) {
      pageTrActive = false;
      syncFabUi();
      showToast("No translatable paragraphs detected on this page.", { durationMs: 3000 });
      return;
    }

    observeBlocks(blocks, session);

    if (typeof MutationObserver === "function" && !mutationObs) {
      mutationObs = new MutationObserver(() => {
        if (!pageTrActive || session !== pageTrSession) return;
        if (mutationDebounceTimer) clearTimeout(mutationDebounceTimer);
        mutationDebounceTimer = setTimeout(() => {
          if (!pageTrActive || session !== pageTrSession) return;
          const fresh = collectPageBlocks(document.body);
          if (fresh.length > 0) observeBlocks(fresh, session);
        }, 500);
      });
      mutationObs.observe(document.body, { childList: true, subtree: true });
    }
    syncFabUi();
  }

  function stopPageTranslation() {
    pageTrActive = false;
    pageTrSession += 1;
    pageTrDone = 0;
    pageTrTotal = 0;
    pageTrInflight = 0;
    pendingQueue = [];
    if (queueFlushTimer) {
      clearTimeout(queueFlushTimer);
      queueFlushTimer = null;
    }
    if (mutationDebounceTimer) {
      clearTimeout(mutationDebounceTimer);
      mutationDebounceTimer = null;
    }
    if (intersectionObs) {
      intersectionObs.disconnect();
      intersectionObs = null;
    }
    if (mutationObs) {
      mutationObs.disconnect();
      mutationObs = null;
    }
    document.querySelectorAll("[data-hy-tr-block='1']").forEach((n) => n.remove());
    document.querySelectorAll("[data-hy-orig-hidden='1']").forEach((child) => {
      child.style.display = "";
      child.removeAttribute("data-hy-orig-hidden");
    });
    document.querySelectorAll("[data-hy-mode]").forEach((n) => n.removeAttribute("data-hy-mode"));
    trackedNodes.clear();
    translatedNodes = new WeakSet();
    queuedNodes = new WeakSet();
    syncFabUi();
  }

  function togglePageTranslation() {
    if (pageTrActive) {
      stopPageTranslation();
    } else {
      startPageTranslation();
    }
    return { active: pageTrActive, done: pageTrDone, total: pageTrTotal, displayMode: pageTrDisplayMode };
  }

  function hideTrigger() {
    if (triggerBtn) triggerBtn.classList.add("hy-hidden");
  }

  function hideCard() {
    if (cardEl) {
      cardEl.classList.add("hy-hidden");
      cardEl.replaceChildren();
    }
    lookupSeq += 1;
    aiSeq += 1;
  }

  function hideAll() {
    hideTrigger();
    hideCard();
    pendingSelection = "";
    pendingRect = null;
  }

  function showTrigger(query, rect) {
    ensureMounted();
    hideCard();
    pendingSelection = query;
    pendingRect = rect;
    const pos = clampPopoverPosition(
      rect,
      { width: 34, height: 34 },
      { width: window.innerWidth, height: window.innerHeight },
      8,
      6
    );
    triggerBtn.style.left = `${pos.left}px`;
    triggerBtn.style.top = `${pos.top}px`;
    triggerBtn.classList.remove("hy-hidden");
  }

  function openOptionsPage() {
    sendMessage({ type: "HY_OPEN_OPTIONS" });
  }

  async function openLookupCard(query, anchorRect) {
    ensureMounted();
    hideTrigger();

    const seq = ++lookupSeq;
    aiSeq += 1;

    const rect = anchorRect || {
      left: Math.max(16, window.innerWidth / 2 - 195),
      top: 64,
      bottom: 64,
    };
    const pos = clampPopoverPosition(
      rect,
      { width: 390, height: 340 },
      { width: window.innerWidth, height: window.innerHeight },
      10,
      8
    );

    cardEl.replaceChildren();
    cardEl.style.left = `${pos.left}px`;
    cardEl.style.top = `${pos.top}px`;
    cardEl.classList.remove("hy-hidden");

    // Header
    const head = el(document, "div", "hy-card-head");
    const headLeft = el(document, "div", "hy-card-head-left");
    const dot = el(document, "span", "hy-brand-dot");
    const titleEl = el(document, "span", "hy-card-query", query);
    titleEl.title = query;
    const modePill = el(document, "span", "hy-mode-pill", "Checking…");
    headLeft.appendChild(dot);
    headLeft.appendChild(titleEl);
    headLeft.appendChild(modePill);

    const actions = el(document, "div", "hy-card-actions");
    const openDeskBtn = el(document, "button", "hy-btn hy-btn-sm hy-hidden", "Open in Desktop ↗");
    openDeskBtn.type = "button";
    openDeskBtn.addEventListener("click", async () => {
      openDeskBtn.disabled = true;
      const r = await sendMessage({ type: "HY_OPEN_DESKTOP", query });
      openDeskBtn.textContent = r?.ok ? "Opened ✓" : "Desktop Offline";
      setTimeout(() => {
        openDeskBtn.textContent = "Open in Desktop ↗";
        openDeskBtn.disabled = false;
      }, 1500);
    });

    const closeBtn = el(document, "button", "hy-btn hy-btn-ghost hy-btn-sm", "✕");
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Close lookup card");
    closeBtn.addEventListener("click", hideAll);

    actions.appendChild(openDeskBtn);
    actions.appendChild(closeBtn);
    head.appendChild(headLeft);
    head.appendChild(actions);

    // Scrollable Body
    const body = el(document, "div", "hy-card-body");
    body.appendChild(el(document, "div", "hy-status-line", "Looking up…"));

    // Manual-only AI Bar (D-03: NEVER invoked automatically)
    const aiBar = el(document, "div", "hy-ai-bar");
    const aiControls = el(document, "div", "hy-ai-controls");
    const taskSelect = el(document, "select", "hy-ai-select");
    taskSelect.setAttribute("aria-label", "AI task");
    for (const t of AI_TASKS) {
      const opt = document.createElement("option");
      opt.value = t.id;
      opt.textContent = t.label;
      taskSelect.appendChild(opt);
    }
    const askAiBtn = el(document, "button", "hy-btn hy-btn-primary hy-btn-sm", "Ask AI");
    askAiBtn.type = "button";
    const aiMount = el(document, "div", "hy-hidden");

    askAiBtn.addEventListener("click", async () => {
      const curAi = ++aiSeq;
      askAiBtn.disabled = true;
      askAiBtn.textContent = "Thinking…";
      aiMount.classList.remove("hy-hidden");
      aiMount.replaceChildren(el(document, "div", "hy-status-line", "Requesting manual AI supplement…"));

      const resp = await sendMessage({
        type: "HY_ASK_AI",
        query,
        tasks: [taskSelect.value || "term"],
        context: null,
        explicitUserAction: true,
      });
      if (curAi !== aiSeq) return;
      askAiBtn.disabled = false;
      askAiBtn.textContent = "Ask AI";
      aiMount.replaceChildren();
      if (resp?.ok && resp.result) {
        aiMount.appendChild(renderAiBlock(document, resp.result));
      } else {
        aiMount.appendChild(
          el(document, "div", "hy-muted-msg", resp?.error || "AI request failed.")
        );
      }
      body.scrollTop = body.scrollHeight;
    });

    aiControls.appendChild(taskSelect);
    aiControls.appendChild(askAiBtn);
    aiBar.appendChild(aiControls);

    cardEl.appendChild(head);
    cardEl.appendChild(body);
    cardEl.appendChild(aiBar);

    // Execute lookup via background service worker (never directly from content script)
    const resp = await sendMessage({ type: "HY_LOOKUP", query, mode: "auto" });
    if (seq !== lookupSeq) return;

    body.replaceChildren();

    if (!resp?.ok || !resp.result) {
      modePill.textContent = "Error";
      body.appendChild(
        el(document, "div", "hy-muted-msg", resp?.error || "Lookup failed.")
      );
      body.appendChild(aiMount);
      return;
    }

    const res = resp.result;
    const online = Boolean(res.bridgeOnline);
    dot.classList.toggle("hy-online", online);
    modePill.textContent = res.mode === "bridge" ? "Desktop" : "Standalone";
    openDeskBtn.classList.toggle("hy-hidden", !online);

    if (res.status === "auth_error" || res.status === "origin_forbidden") {
      body.appendChild(
        el(
          document,
          "div",
          "hy-muted-msg",
          res.message || "Desktop bridge authentication failed. Update your pairing token in Options."
        )
      );
      const optBtn = el(document, "button", "hy-btn hy-btn-sm", "Open Extension Options");
      optBtn.type = "button";
      optBtn.addEventListener("click", openOptionsPage);
      body.appendChild(optBtn);
      body.appendChild(aiMount);
      return;
    }

    if (res.translation) {
      const trNode = renderTranslationBlock(document, res.translation, {
        bilingual: true,
        onOpenOptions: openOptionsPage,
      });
      if (trNode) body.appendChild(trNode);
    }

    const hits = Array.isArray(res.hits) ? res.hits : [];
    if (hits.length > 0) {
      hits.forEach((hit, idx) => {
        body.appendChild(
          renderHitCard(document, hit, { collapsed: idx > 0, senseLimit: 3 })
        );
      });
    } else if (!res.translation) {
      body.appendChild(
        el(
          document,
          "div",
          "hy-muted-msg",
          res.message || `No dictionary result for “${query}”. You can click “Ask AI” below.`
        )
      );
    }

    if (Array.isArray(res.source_errors) && res.source_errors.length > 0) {
      body.appendChild(
        el(document, "div", "hy-foot-meta", `Source errors: ${res.source_errors.join("; ")}`)
      );
    }

    body.appendChild(aiMount);

    // Re-clamp once content has rendered so tall cards never clip off bottom edge.
    const measured = cardEl.getBoundingClientRect();
    const reclamped = clampPopoverPosition(
      rect,
      { width: measured.width || 390, height: measured.height || 340 },
      { width: window.innerWidth, height: window.innerHeight },
      10,
      8
    );
    cardEl.style.left = `${reclamped.left}px`;
    cardEl.style.top = `${reclamped.top}px`;
  }

  function isEditableTarget(target) {
    if (!target || !(target instanceof Element)) return false;
    const tag = target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    return Boolean(target.isContentEditable || target.closest?.("[contenteditable='true']"));
  }

  function readCurrentSelection() {
    const sel = window.getSelection?.();
    if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
    const text = normalizeSelectionText(sel.toString());
    if (!text) return null;
    const rect = sel.getRangeAt(0).getBoundingClientRect();
    if (!rect || (rect.width === 0 && rect.height === 0)) return null;
    return { text, rect };
  }

  function eventIsInsideHost(ev) {
    if (!host) return false;
    if (ev.target === host) return true;
    const path = typeof ev.composedPath === "function" ? ev.composedPath() : [];
    return path.includes(host);
  }

  document.addEventListener("mousedown", (ev) => {
    if (eventIsInsideHost(ev)) return;
    hideAll();
  });

  document.addEventListener("mouseup", (ev) => {
    if (ev.button !== 0) return;
    if (eventIsInsideHost(ev)) return;
    if (isCurrentSiteBlocked()) return;
    if (isEditableTarget(ev.target)) return;
    if (publicConfig.triggerMode === "shortcut") return;

    setTimeout(() => {
      const sel = readCurrentSelection();
      if (!sel) return;
      if (publicConfig.triggerMode === "instant") {
        // Only auto-query in instant mode when desktop bridge or standalone online is enabled.
        if (publicConfig.bridgeEnabled || publicConfig.standaloneOnlineEnabled) {
          openLookupCard(sel.text, sel.rect);
        } else {
          showTrigger(sel.text, sel.rect);
        }
      } else {
        showTrigger(sel.text, sel.rect);
      }
    }, 10);
  });

  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      hideAll();
      return;
    }
    // Alt+D (Option+D on macOS) triggers lookup for selected text even in shortcut mode.
    if (ev.altKey && !ev.ctrlKey && !ev.metaKey && !ev.shiftKey && ev.code === "KeyD") {
      if (isCurrentSiteBlocked()) return;
      const sel = readCurrentSelection();
      if (sel) {
        ev.preventDefault();
        openLookupCard(sel.text, sel.rect);
      }
      return;
    }
    // Alt+T (Option+T on macOS) toggles immersive EN <-> ZH full-page bilingual translation (EXT-08).
    if (ev.altKey && !ev.ctrlKey && !ev.metaKey && !ev.shiftKey && ev.code === "KeyT") {
      if (isCurrentSiteBlocked()) return;
      if (isEditableTarget(ev.target)) return;
      ev.preventDefault();
      togglePageTranslation();
    }
  });

  if (ext?.runtime?.onMessage) {
    ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
      if (message?.type === "HY_SHOW_LOOKUP") {
        const q = normalizeSelectionText(message.query || "");
        if (q) {
          const sel = readCurrentSelection();
          openLookupCard(q, sel?.rect || null);
        }
        sendResponse?.({ ok: true });
        return false;
      }
      if (message?.type === "HY_TOGGLE_PAGE_TRANSLATE") {
        const state = togglePageTranslation();
        sendResponse?.({ ok: true, ...state });
        return false;
      }
      if (message?.type === "HY_GET_PAGE_TRANSLATE_STATE") {
        sendResponse?.({
          ok: true,
          active: pageTrActive,
          done: pageTrDone,
          total: pageTrTotal,
          displayMode: pageTrDisplayMode,
        });
        return false;
      }
      return false;
    });
  }

  if (ext?.storage?.onChanged) {
    ext.storage.onChanged.addListener(() => {
      refreshPublicConfig().catch(() => {});
    });
  }

  syncFabVisibility();
  refreshPublicConfig().catch(() => {});
})();
