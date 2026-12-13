/**
 * Hy-dictionary Extension Options page.
 * Manages Desktop Bridge pairing, multi-provider & multi-model Standalone mode,
 * multi-select triggers, custom editable shortcuts (Option/Alt aware), and Page Translation.
 */
(function () {
  "use strict";

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const {
    DEFAULT_IMMERSIVE_STYLE,
    normalizeImmersiveStyle,
    applyImmersiveBlockStyle,
    sendMessage,
    formatShortcut,
    shortcutFromKeyEvent,
    el,
  } = shared;

  const bridgeEnabled = document.getElementById("bridge-enabled");
  const bridgeUrl = document.getElementById("bridge-url");
  const bridgeToken = document.getElementById("bridge-token");
  const bridgeTokenToggle = document.getElementById("bridge-token-toggle");
  const testBridgeBtn = document.getElementById("test-bridge");
  const bridgeTestStatus = document.getElementById("bridge-test-status");

  const defaultServiceSelect = document.getElementById("standalone-default-service");
  const standaloneOnline = document.getElementById("standalone-online");
  const providersList = document.getElementById("providers-list");
  const standaloneAiEnabled = document.getElementById("standalone-ai-enabled");
  const aiModelsSection = document.getElementById("ai-models-section");
  const aiPreset = document.getElementById("ai-preset");
  const addAiModelBtn = document.getElementById("add-ai-model");
  const aiModelsList = document.getElementById("ai-models-list");

  const triggerIcon = document.getElementById("trigger-icon");
  const triggerShortcut = document.getElementById("trigger-shortcut");
  const triggerInstant = document.getElementById("trigger-instant");
  const resetShortcutsBtn = document.getElementById("reset-shortcuts");
  const scLookupBtn = document.getElementById("sc-lookup");
  const scPageBtn = document.getElementById("sc-page");
  const scSelectionBtn = document.getElementById("sc-selection");
  const selectionTrDisplay = document.getElementById("selection-tr-display");
  const popoverMaxHits = document.getElementById("popover-max-hits");
  const blockedSites = document.getElementById("blocked-sites");

  const immersiveFabState = document.getElementById("immersive-fab-state");
  const immersiveFabAutoShrink = document.getElementById("immersive-fab-autoshrink");
  const immersiveDisplay = document.getElementById("immersive-display");
  const immersiveTarget = document.getElementById("immersive-target");
  const immersiveStylePreset = document.getElementById("immersive-style-preset");
  const immersiveStyleFont = document.getElementById("immersive-style-font");
  const immersiveStyleSize = document.getElementById("immersive-style-size");
  const immersiveStyleSizeVal = document.getElementById("immersive-style-size-val");
  const immersiveStyleOpacity = document.getElementById("immersive-style-opacity");
  const immersiveStyleOpacityVal = document.getElementById("immersive-style-opacity-val");
  const immersiveStyleColor = document.getElementById("immersive-style-color");
  const immersiveStyleCustomColor = document.getElementById("immersive-style-custom-color");
  const immersiveStylePreview = document.getElementById("immersive-style-preview");

  const saveStatus = document.getElementById("save-status");
  const resetBtn = document.getElementById("reset-btn");

  const DEFAULT_SHORTCUTS = {
    lookupSelection: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyD" },
    translatePage: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyT" },
    translateSelection: { altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, code: "KeyS" },
  };

  const AI_PRESETS = {
    gemini: { name: "Gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai", model: "gemini-2.5-flash" },
    openai: { name: "OpenAI", baseUrl: "https://api.openai.com/v1", model: "gpt-4o-mini" },
    deepseek: { name: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat" },
    ollama: { name: "Ollama", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5:7b" },
    custom: { name: "Custom AI", baseUrl: "https://api.openai.com/v1", model: "" },
  };

  const DEFAULT_FORM = {
    bridgeEnabled: true,
    bridgeUrl: "http://127.0.0.1:18423",
    bridgeToken: "",
    standaloneOnlineEnabled: true,
    standaloneProviders: [
      { id: "mymemory", type: "mymemory", name: "MyMemory (Free)", enabled: true },
      { id: "deepl", type: "deepl", name: "DeepL API", enabled: false, apiKey: "" },
      { id: "custom-http", type: "custom-http", name: "Custom HTTP", enabled: false, endpoint: "" },
    ],
    standaloneAiEnabled: false,
    standaloneAiModels: [],
    standaloneDefaultService: "provider:mymemory",
    triggers: { icon: true, shortcut: true, instant: false },
    blockedSites: [],
    shortcuts: structuredClone(DEFAULT_SHORTCUTS),
    immersiveFabState: "visible",
    immersiveFabAutoShrink: false,
    immersiveDisplayMode: "bilingual",
    immersiveTargetLang: "auto",
    immersiveStyle: { ...DEFAULT_IMMERSIVE_STYLE },
    selectionTranslateDisplay: "inline",
    popoverMaxHits: 1,
  };

  let providersState = structuredClone(DEFAULT_FORM.standaloneProviders);
  let aiModelsState = [];
  let shortcutsState = structuredClone(DEFAULT_SHORTCUTS);
  let recordingTarget = null;
  let autoSaveTimer = null;

  function scheduleAutoSave() {
    if (autoSaveTimer) clearTimeout(autoSaveTimer);
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = null;
      autoSaveSettings();
    }, 350);
  }

  function moveItem(arr, idx, delta) {
    const next = idx + delta;
    if (next < 0 || next >= arr.length) return;
    const [item] = arr.splice(idx, 1);
    arr.splice(next, 0, item);
  }

  function syncDefaultServiceDropdown(preferredVal = null) {
    const prev = preferredVal || defaultServiceSelect.value;
    defaultServiceSelect.replaceChildren();

    for (const p of providersState) {
      const opt = document.createElement("option");
      opt.value = `provider:${p.id}`;
      opt.textContent = p.enabled ? p.name : `${p.name} (Off)`;
      defaultServiceSelect.appendChild(opt);
    }
    if (standaloneAiEnabled.checked) {
      for (const m of aiModelsState) {
        const opt = document.createElement("option");
        opt.value = `ai:${m.id}`;
        const suffix = m.model ? ` · ${m.model}` : "";
        opt.textContent = `AI: ${m.name || "Model"}${suffix}`;
        defaultServiceSelect.appendChild(opt);
      }
    }

    const exists = [...defaultServiceSelect.options].some((o) => o.value === prev);
    if (exists) {
      defaultServiceSelect.value = prev;
    } else if (defaultServiceSelect.options.length > 0) {
      defaultServiceSelect.selectedIndex = 0;
    }
  }

  function renderProviders() {
    providersList.replaceChildren();
    providersState.forEach((p, idx) => {
      const card = el(document, "div", "item-card");
      const head = el(document, "div", "item-card-head");

      const left = el(document, "label", "item-card-left");
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = Boolean(p.enabled);
      cb.addEventListener("change", () => {
        p.enabled = cb.checked;
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      left.appendChild(cb);
      left.appendChild(el(document, "span", "", `#${idx + 1} ${p.name}`));

      const actions = el(document, "div", "item-card-actions");
      const upBtn = el(document, "button", "hy-btn hy-btn-xs", "↑");
      upBtn.type = "button";
      upBtn.disabled = idx === 0;
      upBtn.addEventListener("click", () => {
        moveItem(providersState, idx, -1);
        renderProviders();
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      const downBtn = el(document, "button", "hy-btn hy-btn-xs", "↓");
      downBtn.type = "button";
      downBtn.disabled = idx === providersState.length - 1;
      downBtn.addEventListener("click", () => {
        moveItem(providersState, idx, 1);
        renderProviders();
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      actions.appendChild(upBtn);
      actions.appendChild(downBtn);
      head.appendChild(left);
      head.appendChild(actions);
      card.appendChild(head);

      if (p.type === "deepl") {
        const row = el(document, "div", "input-inline");
        const inp = el(document, "input", "form-control mono");
        inp.type = "password";
        inp.style.flex = "1";
        inp.autocomplete = "off";
        inp.placeholder = "DeepL API key (:fx for Free)";
        inp.value = p.apiKey || "";
        inp.addEventListener("input", () => { p.apiKey = inp.value.trim(); scheduleAutoSave(); });
        inp.addEventListener("blur", autoSaveSettings);
        const toggle = el(document, "button", "hy-btn hy-btn-xs", "Show");
        toggle.type = "button";
        toggle.addEventListener("click", () => {
          const show = inp.type === "password";
          inp.type = show ? "text" : "password";
          toggle.textContent = show ? "Hide" : "Show";
        });
        row.appendChild(inp);
        row.appendChild(toggle);
        card.appendChild(row);
      } else if (p.type === "custom-http") {
        const inp = el(document, "input", "form-control mono");
        inp.type = "url";
        inp.placeholder = "https://example.com/translate";
        inp.value = p.endpoint || "";
        inp.addEventListener("input", () => { p.endpoint = inp.value.trim(); scheduleAutoSave(); });
        inp.addEventListener("blur", autoSaveSettings);
        card.appendChild(inp);
      }

      providersList.appendChild(card);
    });
  }

  function renderAiModels() {
    aiModelsSection.classList.toggle("hy-hidden", !standaloneAiEnabled.checked);
    aiModelsList.replaceChildren();
    if (aiModelsState.length === 0) {
      aiModelsList.appendChild(el(document, "div", "hint", "No AI models added 暂无模型"));
      return;
    }

    aiModelsState.forEach((m, idx) => {
      const card = el(document, "div", "item-card");
      const head = el(document, "div", "item-card-head");
      head.appendChild(el(document, "span", "item-card-left", `#${idx + 1} ${m.name || "AI Model"}`));

      const actions = el(document, "div", "item-card-actions");
      const upBtn = el(document, "button", "hy-btn hy-btn-xs", "↑");
      upBtn.type = "button";
      upBtn.disabled = idx === 0;
      upBtn.addEventListener("click", () => {
        moveItem(aiModelsState, idx, -1);
        renderAiModels();
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      const downBtn = el(document, "button", "hy-btn hy-btn-xs", "↓");
      downBtn.type = "button";
      downBtn.disabled = idx === aiModelsState.length - 1;
      downBtn.addEventListener("click", () => {
        moveItem(aiModelsState, idx, 1);
        renderAiModels();
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      const delBtn = el(document, "button", "hy-btn hy-btn-xs", "Delete");
      delBtn.type = "button";
      delBtn.addEventListener("click", () => {
        aiModelsState.splice(idx, 1);
        renderAiModels();
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      actions.appendChild(upBtn);
      actions.appendChild(downBtn);
      actions.appendChild(delBtn);
      head.appendChild(actions);
      card.appendChild(head);

      const grid = el(document, "div", "item-grid");

      const nameInp = el(document, "input", "form-control");
      nameInp.type = "text";
      nameInp.placeholder = "Name";
      nameInp.value = m.name || "";
      nameInp.addEventListener("input", () => {
        m.name = nameInp.value.trim();
        syncDefaultServiceDropdown();
        scheduleAutoSave();
      });
      nameInp.addEventListener("blur", autoSaveSettings);

      const modelWrap = el(document, "div", "input-inline");
      const modelInp = el(document, "input", "form-control mono");
      modelInp.type = "text";
      modelInp.placeholder = "Model ID";
      modelInp.value = m.model || "";
      modelInp.addEventListener("input", () => {
        m.model = modelInp.value.trim();
        syncDefaultServiceDropdown();
        scheduleAutoSave();
      });
      modelInp.addEventListener("blur", autoSaveSettings);
      const fetchBtn = el(document, "button", "hy-btn hy-btn-xs", "Fetch 获取");
      fetchBtn.type = "button";
      fetchBtn.title = "Fetch models from /models 获取模型列表";
      modelWrap.appendChild(modelInp);
      modelWrap.appendChild(fetchBtn);

      const urlInp = el(document, "input", "form-control mono");
      urlInp.type = "url";
      urlInp.placeholder = "Base URL";
      urlInp.value = m.baseUrl || "";
      urlInp.addEventListener("input", () => { m.baseUrl = urlInp.value.trim(); scheduleAutoSave(); });
      urlInp.addEventListener("blur", autoSaveSettings);

      const keyWrap = el(document, "div", "input-inline");
      const keyInp = el(document, "input", "form-control mono");
      keyInp.type = "password";
      keyInp.autocomplete = "off";
      keyInp.placeholder = "API Key";
      keyInp.value = m.apiKey || "";
      keyInp.addEventListener("input", () => { m.apiKey = keyInp.value.trim(); scheduleAutoSave(); });
      keyInp.addEventListener("blur", autoSaveSettings);
      const showBtn = el(document, "button", "hy-btn hy-btn-xs", "Show");
      showBtn.type = "button";
      showBtn.addEventListener("click", () => {
        const show = keyInp.type === "password";
        keyInp.type = show ? "text" : "password";
        showBtn.textContent = show ? "Hide" : "Show";
      });
      keyWrap.appendChild(keyInp);
      keyWrap.appendChild(showBtn);

      grid.appendChild(nameInp);
      grid.appendChild(modelWrap);
      grid.appendChild(urlInp);
      grid.appendChild(keyWrap);
      card.appendChild(grid);

      const fetchRow = el(document, "div", "ai-fetch-row hy-hidden");
      const fetchSelect = el(document, "select", "form-control mono");
      fetchSelect.style.width = "100%";
      fetchSelect.setAttribute("aria-label", "Fetched AI models");
      fetchSelect.addEventListener("change", () => {
        if (!fetchSelect.value) return;
        m.model = fetchSelect.value;
        modelInp.value = fetchSelect.value;
        syncDefaultServiceDropdown();
        autoSaveSettings();
      });
      const fetchMsg = el(document, "div", "hint");
      fetchRow.appendChild(fetchSelect);
      fetchRow.appendChild(fetchMsg);
      card.appendChild(fetchRow);

      function renderFetchedPicker(models, errText = "") {
        fetchSelect.replaceChildren();
        if (errText) {
          fetchRow.classList.remove("hy-hidden");
          fetchSelect.classList.add("hy-hidden");
          fetchMsg.classList.remove("hy-hidden");
          fetchMsg.style.color = "var(--hy-err)";
          fetchMsg.textContent = errText;
          return;
        }
        if (!Array.isArray(models) || models.length === 0) {
          fetchRow.classList.add("hy-hidden");
          return;
        }
        fetchRow.classList.remove("hy-hidden");
        fetchSelect.classList.remove("hy-hidden");
        fetchMsg.classList.add("hy-hidden");
        const ph = document.createElement("option");
        ph.value = "";
        ph.textContent = `Select fetched model 选择模型 (${models.length})`;
        fetchSelect.appendChild(ph);
        for (const id of models) {
          const opt = document.createElement("option");
          opt.value = id;
          opt.textContent = id;
          if (id === m.model) opt.selected = true;
          fetchSelect.appendChild(opt);
        }
      }

      if (Array.isArray(m._fetchedModels) && m._fetchedModels.length > 0) {
        renderFetchedPicker(m._fetchedModels);
      }

      fetchBtn.addEventListener("click", async () => {
        fetchBtn.disabled = true;
        fetchBtn.textContent = "Fetching…";
        const resp = await sendMessage({
          type: "HY_FETCH_AI_MODELS",
          baseUrl: m.baseUrl,
          apiKey: m.apiKey,
        });
        fetchBtn.disabled = false;
        fetchBtn.textContent = "Fetch 获取";
        if (resp?.ok && Array.isArray(resp.models) && resp.models.length > 0) {
          m._fetchedModels = resp.models;
          if (!m.model) {
            m.model = resp.models[0];
            modelInp.value = m.model;
            syncDefaultServiceDropdown();
            autoSaveSettings();
          }
          renderFetchedPicker(resp.models);
        } else {
          renderFetchedPicker([], resp?.error || "Failed to fetch models 获取失败");
        }
      });
      aiModelsList.appendChild(card);
    });
  }

  function renderShortcuts() {
    const map = [
      ["lookupSelection", scLookupBtn],
      ["translatePage", scPageBtn],
      ["translateSelection", scSelectionBtn],
    ];
    for (const [key, btn] of map) {
      const isRec = recordingTarget === key;
      btn.classList.toggle("recording", isRec);
      btn.textContent = isRec ? "Press keys… 按快捷键" : formatShortcut(shortcutsState[key]);
    }
  }

  function bindShortcutRecorder(key, btn) {
    btn.addEventListener("click", () => {
      recordingTarget = recordingTarget === key ? null : key;
      renderShortcuts();
    });
  }

  document.addEventListener("keydown", (ev) => {
    if (!recordingTarget) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key === "Escape") {
      recordingTarget = null;
      renderShortcuts();
      return;
    }
    const sc = shortcutFromKeyEvent(ev);
    if (!sc) return;
    shortcutsState[recordingTarget] = sc;
    recordingTarget = null;
    renderShortcuts();
    autoSaveSettings();
  });

  function readImmersiveStyleFromForm() {
    return normalizeImmersiveStyle({
      preset: immersiveStylePreset.value,
      fontFamily: immersiveStyleFont.value,
      fontSize: Number(immersiveStyleSize.value),
      color: immersiveStyleColor.value,
      customColor: immersiveStyleCustomColor.value,
      opacity: Number(immersiveStyleOpacity.value),
    });
  }

  function renderStylePreview() {
    const st = readImmersiveStyleFromForm();
    immersiveStyleSizeVal.textContent = `${st.fontSize}%`;
    immersiveStyleOpacityVal.textContent = `${st.opacity}%`;
    immersiveStyleCustomColor.classList.toggle("hy-hidden", st.color !== "custom");
    const theme = window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ? "dark" : "light";
    applyImmersiveBlockStyle(immersiveStylePreview, st, {
      displayMode: immersiveDisplay.value || "bilingual",
      theme,
    });
  }

  immersiveStylePreview.addEventListener("pointerenter", () => {
    if (immersiveStylePreview.getAttribute("data-hy-blur-hover") === "1") {
      immersiveStylePreview.style.filter = "none";
    }
  });
  immersiveStylePreview.addEventListener("pointerleave", () => {
    if (
      immersiveStylePreview.getAttribute("data-hy-blur-hover") === "1" &&
      immersiveStylePreview.getAttribute("data-hy-blur-revealed") !== "1"
    ) {
      immersiveStylePreview.style.filter = "blur(4.5px)";
    }
  });
  immersiveStylePreview.addEventListener("click", () => {
    if (immersiveStylePreview.getAttribute("data-hy-blur-hover") !== "1") return;
    const locked = immersiveStylePreview.getAttribute("data-hy-blur-revealed") === "1";
    if (locked) {
      immersiveStylePreview.removeAttribute("data-hy-blur-revealed");
      immersiveStylePreview.style.filter = "blur(4.5px)";
    } else {
      immersiveStylePreview.setAttribute("data-hy-blur-revealed", "1");
      immersiveStylePreview.style.filter = "none";
    }
  });

  function populateForm(s) {
    bridgeEnabled.checked = Boolean(s.bridgeEnabled);
    bridgeUrl.value = s.bridgeUrl || DEFAULT_FORM.bridgeUrl;
    bridgeToken.value = s.bridgeToken || "";

    standaloneOnline.checked = s.standaloneOnlineEnabled !== false;
    providersState = structuredClone(
      Array.isArray(s.standaloneProviders) && s.standaloneProviders.length > 0
        ? s.standaloneProviders
        : DEFAULT_FORM.standaloneProviders
    );
    standaloneAiEnabled.checked = Boolean(s.standaloneAiEnabled);
    aiModelsState = structuredClone(Array.isArray(s.standaloneAiModels) ? s.standaloneAiModels : []);

    renderProviders();
    renderAiModels();
    syncDefaultServiceDropdown(s.standaloneDefaultService || "provider:mymemory");

    const tr = s.triggers || DEFAULT_FORM.triggers;
    triggerIcon.checked = Boolean(tr.icon);
    triggerShortcut.checked = Boolean(tr.shortcut);
    triggerInstant.checked = Boolean(tr.instant);

    shortcutsState = {
      lookupSelection: { ...DEFAULT_SHORTCUTS.lookupSelection, ...(s.shortcuts?.lookupSelection || {}) },
      translatePage: { ...DEFAULT_SHORTCUTS.translatePage, ...(s.shortcuts?.translatePage || {}) },
      translateSelection: { ...DEFAULT_SHORTCUTS.translateSelection, ...(s.shortcuts?.translateSelection || {}) },
    };
    renderShortcuts();

    selectionTrDisplay.value = s.selectionTranslateDisplay || "inline";
    popoverMaxHits.value = String(s.popoverMaxHits ?? 1);
    blockedSites.value = Array.isArray(s.blockedSites) ? s.blockedSites.join("\n") : "";
    immersiveFabState.value = s.immersiveFabState === "hidden" ? "hidden" : "visible";
    immersiveFabAutoShrink.checked = Boolean(s.immersiveFabAutoShrink);
    immersiveDisplay.value = s.immersiveDisplayMode || "bilingual";
    immersiveTarget.value = s.immersiveTargetLang || "auto";
    const st = normalizeImmersiveStyle(s.immersiveStyle);
    immersiveStylePreset.value = st.preset;
    immersiveStyleFont.value = st.fontFamily;
    immersiveStyleSize.value = String(st.fontSize);
    immersiveStyleOpacity.value = String(st.opacity);
    immersiveStyleColor.value = st.color;
    immersiveStyleCustomColor.value = st.customColor;
    renderStylePreview();
  }

  function collectForm() {
    const sites = blockedSites.value
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    const fabState = immersiveFabState.value || "visible";
    return {
      bridgeEnabled: bridgeEnabled.checked,
      bridgeUrl: bridgeUrl.value.trim() || DEFAULT_FORM.bridgeUrl,
      bridgeToken: bridgeToken.value.trim(),
      standaloneOnlineEnabled: standaloneOnline.checked,
      standaloneProviders: structuredClone(providersState),
      standaloneAiEnabled: standaloneAiEnabled.checked,
      standaloneAiModels: aiModelsState.map(({ _fetchedModels, ...rest }) => ({ ...rest })),
      standaloneDefaultService: defaultServiceSelect.value || "provider:mymemory",
      triggers: {
        icon: triggerIcon.checked,
        shortcut: triggerShortcut.checked,
        instant: triggerInstant.checked,
      },
      shortcuts: structuredClone(shortcutsState),
      selectionTranslateDisplay: selectionTrDisplay.value || "inline",
      popoverMaxHits: Number(popoverMaxHits.value ?? 1),
      blockedSites: sites,
      immersiveFabState: fabState,
      immersiveFabAutoShrink: immersiveFabAutoShrink.checked,
      immersiveFabEnabled: fabState !== "hidden",
      immersiveDisplayMode: immersiveDisplay.value || "bilingual",
      immersiveTargetLang: immersiveTarget.value || "auto",
      immersiveStyle: readImmersiveStyleFromForm(),
    };
  }

  function showBridgeNotice(kind, text) {
    bridgeTestStatus.classList.remove("hy-hidden", "ok", "err");
    if (kind) bridgeTestStatus.classList.add(kind);
    bridgeTestStatus.textContent = text;
  }

  async function loadCurrentSettings() {
    const resp = await sendMessage({ type: "HY_GET_SETTINGS" });
    if (resp?.ok && resp.settings) populateForm(resp.settings);
    else populateForm(DEFAULT_FORM);
  }

  bridgeTokenToggle.addEventListener("click", () => {
    const show = bridgeToken.type === "password";
    bridgeToken.type = show ? "text" : "password";
    bridgeTokenToggle.textContent = show ? "Hide" : "Show";
  });

  async function autoSaveSettings() {
    const resp = await sendMessage({
      type: "HY_SAVE_SETTINGS",
      settings: collectForm(),
    });
    if (resp?.ok) {
      saveStatus.textContent = "Saved ✓";
      setTimeout(() => {
        if (saveStatus.textContent === "Saved ✓") saveStatus.textContent = "";
      }, 1500);
    }
  }

  for (const ctrl of [
    bridgeEnabled,
    standaloneOnline,
    defaultServiceSelect,
    triggerIcon,
    triggerShortcut,
    triggerInstant,
    selectionTrDisplay,
    popoverMaxHits,
    immersiveFabState,
    immersiveFabAutoShrink,
    immersiveDisplay,
    immersiveTarget,
    immersiveStylePreset,
    immersiveStyleFont,
    immersiveStyleColor,
  ]) {
    ctrl?.addEventListener("change", () => {
      renderStylePreview();
      autoSaveSettings();
    });
  }

  for (const liveCtrl of [immersiveStyleSize, immersiveStyleOpacity, immersiveStyleCustomColor]) {
    liveCtrl?.addEventListener("input", () => {
      renderStylePreview();
      scheduleAutoSave();
    });
    liveCtrl?.addEventListener("change", () => {
      renderStylePreview();
      autoSaveSettings();
    });
  }

  for (const textCtrl of [bridgeUrl, bridgeToken, blockedSites]) {
    textCtrl?.addEventListener("input", scheduleAutoSave);
    textCtrl?.addEventListener("blur", autoSaveSettings);
  }

  standaloneAiEnabled.addEventListener("change", () => {
    renderAiModels();
    syncDefaultServiceDropdown();
    autoSaveSettings();
  });

  addAiModelBtn.addEventListener("click", () => {
    const preset = AI_PRESETS[aiPreset.value] || AI_PRESETS.custom;
    aiModelsState.push({
      id: `ai_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      name: preset.name,
      baseUrl: preset.baseUrl,
      model: preset.model,
      apiKey: "",
    });
    renderAiModels();
    syncDefaultServiceDropdown();
    autoSaveSettings();
  });

  resetShortcutsBtn.addEventListener("click", () => {
    shortcutsState = structuredClone(DEFAULT_SHORTCUTS);
    recordingTarget = null;
    renderShortcuts();
    autoSaveSettings();
  });

  bindShortcutRecorder("lookupSelection", scLookupBtn);
  bindShortcutRecorder("translatePage", scPageBtn);
  bindShortcutRecorder("translateSelection", scSelectionBtn);

  testBridgeBtn.addEventListener("click", async () => {
    testBridgeBtn.disabled = true;
    showBridgeNotice("", "Testing…");
    const form = collectForm();
    const res = await sendMessage({
      type: "HY_TEST_BRIDGE",
      override: {
        bridgeEnabled: true,
        bridgeUrl: form.bridgeUrl,
        bridgeToken: form.bridgeToken,
      },
    });
    testBridgeBtn.disabled = false;
    if (res?.ok) {
      const n = Number(res.sources || 0);
      showBridgeNotice("ok", `Connected ✓ · v${res.version || "0.1.0"} · ${n} local dict${n === 1 ? "" : "s"}`);
      autoSaveSettings();
    } else {
      showBridgeNotice("err", res?.error || "Connection failed");
    }
  });

  resetBtn.addEventListener("click", async () => {
    populateForm(DEFAULT_FORM);
    const resp = await sendMessage({
      type: "HY_SAVE_SETTINGS",
      settings: DEFAULT_FORM,
    });
    saveStatus.textContent = resp?.ok ? "Defaults restored ✓" : "Reset failed";
    bridgeTestStatus.classList.add("hy-hidden");
  });

  loadCurrentSettings();
})();
