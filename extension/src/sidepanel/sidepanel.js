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
    isMobileDevice,
    copyToClipboard,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  } = shared;

  const isMobile = typeof isMobileDevice === "function" && isMobileDevice();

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
  const photoFileInput = document.getElementById("photo-file-input");
  const photoPickBtn = document.getElementById("photo-pick-btn");
  const photoPanel = document.getElementById("photo-panel");
  const photoPreview = document.getElementById("photo-preview");
  const photoMeta = document.getElementById("photo-meta");
  const photoClearBtn = document.getElementById("photo-clear-btn");
  const photoTargetLang = document.getElementById("photo-target-lang");
  const photoEngine = document.getElementById("photo-engine");
  const photoResult = document.getElementById("photo-result");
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
  let photoSeq = 0;
  let pendingPhotoDataUrl = "";
  let lastPhotoResponse = null;
  let photoViewMode = "bilingual"; // "bilingual" | "source" | "translation"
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

  function clearPhoto() {
    photoSeq += 1;
    pendingPhotoDataUrl = "";
    lastPhotoResponse = null;
    photoPreview.removeAttribute("src");
    photoMeta.textContent = "";
    photoResult.replaceChildren();
    photoResult.classList.add("hy-hidden");
    photoPanel.classList.add("hy-hidden");
    if (photoFileInput) photoFileInput.value = "";
  }

  function formatBytes(n) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
    return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function compressImageBlob(blob) {
    const rawDataUrl = await new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ""));
      reader.onerror = () => reject(new Error("Failed to read image"));
      reader.readAsDataURL(blob);
    });

    const img = await new Promise((resolve, reject) => {
      const im = new Image();
      im.onload = () => resolve(im);
      im.onerror = () => reject(new Error("Unsupported image format"));
      im.src = rawDataUrl;
    });

    const maxEdge = 1600;
    let w = img.naturalWidth || img.width;
    let h = img.naturalHeight || img.height;
    const needsResize = w > maxEdge || h > maxEdge;

    // Keep small crisp PNGs/JPEGs untouched; otherwise resize/compress cleanly on canvas.
    if (!needsResize && rawDataUrl.length <= 450 * 1024) {
      return { dataUrl: rawDataUrl, width: w, height: h };
    }

    if (needsResize) {
      const scale = maxEdge / Math.max(w, h);
      w = Math.max(1, Math.round(w * scale));
      h = Math.max(1, Math.round(h * scale));
    }

    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d");
    if (!ctx) return { dataUrl: rawDataUrl, width: w, height: h };
    ctx.drawImage(img, 0, 0, w, h);

    let out = canvas.toDataURL("image/jpeg", 0.86);
    if (out.length > 3.5 * 1024 * 1024) {
      out = canvas.toDataURL("image/jpeg", 0.72);
    }
    return { dataUrl: out, width: w, height: h };
  }

  async function loadPhotoBlob(blob) {
    if (!blob || !String(blob.type || "").startsWith("image/")) return;
    const loadSeq = ++photoSeq;
    try {
      statusLine.textContent = "Preparing image…";
      const { dataUrl, width, height } = await compressImageBlob(blob);
      if (loadSeq !== photoSeq) return;
      pendingPhotoDataUrl = dataUrl;
      lastPhotoResponse = null;
      photoPreview.src = dataUrl;
      const approxBytes = Math.round((dataUrl.length * 3) / 4);
      photoMeta.textContent = `${width}×${height} · ${formatBytes(approxBytes)}`;
      photoResult.replaceChildren();
      photoResult.classList.add("hy-hidden");
      photoPanel.classList.remove("hy-hidden");
      runPhotoTranslate();
    } catch (err) {
      if (loadSeq !== photoSeq) return;
      statusLine.textContent = err?.message || "Failed to load image.";
    }
  }

  function renderPhotoResult(res) {
    photoResult.replaceChildren();
    photoResult.classList.remove("hy-hidden");

    if (!res || res.status !== "ok") {
      photoResult.appendChild(
        el(document, "div", "hy-muted-msg", res?.message || "Photo translation failed.")
      );
      const errActions = el(document, "div", "photo-controls hy-mt-6");
      if (res?.status === "not_configured" || res?.status === "auth_error") {
        const optBtn = el(document, "button", "hy-btn hy-btn-xs", "Options 设置");
        optBtn.type = "button";
        optBtn.addEventListener("click", () => sendMessage({ type: "HY_OPEN_OPTIONS" }));
        errActions.appendChild(optBtn);
      }
      const retryBtn = el(document, "button", "hy-btn hy-btn-primary hy-btn-xs", "Retry 重试");
      retryBtn.type = "button";
      retryBtn.addEventListener("click", runPhotoTranslate);
      errActions.appendChild(retryBtn);
      photoResult.appendChild(errActions);
      return;
    }

    lastPhotoResponse = res;
    const bar = el(document, "div", "photo-res-bar");

    const modeSeg = el(document, "div", "photo-view-seg");
    for (const opt of [
      { id: "bilingual", label: "双语" },
      { id: "source", label: "原文" },
      { id: "translation", label: "译文" },
    ]) {
      const b = el(
        document,
        "button",
        `hy-btn hy-btn-xs${photoViewMode === opt.id ? " hy-btn-primary" : ""}`,
        opt.label
      );
      b.type = "button";
      b.addEventListener("click", () => {
        photoViewMode = opt.id;
        renderPhotoResult(res);
      });
      modeSeg.appendChild(b);
    }

    const copyBtn = el(document, "button", "hy-btn hy-btn-xs", "Copy 复制");
    copyBtn.type = "button";
    copyBtn.addEventListener("click", async () => {
      const segs = Array.isArray(res.segments) ? res.segments : [];
      let text = "";
      if (photoViewMode === "source") {
        text = res.source_text || segs.map((s) => s.source).filter(Boolean).join("\n");
      } else if (photoViewMode === "translation") {
        text = res.translation_text || segs.map((s) => s.translation).filter(Boolean).join("\n");
      } else {
        text = segs
          .map((s) => [s.source, s.translation].filter(Boolean).join("\n"))
          .filter(Boolean)
          .join("\n\n");
      }
      if (!text) return;
      const ok = await copyToClipboard(text);
      copyBtn.textContent = ok ? "Copied ✓" : "Copy failed";
      setTimeout(() => { copyBtn.textContent = "Copy 复制"; }, 1400);
    });

    bar.appendChild(modeSeg);
    bar.appendChild(copyBtn);
    photoResult.appendChild(bar);

    const list = el(document, "div", "photo-seg-list");
    const segs = Array.isArray(res.segments) ? res.segments : [];
    if (segs.length === 0) {
      list.appendChild(el(document, "div", "hy-muted-msg", "No text detected in image 未识别到文字。"));
    } else {
      for (const seg of segs) {
        const item = el(document, "div", `photo-seg photo-seg-${seg.kind || "paragraph"}`);
        if (photoViewMode !== "translation" && seg.source) {
          item.appendChild(el(document, "div", "photo-seg-src", `${seg.prefix || ""}${seg.source}`));
        }
        if (photoViewMode !== "source" && seg.translation) {
          item.appendChild(el(document, "div", "photo-seg-tr", seg.translation));
        }
        if (item.childNodes.length > 0) list.appendChild(item);
      }
    }
    photoResult.appendChild(list);

    const provParts = [res.profile_name || res.provenance || "Vision"];
    if (res.model) provParts.push(res.model);
    if (res.cached) provParts.push("cached");
    photoResult.appendChild(el(document, "div", "hy-foot-meta", provParts.join(" · ")));
  }

  async function runPhotoTranslate() {
    if (!pendingPhotoDataUrl) return;
    const seq = ++photoSeq;
    photoResult.classList.remove("hy-hidden");
    photoResult.replaceChildren(el(document, "div", "hy-muted-msg", "Recognizing & translating image…"));
    statusLine.textContent = "Recognizing & translating image…";

    const resp = await sendMessage({
      type: "HY_TRANSLATE_PHOTO",
      imageDataUrl: pendingPhotoDataUrl,
      targetLang: photoTargetLang.value || "auto",
      engine: photoEngine.value || "auto",
      explicitUserAction: true,
    });
    if (seq !== photoSeq) return;

    if (resp?.ok && resp.result) {
      renderPhotoResult(resp.result);
      statusLine.textContent =
        resp.result.status === "ok"
          ? `Photo translated (${resp.result.segments?.length || 0} blocks)`
          : resp.result.message || "Photo translation failed.";
    } else {
      renderPhotoResult({ status: "error", message: resp?.error || "Photo translation failed." });
    }
  }

  function clearAll() {
    lookupSeq += 1;
    aiSeq += 1;
    currentQuery = "";
    queryInput.value = "";
    autoGrow();
    clearPhoto();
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
  photoPickBtn.addEventListener("click", () => photoFileInput.click());
  photoClearBtn.addEventListener("click", clearPhoto);
  photoEngine.addEventListener("change", () => {
    if (pendingPhotoDataUrl) runPhotoTranslate();
  });
  photoTargetLang.addEventListener("change", () => {
    if (pendingPhotoDataUrl) runPhotoTranslate();
  });
  photoFileInput.addEventListener("change", () => {
    const file = photoFileInput.files?.[0];
    photoFileInput.value = "";
    if (file) loadPhotoBlob(file);
  });

  // Paste image directly anywhere in the Side Panel (⌘V / Ctrl+V)
  document.addEventListener("paste", (ev) => {
    const items = ev.clipboardData?.items;
    if (!items) return;
    for (const item of items) {
      if (item.kind === "file" && String(item.type || "").startsWith("image/")) {
        const blob = item.getAsFile();
        if (blob) {
          ev.preventDefault();
          loadPhotoBlob(blob);
          return;
        }
      }
    }
  });

  // Drag & drop image onto the Side Panel
  document.body.addEventListener("dragover", (ev) => {
    if (ev.dataTransfer?.types?.includes("Files")) {
      ev.preventDefault();
      document.body.classList.add("drag-over");
    }
  });
  document.body.addEventListener("dragleave", (ev) => {
    if (ev.target === document.body) document.body.classList.remove("drag-over");
  });
  document.body.addEventListener("drop", (ev) => {
    document.body.classList.remove("drag-over");
    const file = ev.dataTransfer?.files?.[0];
    if (file && String(file.type || "").startsWith("image/")) {
      ev.preventDefault();
      loadPhotoBlob(file);
    }
  });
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

  // On mobile standalone browsers, Local OCR (macOS Apple Vision via desktop bridge) is unavailable.
  if (isMobile && photoEngine) {
    const localOpt = photoEngine.querySelector('option[value="apple-vision"]');
    if (localOpt) localOpt.remove();
  }

  if (!isMobile) {
    refreshHealth(false);
  }
  loadHistory();
  consumePendingQuery();
  if (!isMobile) {
    queryInput.focus();
  }
})();
