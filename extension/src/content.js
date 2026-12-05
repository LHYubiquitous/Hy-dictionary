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
  };

  let host = null;
  let shadow = null;
  let layer = null;
  let triggerBtn = null;
  let cardEl = null;

  let pendingSelection = "";
  let pendingRect = null;
  let lookupSeq = 0;
  let aiSeq = 0;

  async function refreshPublicConfig() {
    const resp = await sendMessage({ type: "HY_GET_PUBLIC_CONFIG" });
    if (resp?.ok && resp.config) {
      publicConfig = resp.config;
      if (isCurrentSiteBlocked()) {
        hideAll();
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

    layer.appendChild(triggerBtn);
    layer.appendChild(cardEl);
    shadow.appendChild(layer);

    (document.documentElement || document.body).appendChild(host);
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
      return false;
    });
  }

  if (ext?.storage?.onChanged) {
    ext.storage.onChanged.addListener(() => {
      refreshPublicConfig().catch(() => {});
    });
  }

  refreshPublicConfig().catch(() => {});
})();
