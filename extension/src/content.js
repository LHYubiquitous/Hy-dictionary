/**
 * Hy-dictionary Webpage Content Script (EXT-03 + EXT-08).
 *
 * - Closed Shadow DOM (`attachShadow({ mode: "closed" })`) for trigger, card, and "Aa" ball.
 * - Zero `innerHTML` anywhere — all dictionary, translation, and AI text uses `textContent`.
 * - Zero direct network calls — all requests route through `background.js`.
 * - Classic Immersive-Translate style: smart DOM paragraph collector, "Aa" floating ball
 *   (click = toggle page translation; double-click / right-click = mini settings popover;
 *   minimize to slim edge tab vs confirm hide), multi-select triggers, custom editable
 *   shortcuts (Option/Alt aware), and single-paragraph/sentence inline or popover translation.
 */
(function () {
  "use strict";

  if (globalThis.__HY_CONTENT_LOADED__) return;
  globalThis.__HY_CONTENT_LOADED__ = true;

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    AI_TASKS,
    TARGET_LANGUAGES,
    DEFAULT_IMMERSIVE_STYLE,
    normalizeImmersiveStyle,
    applyImmersiveBlockStyle,
    getExt,
    sendMessage,
    normalizeSelectionText,
    isTranslatableParagraph,
    isMobileDevice,
    isIOSDevice,
    formatShortcut,
    matchesShortcut,
    isHostBlocked,
    clampPopoverPosition,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const ext = getExt();
  const IS_TOP_FRAME = (() => {
    try {
      return window.self === window.top;
    } catch {
      return false;
    }
  })();
  const IS_MOBILE = typeof isMobileDevice === "function" && isMobileDevice();
  const IS_IOS = typeof isIOSDevice === "function" && isIOSDevice();

  function getViewportBox() {
    const vv = window.visualViewport;
    if (
      vv &&
      Number.isFinite(vv.width) &&
      Number.isFinite(vv.height) &&
      vv.width > 0 &&
      vv.height > 0
    ) {
      return {
        width: vv.width,
        height: vv.height,
        offsetLeft: Number.isFinite(vv.offsetLeft) ? vv.offsetLeft : 0,
        offsetTop: Number.isFinite(vv.offsetTop) ? vv.offsetTop : 0,
      };
    }
    return {
      width: window.innerWidth || 1024,
      height: window.innerHeight || 768,
      offsetLeft: 0,
      offsetTop: 0,
    };
  }

  const DEFAULT_SHORTCUTS = {
    lookupSelection: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyD" },
    translatePage: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" },
    translateSelection: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyS" },
  };

  let publicConfig = {
    bridgeEnabled: true,
    standaloneOnlineEnabled: true,
    triggers: { icon: true, shortcut: true, instant: false },
    blockedSites: [],
    shortcuts: DEFAULT_SHORTCUTS,
    immersiveFabState: "visible", // "visible" | "minimized" | "hidden"
    immersiveFabAutoShrink: false,
    immersiveFabEnabled: true,
    immersiveDisplayMode: "bilingual",
    immersiveTargetLang: "auto",
    immersiveStyle: { ...DEFAULT_IMMERSIVE_STYLE },
    selectionTranslateDisplay: "inline",
    popoverMaxHits: 1,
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
  let fabPanel = null;
  let toastEl = null;
  let toastTimer = null;

  let pendingSelection = "";
  let pendingRect = null;
  let lastPointerX = 0;
  let lastPointerY = 0;
  let lookupSeq = 0;
  let aiSeq = 0;
  let fabClickTimer = null;
  let fabDismissedForTab = false;

  // Smart recursive DOM paragraph collector constants
  const SKIP_TAGS = new Set([
    "SCRIPT", "STYLE", "NOSCRIPT", "SVG", "MATH", "CANVAS",
    "PRE", "CODE", "KBD", "SAMP", "TEXTAREA", "INPUT", "SELECT", "OPTION",
    "TEMPLATE", "AUDIO", "VIDEO", "OBJECT", "EMBED", "IMG", "PICTURE", "BR", "HR",
  ]);
  const BLOCK_TAGS = new Set([
    "P", "H1", "H2", "H3", "H4", "H5", "H6", "LI", "BLOCKQUOTE",
    "DD", "DT", "FIGCAPTION", "CAPTION", "TD", "TH", "SUMMARY",
    "DIV", "ARTICLE", "SECTION", "MAIN", "ASIDE", "HEADER", "FOOTER",
    "NAV", "UL", "OL", "DL", "TABLE", "THEAD", "TBODY", "TFOOT", "TR",
    "FORM", "FIELDSET", "DETAILS", "DIALOG",
  ]);
  const DESCENDANT_BLOCK_SELECTOR =
    "p, h1, h2, h3, h4, h5, h6, li, div, article, section, main, aside, blockquote, table, tr, td, th, ul, ol, dd, dt, summary, figcaption, iframe";
  // Protect code editors, math formulas, and inputs, but do NOT let page-level `translate="no"` /
  // `.notranslate` wrappers (used by EdStem/LMS shells) block explicit user-triggered page translation.
  const SKIP_ANCESTOR_SELECTOR =
    "pre, code, kbd, samp, script, style, noscript, svg, math, textarea, input, select, [contenteditable='true'], [contenteditable=''], .katex, .MathJax, .monaco-editor, .cm-editor, .CodeMirror, .ace_editor, [data-hy-dict-root], [data-hy-tr-block]";
  const NOISE_TEXT_SELECTOR =
    "[data-hy-tr-block], .katex-mathml, .MJX_Assistive_MathML, mjx-assistive-mml, annotation, script, style, noscript, template";

  const trCache = new Map();
  let pageTrActive = false;
  let pageTrSession = 0;
  let pageTrDisplayMode = "bilingual";
  let pageTrDone = 0;
  let pageTrTotal = 0;
  let pageTrInflight = 0;
  let intersectionObs = null;
  let mutationObs = null;
  let observedShadowRoots = new WeakSet();
  let pendingQueue = [];
  let queueFlushTimer = null;
  let mutationDebounceTimer = null;
  const trackedNodes = new Set();
  const blockInsertMeta = new WeakMap(); // node -> { beforeNode: Element | null, directTextOnly: boolean }
  let translatedNodes = new WeakSet();
  let queuedNodes = new WeakSet();

  function applyPublicConfig(cfg) {
    if (!cfg) return;
    publicConfig = {
      ...publicConfig,
      ...cfg,
      triggers: { ...publicConfig.triggers, ...(cfg.triggers || {}) },
      shortcuts: { ...DEFAULT_SHORTCUTS, ...(cfg.shortcuts || {}) },
      immersiveStyle: normalizeImmersiveStyle(cfg.immersiveStyle || publicConfig.immersiveStyle),
    };
    pageTrDisplayMode = publicConfig.immersiveDisplayMode || "bilingual";
    if (isCurrentSiteBlocked()) {
      stopPageTranslation();
      hideAll();
    } else if (!publicConfig.triggers?.icon) {
      hideTrigger();
    }
    syncFabVisibility();
    if (trackedNodes.size > 0) {
      applyDisplayModeToAll();
    }
  }

  async function refreshPublicConfig() {
    const resp = await sendMessage({ type: "HY_GET_PUBLIC_CONFIG" });
    if (resp?.ok && resp.config) {
      applyPublicConfig(resp.config);
    }
  }

  async function saveUiPrefs(patch) {
    const resp = await sendMessage({ type: "HY_UPDATE_UI_PREFS", patch });
    if (resp?.ok && resp.config) {
      applyPublicConfig(resp.config);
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

    // Selection lookup trigger button
    triggerBtn = el(document, "button", "hy-trigger hy-hidden");
    triggerBtn.type = "button";
    triggerBtn.setAttribute("aria-label", "Look up selection");
    const iconUrl = ext?.runtime?.getURL?.("assets/icon-32.png");
    if (iconUrl) {
      const img = document.createElement("img");
      img.src = iconUrl;
      img.alt = "Aa";
      triggerBtn.appendChild(img);
    } else {
      triggerBtn.textContent = "Aa";
    }
    triggerBtn.addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
    });
    triggerBtn.addEventListener(
      "touchstart",
      (ev) => {
        ev.stopPropagation();
      },
      { passive: true }
    );
    triggerBtn.addEventListener("click", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      const query = pendingSelection;
      const rect = pendingRect;
      hideTrigger();
      if (query) openLookupCard(query, rect, "auto");
    });

    cardEl = el(document, "div", "hy-card hy-hidden");
    cardEl.setAttribute("role", "dialog");
    cardEl.setAttribute("aria-label", "Hy-dictionary lookup");

    // "Aa" Floating Translate Ball (click = translate/restore, double-click / right-click = mini settings)
    fabWrap = el(document, "div", "hy-fab-wrap hy-hidden");
    fabBtn = el(document, "button", "hy-fab");
    fabBtn.type = "button";
    fabBtn.setAttribute("aria-label", "Hy-dictionary translate page");
    fabLabel = el(document, "span", "", "Aa");
    fabCount = el(document, "span", "hy-fab-count hy-hidden", "");
    fabBtn.appendChild(fabLabel);
    fabBtn.appendChild(fabCount);

    let dragStartY = 0;
    let dragStartTop = 0;
    let dragged = false;
    let draggingPointerId = null;
    // Touch has no double-click/right-click: a long press opens the mini settings panel.
    let fabLongPressTimer = null;
    let fabLongPressed = false;
    const clearFabLongPress = () => {
      if (fabLongPressTimer) {
        clearTimeout(fabLongPressTimer);
        fabLongPressTimer = null;
      }
    };
    fabBtn.style.touchAction = "none";
    fabBtn.addEventListener("pointerdown", (ev) => {
      if (ev.pointerType !== "touch" && ev.button !== 0) return;
      draggingPointerId = ev.pointerId;
      dragStartY = ev.clientY;
      dragStartTop = fabWrap.getBoundingClientRect().top;
      dragged = false;
      fabLongPressed = false;
      clearFabLongPress();
      if (ev.pointerType === "touch") {
        fabLongPressTimer = setTimeout(() => {
          fabLongPressTimer = null;
          if (dragged) return;
          fabLongPressed = true;
          toggleFabPanel();
        }, 550);
      }
      try {
        fabBtn.setPointerCapture?.(ev.pointerId);
      } catch {
        // Safari touch pointers may decline capture on synthetic/edge events.
      }
    });
    fabBtn.addEventListener("pointermove", (ev) => {
      if (draggingPointerId === null || ev.pointerId !== draggingPointerId) return;
      if (ev.pointerType === "mouse" && !ev.buttons) {
        draggingPointerId = null;
        return;
      }
      const dy = ev.clientY - dragStartY;
      if (Math.abs(dy) > 5) {
        dragged = true;
        clearFabLongPress();
      }
      if (!dragged) return;
      const vp = getViewportBox();
      const minTop = vp.offsetTop + 48;
      const maxTop = Math.max(minTop, vp.offsetTop + vp.height - 54);
      const nextTop = Math.min(maxTop, Math.max(minTop, dragStartTop + dy));
      fabWrap.style.top = `${Math.round(nextTop)}px`;
    });
    const endFabDrag = (ev) => {
      clearFabLongPress();
      if (draggingPointerId === ev.pointerId) {
        draggingPointerId = null;
      }
    };
    fabBtn.addEventListener("pointerup", endFabDrag);
    fabBtn.addEventListener("pointercancel", endFabDrag);
    fabBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (fabLongPressed) {
        fabLongPressed = false;
        return;
      }
      if (dragged) {
        dragged = false;
        return;
      }
      if (!publicConfig.immersiveFabAutoShrink && publicConfig.immersiveFabState === "minimized") {
        saveUiPrefs({ immersiveFabState: "visible" });
        return;
      }
      // Disambiguate single-click (translate) vs double-click (mini settings)
      if (fabClickTimer) {
        clearTimeout(fabClickTimer);
        fabClickTimer = null;
        toggleFabPanel();
        return;
      }
      fabClickTimer = setTimeout(() => {
        fabClickTimer = null;
        hideFabPanel();
        togglePageTranslation();
      }, 220);
    });
    fabBtn.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      clearFabLongPress();
      if (fabClickTimer) {
        clearTimeout(fabClickTimer);
        fabClickTimer = null;
      }
      // Avoid double-toggling when Android/mobile fires contextmenu alongside the touch long-press timer.
      if (fabLongPressed) {
        return;
      }
      if (Date.now() - lastTouchAt < 1500) {
        fabLongPressed = true;
      }
      toggleFabPanel();
    });

    fabWrap.appendChild(fabBtn);

    fabPanel = el(document, "div", "hy-fab-panel hy-hidden");
    fabPanel.setAttribute("role", "dialog");
    fabPanel.setAttribute("aria-label", "Floating ball settings");

    toastEl = el(document, "div", "hy-toast hy-hidden");
    toastEl.setAttribute("role", "status");

    layer.appendChild(triggerBtn);
    layer.appendChild(cardEl);
    layer.appendChild(fabWrap);
    layer.appendChild(fabPanel);
    layer.appendChild(toastEl);
    shadow.appendChild(layer);

    (document.documentElement || document.body).appendChild(host);
    syncFabUi();
  }

  function hideFabPanel() {
    if (fabPanel) fabPanel.classList.add("hy-hidden");
  }

  function renderFabPanel(confirmingHide = false) {
    if (!fabPanel) return;
    fabPanel.replaceChildren();

    const head = el(document, "div", "hy-fab-panel-head");
    head.appendChild(el(document, "span", "", "Hy-dictionary · 悬浮设置"));
    const closeBtn = el(document, "button", "hy-btn hy-btn-ghost hy-btn-xs", "✕");
    closeBtn.type = "button";
    closeBtn.addEventListener("click", hideFabPanel);
    head.appendChild(closeBtn);
    fabPanel.appendChild(head);

    // Compact shortcut cheat-sheet at top of floating settings
    const scBox = el(document, "div", "hy-fab-shortcuts");
    const sc = publicConfig.shortcuts || DEFAULT_SHORTCUTS;
    for (const item of [
      { label: "查词", key: formatShortcut(sc.lookupSelection || DEFAULT_SHORTCUTS.lookupSelection) },
      { label: "整页", key: formatShortcut(sc.translatePage || DEFAULT_SHORTCUTS.translatePage) },
      { label: "单段", key: formatShortcut(sc.translateSelection || DEFAULT_SHORTCUTS.translateSelection) },
    ]) {
      const chip = el(document, "div", "hy-fab-sc-item");
      chip.appendChild(el(document, "span", "hy-fab-sc-label", item.label));
      chip.appendChild(el(document, "kbd", "hy-fab-kbd", item.key));
      scBox.appendChild(chip);
    }
    fabPanel.appendChild(scBox);

    // Display mode row
    const dispRow = el(document, "div", "hy-fab-row");
    dispRow.appendChild(el(document, "div", "hy-fab-row-label", "Display 显示方式"));
    const dispSeg = el(document, "div", "hy-seg");
    for (const opt of [
      { id: "bilingual", label: "Bilingual 双语" },
      { id: "translated", label: "Translated 仅译" },
    ]) {
      const b = el(
        document,
        "button",
        `hy-btn${pageTrDisplayMode === opt.id ? " hy-seg-active" : ""}`,
        opt.label
      );
      b.type = "button";
      b.addEventListener("click", () => {
        pageTrDisplayMode = opt.id;
        saveUiPrefs({ immersiveDisplayMode: opt.id });
        renderFabPanel(false);
      });
      dispSeg.appendChild(b);
    }
    dispRow.appendChild(dispSeg);
    fabPanel.appendChild(dispRow);

    // Target language dropdown (supports all configured languages cleanly)
    const langRow = el(document, "div", "hy-fab-row");
    langRow.appendChild(el(document, "div", "hy-fab-row-label", "Target 目标语言"));
    const langSelect = el(document, "select", "hy-fab-select");
    langSelect.setAttribute("aria-label", "Target language");
    const curLang = publicConfig.immersiveTargetLang || "auto";
    const langOpts = Array.isArray(TARGET_LANGUAGES) && TARGET_LANGUAGES.length > 0
      ? TARGET_LANGUAGES
      : [
          { id: "auto", label: "Auto 自动" },
          { id: "zh", label: "中文 (简体)" },
          { id: "en", label: "English 英语" },
          { id: "de", label: "Deutsch 德语" },
          { id: "ru", label: "Русский 俄语" },
        ];
    for (const opt of langOpts) {
      const optionEl = el(document, "option", "", opt.label);
      optionEl.value = opt.id;
      if (curLang === opt.id) optionEl.selected = true;
      langSelect.appendChild(optionEl);
    }
    langSelect.value = curLang;
    langSelect.addEventListener("change", () => {
      const nextLang = langSelect.value || "auto";
      publicConfig.immersiveTargetLang = nextLang;
      saveUiPrefs({ immersiveTargetLang: nextLang });
    });
    langRow.appendChild(langSelect);
    fabPanel.appendChild(langRow);

    // Quick translation style controls (preset, font size, color swatches)
    const curStyle = normalizeImmersiveStyle(publicConfig.immersiveStyle);

    const presetRow = el(document, "div", "hy-fab-row");
    presetRow.appendChild(el(document, "div", "hy-fab-row-label", "Style 显示形式"));
    const presetGrid = el(document, "div", "hy-seg hy-seg-wrap");
    for (const opt of [
      { id: "left-bar", label: "色条" },
      { id: "plain", label: "纯文本" },
      { id: "card", label: "卡片" },
      { id: "underline", label: "虚线" },
      { id: "blur-hover", label: "悬停显译" },
    ]) {
      const b = el(
        document,
        "button",
        `hy-btn${curStyle.preset === opt.id ? " hy-seg-active" : ""}`,
        opt.label
      );
      b.type = "button";
      b.addEventListener("click", () => {
        publicConfig.immersiveStyle = { ...curStyle, preset: opt.id };
        applyDisplayModeToAll();
        saveUiPrefs({ immersiveStyle: { preset: opt.id } });
        renderFabPanel(false);
      });
      presetGrid.appendChild(b);
    }
    presetRow.appendChild(presetGrid);
    fabPanel.appendChild(presetRow);

    const lookRow = el(document, "div", "hy-fab-look-row");
    const sizeWrap = el(document, "div", "hy-fab-size-ctrl");
    const decBtn = el(document, "button", "hy-btn hy-btn-xs", "A−");
    decBtn.type = "button";
    decBtn.disabled = curStyle.fontSize <= 80;
    decBtn.addEventListener("click", () => {
      const nextSize = Math.max(80, curStyle.fontSize - 5);
      publicConfig.immersiveStyle = { ...curStyle, fontSize: nextSize };
      applyDisplayModeToAll();
      saveUiPrefs({ immersiveStyle: { fontSize: nextSize } });
      renderFabPanel(false);
    });
    const sizeVal = el(document, "span", "hy-fab-size-val", `${curStyle.fontSize}%`);
    const incBtn = el(document, "button", "hy-btn hy-btn-xs", "A+");
    incBtn.type = "button";
    incBtn.disabled = curStyle.fontSize >= 130;
    incBtn.addEventListener("click", () => {
      const nextSize = Math.min(130, curStyle.fontSize + 5);
      publicConfig.immersiveStyle = { ...curStyle, fontSize: nextSize };
      applyDisplayModeToAll();
      saveUiPrefs({ immersiveStyle: { fontSize: nextSize } });
      renderFabPanel(false);
    });
    sizeWrap.appendChild(decBtn);
    sizeWrap.appendChild(sizeVal);
    sizeWrap.appendChild(incBtn);

    const swatches = el(document, "div", "hy-fab-swatches");
    for (const sw of [
      { id: "ink", bg: "linear-gradient(135deg, #1f2328 50%, #e5e7eb 50%)", title: "Ink 深墨 / 亮白" },
      { id: "slate", bg: "#4b5563", title: "Slate 深灰" },
      { id: "ash", bg: "#7d8590", title: "Ash 烟灰" },
      { id: "mist", bg: "#b0b8c1", title: "Mist 雾灰" },
      { id: "sage", bg: "#7b9687", title: "Sage 灰绿" },
      { id: "steel", bg: "#7890ab", title: "Steel 雾蓝" },
      { id: "taupe", bg: "#9c8979", title: "Taupe 暖褐" },
      { id: "rosewood", bg: "#9e6d74", title: "Rosewood 烟粉褐" },
    ]) {
      const dot = el(document, "button", `hy-swatch${curStyle.color === sw.id ? " active" : ""}`);
      dot.type = "button";
      dot.title = sw.title;
      dot.setAttribute("aria-label", sw.title);
      dot.style.background = sw.bg;
      dot.addEventListener("click", () => {
        publicConfig.immersiveStyle = { ...curStyle, color: sw.id };
        applyDisplayModeToAll();
        saveUiPrefs({ immersiveStyle: { color: sw.id } });
        renderFabPanel(false);
      });
      swatches.appendChild(dot);
    }
    lookRow.appendChild(sizeWrap);
    lookRow.appendChild(swatches);
    fabPanel.appendChild(lookRow);

    fabPanel.appendChild(el(document, "div", "hy-fab-divider"));

    // Minimize vs Double-confirm Hide
    const actSeg = el(document, "div", "hy-seg");
    const isShrunk =
      Boolean(publicConfig.immersiveFabAutoShrink) || publicConfig.immersiveFabState === "minimized";
    const minBtn = el(
      document,
      "button",
      "hy-btn",
      isShrunk ? "Expand 取消收缩" : "Shrink 收起至侧边"
    );
    minBtn.type = "button";
    minBtn.addEventListener("click", () => {
      hideFabPanel();
      if (isShrunk) {
        saveUiPrefs({ immersiveFabAutoShrink: false, immersiveFabState: "visible" });
      } else {
        saveUiPrefs({ immersiveFabAutoShrink: true, immersiveFabState: "visible" });
      }
    });
    const hideBtn = el(document, "button", "hy-btn", "Close 隐藏");
    hideBtn.type = "button";
    hideBtn.addEventListener("click", () => renderFabPanel(true));
    actSeg.appendChild(minBtn);
    actSeg.appendChild(hideBtn);
    fabPanel.appendChild(actSeg);

    if (confirmingHide) {
      const box = el(document, "div", "hy-fab-confirm");
      box.appendChild(el(document, "div", "", "确认隐藏悬浮球？（可在扩展弹窗顶部重新打开）"));
      const row = el(document, "div", "hy-seg");
      const siteBtn = el(document, "button", "hy-btn hy-btn-xs", "仅本页隐藏");
      siteBtn.type = "button";
      siteBtn.addEventListener("click", () => {
        fabDismissedForTab = true;
        hideFabPanel();
        syncFabVisibility();
      });
      const allBtn = el(document, "button", "hy-btn hy-btn-primary hy-btn-xs", "全局隐藏");
      allBtn.type = "button";
      allBtn.addEventListener("click", () => {
        hideFabPanel();
        saveUiPrefs({ immersiveFabState: "hidden" });
      });
      row.appendChild(siteBtn);
      row.appendChild(allBtn);
      box.appendChild(row);
      fabPanel.appendChild(box);
    }

    const optBtn = el(document, "button", "hy-btn hy-btn-ghost hy-btn-xs", "⚙ More Options 更多设置");
    optBtn.type = "button";
    optBtn.addEventListener("click", () => {
      hideFabPanel();
      openOptionsPage();
    });
    fabPanel.appendChild(optBtn);
  }

  function toggleFabPanel() {
    ensureMounted();
    if (!fabPanel.classList.contains("hy-hidden")) {
      hideFabPanel();
      return;
    }
    renderFabPanel(false);
    fabPanel.classList.remove("hy-hidden");
    const vp = getViewportBox();
    const fabRect = fabWrap.getBoundingClientRect();
    const measuredH = fabPanel.getBoundingClientRect().height || 320;
    const clampedH = Math.min(measuredH, Math.max(120, vp.height - 24));
    const minTop = vp.offsetTop + 12;
    const maxTop = Math.max(minTop, vp.offsetTop + vp.height - clampedH - 12);
    const top = Math.min(maxTop, Math.max(minTop, fabRect.top - 90));
    fabPanel.style.top = `${Math.round(top)}px`;
  }

  function showToast(message, { showOptions = false, durationMs = 4500 } = {}) {
    if (!IS_TOP_FRAME) return;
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
    if (!IS_TOP_FRAME) {
      if (fabWrap) fabWrap.classList.add("hy-hidden");
      hideFabPanel();
      return;
    }
    const state = publicConfig.immersiveFabState || "visible";
    const shouldShow = state !== "hidden" && !fabDismissedForTab && !isCurrentSiteBlocked();
    if (shouldShow) {
      ensureMounted();
      fabWrap.classList.remove("hy-hidden");
      syncFabUi();
    } else {
      hideFabPanel();
      if (fabWrap) fabWrap.classList.add("hy-hidden");
    }
  }

  function syncFabUi() {
    if (!fabBtn) return;
    const isMin =
      Boolean(publicConfig.immersiveFabAutoShrink) || publicConfig.immersiveFabState === "minimized";
    fabBtn.classList.toggle("hy-fab-active", pageTrActive);
    fabBtn.classList.toggle("hy-fab-busy", pageTrActive && pageTrInflight > 0);
    fabBtn.classList.toggle("hy-fab-minimized", isMin);
    fabLabel.textContent = "Aa";
    if (IS_MOBILE) {
      fabBtn.title = isMin
        ? "Tap to expand Aa"
        : pageTrActive
          ? "Tap to restore · Long-press for settings"
          : "Tap to translate page · Long-press for settings";
    } else {
      const scLabel = formatShortcut(publicConfig.shortcuts?.translatePage || DEFAULT_SHORTCUTS.translatePage);
      fabBtn.title = isMin
        ? "Click to expand Aa"
        : pageTrActive
          ? `Restore original (${scLabel}) · Double-click for settings`
          : `Translate page (${scLabel}) · Double-click for settings`;
    }
    if (pageTrActive && pageTrTotal > 0 && !isMin) {
      fabCount.textContent = `${pageTrDone}/${pageTrTotal}`;
      fabCount.classList.remove("hy-hidden");
    } else {
      fabCount.classList.add("hy-hidden");
    }
  }

  function extractCleanBlockText(node, { excludeChildBlocks = false } = {}) {
    if (!node) return "";
    if (!excludeChildBlocks) {
      const clone = node.cloneNode(true);
      clone.querySelectorAll?.(NOISE_TEXT_SELECTOR).forEach((n) => n.remove());
      return String(clone.textContent || "").replace(/\s+/g, " ").trim();
    }
    const parts = [];
    for (const child of node.childNodes || []) {
      if (child.nodeType === 3) {
        parts.push(child.textContent || "");
      } else if (child.nodeType === 1) {
        if (SKIP_TAGS.has(child.tagName)) continue;
        if (child.hasAttribute?.("data-hy-tr-block")) continue;
        if (isBlockLikeElement(child)) continue;
        parts.push(extractCleanBlockText(child, { excludeChildBlocks: false }));
      }
    }
    return parts.join(" ").replace(/\s+/g, " ").trim();
  }

  function isBlockLikeElement(node) {
    if (!node || node.nodeType !== 1) return false;
    if (BLOCK_TAGS.has(node.tagName)) return true;
    try {
      const win = node.ownerDocument?.defaultView || window;
      const d = win.getComputedStyle(node).display;
      return (
        d === "block" ||
        d === "flex" ||
        d === "grid" ||
        d === "list-item" ||
        d === "table" ||
        d === "table-row-group" ||
        d === "table-header-group" ||
        d === "table-footer-group" ||
        d === "table-row" ||
        d === "table-cell" ||
        d === "table-caption" ||
        d === "inline-block" ||
        d === "inline-flex" ||
        d === "inline-grid" ||
        d === "flow-root"
      );
    } catch {
      return false;
    }
  }

  function isElementVisible(node) {
    if (!node || node.getAttribute?.("aria-hidden") === "true") return false;
    try {
      const win = node.ownerDocument?.defaultView || window;
      const style = win.getComputedStyle(node);
      if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
        return false;
      }
      if (style.display === "contents") return true;
    } catch {
      // Ignore
    }
    const rect = node.getBoundingClientRect?.();
    if (!rect || (rect.width === 0 && rect.height === 0)) return false;
    return true;
  }

  function isDisplayContents(node) {
    try {
      const win = node.ownerDocument?.defaultView || window;
      return win.getComputedStyle(node).display === "contents";
    } catch {
      return false;
    }
  }

  function shouldDescendChild(child) {
    if (!child || child.nodeType !== 1) return false;
    if (SKIP_TAGS.has(child.tagName) || child.hasAttribute?.("data-hy-tr-block")) return false;
    if (child.tagName === "IFRAME") return true;
    if (child.shadowRoot) return true;
    if (isBlockLikeElement(child) || isDisplayContents(child)) return true;
    if (child.children && child.children.length > 0 && child.querySelector?.(DESCENDANT_BLOCK_SELECTOR)) {
      return true;
    }
    return false;
  }

  function observeRootIfNeeded(rootNode) {
    if (!rootNode || !mutationObs || observedShadowRoots.has(rootNode)) return;
    observedShadowRoots.add(rootNode);
    try {
      mutationObs.observe(rootNode, { childList: true, subtree: true });
    } catch {
      // Ignore unsupported root observe
    }
  }

  function findLastInlineChildWithText(node) {
    let last = null;
    for (const ch of node.childNodes || []) {
      if (ch.nodeType === 3 && String(ch.textContent || "").trim()) {
        last = ch;
      } else if (
        ch.nodeType === 1 &&
        !SKIP_TAGS.has(ch.tagName) &&
        !ch.hasAttribute?.("data-hy-tr-block") &&
        !shouldDescendChild(ch) &&
        extractCleanBlockText(ch).length > 0
      ) {
        last = ch;
      }
    }
    return last;
  }

  /**
   * Smart recursive DOM block collector (EdStem / SPA / iframe / Shadow DOM / KaTeX aware).
   * - Traverses open Shadow DOM (`node.shadowRoot`) and same-origin / `srcdoc` iframes that do not
   *   already host a content script.
   * - Descends through `display: contents`, custom inline wrappers, tables, flex/inline-block cards,
   *   and oversized containers (> 900 chars with children).
   * - Preserves direct prose inside mixed containers without moving existing React nodes.
   * - Falls back to a `TreeWalker(SHOW_TEXT)` pass if structured block traversal yields 0 results.
   */
  function collectPageBlocks(rootEl = document.body) {
    if (!rootEl) return [];
    const targetLang = publicConfig.immersiveTargetLang || "auto";
    const results = [];
    const seenNodes = new Set();

    function walk(node) {
      if (!node || node.nodeType !== 1) return;
      if (SKIP_TAGS.has(node.tagName)) return;
      if (node.hasAttribute?.("data-hy-dict-root") || node.hasAttribute?.("data-hy-tr-block")) return;
      const ceAttr = node.getAttribute?.("contenteditable");
      if (ceAttr !== "false" && (node.isContentEditable || ceAttr === "true" || ceAttr === "")) return;
      if (
        node.classList?.contains("katex") ||
        node.classList?.contains("MathJax") ||
        node.classList?.contains("monaco-editor") ||
        node.classList?.contains("cm-editor") ||
        node.classList?.contains("CodeMirror") ||
        node.classList?.contains("ace_editor")
      ) {
        return;
      }
      if (node.getAttribute?.("aria-hidden") === "true") return;

      // Same-origin / srcdoc / React-portal iframe fallback when content script wasn't injected there
      if (node.tagName === "IFRAME") {
        try {
          const iWin = node.contentWindow;
          const iBody = node.contentDocument?.body;
          if (iBody && !iWin?.__HY_CONTENT_LOADED__) {
            observeRootIfNeeded(iBody);
            walk(iBody);
          }
        } catch {
          // Cross-origin iframe: handled by all_frames content script broadcast
        }
        return;
      }

      // Traverse open Shadow DOM (Web Components / EdStem custom elements)
      if (node.shadowRoot) {
        observeRootIfNeeded(node.shadowRoot);
        for (const sc of [...(node.shadowRoot.children || [])]) {
          walk(sc);
        }
      }

      const children = node.children ? [...node.children] : [];

      // Always descend through `display: contents` wrappers or root containers
      if (isDisplayContents(node) || node === rootEl) {
        for (const c of children) walk(c);
        if (node === rootEl && results.length === 0) {
          collectTextNodeFallback(rootEl);
        }
        return;
      }

      const childContainers = children.filter((c) => shouldDescendChild(c));
      const meaningfulChildContainers = childContainers.filter((c) => {
        if (c.tagName === "IFRAME" || c.shadowRoot) return true;
        const t = extractCleanBlockText(c);
        return t.length >= 2;
      });

      if (meaningfulChildContainers.length > 0) {
        // Also preserve direct non-block prose inside mixed containers (e.g. <li>Text... <div>note</div></li>)
        if (
          isBlockLikeElement(node) &&
          !translatedNodes.has(node) &&
          !queuedNodes.has(node) &&
          !seenNodes.has(node) &&
          !node.closest?.(SKIP_ANCESTOR_SELECTOR) &&
          isElementVisible(node)
        ) {
          const directText = extractCleanBlockText(node, { excludeChildBlocks: true });
          if (
            isTranslatableParagraph(directText, targetLang) &&
            !(directText.length < 22 && node.closest?.("nav, footer, button"))
          ) {
            const lastInline = findLastInlineChildWithText(node);
            seenNodes.add(node);
            blockInsertMeta.set(node, {
              beforeNode: lastInline ? lastInline.nextSibling : meaningfulChildContainers[0],
              directTextOnly: true,
            });
            results.push({ node, text: directText });
          }
        }
        for (const c of children) {
          walk(c);
        }
        return;
      }

      const text = extractCleanBlockText(node);

      // Never reject a large wrapper with child elements as an oversized leaf — recurse instead
      if (children.length > 0 && text.length > 900) {
        for (const c of children) walk(c);
        return;
      }

      // Leaf block candidate (allow non-block custom elements if they hold clean leaf prose)
      if (!isBlockLikeElement(node)) {
        if (children.length > 0) {
          for (const c of children) walk(c);
          return;
        }
      }
      if (translatedNodes.has(node) || queuedNodes.has(node) || seenNodes.has(node)) return;
      if (node.closest?.(SKIP_ANCESTOR_SELECTOR)) return;
      if (!isElementVisible(node)) return;

      if (!isTranslatableParagraph(text, targetLang)) return;

      // Skip tiny chrome/navigation/button labels while keeping real headings/paragraphs
      if (text.length < 22 && node.closest?.("nav, footer, button")) return;

      seenNodes.add(node);
      blockInsertMeta.delete(node);
      results.push({ node, text });
    }

    function collectTextNodeFallback(scope) {
      const doc = scope.ownerDocument || document;
      if (typeof doc.createTreeWalker !== "function" || typeof NodeFilter === "undefined") return;
      const walker = doc.createTreeWalker(scope, NodeFilter.SHOW_TEXT);
      let textNode;
      while ((textNode = walker.nextNode())) {
        const raw = String(textNode.textContent || "").trim();
        if (raw.length < 4) continue;
        const parent = textNode.parentElement;
        if (!parent || parent === scope || SKIP_TAGS.has(parent.tagName)) continue;
        if (translatedNodes.has(parent) || queuedNodes.has(parent) || seenNodes.has(parent)) continue;
        if (parent.closest?.(SKIP_ANCESTOR_SELECTOR)) continue;
        if (!isElementVisible(parent)) continue;
        const fullText = extractCleanBlockText(parent);
        if (!isTranslatableParagraph(fullText, targetLang)) continue;
        if (fullText.length < 22 && parent.closest?.("nav, footer, button")) continue;
        seenNodes.add(parent);
        blockInsertMeta.delete(parent);
        results.push({ node: parent, text: fullText });
      }
    }

    walk(rootEl);
    return results;
  }

  function attachBlurHoverHandlers(trEl) {
    if (trEl._hyBlurBound) return;
    trEl._hyBlurBound = true;
    trEl.addEventListener("pointerenter", () => {
      if (trEl.getAttribute("data-hy-blur-hover") === "1") {
        trEl.style.filter = "none";
      }
    });
    trEl.addEventListener("pointerleave", () => {
      if (
        trEl.getAttribute("data-hy-blur-hover") === "1" &&
        trEl.getAttribute("data-hy-blur-revealed") !== "1"
      ) {
        trEl.style.filter = "blur(4.5px)";
      }
    });
    trEl.addEventListener("click", (ev) => {
      if (trEl.getAttribute("data-hy-blur-hover") !== "1") return;
      ev.stopPropagation();
      const locked = trEl.getAttribute("data-hy-blur-revealed") === "1";
      if (locked) {
        trEl.removeAttribute("data-hy-blur-revealed");
        trEl.style.filter = "blur(4.5px)";
      } else {
        trEl.setAttribute("data-hy-blur-revealed", "1");
        trEl.style.filter = "none";
      }
    });
  }

  function injectTranslationNode(targetNode, translatedText) {
    if (!targetNode?.isConnected) return;
    let trEl = targetNode.querySelector?.(":scope > [data-hy-tr-block='1']");
    if (!trEl) {
      const doc = targetNode.ownerDocument || document;
      trEl = doc.createElement("span");
      trEl.setAttribute("data-hy-tr-block", "1");
      trEl.setAttribute("translate", "no");
      attachBlurHoverHandlers(trEl);
      const meta = blockInsertMeta.get(targetNode);
      if (meta?.beforeNode && meta.beforeNode.parentNode === targetNode) {
        targetNode.insertBefore(trEl, meta.beforeNode);
      } else {
        targetNode.appendChild(trEl);
      }
    }
    trEl.textContent = translatedText;
    translatedNodes.add(targetNode);
    trackedNodes.add(targetNode);
    applyDisplayModeToNode(targetNode);
  }

  function removeTranslationFromNode(targetNode) {
    if (!targetNode?.isConnected) return;
    targetNode.querySelectorAll?.(":scope > [data-hy-tr-block='1']").forEach((n) => n.remove());
    targetNode.querySelectorAll?.("[data-hy-orig-hidden='1']").forEach((child) => {
      child.style.display = "";
      child.removeAttribute("data-hy-orig-hidden");
    });
    targetNode.removeAttribute("data-hy-mode");
    trackedNodes.delete(targetNode);
    translatedNodes.delete(targetNode);
    blockInsertMeta.delete(targetNode);
  }

  function applyDisplayModeToNode(targetNode) {
    if (!targetNode?.isConnected) return;
    const trEl = targetNode.querySelector?.(":scope > [data-hy-tr-block='1']");
    if (!trEl) return;
    const theme = detectPageTheme();
    const meta = blockInsertMeta.get(targetNode);
    const effectiveMode = meta?.directTextOnly ? "bilingual" : pageTrDisplayMode;

    applyImmersiveBlockStyle(trEl, publicConfig.immersiveStyle, {
      displayMode: effectiveMode,
      theme,
    });

    if (effectiveMode === "translated") {
      for (const child of targetNode.childNodes) {
        if (child === trEl) continue;
        if (child.nodeType === 1) {
          child.setAttribute("data-hy-orig-hidden", "1");
          child.style.display = "none";
        }
      }
      targetNode.setAttribute("data-hy-mode", "translated");
    } else {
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
        const msg = resp.fatalError.message || "Translation unavailable";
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

  function isNearViewport(node) {
    try {
      const rect = node.getBoundingClientRect?.();
      if (!rect) return true;
      const vh = window.innerHeight || 900;
      const vw = window.innerWidth || 1280;
      return rect.bottom >= -320 && rect.top <= vh + 320 && rect.right >= -100 && rect.left <= vw + 100;
    } catch {
      return true;
    }
  }

  function observeBlocks(blocks, session) {
    if (blocks.length === 0) return;
    pageTrTotal += blocks.length;
    syncFabUi();

    const eager = [];
    const deferred = [];
    for (const b of blocks) {
      queuedNodes.add(b.node);
      // Enqueue visible / near-viewport blocks and same-origin iframe blocks immediately
      // so nested scroll panes (e.g. EdStem) or cross-document nodes never stall waiting on IntersectionObserver.
      if (b.node.ownerDocument !== document || isNearViewport(b.node)) {
        eager.push(b);
      } else {
        deferred.push(b);
      }
    }

    if (eager.length > 0) {
      pendingQueue.push(...eager);
      scheduleQueueFlush(session);
    }

    if (deferred.length > 0 && typeof IntersectionObserver === "function") {
      if (!intersectionObs) {
        intersectionObs = new IntersectionObserver(
          (entries) => {
            if (!pageTrActive || session !== pageTrSession) return;
            for (const entry of entries) {
              if (!entry.isIntersecting) continue;
              const node = entry.target;
              intersectionObs.unobserve(node);
              const meta = blockInsertMeta.get(node);
              const text = extractCleanBlockText(node, {
                excludeChildBlocks: Boolean(meta?.directTextOnly),
              });
              if (text) pendingQueue.push({ node, text });
            }
            if (pendingQueue.length > 0) scheduleQueueFlush(session);
          },
          { rootMargin: "320px 0px" }
        );
      }
      for (const b of deferred) {
        intersectionObs.observe(b.node);
      }
    } else if (deferred.length > 0) {
      pendingQueue.push(...deferred);
      scheduleQueueFlush(session);
    }
  }

  function startPageTranslation({ broadcast = true } = {}) {
    if (isCurrentSiteBlocked()) {
      showToast("Excluded site 本站已排除", { showOptions: true });
      return;
    }
    if (IS_TOP_FRAME) ensureMounted();
    pageTrActive = true;
    pageTrSession += 1;
    const session = pageTrSession;
    pageTrDone = 0;
    pageTrTotal = 0;
    pageTrInflight = 0;
    pendingQueue = [];
    observedShadowRoots = new WeakSet();

    if (typeof MutationObserver === "function" && !mutationObs && document.body) {
      mutationObs = new MutationObserver(() => {
        if (!pageTrActive || session !== pageTrSession) return;
        if (mutationDebounceTimer) clearTimeout(mutationDebounceTimer);
        mutationDebounceTimer = setTimeout(() => {
          if (!pageTrActive || session !== pageTrSession) return;
          const fresh = collectPageBlocks(document.body);
          if (fresh.length > 0) observeBlocks(fresh, session);
        }, 450);
      });
      mutationObs.observe(document.body, { childList: true, subtree: true });
    }

    const blocks = collectPageBlocks(document.body);
    if (blocks.length > 0) {
      observeBlocks(blocks, session);
    } else if (IS_TOP_FRAME && !document.querySelector?.("iframe")) {
      showToast("Waiting for translatable content / 当前区域暂未发现正文，动态加载后会自动翻译", {
        durationMs: 3200,
      });
    }

    syncFabUi();
    if (broadcast && IS_TOP_FRAME) {
      sendMessage({ type: "HY_SYNC_TAB_TRANSLATION", active: true }).catch(() => {});
    }
  }

  function stopPageTranslation({ broadcast = true } = {}) {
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
    for (const node of [...trackedNodes]) {
      removeTranslationFromNode(node);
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
    observedShadowRoots = new WeakSet();
    syncFabUi();
    if (broadcast && IS_TOP_FRAME) {
      sendMessage({ type: "HY_SYNC_TAB_TRANSLATION", active: false }).catch(() => {});
    }
  }

  function togglePageTranslation() {
    if (!IS_TOP_FRAME) {
      sendMessage({ type: "HY_TOGGLE_TAB_TRANSLATION" }).catch(() => {});
      return { active: !pageTrActive, done: pageTrDone, total: pageTrTotal, displayMode: pageTrDisplayMode };
    }
    if (pageTrActive) stopPageTranslation({ broadcast: true });
    else startPageTranslation({ broadcast: true });
    return { active: pageTrActive, done: pageTrDone, total: pageTrTotal, displayMode: pageTrDisplayMode };
  }

  function findEnclosingBlock(startNode) {
    let cur = startNode?.nodeType === 1 ? startNode : startNode?.parentElement;
    while (cur && cur !== document.body && cur !== document.documentElement) {
      if (SKIP_TAGS.has(cur.tagName)) return null;
      if (isBlockLikeElement(cur)) return cur;
      cur = cur.parentElement;
    }
    return null;
  }

  /**
   * Single-sentence / single-paragraph translation shortcut (default Option+S / Alt+S).
   * Supports both "inline" (directly under the paragraph, toggleable) and "popover" display.
   */
  async function translateSelectionOrHoveredBlock() {
    const sel = readCurrentSelection();
    const display = publicConfig.selectionTranslateDisplay || "inline";

    if (sel && display === "popover") {
      openLookupCard(sel.text, sel.rect, "sentence");
      return;
    }

    // Inline mode: locate block from selection or from current pointer hover
    let block = null;
    let queryText = "";
    if (sel) {
      const range = window.getSelection().getRangeAt(0);
      block = findEnclosingBlock(range.commonAncestorContainer);
      queryText = sel.text;
    } else if (lastPointerX || lastPointerY) {
      const hovered = document.elementFromPoint?.(lastPointerX, lastPointerY);
      block = findEnclosingBlock(hovered);
      if (block) queryText = extractCleanBlockText(block);
    }

    if (!block || !queryText) {
      if (sel) openLookupCard(sel.text, sel.rect, "sentence");
      return;
    }

    // Toggle off if this paragraph already has an inline translation
    if (block.querySelector?.(":scope > [data-hy-tr-block='1']")) {
      removeTranslationFromNode(block);
      return;
    }

    const targetLang = publicConfig.immersiveTargetLang || "auto";
    const cacheKey = `${targetLang}|${queryText}`;
    if (trCache.has(cacheKey)) {
      injectTranslationNode(block, trCache.get(cacheKey));
      return;
    }

    injectTranslationNode(block, "Translating 翻译中…");
    const resp = await sendMessage({
      type: "HY_TRANSLATE",
      query: queryText,
      forceSentence: true,
      targetLang,
    });
    const tr = resp?.result?.translation;
    if (resp?.ok && tr?.status === "translated" && tr.translation) {
      trCache.set(cacheKey, tr.translation);
      injectTranslationNode(block, tr.translation);
    } else {
      removeTranslationFromNode(block);
      showToast(resp?.result?.message || tr?.message || "Translation unavailable", {
        showOptions: true,
        durationMs: 4500,
      });
    }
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
    hideFabPanel();
    pendingSelection = "";
    pendingRect = null;
  }

  function showTrigger(query, rect) {
    if (!publicConfig.triggers?.icon) return;
    ensureMounted();
    hideCard();
    pendingSelection = query;
    pendingRect = rect;
    const scLabel = formatShortcut(publicConfig.shortcuts?.lookupSelection || DEFAULT_SHORTCUTS.lookupSelection);
    triggerBtn.title = `Hy-dictionary (${scLabel})`;
    // Place the compact 20px icon near the end of the selection so it doesn't cover the next line's start.
    const anchor = {
      left: (rect.endRight ?? rect.right ?? rect.left) + 4,
      top: rect.endTop ?? rect.top,
      bottom: (rect.endBottom ?? rect.bottom) + 2,
    };
    const vp = getViewportBox();
    const trigSize = IS_MOBILE || window.matchMedia?.("(pointer: coarse)")?.matches ? 44 : 22;
    const pos = clampPopoverPosition(
      anchor,
      { width: trigSize, height: trigSize },
      vp,
      6,
      4
    );
    triggerBtn.style.left = `${pos.left}px`;
    triggerBtn.style.top = `${pos.top}px`;
    triggerBtn.classList.remove("hy-hidden");
  }

  function openOptionsPage() {
    sendMessage({ type: "HY_OPEN_OPTIONS" });
  }

  async function openLookupCard(query, anchorRect, mode = "auto") {
    ensureMounted();
    hideTrigger();
    hideFabPanel();

    const seq = ++lookupSeq;
    aiSeq += 1;

    const vp = getViewportBox();
    const rect = anchorRect || {
      left: Math.max(vp.offsetLeft + 16, vp.offsetLeft + vp.width / 2 - 195),
      top: vp.offsetTop + 64,
      bottom: vp.offsetTop + 64,
    };
    const pos = clampPopoverPosition(
      rect,
      { width: 390, height: 340 },
      vp,
      10,
      8
    );

    cardEl.replaceChildren();
    cardEl.style.left = `${pos.left}px`;
    cardEl.style.top = `${pos.top}px`;
    cardEl.classList.remove("hy-hidden");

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

    const body = el(document, "div", "hy-card-body");
    body.appendChild(el(document, "div", "hy-status-line", "Looking up…"));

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
      aiMount.replaceChildren(el(document, "div", "hy-status-line", "Requesting AI…"));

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

    const resp = await sendMessage({ type: "HY_LOOKUP", query, mode });
    if (seq !== lookupSeq) return;

    body.replaceChildren();

    if (!resp?.ok || !resp.result) {
      modePill.textContent = "Error";
      body.appendChild(el(document, "div", "hy-muted-msg", resp?.error || "Lookup failed."));
      body.appendChild(aiMount);
      return;
    }

    const res = resp.result;
    const online = Boolean(res.bridgeOnline);
    dot.classList.toggle("hy-online", online);
    modePill.textContent = res.mode === "bridge" ? "Desktop" : "Standalone";
    openDeskBtn.classList.toggle("hy-hidden", !online);

    if (res.status === "auth_error" || res.status === "origin_forbidden") {
      body.appendChild(el(document, "div", "hy-muted-msg", res.message || "Authentication failed."));
      const optBtn = el(document, "button", "hy-btn hy-btn-sm", "Options 设置");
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
      const maxHits = Number(publicConfig.popoverMaxHits ?? 1);
      const visibleHits = maxHits > 0 ? hits.slice(0, maxHits) : hits;
      visibleHits.forEach((hit, idx) => {
        body.appendChild(renderHitCard(document, hit, { collapsed: idx > 0, senseLimit: 3 }));
      });
    } else if (!res.translation) {
      body.appendChild(el(document, "div", "hy-muted-msg", res.message || `No result for “${query}”.`));
    }

    if (Array.isArray(res.source_errors) && res.source_errors.length > 0) {
      body.appendChild(el(document, "div", "hy-foot-meta", `Errors: ${res.source_errors.join("; ")}`));
    }

    body.appendChild(aiMount);

    const measured = cardEl.getBoundingClientRect();
    const reclamped = clampPopoverPosition(
      rect,
      { width: measured.width || 390, height: measured.height || 340 },
      getViewportBox(),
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
    const range = sel.getRangeAt(0);
    const box = range.getBoundingClientRect();
    if (!box || (box.width === 0 && box.height === 0)) return null;
    const rects = range.getClientRects?.();
    const last = rects && rects.length > 0 ? rects[rects.length - 1] : box;
    return {
      text,
      rect: {
        left: box.left,
        right: box.right,
        top: box.top,
        bottom: box.bottom,
        endRight: last.right,
        endTop: last.top,
        endBottom: last.bottom,
      },
    };
  }

  function eventIsInsideHost(ev) {
    if (!host) return false;
    if (ev.target === host) return true;
    const path = typeof ev.composedPath === "function" ? ev.composedPath() : [];
    return path.includes(host);
  }

  document.addEventListener("mousemove", (ev) => {
    lastPointerX = ev.clientX;
    lastPointerY = ev.clientY;
  }, { passive: true });

  document.addEventListener("mousedown", (ev) => {
    if (Date.now() - lastTouchAt < 700) return;
    if (eventIsInsideHost(ev)) return;
    hideAll();
  });

  let touchSelectionTimer = null;
  let selectionTriggerTimer = null;
  let lastTouchAt = 0;
  let dismissedOnTouchStart = false;
  let dismissedSelectionText = "";
  let suppressedSelectionText = "";

  function isOverlayOpen() {
    return Boolean(
      (cardEl && !cardEl.classList.contains("hy-hidden")) ||
      (triggerBtn && !triggerBtn.classList.contains("hy-hidden")) ||
      (fabPanel && !fabPanel.classList.contains("hy-hidden"))
    );
  }

  function triggerFromCurrentSelection(delayMs = 10) {
    if (isCurrentSiteBlocked()) return;
    const triggers = publicConfig.triggers || { icon: true, shortcut: true, instant: false };
    if (!triggers.icon && !triggers.instant) return;
    if (selectionTriggerTimer) {
      clearTimeout(selectionTriggerTimer);
      selectionTriggerTimer = null;
    }

    selectionTriggerTimer = setTimeout(() => {
      selectionTriggerTimer = null;
      const sel = readCurrentSelection();
      if (!sel) return;
      // Touch selectionchange can arrive after a tap dismisses the overlay.
      // Require a different selection before offering the same lookup again.
      if (sel.text === suppressedSelectionText) return;
      suppressedSelectionText = "";
      if (triggers.instant) {
        if (publicConfig.bridgeEnabled || publicConfig.standaloneOnlineEnabled) {
          openLookupCard(sel.text, sel.rect, "auto");
        } else if (triggers.icon) {
          showTrigger(sel.text, sel.rect);
        }
      } else if (triggers.icon) {
        showTrigger(sel.text, sel.rect);
      }
    }, delayMs);
  }

  document.addEventListener("touchstart", (ev) => {
    lastTouchAt = Date.now();
    dismissedOnTouchStart = false;
    if (eventIsInsideHost(ev)) return;
    if (isOverlayOpen()) {
      dismissedOnTouchStart = true;
      dismissedSelectionText = readCurrentSelection()?.text || "";
      suppressedSelectionText = dismissedSelectionText;
      hideAll();
    }
  }, { passive: true });

  document.addEventListener("touchend", (ev) => {
    lastTouchAt = Date.now();
    if (eventIsInsideHost(ev)) return;
    if (isEditableTarget(ev.target)) return;
    if (dismissedOnTouchStart) {
      dismissedOnTouchStart = false;
      const currentText = readCurrentSelection()?.text || "";
      if (!currentText || currentText === dismissedSelectionText) {
        return;
      }
      dismissedSelectionText = "";
    }
    triggerFromCurrentSelection(80);
  }, { passive: true });

  // iOS / iPadOS Safari & Android browsers adjust text selection handles via selectionchange.
  document.addEventListener("selectionchange", () => {
    if (!IS_MOBILE && Date.now() - lastTouchAt > 15000) return;
    if (isCurrentSiteBlocked()) return;
    if (isEditableTarget(document.activeElement)) return;
    if (touchSelectionTimer) clearTimeout(touchSelectionTimer);
    touchSelectionTimer = setTimeout(() => {
      touchSelectionTimer = null;
      if (isEditableTarget(document.activeElement)) return;
      const sel = readCurrentSelection();
      if (!sel) {
        // iOS may retain the same text after a collapsed selection is selected again.
        if (IS_IOS) suppressedSelectionText = "";
        hideTrigger();
        return;
      }
      if (cardEl && !cardEl.classList.contains("hy-hidden")) return;
      triggerFromCurrentSelection(0);
    }, 260);
  });

  document.addEventListener("mouseup", (ev) => {
    if (Date.now() - lastTouchAt < 700) return;
    if (ev.button !== 0) return;
    if (eventIsInsideHost(ev)) return;
    if (isCurrentSiteBlocked()) return;
    if (isEditableTarget(ev.target)) return;
    triggerFromCurrentSelection(10);
  });

  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      hideAll();
      return;
    }
    if (isCurrentSiteBlocked()) return;

    const triggers = publicConfig.triggers || { icon: true, shortcut: true, instant: false };
    const sc = publicConfig.shortcuts || DEFAULT_SHORTCUTS;

    // 1. Lookup selection shortcut (default Option+D / Alt+D)
    if (triggers.shortcut && matchesShortcut(ev, sc.lookupSelection)) {
      const sel = readCurrentSelection();
      if (sel) {
        ev.preventDefault();
        openLookupCard(sel.text, sel.rect, "auto");
      }
      return;
    }

    // 2. Full-page bilingual translation shortcut (default Option+T / Alt+T)
    if (!isEditableTarget(ev.target) && matchesShortcut(ev, sc.translatePage)) {
      ev.preventDefault();
      togglePageTranslation();
      return;
    }

    // 3. Single-sentence / single-paragraph translation shortcut (default Option+S / Alt+S)
    if (!isEditableTarget(ev.target) && matchesShortcut(ev, sc.translateSelection)) {
      ev.preventDefault();
      translateSelectionOrHoveredBlock();
    }
  });

  if (ext?.runtime?.onMessage) {
    const isPromiseBrowser = Boolean(globalThis.browser?.runtime?.onMessage);
    const reply = (payload, sendResponse) => {
      if (isPromiseBrowser) return Promise.resolve(payload);
      sendResponse?.(payload);
      return false;
    };

    ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
      if (message?.type === "HY_SHOW_LOOKUP") {
        const q = normalizeSelectionText(message.query || "");
        if (q) {
          const sel = readCurrentSelection();
          openLookupCard(q, sel?.rect || null, "auto");
        }
        return reply({ ok: true }, sendResponse);
      }
      if (message?.type === "HY_TOGGLE_PAGE_TRANSLATE") {
        if (!IS_TOP_FRAME) return undefined;
        const state = togglePageTranslation();
        return reply({ ok: true, ...state }, sendResponse);
      }
      if (message?.type === "HY_SET_PAGE_TRANSLATE") {
        const wantActive = Boolean(message.active);
        if (wantActive && !pageTrActive) {
          startPageTranslation({ broadcast: false });
        } else if (!wantActive && pageTrActive) {
          stopPageTranslation({ broadcast: false });
        }
        return reply(
          {
            ok: true,
            active: pageTrActive,
            done: pageTrDone,
            total: pageTrTotal,
            displayMode: pageTrDisplayMode,
          },
          sendResponse
        );
      }
      if (message?.type === "HY_GET_PAGE_TRANSLATE_STATE") {
        if (!IS_TOP_FRAME) return undefined;
        return reply(
          {
            ok: true,
            active: pageTrActive,
            done: pageTrDone,
            total: pageTrTotal,
            displayMode: pageTrDisplayMode,
            fabVisible: !fabDismissedForTab && publicConfig.immersiveFabState === "visible",
            fabState: fabDismissedForTab ? "hidden" : publicConfig.immersiveFabState,
          },
          sendResponse
        );
      }
      if (message?.type === "HY_SHOW_FAB") {
        if (!IS_TOP_FRAME) return undefined;
        fabDismissedForTab = false;
        publicConfig.immersiveFabState = "visible";
        publicConfig.immersiveFabEnabled = true;
        syncFabVisibility();
        return reply({ ok: true, fabState: "visible" }, sendResponse);
      }
      return undefined;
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
