/**
 * Hy-dictionary Extension Options page (EXT-04).
 * Configures desktop bridge pairing, standalone fallback, trigger mode, and site blocklist.
 */
(function () {
  "use strict";

  const shared = globalThis.__HY_SHARED__;
  if (!shared) return;

  const { sendMessage } = shared;

  const bridgeEnabled = document.getElementById("bridge-enabled");
  const bridgeUrl = document.getElementById("bridge-url");
  const bridgeToken = document.getElementById("bridge-token");
  const bridgeTokenToggle = document.getElementById("bridge-token-toggle");
  const testBridgeBtn = document.getElementById("test-bridge");
  const bridgeTestStatus = document.getElementById("bridge-test-status");

  const standaloneOnline = document.getElementById("standalone-online");
  const standaloneProvider = document.getElementById("standalone-provider");
  const deeplRow = document.getElementById("deepl-row");
  const deeplKey = document.getElementById("deepl-key");
  const deeplKeyToggle = document.getElementById("deepl-key-toggle");
  const aiBaseUrl = document.getElementById("ai-base-url");
  const aiModel = document.getElementById("ai-model");
  const aiApiKey = document.getElementById("ai-api-key");
  const aiKeyToggle = document.getElementById("ai-key-toggle");

  const blockedSites = document.getElementById("blocked-sites");
  const immersiveFab = document.getElementById("immersive-fab");
  const immersiveDisplay = document.getElementById("immersive-display");
  const immersiveTarget = document.getElementById("immersive-target");
  const saveStatus = document.getElementById("save-status");
  const resetBtn = document.getElementById("reset-btn");
  const saveBtn = document.getElementById("save-btn");

  const DEFAULT_FORM = {
    bridgeEnabled: true,
    bridgeUrl: "http://127.0.0.1:18423",
    bridgeToken: "",
    standaloneOnlineEnabled: false,
    standaloneProvider: "mymemory",
    standaloneDeeplKey: "",
    standaloneAiBaseUrl: "https://api.openai.com/v1",
    standaloneAiApiKey: "",
    standaloneAiModel: "",
    triggerMode: "icon",
    blockedSites: [],
    immersiveFabEnabled: true,
    immersiveDisplayMode: "bilingual",
    immersiveTargetLang: "auto",
  };

  function bindPasswordToggle(inputEl, btnEl) {
    btnEl.addEventListener("click", () => {
      const showing = inputEl.type === "text";
      inputEl.type = showing ? "password" : "text";
      btnEl.textContent = showing ? "Show" : "Hide";
    });
  }

  function syncConditionalRows() {
    deeplRow.classList.toggle("hy-hidden", standaloneProvider.value !== "deepl");
  }

  function getTriggerMode() {
    const checked = document.querySelector('input[name="trigger-mode"]:checked');
    return checked ? checked.value : "icon";
  }

  function setTriggerMode(val) {
    const mode = ["icon", "shortcut", "instant"].includes(val) ? val : "icon";
    document.querySelectorAll('input[name="trigger-mode"]').forEach((r) => {
      r.checked = r.value === mode;
    });
  }

  function populateForm(s) {
    bridgeEnabled.checked = Boolean(s.bridgeEnabled);
    bridgeUrl.value = s.bridgeUrl || DEFAULT_FORM.bridgeUrl;
    bridgeToken.value = s.bridgeToken || "";
    standaloneOnline.checked = Boolean(s.standaloneOnlineEnabled);
    standaloneProvider.value = s.standaloneProvider || "mymemory";
    deeplKey.value = s.standaloneDeeplKey || "";
    aiBaseUrl.value = s.standaloneAiBaseUrl || DEFAULT_FORM.standaloneAiBaseUrl;
    aiModel.value = s.standaloneAiModel || "";
    aiApiKey.value = s.standaloneAiApiKey || "";
    setTriggerMode(s.triggerMode || "icon");
    blockedSites.value = Array.isArray(s.blockedSites) ? s.blockedSites.join("\n") : "";
    immersiveFab.checked = s.immersiveFabEnabled !== false;
    immersiveDisplay.value = s.immersiveDisplayMode || "bilingual";
    immersiveTarget.value = s.immersiveTargetLang || "auto";
    syncConditionalRows();
  }

  function collectForm() {
    const sites = blockedSites.value
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    return {
      bridgeEnabled: bridgeEnabled.checked,
      bridgeUrl: bridgeUrl.value.trim() || DEFAULT_FORM.bridgeUrl,
      bridgeToken: bridgeToken.value.trim(),
      standaloneOnlineEnabled: standaloneOnline.checked,
      standaloneProvider: standaloneProvider.value,
      standaloneDeeplKey: deeplKey.value.trim(),
      standaloneAiBaseUrl: aiBaseUrl.value.trim() || DEFAULT_FORM.standaloneAiBaseUrl,
      standaloneAiApiKey: aiApiKey.value.trim(),
      standaloneAiModel: aiModel.value.trim(),
      triggerMode: getTriggerMode(),
      blockedSites: sites,
      immersiveFabEnabled: immersiveFab.checked,
      immersiveDisplayMode: immersiveDisplay.value,
      immersiveTargetLang: immersiveTarget.value,
    };
  }

  function showBridgeNotice(kind, text) {
    bridgeTestStatus.classList.remove("hy-hidden", "ok", "err");
    if (kind) bridgeTestStatus.classList.add(kind);
    bridgeTestStatus.textContent = text;
  }

  async function loadCurrentSettings() {
    const resp = await sendMessage({ type: "HY_GET_SETTINGS" });
    if (resp?.ok && resp.settings) {
      populateForm(resp.settings);
    } else {
      populateForm(DEFAULT_FORM);
      saveStatus.textContent = resp?.error || "Loaded defaults.";
    }
  }

  testBridgeBtn.addEventListener("click", async () => {
    testBridgeBtn.disabled = true;
    showBridgeNotice("", "Testing connection to desktop bridge…");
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
      showBridgeNotice(
        "ok",
        `Connected ✓ · Hy-dictionary v${res.version || "0.1.0"} · ${n} local dictionar${n === 1 ? "y" : "ies"} ready.`
      );
    } else {
      showBridgeNotice("err", res?.error || "Could not connect to desktop bridge.");
    }
  });

  saveBtn.addEventListener("click", async () => {
    saveBtn.disabled = true;
    saveStatus.textContent = "Saving…";
    const resp = await sendMessage({
      type: "HY_SAVE_SETTINGS",
      settings: collectForm(),
    });
    saveBtn.disabled = false;
    if (resp?.ok && resp.settings) {
      populateForm(resp.settings);
      saveStatus.textContent = "Saved ✓";
      setTimeout(() => {
        if (saveStatus.textContent === "Saved ✓") saveStatus.textContent = "";
      }, 2200);
    } else {
      saveStatus.textContent = `Save failed: ${resp?.error || "unknown error"}`;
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

  standaloneProvider.addEventListener("change", syncConditionalRows);
  bindPasswordToggle(bridgeToken, bridgeTokenToggle);
  bindPasswordToggle(deeplKey, deeplKeyToggle);
  bindPasswordToggle(aiApiKey, aiKeyToggle);

  loadCurrentSettings();
})();
