const { invoke: tauriInvoke } = window.__TAURI__.core;

// Android can load the WebView before Tauri's setup callback has registered
// AppState. Retry only that startup condition; other command errors surface.
async function invoke(command, args) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await tauriInvoke(command, args);
    } catch (error) {
      if (!String(error).includes('state not managed for field') || attempt >= 79) throw error;
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
  }
}
const q = document.getElementById('q');
const status = document.getElementById('status');
const results = document.getElementById('results');
const mobileEmptyGuide = document.getElementById('mobile-empty-guide');
const sourcesEl = document.getElementById('sources');
const sourcesMobileList = document.getElementById('sources-mobile-list');
const sourcesSummary = document.getElementById('sources-summary');
const sourcesHint = document.getElementById('sources-hint');
const packsListEl = document.getElementById('packs-list');
const packsDomainFiltersEl = document.getElementById('packs-domain-filters');
const packsRefreshBtn = document.getElementById('packs-refresh');
const packsStatusHint = document.getElementById('packs-status-hint');
const sentenceBox = document.getElementById('sentence-box');
const queryMode = document.getElementById('query-mode');
const historyToggleBtn = document.getElementById('history-toggle');
const historyPopover = document.getElementById('history-popover');
const historyTitle = document.getElementById('history-title');
const historyFilter = document.getElementById('history-filter');
const historyList = document.getElementById('history-list');
const historyMaxInput = document.getElementById('history-max');
const historySettingsMeta = document.getElementById('history-settings-meta');
const clipboardToggleBtn = document.getElementById('clipboard-toggle');
const clipboardLabelEl = document.getElementById('clipboard-label');
const homeGuideEl = document.getElementById('home-guide');
const homeReadinessPillsEl = document.getElementById('home-readiness-pills');
const homeSetupCalloutEl = document.getElementById('home-setup-callout');
const headerExpandPill = document.getElementById('header-expand-pill');
const headerExpandQuery = document.getElementById('header-expand-query');
const trAdvancedOfflineEl = document.getElementById('tr-advanced-offline');
const settingsModal = document.getElementById('settings-modal');
const tabBar = document.getElementById('tab-bar');
const trOfflineGroup = document.getElementById('tr-offline-group');
const trOnlineTitle = document.getElementById('tr-online-title');
const trOnlineHint = document.getElementById('tr-online-hint');
const trOfflineEngine = document.getElementById('tr-offline-engine');
const trOfflineEndpoint = document.getElementById('tr-offline-endpoint');
const trOfflineModel = document.getElementById('tr-offline-model');
const trModelMirror = document.getElementById('tr-model-mirror');
const trOfflineMsg = document.getElementById('tr-offline-msg');
const trDefaultTarget = document.getElementById('tr-default-target');
const trForeignTarget = document.getElementById('tr-foreign-target');
const trLangMsg = document.getElementById('tr-lang-msg');
const trOnline = document.getElementById('tr-online');
const trActiveSelect = document.getElementById('tr-active-profile');
const trProfilesList = document.getElementById('tr-profiles-list');
const trPresetSelect = document.getElementById('tr-preset-select');
const trProfilesHint = document.getElementById('tr-profiles-hint');
const aiProfilesHint = document.getElementById('ai-profiles-hint');

let platformInfo = {
  os: '',
  is_mobile: false,
  supports_argos_local: true,
  ct2_available: false,
  supports_clipboard_watch: true,
  secret_storage: 'OS credential storage',
  has_native_ocr: false,
  native_ocr_label: '',
};

async function copyText(text) {
  try {
    await invoke('write_clipboard', { text });
    return true;
  } catch (_) {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
    return false;
  }
}

// Popover elements
const popover = document.getElementById('preview-popover');
const popQuery = document.getElementById('pop-query');
const popBody = document.getElementById('pop-body');
const popOpenTab = document.getElementById('pop-open-tab');
const popClose = document.getElementById('pop-close');

// AI UI elements
const aiActiveSelect = document.getElementById('ai-active-profile');
const aiProfilesList = document.getElementById('ai-profiles-list');
const aiPresetSelect = document.getElementById('ai-preset-select');
const aiBar = document.getElementById('ai-bar');
const aiRunBtn = document.getElementById('ai-run');
const aiResult = document.getElementById('ai-result');

let latest = 0;
let aiReqId = 0;
let debounceTimer = null;
let defaultView = localStorage.getItem('hy_default_view') || 'structured';
let fontScalePct = Math.min(140, Math.max(85, parseInt(localStorage.getItem('hy_font_scale') || '100', 10) || 100));
let modules = { phonetics: true, pos: true, definitions: true, examples: true, etymology: true, phrases: true };
let aiConfig = { active_profile_id: 'gemini', profiles: [] };
let trConfig = {
  offline_engine: 'argos-local',
  offline_endpoint: '',
  offline_model: '',
  default_target_lang: 'auto',
  foreign_target_lang: 'en',
  online_enabled: false,
  active_online_profile_id: 'mymemory',
  online_profiles: [],
};
let sentenceTargetLang = localStorage.getItem('hy_sentence_target_lang') || 'auto';
let historyState = { max_items: 100, items: [] };
const expandedAiIds = new Set();
const expandedTrIds = new Set();

// In-app Tabs state (each tab owns its independent AI Supplement state)
function createTab(id, title = 'New', query = '') {
  return {
    id,
    title,
    query,
    mode: 'auto',
    sentence: null,
    lookupQuery: query,
    searchRes: null,
    ai: { state: 'idle', reqId: 0, streamId: '', streamText: '', res: null, error: null },
  };
}

let nextTabId = 1;
let tabs = [createTab(nextTabId++, 'New', '')];
let activeTabId = tabs[0].id;

function activeTab() {
  return tabs.find((t) => t.id === activeTabId) || tabs[0];
}

function shouldShowMobileEmptyGuide(tab, input, platform) {
  return platform.is_mobile && platform.os === 'android' && !input.trim()
    && !tab.query && !tab.lookupQuery && !tab.sentence && !tab.searchRes;
}

function syncMobileEmptyGuide() {
  const show = shouldShowMobileEmptyGuide(activeTab(), q.value, platformInfo)
    && (!homeGuideEl || homeGuideEl.classList.contains('hidden'));
  mobileEmptyGuide.classList.toggle('hidden', !show);
}
document.getElementById('mobile-guide-settings').addEventListener('click', () => openSettings('dictionaries'));

function renderTabs() {
  tabBar.replaceChildren();
  for (const t of tabs) {
    const el = document.createElement('div');
    el.className = `tab-item${t.id === activeTabId ? ' active' : ''}`;
    if (t.ai?.state === 'loading') {
      const dot = document.createElement('span');
      dot.className = 'tab-ai-dot';
      dot.title = 'AI thinking…';
      el.append(dot);
    }
    const title = document.createElement('span');
    title.className = 'tab-title';
    title.textContent = t.title || 'New Tab';
    el.append(title);
    if (tabs.length > 1) {
      const close = document.createElement('button');
      close.type = 'button';
      close.className = 'tab-close';
      close.textContent = '✕';
      close.addEventListener('click', (ev) => {
        ev.stopPropagation();
        const idx = tabs.findIndex((x) => x.id === t.id);
        tabs = tabs.filter((x) => x.id !== t.id);
        if (activeTabId === t.id) {
          activeTabId = tabs[Math.max(0, idx - 1)].id;
          restoreActiveTab();
        }
        renderTabs();
      });
      el.append(close);
    }
    el.addEventListener('click', () => {
      if (activeTabId === t.id) return;
      activeTabId = t.id;
      restoreActiveTab();
      renderTabs();
    });
    tabBar.append(el);
  }
  const addBtn = document.createElement('button');
  addBtn.type = 'button';
  addBtn.className = 'tab-add';
  addBtn.title = 'New Tab';
  addBtn.textContent = '+';
  addBtn.addEventListener('click', () => {
    const id = nextTabId++;
    tabs.push(createTab(id, 'New Tab', ''));
    activeTabId = id;
    restoreActiveTab();
    renderTabs();
    q.focus();
  });
  tabBar.append(addBtn);
}

function openInNewTab(query) {
  hidePopover();
  window.__hyPhotoDoc?.showDictionary?.();
  window.__hyVoice?.hideWorkspace?.();
  const id = nextTabId++;
  tabs.push(createTab(id, query.slice(0, 22), query));
  activeTabId = id;
  q.value = query;
  autoGrowInput();
  queryMode.value = 'auto';
  renderTabs();
  runSearch();
}

function setStatusPill(el, text, tone = 'neutral') {
  if (!el) return;
  el.textContent = text;
  el.className = `status-pill ${tone}`;
}

function buildSvgIcon(kind) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'icon-svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  if (kind === 'check') {
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', 'M3.2 8.4 6.5 11.6 12.8 4.6');
    path.setAttribute('fill', 'none');
    path.setAttribute('stroke', 'currentColor');
    path.setAttribute('stroke-width', '1.8');
    path.setAttribute('stroke-linecap', 'round');
    path.setAttribute('stroke-linejoin', 'round');
    svg.append(path);
    return svg;
  }
  const rect = document.createElementNS(ns, 'rect');
  rect.setAttribute('x', '5');
  rect.setAttribute('y', '5');
  rect.setAttribute('width', '8.5');
  rect.setAttribute('height', '9');
  rect.setAttribute('rx', '1.5');
  rect.setAttribute('fill', 'none');
  rect.setAttribute('stroke', 'currentColor');
  rect.setAttribute('stroke-width', '1.4');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', 'M3 10.5V3.2A1.2 1.2 0 0 1 4.2 2h6.3');
  path.setAttribute('fill', 'none');
  path.setAttribute('stroke', 'currentColor');
  path.setAttribute('stroke-width', '1.4');
  path.setAttribute('stroke-linecap', 'round');
  svg.append(rect, path);
  return svg;
}

function createCopyIconButton(ariaLabel, getText) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'btn-sm icon-copy-btn';
  btn.setAttribute('aria-label', ariaLabel);
  btn.title = ariaLabel;
  btn.append(buildSvgIcon('copy'));
  let resetTimer = null;
  btn.addEventListener('click', (ev) => {
    ev.stopPropagation();
    const txt = typeof getText === 'function' ? getText() : String(getText || '');
    if (!txt) return;
    copyText(txt).then((ok) => {
      if (!ok) return;
      btn.classList.add('copied');
      btn.replaceChildren(buildSvgIcon('check'));
      if (resetTimer) clearTimeout(resetTimer);
      resetTimer = setTimeout(() => {
        btn.classList.remove('copied');
        btn.replaceChildren(buildSvgIcon('copy'));
      }, 1200);
    }).catch(() => {});
  });
  return btn;
}

let loadedSourcesCount = null;

function syncHomeGuide() {
  if (!homeGuideEl) return;
  const t = activeTab();
  const hasContent = Boolean(
    (q.value || '').trim()
    || (t.query || '').trim()
    || t.sentence
    || (t.searchRes && (t.searchRes.hits?.length > 0 || t.searchRes.source_errors?.length > 0))
    || results.childElementCount > 0
  );
  homeGuideEl.classList.toggle('hidden', hasContent);
}

function renderHomeReadiness() {
  if (!homeReadinessPillsEl || !homeSetupCalloutEl) return;
  homeReadinessPillsEl.replaceChildren();
  homeSetupCalloutEl.replaceChildren();

  const dictsReady = typeof loadedSourcesCount === 'number' ? loadedSourcesCount > 0 : null;
  const trKnown = typeof offlineModelStatus !== 'undefined' && Boolean(offlineModelStatus);
  const trOfflineReady = trKnown && (offlineModelStatus.state === 'installed_appdata' || offlineModelStatus.state === 'installed_dev');
  const trReady = !platformInfo.supports_argos_local || trOfflineReady || Boolean(trConfig.online_enabled);

  // Exception-only status: show a single green Ready when healthy; show details only when missing/broken.
  if (dictsReady === true && (!trKnown || trReady)) {
    const readyEl = document.createElement('span');
    readyEl.className = 'status-pill ok';
    readyEl.textContent = 'Ready';
    homeReadinessPillsEl.append(readyEl);
    homeSetupCalloutEl.classList.add('hidden');
    return;
  }

  if (dictsReady === false) {
    const warn = document.createElement('span');
    warn.className = 'status-pill warn';
    warn.textContent = 'No dictionaries';
    homeReadinessPillsEl.append(warn);

    const copy = document.createElement('div');
    copy.className = 'guide-callout-copy';
    const strong = document.createElement('strong');
    strong.textContent = 'No dictionaries installed';
    copy.append(strong);
    const acts = document.createElement('div');
    acts.className = 'guide-callout-actions';
    const browseBtn = document.createElement('button');
    browseBtn.type = 'button';
    browseBtn.className = 'btn-primary btn-sm';
    browseBtn.textContent = 'Open Dictionaries';
    browseBtn.addEventListener('click', () => {
      openSettings('dictionaries');
      setTimeout(() => document.getElementById('packs-list')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 120);
    });
    const impBtn = document.createElement('button');
    impBtn.type = 'button';
    impBtn.className = 'btn-sm';
    impBtn.textContent = 'Import…';
    impBtn.addEventListener('click', () => {
      openSettings('dictionaries');
      document.getElementById('import')?.click();
    });
    acts.append(browseBtn, impBtn);
    homeSetupCalloutEl.append(copy, acts);
    homeSetupCalloutEl.classList.remove('hidden');
  } else if (trKnown && !trReady) {
    const warn = document.createElement('span');
    warn.className = 'status-pill warn';
    warn.textContent = offlineModelStatus.state === 'installed_partial' ? 'Offline pack incomplete' : 'Translation not set up';
    homeReadinessPillsEl.append(warn);

    const copy = document.createElement('div');
    copy.className = 'guide-callout-copy';
    const strong = document.createElement('strong');
    strong.textContent = 'Offline translation pack missing';
    copy.append(strong);
    const acts = document.createElement('div');
    acts.className = 'guide-callout-actions';
    const setupBtn = document.createElement('button');
    setupBtn.type = 'button';
    setupBtn.className = 'btn-primary btn-sm';
    setupBtn.textContent = 'Install Pack';
    setupBtn.addEventListener('click', () => openSettings('translation'));
    acts.append(setupBtn);
    homeSetupCalloutEl.append(copy, acts);
    homeSetupCalloutEl.classList.remove('hidden');
  } else {
    homeSetupCalloutEl.classList.add('hidden');
  }
}

document.getElementById('home-open-dicts')?.addEventListener('click', () => openSettings('dictionaries'));
document.getElementById('home-open-tr')?.addEventListener('click', () => openSettings('translation'));
document.getElementById('home-open-display')?.addEventListener('click', () => openSettings('display'));
document.getElementById('home-open-ai')?.addEventListener('click', () => openSettings('ai'));
document.querySelectorAll('[data-sample-query]').forEach((btn) => {
  btn.addEventListener('click', () => {
    const sample = btn.getAttribute('data-sample-query') || '';
    if (!sample) return;
    q.value = sample;
    autoGrowInput();
    runSearch();
  });
});

// Auto-collapse top search/toolbar chrome when scrolling down through lookup results
let headerCollapsed = false;
let lastScrollY = 0;
let headerScrollCooldownUntil = 0;

function hasActiveLookupContent() {
  if (document.body.classList.contains('workspace-active')) return false;
  if (!settingsModal.classList.contains('hidden')) return false;
  if (!historyPopover.classList.contains('hidden')) return false;
  if (homeGuideEl && !homeGuideEl.classList.contains('hidden')) return false;
  return !sentenceBox.classList.contains('hidden') || results.childElementCount > 0;
}

function setHeaderCollapsed(collapsed) {
  const next = Boolean(collapsed) && hasActiveLookupContent();
  if (next === headerCollapsed) return;
  headerCollapsed = next;
  headerScrollCooldownUntil = Date.now() + 220;
  document.body.classList.toggle('header-collapsed', next);
  if (headerExpandPill) {
    headerExpandPill.classList.toggle('hidden', !next);
    if (next && headerExpandQuery) {
      const label = (q.value || activeTab().query || '').trim();
      headerExpandQuery.textContent = label || 'Search';
    }
  }
}

headerExpandPill?.addEventListener('click', () => {
  setHeaderCollapsed(false);
  q.focus();
});

q.addEventListener('focus', () => setHeaderCollapsed(false));

window.addEventListener('scroll', () => {
  const y = window.scrollY || document.documentElement.scrollTop || 0;
  const delta = y - lastScrollY;
  lastScrollY = y;
  if (!hasActiveLookupContent() || y <= 16) {
    setHeaderCollapsed(false);
    return;
  }
  if (document.activeElement === q) return;
  if (Date.now() < headerScrollCooldownUntil) return;
  if (y > 48 && delta > 12) {
    setHeaderCollapsed(true);
  } else if (delta < -16) {
    setHeaderCollapsed(false);
  }
}, { passive: true });

function restoreActiveTab() {
  hidePopover();
  setHeaderCollapsed(false);
  const t = activeTab();
  q.value = t.query || '';
  autoGrowInput();
  queryMode.value = t.mode || 'auto';
  if (t.sentence) renderSentencePanel(t.sentence);
  else { sentenceBox.replaceChildren(); sentenceBox.classList.add('hidden'); }
  if (t.searchRes) renderSearchHits(t.lookupQuery, t.searchRes);
  else { results.replaceChildren(); status.textContent = ''; }
  aiBar.classList.toggle('hidden', !(t.query || t.lookupQuery));
  renderTabAiState(t);
  syncHomeGuide();
  syncMobileEmptyGuide();
}

// Auto-expand textarea for long input
function autoGrowInput() {
  const minH = window.innerWidth <= 720 ? 44 : 38;
  q.style.height = 'auto';
  q.style.height = `${Math.min(200, Math.max(minH, q.scrollHeight))}px`;
}
window.addEventListener('resize', autoGrowInput);

// Clipboard auto-lookup & Floating Popup:
// - Desktop: native Rust Clipboard Watch + Floating Popup + Menu Bar Tray + Global Shortcuts (⌥⇧C / ⌥⇧D)
// - Mobile (iOS/Android): opt-in Eudic-style foreground auto-paste when switching into the app
const MAX_CLIPBOARD_CHARS = 4000;
let clipBusy = false;
let lastClipText = null;
let mobileClipEnabled = localStorage.getItem('hy_clipboard_watch') === '1';

const clipboardHintEl = document.getElementById('clipboard-hint');
const clipEnabledInput = document.getElementById('clip-enabled');
const clipTriggerSelect = document.getElementById('clip-trigger-mode');
const clipActionSelect = document.getElementById('clip-action');
const clipToggleScBtn = document.getElementById('clip-toggle-sc-btn');
const clipToggleScStatus = document.getElementById('clip-toggle-sc-status');
const clipOpenScBtn = document.getElementById('clip-open-sc-btn');
const clipOpenScStatus = document.getElementById('clip-open-sc-status');
const isMacPlatform = /Mac/i.test(navigator.platform || navigator.userAgent || '');

let clipSettings = {
  enabled: false,
  trigger_mode: 'double',
  action: 'popup',
  double_window_ms: 650,
  toggle_shortcut: 'Alt+Shift+C',
  open_app_shortcut: 'Alt+Shift+D',
};

function formatShortcutLabel(sc) {
  if (!sc) return 'Not set';
  if (!isMacPlatform) return sc;
  return sc
    .replace(/Super\+/gi, '⌘')
    .replace(/Command\+/gi, '⌘')
    .replace(/Control\+/gi, '⌃')
    .replace(/Ctrl\+/gi, '⌃')
    .replace(/Alt\+/gi, '⌥')
    .replace(/Option\+/gi, '⌥')
    .replace(/Shift\+/gi, '⇧');
}

function eventToTauriShortcut(ev) {
  const mods = [];
  if (ev.metaKey) mods.push('Super');
  if (ev.ctrlKey) mods.push('Control');
  if (ev.altKey) mods.push('Alt');
  if (ev.shiftKey) mods.push('Shift');
  if (mods.length === 0) return null;
  const code = ev.code || '';
  if (['MetaLeft', 'MetaRight', 'ControlLeft', 'ControlRight', 'AltLeft', 'AltRight', 'ShiftLeft', 'ShiftRight'].includes(code)) {
    return null;
  }
  let key = '';
  if (/^Key([A-Z])$/.test(code)) key = code.slice(3);
  else if (/^Digit([0-9])$/.test(code)) key = code.slice(5);
  else if (code === 'Space') key = 'Space';
  else if (/^F([1-9]|1[0-2])$/.test(code)) key = code;
  else return null;
  return `${mods.join('+')}+${key}`;
}

function bindShortcutRecorder(btn, field) {
  if (!btn) return;
  btn.addEventListener('click', () => {
    btn.textContent = 'Press keys…';
    const onKey = (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      if (ev.key === 'Escape') {
        cleanup();
        syncClipboardBtn();
        return;
      }
      const combo = eventToTauriShortcut(ev);
      if (!combo) return;
      cleanup();
      persistClipboardSettings({ [field]: combo });
    };
    const cleanup = () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('blur', cleanup);
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', cleanup);
  });
}

function renderShortcutStatus(st) {
  if (!st) return;
  if (clipToggleScStatus) {
    clipToggleScStatus.textContent = st.toggle_ok
      ? 'Active ✓ (click button to change)'
      : (st.toggle_error ? `Conflict: ${st.toggle_error} — click button to pick another` : 'Not registered');
  }
  if (clipOpenScStatus) {
    clipOpenScStatus.textContent = st.open_ok
      ? 'Active ✓ (shows/hides app & focuses search)'
      : (st.open_error ? `Conflict: ${st.open_error} — click button to pick another` : 'Not registered');
  }
}

function syncClipboardBtn() {
  if (!platformInfo.supports_clipboard_watch) {
    clipboardToggleBtn.classList.toggle('active', mobileClipEnabled);
    clipboardToggleBtn.setAttribute('aria-pressed', mobileClipEnabled ? 'true' : 'false');
    clipboardToggleBtn.setAttribute('aria-label', 'Auto Paste on Open');
    clipboardToggleBtn.title = mobileClipEnabled
      ? 'Auto Paste on Return: ON'
      : 'Auto Paste on Return: OFF';
    if (clipboardLabelEl) clipboardLabelEl.textContent = 'Paste';
    if (clipboardHintEl) clipboardHintEl.textContent = mobileClipEnabled ? 'Auto · On' : 'Auto · Off';
    return;
  }
  const on = Boolean(clipSettings.enabled);
  const modeLabel = clipSettings.trigger_mode === 'single' ? 'Single Copy' : 'Double 2× ⌘C';
  const scLabel = formatShortcutLabel(clipSettings.toggle_shortcut);
  clipboardToggleBtn.classList.toggle('active', on);
  clipboardToggleBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
  clipboardToggleBtn.setAttribute('aria-label', 'Copy Popup');
  clipboardToggleBtn.title = on
    ? `Copy Popup: ON (${modeLabel}) · ${scLabel}`
    : `Copy Popup: OFF (${modeLabel}) · ${scLabel}`;
  if (clipboardLabelEl) clipboardLabelEl.textContent = 'Copy Popup';
  if (clipboardHintEl) {
    if (!on) {
      clipboardHintEl.textContent = 'Off';
    } else if (clipSettings.trigger_mode === 'single') {
      clipboardHintEl.textContent = 'Single · On';
    } else {
      clipboardHintEl.textContent = platformInfo.os === 'macos' ? '2×⌘C · On' : '2×Ctrl+C · On';
    }
  }
  if (clipEnabledInput) clipEnabledInput.checked = on;
  if (clipTriggerSelect) clipTriggerSelect.value = clipSettings.trigger_mode || 'double';
  if (clipActionSelect) clipActionSelect.value = clipSettings.action || 'popup';
  if (clipToggleScBtn) clipToggleScBtn.textContent = formatShortcutLabel(clipSettings.toggle_shortcut);
  if (clipOpenScBtn) clipOpenScBtn.textContent = formatShortcutLabel(clipSettings.open_app_shortcut);
}

async function persistClipboardSettings(patch) {
  const next = { ...clipSettings, ...patch };
  try {
    clipSettings = await invoke('set_clipboard_settings', { settings: next });
    syncClipboardBtn();
  } catch (e) {
    status.textContent = `Clipboard settings error: ${e}`;
  }
}

async function readClipboardSafe() {
  try {
    return (await invoke('read_clipboard') || '').trim();
  } catch (_) {
    if (navigator.clipboard?.readText) {
      return (await navigator.clipboard.readText() || '').trim();
    }
    return '';
  }
}

async function pollMobileClipboardOnce() {
  if (!mobileClipEnabled || clipBusy || platformInfo.supports_clipboard_watch) return;
  clipBusy = true;
  try {
    const txt = await readClipboardSafe();
    if (!txt || txt === lastClipText || txt.length > MAX_CLIPBOARD_CHARS) return;
    lastClipText = txt;
    q.value = txt;
    autoGrowInput();
    runSearch();
  } catch (_) {
  } finally {
    clipBusy = false;
  }
}

let lastQuickLookupText = '';
let lastQuickLookupAt = 0;

function applyIncomingQuickLookup(rawPayload) {
  const text = String(
    typeof rawPayload === 'string'
      ? rawPayload
      : (rawPayload && typeof rawPayload === 'object' ? (rawPayload.query || rawPayload.text || '') : '')
  ).trim();
  if (!text) return;
  const now = Date.now();
  if (text === lastQuickLookupText && now - lastQuickLookupAt < 800) return;
  lastQuickLookupText = text;
  lastQuickLookupAt = now;

  settingsModal.classList.add('hidden');
  historyPopover.classList.add('hidden');
  hidePopover();
  window.__hyPhotoDoc?.showDictionary?.();
  window.__hyVoice?.hideWorkspace?.();
  q.value = text;
  autoGrowInput();
  runSearch();
}

async function checkPendingQuickLookup() {
  try {
    const pending = (await invoke('take_pending_lookup') || '').trim();
    if (!pending) return;
    applyIncomingQuickLookup(pending);
  } catch (_) {}
}

const onAppForeground = () => {
  checkPendingQuickLookup();
  if (!platformInfo.supports_clipboard_watch && mobileClipEnabled) {
    pollMobileClipboardOnce();
  }
};
window.addEventListener('focus', onAppForeground);
window.addEventListener('pageshow', onAppForeground);
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) onAppForeground();
});

clipboardToggleBtn.addEventListener('click', () => {
  if (!platformInfo.supports_clipboard_watch) {
    mobileClipEnabled = !mobileClipEnabled;
    localStorage.setItem('hy_clipboard_watch', mobileClipEnabled ? '1' : '0');
    syncClipboardBtn();
    if (mobileClipEnabled) {
      if (platformInfo.is_mobile && platformInfo.os === 'ios') {
        status.textContent = 'Auto-paste ON (tip: set iOS Settings → Hy-dictionary → Paste from Other Apps → Allow).';
      }
      pollMobileClipboardOnce();
    } else if (platformInfo.is_mobile) {
      status.textContent = 'Auto-paste OFF.';
    }
    return;
  }
  persistClipboardSettings({ enabled: !clipSettings.enabled });
});

clipEnabledInput?.addEventListener('change', () => {
  persistClipboardSettings({ enabled: clipEnabledInput.checked });
});
clipTriggerSelect?.addEventListener('change', () => {
  persistClipboardSettings({ trigger_mode: clipTriggerSelect.value });
});
clipActionSelect?.addEventListener('change', () => {
  persistClipboardSettings({ action: clipActionSelect.value });
});
bindShortcutRecorder(clipToggleScBtn, 'toggle_shortcut');
bindShortcutRecorder(clipOpenScBtn, 'open_app_shortcut');

if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('clipboard-settings-changed', ({ payload }) => {
    if (!payload) return;
    clipSettings = payload;
    syncClipboardBtn();
  });
  window.__TAURI__.event.listen('shortcut-status-changed', ({ payload }) => {
    renderShortcutStatus(payload);
  });
  window.__TAURI__.event.listen('focus-search-input', () => {
    q.focus();
    q.select();
  });
  window.__TAURI__.event.listen('open-query-in-tab', ({ payload }) => {
    const query = String(payload || '').trim();
    if (query) openInNewTab(query);
  });
}

invoke('get_clipboard_settings').then((cfg) => {
  if (cfg) {
    clipSettings = cfg;
    syncClipboardBtn();
  }
}).catch(() => {});
invoke('get_shortcut_status').then(renderShortcutStatus).catch(() => {});
syncClipboardBtn();

// Settings modal + sidebar tabs
const settingsPaneTitle = document.getElementById('settings-pane-title');
const sourcesCountBadge = document.getElementById('sources-count');
const trOfflineEndpointRow = document.getElementById('tr-offline-endpoint-row');
const trMsg = document.getElementById('tr-msg');
const SETTINGS_TITLES = {
  dictionaries: 'Dictionaries',
  display: 'Display',
  translation: 'Translation',
  ai: 'AI Providers',
  extension: 'Browser Extension',
};

function switchSettingsTab(tabKey) {
  const key = SETTINGS_TITLES[tabKey] ? tabKey : 'dictionaries';
  settingsPaneTitle.textContent = SETTINGS_TITLES[key];
  document.querySelectorAll('.settings-tab').forEach((btn) => {
    const active = btn.dataset.tab === key;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-selected', active ? 'true' : 'false');
  });
  document.querySelectorAll('.settings-panel').forEach((panel) => {
    panel.classList.toggle('hidden', panel.dataset.panel !== key);
  });
}

const settingsShell = settingsModal.querySelector('.settings-shell');
let settingsCloseTimer = null;

function openSettings(tabKey) {
  if (settingsCloseTimer) { clearTimeout(settingsCloseTimer); settingsCloseTimer = null; }
  settingsModal.classList.remove('closing');
  if (settingsShell) {
    settingsShell.style.animation = '';
    settingsShell.style.transform = '';
    settingsShell.style.transition = '';
  }
  if (tabKey) switchSettingsTab(tabKey);
  if (platformInfo.is_mobile && settingsModal.classList.contains('hidden')) {
    try {
      if (window.history?.state?.hyLayer !== 'settings') {
        window.history.pushState({ hyLayer: 'settings' }, '');
      }
    } catch (_) {}
  }
  settingsModal.classList.remove('hidden');
}

function closeSettings(fromDrag = false) {
  if (settingsModal.classList.contains('hidden')) return;
  if (window.innerWidth <= 720) {
    if (settingsCloseTimer) return;
    if (fromDrag && settingsShell) {
      settingsShell.style.animation = 'none';
      settingsShell.style.transition = 'transform 200ms cubic-bezier(0.4, 0, 1, 1)';
      settingsShell.style.transform = 'translateY(100%)';
    } else if (settingsShell) {
      settingsShell.style.animation = '';
      settingsShell.style.transform = '';
      settingsShell.style.transition = '';
    }
    settingsModal.classList.add('closing');
    settingsCloseTimer = setTimeout(() => {
      settingsModal.classList.add('hidden');
      settingsModal.classList.remove('closing');
      if (settingsShell) {
        settingsShell.style.animation = '';
        settingsShell.style.transform = '';
        settingsShell.style.transition = '';
      }
      settingsCloseTimer = null;
    }, 210);
  } else {
    settingsModal.classList.add('hidden');
  }
}

// Swipe down on the mobile Settings sheet grab area or header to dismiss smoothly
if (settingsShell) {
  let swipeStartX = null;
  let swipeStartY = null;
  let swipeActive = false;
  let swipeDy = 0;

  settingsShell.addEventListener('touchstart', (ev) => {
    if (window.innerWidth > 720 || ev.touches.length !== 1) return;
    const inHeaderArea = ev.target === settingsShell
      || Boolean(ev.target.closest('.modal-head'));
    if (!inHeaderArea) return;
    swipeStartX = ev.touches[0].clientX;
    swipeStartY = ev.touches[0].clientY;
    swipeActive = false;
    swipeDy = 0;
  }, { passive: true });

  settingsShell.addEventListener('touchmove', (ev) => {
    if (swipeStartY === null || ev.touches.length !== 1) return;
    const dx = ev.touches[0].clientX - swipeStartX;
    const dy = ev.touches[0].clientY - swipeStartY;
    if (!swipeActive) {
      if (Math.abs(dx) > Math.abs(dy) && Math.abs(dx) > 8) {
        // A horizontal gesture does not dismiss the sheet.
        swipeStartX = null;
        swipeStartY = null;
        return;
      }
      if (dy > 8 && dy > Math.abs(dx)) {
        swipeActive = true;
        settingsShell.style.animation = 'none';
        settingsShell.style.transition = 'none';
      } else {
        return;
      }
    }
    if (dy > 0) {
      swipeDy = dy;
      settingsShell.style.transform = `translateY(${dy}px)`;
      ev.preventDefault();
    }
  }, { passive: false });

  const finishSwipe = () => {
    if (swipeStartY === null) return;
    swipeStartX = null;
    swipeStartY = null;
    if (!swipeActive) return;
    swipeActive = false;
    if (swipeDy > 80) {
      closeSettings(true);
    } else {
      settingsShell.style.transition = 'transform 200ms cubic-bezier(0.22, 1, 0.36, 1)';
      settingsShell.style.transform = 'translateY(0)';
    }
    swipeDy = 0;
  };
  settingsShell.addEventListener('touchend', finishSwipe, { passive: true });
  settingsShell.addEventListener('touchcancel', finishSwipe, { passive: true });
}

document.querySelectorAll('.settings-tab').forEach((btn) => {
  btn.addEventListener('click', () => switchSettingsTab(btn.dataset.tab));
});
document.getElementById('settings-open').addEventListener('click', () => openSettings());
document.getElementById('settings-close').addEventListener('click', () => closeSettings());
settingsModal.addEventListener('click', (ev) => {
  if (ev.target === settingsModal) closeSettings();
});
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape') {
    hidePopover();
    historyPopover.classList.add('hidden');
    if (!settingsModal.classList.contains('hidden')) closeSettings();
    return;
  }
  const mod = ev.metaKey || ev.ctrlKey;
  if (!mod || ev.altKey) return;
  const k = ev.key.toLowerCase();
  if (k === ',' && !ev.shiftKey) {
    ev.preventDefault();
    if (settingsModal.classList.contains('hidden')) openSettings();
    else closeSettings();
  } else if ((k === 'k' || k === 'l') && !ev.shiftKey) {
    ev.preventDefault();
    closeSettings();
    historyPopover.classList.add('hidden');
    q.focus();
    q.select();
  } else if (k === 't' && !ev.shiftKey) {
    ev.preventDefault();
    const id = nextTabId++;
    tabs.push(createTab(id, 'New Tab', ''));
    activeTabId = id;
    restoreActiveTab();
    renderTabs();
    q.focus();
  } else if (k === 'w' && !ev.shiftKey && tabs.length > 1) {
    ev.preventDefault();
    const idx = tabs.findIndex((x) => x.id === activeTabId);
    tabs = tabs.filter((x) => x.id !== activeTabId);
    activeTabId = tabs[Math.max(0, idx - 1)].id;
    restoreActiveTab();
    renderTabs();
  }
});

// Search History UI
function formatRelTime(ts) {
  if (!ts) return '';
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - ts);
  if (diff < 60) return 'now';
  if (diff < 3600) return `${Math.floor(diff / 60)}m`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h`;
  return `${Math.floor(diff / 86400)}d`;
}

function renderHistory() {
  const items = historyState.items || [];
  const max = historyState.max_items || 100;
  historyTitle.textContent = `History (${items.length})`;
  historyMaxInput.value = String(max);
  historySettingsMeta.textContent = `${items.length} / ${max}`;

  const kw = (historyFilter.value || '').trim().toLowerCase();
  const filtered = kw ? items.filter((it) => it.query.toLowerCase().includes(kw)) : items;

  historyList.replaceChildren();
  if (filtered.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'ws-empty-output';
    const msg = document.createElement('div');
    msg.textContent = items.length === 0
      ? 'No history yet.'
      : `No match for “${kw}”.`;
    empty.append(msg);
    if (kw) {
      const resetBtn = document.createElement('button');
      resetBtn.type = 'button';
      resetBtn.className = 'btn-sm';
      resetBtn.textContent = 'Clear Filter';
      resetBtn.addEventListener('click', () => {
        historyFilter.value = '';
        renderHistory();
      });
      empty.append(resetBtn);
    }
    historyList.append(empty);
    return;
  }

  for (const it of filtered) {
    const row = document.createElement('div');
    row.className = 'history-row';
    row.title = it.query;
    const text = document.createElement('span');
    text.className = 'history-q';
    text.textContent = it.query;
    const time = document.createElement('span');
    time.className = 'history-time';
    time.textContent = formatRelTime(it.timestamp);
    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'history-del';
    del.title = 'Remove';
    del.textContent = '✕';
    del.addEventListener('click', async (ev) => {
      ev.stopPropagation();
      try {
        historyState = await invoke('remove_history_item', { query: it.query });
        renderHistory();
      } catch (_) {}
    });
    row.addEventListener('click', () => {
      historyPopover.classList.add('hidden');
      q.value = it.query;
      autoGrowInput();
      if (it.mode && ['auto', 'word', 'sentence'].includes(it.mode)) {
        queryMode.value = it.mode;
      }
      runSearch();
    });
    row.append(text, time, del);
    historyList.append(row);
  }
}

historyToggleBtn.addEventListener('click', (ev) => {
  ev.stopPropagation();
  const willOpen = historyPopover.classList.contains('hidden');
  historyPopover.classList.toggle('hidden', !willOpen);
  if (willOpen) {
    if (platformInfo.is_mobile) {
      try {
        if (window.history?.state?.hyLayer !== 'history') {
          window.history.pushState({ hyLayer: 'history' }, '');
        }
      } catch (_) {}
    }
    const rect = historyToggleBtn.getBoundingClientRect();
    const popW = Math.min(360, window.innerWidth - 32);
    const left = Math.min(window.innerWidth - popW - 16, Math.max(16, rect.left));
    const top = Math.min(window.innerHeight - 180, Math.max(60, rect.bottom + 8));
    historyPopover.style.left = `${left}px`;
    historyPopover.style.right = 'auto';
    historyPopover.style.top = `${top}px`;
    renderHistory();
    if (!platformInfo.is_mobile && window.innerWidth > 720) {
      historyFilter.focus();
    }
  }
});
document.getElementById('history-close').addEventListener('click', () => historyPopover.classList.add('hidden'));
historyFilter.addEventListener('input', renderHistory);
document.addEventListener('click', (ev) => {
  if (!historyPopover.classList.contains('hidden')
    && !historyPopover.contains(ev.target)
    && ev.target !== historyToggleBtn) {
    historyPopover.classList.add('hidden');
  }
});

const clearAllHistory = async () => {
  try {
    historyState = await invoke('clear_history');
    renderHistory();
  } catch (_) {}
};
document.getElementById('history-clear').addEventListener('click', clearAllHistory);
document.getElementById('history-settings-clear').addEventListener('click', clearAllHistory);
document.getElementById('history-max-save').addEventListener('click', async () => {
  const val = Math.min(2000, Math.max(10, parseInt(historyMaxInput.value, 10) || 100));
  try {
    historyState = await invoke('set_history_limit', { maxItems: val });
    renderHistory();
  } catch (_) {}
});

function syncTrRows() {
  const off = trOfflineEngine.value;
  const showArgos = platformInfo.supports_argos_local && off === 'argos-local';
  document.getElementById('offline-pkg-row')?.classList.toggle('hidden', !showArgos);
  document.getElementById('offline-ru-pkg-row')?.classList.toggle('hidden', !showArgos);
  document.getElementById('offline-de-pkg-row')?.classList.toggle('hidden', !showArgos);
  document.getElementById('offline-pkg-import-row')?.classList.toggle('hidden', !showArgos);
  document.getElementById('tr-model-mirror-row')?.classList.toggle('hidden', !showArgos);
  trOfflineEndpointRow.classList.toggle('hidden', off === 'argos-local');
  document.getElementById('tr-offline-model-row')?.classList.toggle('hidden', off !== 'ollama-local');
  document.getElementById('tr-online-provider-row')?.classList.toggle('hidden', !trOnline.checked);
  document.getElementById('tr-online-profiles')?.classList.toggle('hidden', !trOnline.checked);
}
trOfflineEngine.addEventListener('change', syncTrRows);
syncTrRows();

// 3-Card Visual Default View Picker
function syncViewModePicker() {
  document.querySelectorAll('#view-mode-picker .view-card').forEach((card) => {
    const active = card.dataset.view === defaultView;
    card.classList.toggle('active', active);
    card.setAttribute('aria-checked', active ? 'true' : 'false');
  });
}
document.querySelectorAll('#view-mode-picker .view-card').forEach((card) => {
  card.addEventListener('click', () => {
    defaultView = card.dataset.view;
    localStorage.setItem('hy_default_view', defaultView);
    syncViewModePicker();
    const t = activeTab();
    if (t.searchRes) renderSearchHits(t.lookupQuery, t.searchRes);
  });
});
syncViewModePicker();

// Reading Font Size control (persisted locally; works across Desktop, iPhone, iPad & Android)
const fontScaleVal = document.getElementById('font-scale-val');
const fontScaleRange = document.getElementById('font-scale-range');
function applyFontScale(pct) {
  const clamped = Math.min(140, Math.max(85, Math.round(pct / 5) * 5));
  fontScalePct = clamped;
  localStorage.setItem('hy_font_scale', String(clamped));
  document.documentElement.style.setProperty('--content-scale', String(clamped / 100));
  if (fontScaleVal) fontScaleVal.textContent = `${clamped}%`;
  if (fontScaleRange) fontScaleRange.value = String(clamped);
  document.querySelectorAll('iframe.entry-frame').forEach((frame) => {
    try {
      const doc = frame.contentDocument;
      if (doc?.body) {
        doc.body.style.fontSize = `${clamped}%`;
        frame.style.height = `${Math.max(90, doc.documentElement.scrollHeight + 16)}px`;
      }
    } catch (_) {}
  });
}
if (fontScaleRange) {
  fontScaleRange.addEventListener('input', () => applyFontScale(parseInt(fontScaleRange.value, 10) || 100));
}
document.getElementById('font-scale-dec')?.addEventListener('click', () => applyFontScale(fontScalePct - 5));
document.getElementById('font-scale-inc')?.addEventListener('click', () => applyFontScale(fontScalePct + 5));
document.getElementById('font-scale-reset')?.addEventListener('click', () => applyFontScale(100));
applyFontScale(fontScalePct);

// Disable iOS/Android pinch-to-zoom gestures on mobile (use Settings -> Display -> Reading Font Size instead)
for (const evName of ['gesturestart', 'gesturechange', 'gestureend']) {
  document.addEventListener(evName, (ev) => {
    if (platformInfo.is_mobile) ev.preventDefault();
  }, { passive: false });
}
document.addEventListener('touchmove', (ev) => {
  if (platformInfo.is_mobile && (ev.touches.length > 1 || (typeof ev.scale === 'number' && ev.scale !== 1))) {
    ev.preventDefault();
  }
}, { passive: false });

// Quick Action labels & hints toggle (default ON for discoverability; manually toggleable in Settings → Display)
const showQuickHintsInput = document.getElementById('show-quick-hints');
let showQuickHints = localStorage.getItem('hy_show_quick_hints') !== '0';
function syncQuickHints() {
  document.body.classList.toggle('hide-quick-hints', !showQuickHints);
  showQuickHintsInput.checked = showQuickHints;
}
showQuickHintsInput.addEventListener('change', () => {
  showQuickHints = showQuickHintsInput.checked;
  localStorage.setItem('hy_show_quick_hints', showQuickHints ? '1' : '0');
  syncQuickHints();
});
syncQuickHints();

// Mobile long-press tooltip for compact icon-only quick-action buttons
const mobileTipEl = document.createElement('div');
mobileTipEl.className = 'mobile-tip-toast';
mobileTipEl.setAttribute('role', 'tooltip');
document.body.append(mobileTipEl);
let mobileTipHideTimer = null;

function hideMobileTip() {
  if (mobileTipHideTimer) { clearTimeout(mobileTipHideTimer); mobileTipHideTimer = null; }
  mobileTipEl.classList.remove('show');
}

function showMobileTip(btn) {
  const label = btn.querySelector('.quick-label')?.textContent?.trim() || '';
  const hint = btn.querySelector('.quick-hint')?.textContent?.trim() || '';
  const text = (label && hint) ? `${label} · ${hint}` : (label || btn.title || btn.getAttribute('aria-label') || '');
  if (!text) return;
  mobileTipEl.textContent = text;
  mobileTipEl.classList.add('show');
  const rect = btn.getBoundingClientRect();
  const tipRect = mobileTipEl.getBoundingClientRect();
  const left = Math.min(
    Math.max(12, rect.left + rect.width / 2 - tipRect.width / 2),
    window.innerWidth - tipRect.width - 12
  );
  const top = Math.min(rect.bottom + 8, window.innerHeight - tipRect.height - 16);
  mobileTipEl.style.left = `${left}px`;
  mobileTipEl.style.top = `${top}px`;
  if (mobileTipHideTimer) clearTimeout(mobileTipHideTimer);
  mobileTipHideTimer = setTimeout(hideMobileTip, 1800);
}

document.querySelectorAll('.quick-action-btn').forEach((btn) => {
  let pressTimer = null;
  let longPressed = false;
  btn.addEventListener('touchstart', (ev) => {
    if (window.innerWidth > 720 && !platformInfo.is_mobile) return;
    if (ev.touches.length !== 1) return;
    longPressed = false;
    pressTimer = setTimeout(() => {
      longPressed = true;
      showMobileTip(btn);
    }, 420);
  }, { passive: true });
  const cancelPress = () => {
    if (pressTimer) { clearTimeout(pressTimer); pressTimer = null; }
  };
  btn.addEventListener('touchmove', cancelPress, { passive: true });
  btn.addEventListener('touchend', cancelPress, { passive: true });
  btn.addEventListener('touchcancel', cancelPress, { passive: true });
  btn.addEventListener('click', (ev) => {
    if (longPressed) {
      longPressed = false;
      ev.preventDefault();
      ev.stopImmediatePropagation();
    } else {
      hideMobileTip();
    }
  }, true);
});
document.addEventListener('touchstart', (ev) => {
  if (!ev.target.closest?.('.quick-action-btn')) hideMobileTip();
}, { passive: true });

function resetAiResult(tab = activeTab()) {
  if (!tab.ai) tab.ai = { state: 'idle', reqId: 0, streamId: '', streamText: '', res: null, error: null };
  tab.ai.reqId += 1;
  tab.ai.state = 'idle';
  tab.ai.streamId = '';
  tab.ai.streamText = '';
  tab.ai.res = null;
  tab.ai.error = null;
  if (tab.id === activeTabId) {
    renderTabAiState(tab);
  }
  renderTabs();
}

function renderTabAiState(tab) {
  const ai = tab.ai || { state: 'idle', reqId: 0, streamId: '', streamText: '', res: null, error: null };
  aiRunBtn.disabled = ai.state === 'loading';
  aiResult.replaceChildren();

  if (ai.state === 'idle') {
    aiResult.classList.add('hidden');
    return;
  }

  aiResult.classList.remove('hidden');
  if (ai.state === 'loading') {
    if (ai.streamText) {
      const live = document.createElement('div');
      live.className = 'ai-stream-live';
      live.textContent = ai.streamText;
      aiResult.append(live);
    } else {
      const loading = document.createElement('div');
      loading.className = 'ai-notes';
      loading.textContent = 'Requesting AI…';
      aiResult.append(loading);
    }
    return;
  }

  if (ai.state === 'error') {
    const errBox = document.createElement('div');
    errBox.className = 'ws-error-box';
    const err = document.createElement('div');
    err.textContent = `AI request failed: ${ai.error}`;
    const acts = document.createElement('div');
    acts.className = 'ws-inline-actions';
    const retryBtn = document.createElement('button');
    retryBtn.type = 'button';
    retryBtn.className = 'btn-sm btn-primary';
    retryBtn.textContent = 'Retry';
    retryBtn.addEventListener('click', () => aiRunBtn.click());
    const cfgBtn = document.createElement('button');
    cfgBtn.type = 'button';
    cfgBtn.className = 'btn-sm';
    cfgBtn.textContent = 'AI Settings';
    cfgBtn.addEventListener('click', () => openSettings('ai'));
    acts.append(retryBtn, cfgBtn);
    errBox.append(err, acts);
    aiResult.append(errBox);
    return;
  }

  const res = ai.res;
  if (res && res.status === 'ok' && res.output?.sections) {
    for (const sec of res.output.sections) {
      const card = document.createElement('div');
      card.className = 'ai-sec-card';
      const title = document.createElement('div');
      title.className = 'ai-sec-title';
      title.textContent = sec.title || sec.task;
      const sum = document.createElement('div');
      sum.className = 'ai-summary';
      sum.textContent = sec.summary;
      card.append(title, sum);
      if (sec.items?.length) {
        const ul = document.createElement('ul');
        ul.className = 'ai-items';
        for (const item of sec.items) {
          const li = document.createElement('li');
          li.textContent = item;
          ul.append(li);
        }
        card.append(ul);
      }
      if (sec.notes) {
        const notes = document.createElement('div');
        notes.className = 'ai-notes';
        notes.textContent = sec.notes;
        card.append(notes);
      }
      aiResult.append(card);
    }
    const foot = document.createElement('div');
    foot.className = 'ai-foot';
    const copyBtn = createCopyIconButton('Copy AI result', () => res.output.sections
      .map((s) => `${s.title}\n${s.summary}\n${(s.items || []).map((i) => `- ${i}`).join('\n')}`)
      .join('\n\n'));
    const badge = document.createElement('span');
    badge.textContent = res.profile_name || '';
    foot.append(badge, copyBtn);
    aiResult.append(foot);
  } else {
    const errBox = document.createElement('div');
    errBox.className = 'ws-error-box';
    const err = document.createElement('div');
    err.textContent = res?.message || `AI unavailable (${res?.status || 'unknown'}). Configure an API key or local model in Settings.`;
    const acts = document.createElement('div');
    acts.className = 'ws-inline-actions';
    const cfgBtn = document.createElement('button');
    cfgBtn.type = 'button';
    cfgBtn.className = 'btn-sm btn-primary';
    cfgBtn.textContent = 'Open AI Providers Settings';
    cfgBtn.addEventListener('click', () => openSettings('ai'));
    const retryBtn = document.createElement('button');
    retryBtn.type = 'button';
    retryBtn.className = 'btn-sm';
    retryBtn.textContent = 'Retry';
    retryBtn.addEventListener('click', () => aiRunBtn.click());
    acts.append(cfgBtn, retryBtn);
    errBox.append(err, acts);
    aiResult.append(errBox);
  }
}

function clearResults(message, keepSentence = false) {
  latest += 1;
  hidePopover();
  results.replaceChildren();
  resetAiResult();
  const t = activeTab();
  t.searchRes = null;
  if (!keepSentence) {
    sentenceBox.replaceChildren();
    sentenceBox.classList.add('hidden');
    t.sentence = null;
    t.lookupQuery = '';
    t.query = '';
    t.title = 'New';
    aiBar.classList.add('hidden');
    renderTabs();
  }
  status.textContent = message || '';
  setHeaderCollapsed(false);
  syncHomeGuide();
  syncMobileEmptyGuide();
}

function applyModuleVisibility() {
  for (const key of Object.keys(modules)) {
    const show = Boolean(modules[key]);
    document.querySelectorAll(`.mod-${key}`).forEach((el) => {
      el.classList.toggle('hidden', !show);
    });
  }
}

// Selection Preview Popover (Item #3 & #8: works in sentences AND dictionary entries!)
function hidePopover() {
  popover.classList.add('hidden');
}
popClose.addEventListener('click', hidePopover);

function expandSelectionToWholeEnglishWords(range) {
  const wordRe = /[A-Za-z0-9\u00C0-\u024F\u0400-\u04FF\u0301'-]/;
  const expandLeft = (node, offset) => {
    if (node.nodeType !== Node.TEXT_NODE) return offset;
    const text = node.textContent || '';
    let i = offset;
    while (i > 0 && wordRe.test(text[i - 1])) i -= 1;
    return i;
  };
  const expandRight = (node, offset) => {
    if (node.nodeType !== Node.TEXT_NODE) return offset;
    const text = node.textContent || '';
    let i = offset;
    while (i < text.length && wordRe.test(text[i])) i += 1;
    return i;
  };

  const findToken = (node) => {
    const el = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
    return el?.closest?.('.tok-word, .tok-phrase') || null;
  };

  const expanded = document.createRange();
  const startTok = findToken(range.startContainer);
  const endTok = findToken(range.endContainer);

  if (startTok) expanded.setStartBefore(startTok);
  else expanded.setStart(range.startContainer, expandLeft(range.startContainer, range.startOffset));

  if (endTok) expanded.setEndAfter(endTok);
  else expanded.setEnd(range.endContainer, expandRight(range.endContainer, range.endOffset));

  const sel = window.getSelection();
  sel.removeAllRanges();
  sel.addRange(expanded);
  return sel.toString().replace(/\s+/g, ' ').trim();
}

async function showSelectionPreview(text, rect) {
  popQuery.textContent = text;
  popOpenTab.onclick = () => openInNewTab(text);
  popBody.replaceChildren();
  const loading = document.createElement('div');
  loading.className = 'pop-meta';
  loading.textContent = 'Loading preview…';
  popBody.append(loading);

  if (window.innerWidth > 720 && rect) {
    const offset = platformInfo.is_mobile ? 18 : 8;
    const top = Math.min(window.innerHeight - 250, Math.max(60, rect.bottom + offset));
    const left = Math.min(window.innerWidth - 460, Math.max(16, rect.left));
    popover.style.top = `${top}px`;
    popover.style.left = `${left}px`;
  } else {
    popover.style.top = '';
    popover.style.left = '';
  }
  popover.classList.remove('hidden');

  try {
    const [dictRes, trRes] = await Promise.all([
      invoke('search', { query: text }).catch(() => ({ hits: [] })),
      text.includes(' ')
        ? invoke('analyze_sentence', {
          query: text,
          forceSentence: true,
          targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
        }).catch(() => null)
        : Promise.resolve(null),
    ]);
    popBody.replaceChildren();

    if (trRes?.translation?.translation) {
      const trEl = document.createElement('div');
      trEl.className = 'pop-zh';
      trEl.textContent = trRes.translation.translation;
      popBody.append(trEl);
    }

    const hit = dictRes?.hits?.[0];
    if (hit && hit.structured?.status === 'structured' && hit.structured.groups?.length) {
      const g = hit.structured.groups[0];
      for (const s of g.senses.slice(0, 2)) {
        const line = document.createElement('div');
        line.textContent = s.definition_zh ? `${s.definition_en} — ${s.definition_zh}` : s.definition_en;
        popBody.append(line);
      }
      const meta = document.createElement('div');
      meta.className = 'pop-meta';
      meta.textContent = hit.source_name;
      popBody.append(meta);
    } else if (!trRes?.translation?.translation) {
      const none = document.createElement('div');
      none.className = 'pop-meta';
      none.textContent = hit ? `Found in ${hit.source_name} — open in tab to view.` : 'No local dictionary entry.';
      popBody.append(none);
    }
  } catch (e) {
    popBody.textContent = `Preview error: ${e}`;
  }
}

document.addEventListener('mouseup', (ev) => {
  if (popover.contains(ev.target) || settingsModal.contains(ev.target)) return;
  const inSelectable = ev.target.closest?.('.sentence-tokens, .structured-body, .photo-bilingual, .doc-bilingual, .pdf-text-layer');
  if (!inSelectable) {
    hidePopover();
    return;
  }
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return;
  const range = sel.getRangeAt(0);
  if (!inSelectable.contains(range.commonAncestorContainer)) return;
  const text = expandSelectionToWholeEnglishWords(range);
  if (text.length >= 2 && text.length <= 120) {
    showSelectionPreview(text, range.getBoundingClientRect());
  }
});

// Touch-friendly selection preview via debounced selectionchange (shows bottom sheet on mobile)
let touchSelTimer = null;
document.addEventListener('selectionchange', () => {
  if (!platformInfo.is_mobile && window.innerWidth > 720) return;
  if (touchSelTimer) clearTimeout(touchSelTimer);
  touchSelTimer = setTimeout(() => {
    if (!settingsModal.classList.contains('hidden')) return;
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return;
    const range = sel.getRangeAt(0);
    const node = range.commonAncestorContainer;
    const el = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
    if (!el || popover.contains(el) || !el.closest?.('.sentence-tokens, .structured-body, .photo-bilingual, .doc-bilingual, .pdf-text-layer')) return;
    const text = sel.toString().replace(/\s+/g, ' ').trim();
    if (text.length >= 2 && text.length <= 120) {
      showSelectionPreview(text, range.getBoundingClientRect());
    }
  }, 320);
});

// Reusable Smooth Pointer Drag-to-Reorder with FLIP animation
function attachSmoothListDrag(container, itemEl, triggerEl, itemSelector, { onSwap, onCommit, onClick }) {
  triggerEl.addEventListener('pointerdown', (ev) => {
    if (ev.button !== 0) return;
    if (ev.target.closest('input, button, select, textarea, label')) return;
    if (platformInfo.is_mobile || ev.pointerType === 'touch') {
      // On touchscreens, use ↑/↓ buttons for reorder so vertical scrolling stays native.
      return;
    }

    const startY = ev.clientY;
    let dragging = false;
    let lastAnchorTop = itemEl.getBoundingClientRect().top;
    const initialOrder = Array.from(container.querySelectorAll(itemSelector)).map((r) => r.dataset.dragId);

    const startDrag = () => {
      dragging = true;
      itemEl.classList.add('dragging');
      itemEl.style.willChange = 'transform';
      lastAnchorTop = itemEl.getBoundingClientRect().top;
      triggerEl.setPointerCapture(ev.pointerId);
    };

    const animateFlip = (el, prevTop) => {
      const nextTop = el.getBoundingClientRect().top;
      const dy = prevTop - nextTop;
      if (Math.abs(dy) < 1) return;
      el.style.transition = 'none';
      el.style.transform = `translateY(${dy}px)`;
      requestAnimationFrame(() => {
        el.style.transition = 'transform 160ms cubic-bezier(0.2, 0.8, 0.2, 1)';
        el.style.transform = '';
      });
    };

    const onMove = (moveEv) => {
      const dyFromStart = moveEv.clientY - startY;
      if (!dragging) {
        if (Math.abs(dyFromStart) < 4) return;
        startDrag();
      }
      moveEv.preventDefault();
      // Keep item smoothly following pointer
      const currentRestTop = itemEl.getBoundingClientRect().top - (parseFloat(itemEl.dataset.dragOffset || '0'));
      const desiredOffset = (moveEv.clientY - startY) + (lastAnchorTop - currentRestTop);
      itemEl.dataset.dragOffset = String(desiredOffset);
      itemEl.style.transform = `translateY(${desiredOffset}px)`;

      const rows = Array.from(container.querySelectorAll(itemSelector));
      for (const other of rows) {
        if (other === itemEl) continue;
        const rect = other.getBoundingClientRect();
        const mid = rect.top + rect.height / 2;
        if (moveEv.clientY < mid && itemEl.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_PRECEDING) {
          const prevOtherTop = rect.top;
          container.insertBefore(itemEl, other);
          animateFlip(other, prevOtherTop);
          const newRestTop = itemEl.getBoundingClientRect().top - desiredOffset;
          const adjOffset = (moveEv.clientY - startY) + (lastAnchorTop - newRestTop);
          itemEl.dataset.dragOffset = String(adjOffset);
          itemEl.style.transform = `translateY(${adjOffset}px)`;
          if (onSwap) onSwap();
          break;
        }
        if (moveEv.clientY > mid && itemEl.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_FOLLOWING) {
          const prevOtherTop = rect.top;
          container.insertBefore(itemEl, other.nextSibling);
          animateFlip(other, prevOtherTop);
          const newRestTop = itemEl.getBoundingClientRect().top - desiredOffset;
          const adjOffset = (moveEv.clientY - startY) + (lastAnchorTop - newRestTop);
          itemEl.dataset.dragOffset = String(adjOffset);
          itemEl.style.transform = `translateY(${adjOffset}px)`;
          if (onSwap) onSwap();
          break;
        }
      }
    };

    const onUp = async (upEv) => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (!dragging) {
        if (onClick) onClick(upEv);
        return;
      }
      itemEl.style.transition = 'transform 140ms ease';
      itemEl.style.transform = '';
      delete itemEl.dataset.dragOffset;
      setTimeout(() => {
        itemEl.classList.remove('dragging');
        itemEl.style.transition = '';
        itemEl.style.willChange = '';
      }, 150);

      const newOrder = Array.from(container.querySelectorAll(itemSelector)).map((r) => r.dataset.dragId);
      const changed = newOrder.length === initialOrder.length && newOrder.some((id, i) => id !== initialOrder[i]);
      if (changed && onCommit) await onCommit(newOrder);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  });
}

// Dictionaries Table
function refreshOrderNumbers() {
  Array.from(sourcesEl.querySelectorAll('tr.dict-row')).forEach((row, idx) => {
    const numEl = row.querySelector('.order-num');
    if (numEl) numEl.textContent = `#${idx + 1}`;
  });
}

function renderSources(list) {
  if (typeof loadedSourcesCount !== 'undefined') loadedSourcesCount = list.length;
  sourcesSummary.textContent = `Dictionaries (${list.length})`;
  sourcesCountBadge.textContent = String(list.length);
  sourcesEl.replaceChildren();
  sourcesMobileList.replaceChildren();
  if (list.length === 0) {
    const tr = document.createElement('tr');
    const td = document.createElement('td');
    td.colSpan = 6;
    td.className = 'source-meta';
    td.textContent = 'No dictionaries imported yet. Import a file above or install an open-source pack below.';
    tr.append(td);
    sourcesEl.append(tr);

    const emptyCard = document.createElement('div');
    emptyCard.className = 'ws-empty-output';
    const emptyTitle = document.createElement('strong');
    emptyTitle.textContent = 'No dictionaries installed yet';
    const emptyDesc = document.createElement('div');
    emptyDesc.textContent = 'Tap "+ Import…" above for MDX / DSL / CSV files, or install a free open dictionary pack below.';
    emptyCard.append(emptyTitle, emptyDesc);
    sourcesMobileList.append(emptyCard);

    status.textContent = '';
    if (typeof renderHomeReadiness === 'function') renderHomeReadiness();
    return;
  }
  if (typeof renderHomeReadiness === 'function') renderHomeReadiness();

  const moveSource = async (fromIdx, delta) => {
    const toIdx = fromIdx + delta;
    if (toIdx < 0 || toIdx >= list.length) return;
    const ids = list.map((item) => item.id);
    const [moved] = ids.splice(fromIdx, 1);
    ids.splice(toIdx, 0, moved);
    try {
      renderSources(await invoke('reorder_sources', { ids }));
    } catch (e) { status.textContent = `Reorder error: ${e}`; }
  };

  const attachCompanions = async (sourceId) => {
    try {
      const picked = await window.__TAURI__.dialog.open({ multiple: true });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      if (!paths.length) return;
      status.textContent = 'Attaching companion files…';
      renderSources(await invoke('attach_source_companion', { id: sourceId, paths }));
      status.textContent = 'Companion files attached ✓';
    } catch (e) { status.textContent = `Attach failed: ${e}`; }
  };

  list.forEach((s, idx) => {
    const tr = document.createElement('tr');
    tr.className = 'dict-row';
    tr.dataset.dragId = String(s.id);

    const tdOrder = document.createElement('td');
    tdOrder.className = 'col-order';
    const handle = document.createElement('span');
    handle.className = 'drag-handle';
    handle.title = 'Drag row to reorder';
    const grip = document.createElement('span');
    grip.textContent = '⋮⋮';
    const num = document.createElement('span');
    num.className = 'order-num';
    num.textContent = `#${idx + 1}`;
    handle.append(grip, num);
    tdOrder.append(handle);

    // Entire row is draggable (inputs/buttons automatically excluded)
    attachSmoothListDrag(sourcesEl, tr, tr, 'tr.dict-row', {
      onSwap: refreshOrderNumbers,
      onCommit: async (ids) => {
        try {
          renderSources(await invoke('reorder_sources', { ids: ids.map(Number) }));
        } catch (e) { status.textContent = `Reorder error: ${e}`; }
      },
    });

    const tdName = document.createElement('td');
    const nameWrap = document.createElement('div');
    nameWrap.className = 'dict-name-cell';
    const aliasInput = document.createElement('input');
    aliasInput.type = 'text';
    aliasInput.className = 'alias-input';
    aliasInput.value = s.alias || '';
    aliasInput.placeholder = s.name;
    aliasInput.title = s.name;
    aliasInput.addEventListener('change', async () => {
      try {
        renderSources(await invoke('rename_source', { id: s.id, alias: aliasInput.value.trim() || null }));
      } catch (e) { status.textContent = `Rename error: ${e}`; }
    });
    const subMeta = document.createElement('div');
    subMeta.className = 'dict-submeta';
    if (s.error) {
      subMeta.textContent = `Error: ${s.error}`;
    } else {
      const parts = [`${s.entry_count.toLocaleString()} entries`];
      if (s.format) parts.push(s.format);
      if (s.license) parts.push(s.license);
      if (s.is_builtin) parts.push('Built-in');
      subMeta.textContent = parts.join(' · ');
    }
    nameWrap.append(aliasInput, subMeta);
    tdName.append(nameWrap);

    const retrieve = document.createElement('input');
    retrieve.type = 'checkbox';
    retrieve.checked = s.retrieve_enabled;

    const display = document.createElement('input');
    display.type = 'checkbox';
    display.checked = s.display_enabled;

    const topN = document.createElement('input');
    topN.type = 'number';
    topN.className = 'num-input';
    topN.min = '1';
    topN.placeholder = 'all';
    topN.value = s.top_n == null ? '' : String(s.top_n);

    const saveControls = async () => {
      const parsedTop = topN.value.trim() === '' ? null : Math.max(1, parseInt(topN.value, 10) || 1);
      try {
        renderSources(await invoke('update_source_controls', {
          id: s.id,
          retrieveEnabled: retrieve.checked,
          displayEnabled: display.checked,
          priority: s.priority,
          topN: parsedTop,
        }));
      } catch (e) { status.textContent = `Error: ${e}`; }
    };

    retrieve.addEventListener('change', saveControls);
    display.addEventListener('change', saveControls);
    topN.addEventListener('change', saveControls);

    const tdRet = document.createElement('td'); tdRet.className = 'center'; tdRet.append(retrieve);
    const tdDisp = document.createElement('td'); tdDisp.className = 'center'; tdDisp.append(display);
    const tdTop = document.createElement('td'); tdTop.className = 'center'; tdTop.append(topN);

    const tdAct = document.createElement('td');
    tdAct.className = 'center';
    const rm = document.createElement('button');
    rm.type = 'button';
    rm.className = 'btn-sm btn-danger-subtle';
    rm.textContent = 'Remove';
    rm.addEventListener('click', async () => {
      try {
        renderSources(await invoke('remove_source', { id: s.id }));
        loadDictPacks();
      } catch (e) { status.textContent = `Error: ${e}`; }
    });
    tdAct.append(rm);

    tr.append(tdOrder, tdName, tdRet, tdDisp, tdTop, tdAct);
    sourcesEl.append(tr);

    // Touch-friendly mobile card with ↑ / ↓ reorder and companion .mdd/.css attach
    const card = document.createElement('div');
    card.className = 'dict-m-card';

    const topRow = document.createElement('div');
    topRow.className = 'dict-m-top';
    const ord = document.createElement('span');
    ord.className = 'dict-m-order';
    ord.textContent = `#${idx + 1}`;
    const mName = document.createElement('button');
    mName.type = 'button';
    mName.className = 'dict-m-name';
    mName.textContent = s.alias || s.name;
    mName.setAttribute('aria-label', `Rename ${s.alias || s.name}`);
    const mAlias = document.createElement('input');
    mAlias.type = 'text';
    mAlias.className = 'alias-input hidden';
    mAlias.value = s.alias || s.name;
    mAlias.placeholder = s.name;
    mAlias.setAttribute('aria-label', 'Dictionary alias');
    mName.addEventListener('click', () => {
      mName.classList.add('hidden');
      mAlias.classList.remove('hidden');
      mAlias.focus();
      mAlias.select();
    });
    mAlias.addEventListener('blur', () => {
      mAlias.classList.add('hidden');
      mName.classList.remove('hidden');
    });
    mAlias.addEventListener('change', async () => {
      try {
        renderSources(await invoke('rename_source', { id: s.id, alias: mAlias.value.trim() || null }));
      } catch (e) { status.textContent = `Rename error: ${e}`; }
    });
    const reorderWrap = document.createElement('div');
    reorderWrap.className = 'dict-m-reorder';
    const upBtn = document.createElement('button');
    upBtn.type = 'button';
    upBtn.className = 'dict-m-btn';
    upBtn.ariaLabel = 'Move up';
    upBtn.textContent = '↑';
    upBtn.disabled = idx === 0;
    upBtn.addEventListener('click', () => moveSource(idx, -1));
    const downBtn = document.createElement('button');
    downBtn.type = 'button';
    downBtn.className = 'dict-m-btn';
    downBtn.ariaLabel = 'Move down';
    downBtn.textContent = '↓';
    downBtn.disabled = idx === list.length - 1;
    downBtn.addEventListener('click', () => moveSource(idx, 1));
    reorderWrap.append(upBtn, downBtn);
    topRow.append(ord, mName, mAlias, reorderWrap);

    const mMeta = document.createElement('div');
    mMeta.className = 'dict-submeta';
    if (s.error) {
      mMeta.textContent = `Error: ${s.error}`;
    } else {
      const mParts = [`${s.entry_count.toLocaleString()} entries`];
      if (s.format) mParts.push(s.format);
      if (s.format === 'MDX') {
        mParts.push(s.has_mdd ? `MDD (${(s.resource_count || 0).toLocaleString()} res)` : 'No MDD');
      }
      if (s.license) mParts.push(s.license);
      if (s.is_builtin) mParts.push('Built-in');
      mMeta.textContent = mParts.join(' · ');
    }

    const ctrlRow = document.createElement('div');
    ctrlRow.className = 'dict-m-controls';
    const mRetLbl = document.createElement('label');
    mRetLbl.className = 'dict-m-toggle';
    const mRet = document.createElement('input');
    mRet.type = 'checkbox';
    mRet.checked = s.retrieve_enabled;
    mRetLbl.append(mRet, document.createTextNode('Search'));

    const mDispLbl = document.createElement('label');
    mDispLbl.className = 'dict-m-toggle';
    const mDisp = document.createElement('input');
    mDisp.type = 'checkbox';
    mDisp.checked = s.display_enabled;
    mDispLbl.append(mDisp, document.createTextNode('Display'));

    const mTopLbl = document.createElement('label');
    mTopLbl.className = 'dict-m-toggle';
    const mTop = document.createElement('input');
    mTop.type = 'number';
    mTop.className = 'num-input';
    mTop.min = '1';
    mTop.placeholder = 'all';
    mTop.value = s.top_n == null ? '' : String(s.top_n);
    mTopLbl.append(document.createTextNode('Top N'), mTop);

    const saveMobileControls = async () => {
      const parsedTop = mTop.value.trim() === '' ? null : Math.max(1, parseInt(mTop.value, 10) || 1);
      try {
        renderSources(await invoke('update_source_controls', {
          id: s.id,
          retrieveEnabled: mRet.checked,
          displayEnabled: mDisp.checked,
          priority: s.priority,
          topN: parsedTop,
        }));
      } catch (e) { status.textContent = `Error: ${e}`; }
    };
    mRet.addEventListener('change', saveMobileControls);
    mDisp.addEventListener('change', saveMobileControls);
    mTop.addEventListener('change', saveMobileControls);
    ctrlRow.append(mRetLbl, mDispLbl, mTopLbl);

    const actRow = document.createElement('div');
    actRow.className = 'dict-m-actions';
    if (!s.format || s.format === 'MDX') {
      const attachBtn = document.createElement('button');
      attachBtn.type = 'button';
      attachBtn.textContent = '+ MDD / CSS';
      attachBtn.addEventListener('click', () => attachCompanions(s.id));
      actRow.append(attachBtn);
    }
    const mRm = document.createElement('button');
    mRm.type = 'button';
    mRm.className = 'btn-danger-subtle';
    mRm.textContent = 'Remove';
    mRm.addEventListener('click', async () => {
      try {
        renderSources(await invoke('remove_source', { id: s.id }));
        loadDictPacks();
      } catch (e) { status.textContent = `Error: ${e}`; }
    });
    actRow.append(mRm);

    card.append(topRow, mMeta, ctrlRow, actRow);
    sourcesMobileList.append(card);
  });
}

function buildStructuredView(s) {
  const wrap = document.createElement('div');
  wrap.className = 'structured-body';

  // Phonetics right under headword for fast scanning (no speaker button per Item #4)
  if (s.phonetics && s.phonetics.length) {
    const pRow = document.createElement('div');
    pRow.className = 'mod-phonetics';
    for (const ph of s.phonetics) {
      const chip = document.createElement('span');
      chip.className = 'phon-chip';
      if (ph.label) {
        const lbl = document.createElement('span');
        lbl.className = 'phon-label';
        lbl.textContent = ph.label;
        chip.append(lbl);
      }
      chip.append(document.createTextNode(`/${ph.ipa.replace(/^\/|\/$/g, '')}/`));
      pRow.append(chip);
    }
    wrap.append(pRow);
  }

  for (const group of (s.groups || [])) {
    const gEl = document.createElement('div');
    gEl.className = 'pos-group';

    if (group.pos) {
      const gHead = document.createElement('div');
      gHead.className = 'pos-header';
      const posBadge = document.createElement('span');
      posBadge.className = 'mod-pos';
      posBadge.textContent = group.pos;
      const cnt = document.createElement('span');
      cnt.className = 'pos-count';
      cnt.textContent = `${group.senses.length}`;
      gHead.append(posBadge, cnt);
      gEl.append(gHead);
    }

    const ol = document.createElement('ol');
    ol.className = 'sense-list';
    const initialLimit = 6;
    const extraItems = [];

    group.senses.forEach((sense, idx) => {
      const li = document.createElement('li');
      li.className = 'sense-item';
      if (idx >= initialLimit) {
        li.classList.add('hidden');
        extraItems.push(li);
      }
      const num = document.createElement('span');
      num.className = 'sense-num';
      num.textContent = `${idx + 1}.`;

      const content = document.createElement('div');
      const defWrap = document.createElement('div');
      defWrap.className = 'mod-definitions';
      if (sense.definition_en) {
        const en = document.createElement('div');
        en.className = 'sense-en';
        en.textContent = sense.definition_en;
        defWrap.append(en);
      }
      if (sense.definition_zh) {
        const zh = document.createElement('div');
        zh.className = 'sense-zh';
        zh.textContent = sense.definition_zh;
        defWrap.append(zh);
      }
      content.append(defWrap);

      if (sense.examples && sense.examples.length) {
        const ul = document.createElement('ul');
        ul.className = 'mod-examples';
        for (const ex of sense.examples) {
          const exLi = document.createElement('li');
          const exEn = document.createElement('div');
          exEn.className = 'ex-en';
          exEn.textContent = ex.en;
          exLi.append(exEn);
          if (ex.zh) {
            const exZh = document.createElement('div');
            exZh.className = 'ex-zh';
            exZh.textContent = ex.zh;
            exLi.append(exZh);
          }
          ul.append(exLi);
        }
        content.append(ul);
      }

      li.append(num, content);
      ol.append(li);
    });

    gEl.append(ol);
    if (extraItems.length > 0) {
      const more = document.createElement('button');
      more.type = 'button';
      more.className = 'expand-btn';
      more.textContent = `Show all ${group.senses.length} (+${extraItems.length})`;
      let expanded = false;
      more.addEventListener('click', () => {
        expanded = !expanded;
        extraItems.forEach((el) => el.classList.toggle('hidden', !expanded));
        more.textContent = expanded ? 'Show fewer' : `Show all ${group.senses.length} (+${extraItems.length})`;
      });
      gEl.append(more);
    }
    wrap.append(gEl);
  }

  if (s.synonyms && s.synonyms.length) {
    const syn = document.createElement('div');
    syn.className = 'meta-block mod-phrases';
    const lbl = document.createElement('span');
    lbl.className = 'meta-label';
    lbl.textContent = 'Synonyms:';
    syn.append(lbl, document.createTextNode(s.synonyms.join(' · ')));
    wrap.append(syn);
  }
  if (s.phrases && s.phrases.length) {
    const ph = document.createElement('div');
    ph.className = 'meta-block mod-phrases';
    const lbl = document.createElement('span');
    lbl.className = 'meta-label';
    lbl.textContent = 'Phrases:';
    ph.append(lbl, document.createTextNode(s.phrases.join(' · ')));
    wrap.append(ph);
  }
  if (s.etymology && s.etymology.length) {
    const et = document.createElement('div');
    et.className = 'meta-block mod-etymology';
    const lbl = document.createElement('span');
    lbl.className = 'meta-label';
    lbl.textContent = 'Etymology:';
    et.append(lbl, document.createTextNode(s.etymology.join(' · ')));
    wrap.append(et);
  }
  if (s.tags && s.tags.length) {
    const tagRow = document.createElement('div');
    tagRow.className = 'entry-tags-row';
    for (const tag of s.tags) {
      const chip = document.createElement('span');
      chip.className = 'entry-tag-chip';
      chip.textContent = tag;
      tagRow.append(chip);
    }
    wrap.append(tagRow);
  }
  return wrap;
}

let trLayout = localStorage.getItem('hy_tr_layout') || 'bilingual';

function appendClickableText(container, text) {
  const parts = String(text || '').split(/([A-Za-z\u00C0-\u024F\u0400-\u04FF][A-Za-z0-9\u00C0-\u024F\u0400-\u04FF\u0301'-]*)/g);
  for (const part of parts) {
    if (!part) continue;
    if (/^[A-Za-z\u00C0-\u024F\u0400-\u04FF][A-Za-z0-9\u00C0-\u024F\u0400-\u04FF\u0301'-]*$/.test(part)) {
      const span = document.createElement('span');
      span.setAttribute('role', 'button');
      span.tabIndex = 0;
      span.className = 'tok-word';
      span.textContent = part;
      span.addEventListener('click', () => {
        const sel = window.getSelection()?.toString().trim() || '';
        if (sel.length > 0 && sel !== part) return;
        sentenceBox.querySelectorAll('.tok-active').forEach((el) => el.classList.remove('tok-active'));
        span.classList.add('tok-active');
        showSelectionPreview(part, span.getBoundingClientRect());
      });
      container.append(span);
    } else {
      container.append(document.createTextNode(part));
    }
  }
}

function onlineTranslationControl(tr, cfg) {
  if (!tr || !cfg.online_enabled || !Array.isArray(cfg.online_profiles) || !cfg.online_profiles.length) {
    return 'none';
  }
  if (tr.network === 'online') return 'provider';
  if (tr.network === 'offline' && tr.status === 'translated') return 'try-online';
  return 'none';
}

function renderSentencePanel(analysis) {
  sentenceBox.replaceChildren();
  const tr = analysis.translation;
  const hasSegments = Boolean(tr && tr.translation && Array.isArray(tr.segments) && tr.segments.length > 0);
  const useBilingual = hasSegments && trLayout === 'bilingual';

  // Top action strip (layout switch + target language + quick online provider switcher + Copy)
  const onlineControl = onlineTranslationControl(tr, trConfig);
  if (tr) {
    const bar = document.createElement('div');
    bar.className = 'tr-top-bar';

    if (hasSegments) {
      const segToggle = document.createElement('div');
      segToggle.className = 'tr-seg-toggle';
      const mkBtn = (mode, label) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = `tr-seg-btn${trLayout === mode ? ' active' : ''}`;
        b.textContent = label;
        b.addEventListener('click', () => {
          if (trLayout === mode) return;
          trLayout = mode;
          localStorage.setItem('hy_tr_layout', trLayout);
          renderSentencePanel(analysis);
        });
        return b;
      };
      segToggle.append(mkBtn('bilingual', 'Bilingual'), mkBtn('merged', 'Merged'));
      bar.append(segToggle);
    } else {
      bar.append(document.createElement('span'));
    }

    const actions = document.createElement('div');
    actions.className = 'tr-top-actions';

    const langSel = document.createElement('select');
    langSel.className = 'tr-lang-switch';
    langSel.setAttribute('aria-label', 'Target language');
    for (const [val, label] of [
      ['auto', 'Auto'],
      ['zh', '→ 中文'],
      ['en', '→ EN'],
      ['ru', '→ RU 俄语'],
      ['de', '→ DE 德语'],
    ]) {
      const opt = document.createElement('option');
      opt.value = val;
      opt.textContent = label;
      langSel.append(opt);
    }
    langSel.value = ['auto', 'zh', 'en', 'ru', 'de'].includes(sentenceTargetLang) ? sentenceTargetLang : 'auto';
    langSel.addEventListener('change', async () => {
      sentenceTargetLang = langSel.value || 'auto';
      localStorage.setItem('hy_sentence_target_lang', sentenceTargetLang);
      const targetText = (tr?.source || activeTab().query || q.value || '').trim();
      langSel.disabled = true;
      status.textContent = 'Translating…';
      try {
        if (targetText) {
          const curPid = (tr?.provider_id && trConfig.online_profiles.some((p) => p.id === tr.provider_id))
            ? tr.provider_id
            : null;
          const updated = await invoke('analyze_sentence', {
            query: targetText,
            forceSentence: true,
            providerId: curPid,
            targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
          });
          if (updated?.is_sentence) {
            activeTab().sentence = updated;
            renderSentencePanel(updated);
          }
        }
        status.textContent = '';
      } catch (e) {
        status.textContent = `Translation switch failed: ${e}`;
        langSel.disabled = false;
      }
    });
    actions.append(langSel);

    if (onlineControl === 'try-online') {
      const tryOnline = document.createElement('button');
      tryOnline.type = 'button';
      tryOnline.className = 'btn-sm tr-try-online';
      tryOnline.textContent = 'Try online (optional)';
      tryOnline.setAttribute('aria-label', 'Try online translation with the selected online service');
      tryOnline.addEventListener('click', async () => {
        const targetText = (tr?.source || activeTab().query || q.value || '').trim();
        const providerId = trConfig.active_online_profile_id || trConfig.online_profiles[0]?.id;
        if (!targetText || !providerId) return;
        tryOnline.disabled = true;
        status.textContent = 'Translating online…';
        try {
          const updated = await invoke('analyze_sentence', {
            query: targetText,
            forceSentence: true,
            providerId,
            targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
          });
          if (updated?.is_sentence) {
            activeTab().sentence = updated;
            renderSentencePanel(updated);
          }
          status.textContent = '';
        } catch (e) {
          status.textContent = `Online translation failed: ${e}`;
          tryOnline.disabled = false;
        }
      });
      actions.append(tryOnline);
    } else if (onlineControl === 'provider') {
      const provSel = document.createElement('select');
      provSel.className = 'tr-provider-switch';
      provSel.setAttribute('aria-label', 'Online translation service');
      for (const p of trConfig.online_profiles) {
        const opt = document.createElement('option');
        opt.value = p.id;
        opt.textContent = p.name;
        provSel.append(opt);
      }
      const curPid = (tr?.provider_id && trConfig.online_profiles.some((p) => p.id === tr.provider_id))
        ? tr.provider_id
        : trConfig.active_online_profile_id;
      if (curPid) provSel.value = curPid;
      provSel.addEventListener('change', async () => {
        const nextId = provSel.value;
        const targetText = (tr?.source || activeTab().query || q.value || '').trim();
        provSel.disabled = true;
        status.textContent = 'Translating…';
        try {
          applyTrConfig(await invoke('set_active_tr_profile', { id: nextId }));
          if (targetText) {
            const updated = await invoke('analyze_sentence', {
              query: targetText,
              forceSentence: true,
              providerId: nextId,
              targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
            });
            if (updated?.is_sentence) {
              activeTab().sentence = updated;
              renderSentencePanel(updated);
            }
          }
          status.textContent = '';
        } catch (e) {
          status.textContent = `Translation switch failed: ${e}`;
          provSel.disabled = false;
        }
      });
      actions.append(provSel);
    }

    if (tr && tr.translation) {
      actions.append(createCopyIconButton('Copy translation', () => tr.translation));
    }

    bar.append(actions);
    sentenceBox.append(bar);
  }

  if (useBilingual) {
    const biList = document.createElement('div');
    biList.className = 'bi-list';
    tr.segments.forEach((seg, idx) => {
      const item = document.createElement('div');
      item.className = `bi-item${seg.line_break && idx > 0 ? ' line-start' : ''}`;
      const srcLine = document.createElement('div');
      srcLine.className = 'bi-src';
      if (seg.prefix) {
        const pre = document.createElement('span');
        pre.className = 'bi-prefix';
        pre.textContent = seg.prefix;
        srcLine.append(pre);
      }
      appendClickableText(srcLine, seg.source);
      const zhLine = document.createElement('div');
      zhLine.className = 'bi-zh';
      zhLine.textContent = seg.translation;
      item.append(srcLine, zhLine);
      biList.append(item);
    });
    sentenceBox.append(biList);
  } else {
    const tokRow = document.createElement('div');
    tokRow.className = 'sentence-tokens';
    if (tr?.source) {
      appendClickableText(tokRow, tr.source);
    } else {
      for (const tok of analysis.tokens) {
        if (tok.kind === 'separator') tokRow.append(document.createTextNode(tok.text));
        else appendClickableText(tokRow, tok.text);
      }
    }
    sentenceBox.append(tokRow);

    if (tr) {
      const trDiv = document.createElement('div');
      trDiv.className = 'sentence-tr';
      if (tr.translation) {
        const body = document.createElement('div');
        body.className = 'tr-text';
        body.textContent = tr.translation;
        trDiv.append(body);
      } else {
        const errCard = document.createElement('div');
        errCard.className = 'tr-error-card';
        const title = document.createElement('div');
        title.className = 'tr-error-title';
        if (tr.status === 'offline_unavailable') {
          title.textContent = 'Offline translation pack not installed';
        } else if (tr.status === 'not_configured') {
          title.textContent = 'Translation provider needs setup';
        } else if (tr.status === 'provider_disabled') {
          title.textContent = 'Online translation fallback is off';
        } else {
          title.textContent = 'Translation could not complete';
        }
        const msg = document.createElement('div');
        msg.className = 'tr-error-msg';
        msg.textContent = tr.message || `Translation error (${tr.status || 'unavailable'}).`;
        const errActions = document.createElement('div');
        errActions.className = 'empty-recovery-actions';
        const openTrBtn = document.createElement('button');
        openTrBtn.type = 'button';
        openTrBtn.className = 'btn-primary btn-sm';
        openTrBtn.textContent = tr.status === 'offline_unavailable' ? 'Install Offline Pack' : 'Open Translation Settings';
        openTrBtn.addEventListener('click', () => openSettings('translation'));
        const retryBtn = document.createElement('button');
        retryBtn.type = 'button';
        retryBtn.className = 'btn-sm';
        retryBtn.textContent = 'Retry';
        retryBtn.addEventListener('click', () => runSearch());
        errActions.append(openTrBtn, retryBtn);
        errCard.append(title, msg, errActions);
        trDiv.append(errCard);
      }
      sentenceBox.append(trDiv);
    }
  }

  sentenceBox.classList.remove('hidden');
  syncHomeGuide();
}

function renderSearchHits(query, res) {
  results.replaceChildren();
  const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : '';
  const errs = res.source_errors.length ? ` · ${res.source_errors.join('; ')}` : '';
  status.textContent = res.hits.length === 0
    ? (res.source_errors.length ? res.source_errors.join('; ') : '')
    : `${res.hits.length} ${res.hits.length === 1 ? 'entry' : 'entries'}${hidden}${errs}`;

  if (res.hits.length === 0 && !activeTab().sentence) {
    const card = document.createElement('div');
    card.className = 'empty-recovery-card';
    const title = document.createElement('div');
    title.className = 'empty-recovery-title';
    title.textContent = `No entry for “${query}”`;
    const actions = document.createElement('div');
    actions.className = 'empty-recovery-actions';

    const trBtn = document.createElement('button');
    trBtn.type = 'button';
    trBtn.className = 'btn-primary btn-sm';
    trBtn.textContent = 'Translate';
    trBtn.addEventListener('click', () => {
      queryMode.value = 'sentence';
      runSearch();
    });
    const dictBtn = document.createElement('button');
    dictBtn.type = 'button';
    dictBtn.className = loadedSourcesCount === 0 ? 'btn-primary btn-sm' : 'btn-sm';
    dictBtn.textContent = 'Open Dictionaries';
    dictBtn.addEventListener('click', () => {
      openSettings('dictionaries');
      setTimeout(() => document.getElementById('packs-list')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 120);
    });
    if (loadedSourcesCount === 0) actions.append(dictBtn, trBtn);
    else actions.append(trBtn, dictBtn);
    card.append(title, actions);
    results.append(card);
    syncHomeGuide();
    return;
  }

  res.hits.forEach((hit, hitIdx) => {
    const box = document.createElement('section');
    const startsCollapsed = hitIdx > 0;
    box.className = `hit${startsCollapsed ? ' collapsed' : ''}`;

    const head = document.createElement('div');
    head.className = 'hit-head';
    const headLeft = document.createElement('div');
    headLeft.className = 'hit-head-left';
    const chev = document.createElement('span');
    chev.className = 'hit-chev';
    chev.textContent = '▸';
    const h = document.createElement('h2');
    h.textContent = hit.headword;
    headLeft.append(chev, h);

    const headRight = document.createElement('div');
    headRight.className = 'hit-head-right';
    const inlineSrc = document.createElement('span');
    inlineSrc.className = 'hit-source-inline';
    inlineSrc.textContent = hit.source_name;
    const hitCopyBtn = createCopyIconButton(`Copy ${hit.headword}`, () => {
      const firstSense = hit.structured?.groups?.[0]?.senses?.[0];
      if (firstSense) {
        const parts = [hit.headword, firstSense.definition_en, firstSense.definition_zh].filter(Boolean);
        return parts.join('\n');
      }
      return hit.headword;
    });
    headRight.append(inlineSrc, hitCopyBtn);
    head.append(headLeft, headRight);

    const hasStructured = hit.structured.status === 'structured';
    const mode = defaultView === 'raw'
      ? 'raw'
      : defaultView === 'rendered'
        ? 'rendered'
        : (hasStructured ? 'structured' : 'rendered');

    const bodyWrap = document.createElement('div');
    bodyWrap.className = `hit-body${startsCollapsed ? ' hidden' : ''}`;

    let frameRef = null;
    if (mode === 'structured' && hasStructured) {
      bodyWrap.append(buildStructuredView(hit.structured));
    } else if (mode === 'raw') {
      const pre = document.createElement('pre');
      pre.textContent = hit.raw;
      bodyWrap.append(pre);
    } else {
      const frame = document.createElement('iframe');
      frameRef = frame;
      frame.className = 'entry-frame';
      frame.sandbox = 'allow-same-origin';
      frame.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:8px;font-family:-apple-system,"Segoe UI","PingFang SC","Microsoft YaHei UI","Noto Sans CJK SC",system-ui,sans-serif;font-size:${fontScalePct}%;line-height:1.5;color:#111;background:#fff;}img{max-width:100%;height:auto;}</style></head><body>${hit.rendered_html}</body></html>`;
      frame.addEventListener('load', () => {
        try {
          const doc = frame.contentDocument;
          if (!doc) return;
          const resize = () => {
            frame.style.height = `${Math.max(90, doc.documentElement.scrollHeight + 16)}px`;
          };
          resize();
          setTimeout(resize, 150);
          doc.addEventListener('click', (ev) => {
            const a = ev.target.closest('a');
            if (!a) return;
            ev.preventDefault();
            if (a.dataset.entryLink) openInNewTab(a.dataset.entryLink);
            else if (a.dataset.externalLink) status.textContent = `Blocked: ${a.dataset.externalLink}`;
          });
        } catch (_) {}
      });
      bodyWrap.append(frame);
    }

    const foot = document.createElement('div');
    foot.className = 'hit-foot';
    const srcSpan = document.createElement('span');
    srcSpan.textContent = hit.source_name;
    foot.append(srcSpan);

    const metaPills = [];
    if (hit.match_kind === 'inflection') metaPills.push(`Inflection → ${hit.matched_via}`);
    else if (hit.match_kind === 'phrase_fallback') metaPills.push(`Phrase → ${hit.matched_via}`);
    if (hit.redirect === 'followed') metaPills.push(`From ${hit.redirected_from}`);
    else if (hit.redirect !== 'none') metaPills.push(`Redirect: ${hit.redirect}`);
    if (!hasStructured && defaultView === 'structured') metaPills.push('Raw fallback');
    if (metaPills.length > 0) {
      const metaWrap = document.createElement('span');
      metaWrap.className = 'hit-foot-meta';
      for (const txt of metaPills) {
        const pill = document.createElement('span');
        pill.className = 'hit-meta-pill';
        pill.textContent = txt;
        metaWrap.append(pill);
      }
      foot.append(metaWrap);
    }
    bodyWrap.append(foot);

    head.addEventListener('click', () => {
      const collapsed = box.classList.toggle('collapsed');
      bodyWrap.classList.toggle('hidden', collapsed);
      if (!collapsed && frameRef && frameRef.contentDocument) {
        frameRef.style.height = `${Math.max(90, frameRef.contentDocument.documentElement.scrollHeight + 16)}px`;
      }
    });

    box.append(head, bodyWrap);
    results.append(box);
  });
  applyModuleVisibility();
  syncHomeGuide();
}

async function runLookup(query, keepSentence = false, autoTranslateFallback = false) {
  const id = ++latest;
  const t = activeTab();
  t.lookupQuery = query;
  if (!keepSentence) {
    t.query = query;
    t.title = query.slice(0, 22);
    renderTabs();
  }
  resetAiResult();
  aiBar.classList.remove('hidden');
  status.textContent = 'Searching…';
  try {
    const res = await invoke('search', { query });
    if (id !== latest) return;
    t.searchRes = res;
    renderSearchHits(query, res);

    // Multi-word Auto query without an exact/inflection dictionary headword:
    // show whole-phrase translation at the top AND keep phrase-fallback dict hits below.
    const hasDirectHit = res.hits.some((h) => h.match_kind === 'exact' || h.match_kind === 'inflection');
    const isMultiWord = query.trim().split(/\s+/).length >= 2;
    if (autoTranslateFallback && isMultiWord && !hasDirectHit) {
      const phraseAnalysis = await invoke('analyze_sentence', {
        query,
        forceSentence: true,
        targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
      });
      if (id !== latest) return;
      if (phraseAnalysis.is_sentence) {
        t.sentence = phraseAnalysis;
        renderSentencePanel(phraseAnalysis);
        if (res.hits.length === 0 && res.source_errors.length === 0) {
          results.replaceChildren();
          status.textContent = '';
        }
      }
    }
  } catch (e) {
    if (id !== latest) return;
    results.replaceChildren();
    status.textContent = `Error: ${e}`;
  }
}

async function runSearch() {
  window.__hyPhotoDoc?.showDictionary?.();
  window.__hyVoice?.hideWorkspace?.();
  if (debounceTimer) { clearTimeout(debounceTimer); debounceTimer = null; }
  hidePopover();
  autoGrowInput();
  const query = q.value.trim();
  syncMobileEmptyGuide();
  if (!query) { clearResults(''); return; }
  syncHomeGuide();
  const mode = queryMode.value;
  const t = activeTab();
  t.query = query;
  t.mode = mode;
  t.title = query.slice(0, 22);
  renderTabs();
  invoke('record_history', { query, mode }).then((h) => {
    historyState = h;
    if (!historyPopover.classList.contains('hidden')) renderHistory();
  }).catch(() => {});

  if (mode === 'word') {
    t.sentence = null;
    sentenceBox.replaceChildren();
    sentenceBox.classList.add('hidden');
    runLookup(query, false, false);
    return;
  }
  const id = ++latest;
  status.textContent = 'Analyzing…';
  try {
    const forceSentence = mode === 'sentence' ? true : null;
    const analysis = await invoke('analyze_sentence', {
      query,
      forceSentence,
      targetLang: sentenceTargetLang === 'auto' ? null : sentenceTargetLang,
    });
    if (id !== latest) return;
    if (analysis.is_sentence) {
      t.sentence = analysis;
      t.lookupQuery = query;
      t.searchRes = null;
      renderSentencePanel(analysis);
      results.replaceChildren();
      resetAiResult();
      aiBar.classList.remove('hidden');
      status.textContent = '';
      return;
    }
  } catch (e) {
    if (id !== latest) return;
    status.textContent = `Error: ${e}`;
  }
  t.sentence = null;
  sentenceBox.replaceChildren();
  sentenceBox.classList.add('hidden');
  runLookup(query, false, mode === 'auto');
}

let isComposing = false;
let histCursor = -1;
let histDraft = '';

function resetHistoryCursor() {
  histCursor = -1;
  histDraft = '';
}

q.addEventListener('compositionstart', () => {
  isComposing = true;
  if (debounceTimer) { clearTimeout(debounceTimer); debounceTimer = null; }
});
q.addEventListener('compositionend', () => {
  isComposing = false;
  resetHistoryCursor();
  autoGrowInput();
  syncMobileEmptyGuide();
  if (debounceTimer) clearTimeout(debounceTimer);
  const val = q.value.trim();
  if (!val) { clearResults(''); return; }
  debounceTimer = setTimeout(() => { runSearch(); }, 700);
});
q.addEventListener('input', () => {
  autoGrowInput();
  syncMobileEmptyGuide();
  if (isComposing) return;
  resetHistoryCursor();
  if (debounceTimer) clearTimeout(debounceTimer);
  const val = q.value.trim();
  if (!val) { clearResults(''); return; }
  debounceTimer = setTimeout(() => { runSearch(); }, 700);
});
q.addEventListener('keydown', (ev) => {
  if (ev.isComposing || isComposing || ev.keyCode === 229) return;
  const noMod = !ev.shiftKey && !ev.metaKey && !ev.ctrlKey && !ev.altKey;
  if (ev.key === 'ArrowUp' && noMod) {
    const items = historyState.items || [];
    const onFirstLine = !q.value.slice(0, q.selectionStart).includes('\n');
    if (items.length > 0 && onFirstLine) {
      ev.preventDefault();
      if (histCursor === -1) {
        histDraft = q.value;
        histCursor = (items[0].query === q.value.trim() && items.length > 1) ? 1 : 0;
      } else if (histCursor < items.length - 1) {
        histCursor += 1;
      }
      q.value = items[histCursor].query;
      autoGrowInput();
      q.setSelectionRange(q.value.length, q.value.length);
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => { runSearch(); }, 700);
      return;
    }
  } else if (ev.key === 'ArrowDown' && noMod && histCursor >= 0) {
    const items = historyState.items || [];
    const onLastLine = !q.value.slice(q.selectionEnd).includes('\n');
    if (onLastLine) {
      ev.preventDefault();
      histCursor -= 1;
      q.value = histCursor === -1 ? histDraft : (items[histCursor]?.query || '');
      autoGrowInput();
      q.setSelectionRange(q.value.length, q.value.length);
      if (debounceTimer) clearTimeout(debounceTimer);
      if (q.value.trim()) debounceTimer = setTimeout(() => { runSearch(); }, 700);
      return;
    }
  }
  if (ev.key === 'Enter' && !ev.shiftKey) {
    ev.preventDefault();
    resetHistoryCursor();
    runSearch();
  } else if (ev.key === 'Escape') {
    resetHistoryCursor();
    q.value = '';
    autoGrowInput();
    clearResults('');
  }
});
document.getElementById('go').addEventListener('click', () => { resetHistoryCursor(); runSearch(); });
document.getElementById('clear').addEventListener('click', () => {
  resetHistoryCursor();
  q.value = ''; autoGrowInput(); clearResults(''); renderTabs();
  q.focus();
});

const dictionaryImportButton = document.getElementById('import');
const dictionaryImportCancel = document.getElementById('import-cancel');

function renderDictionaryImportJob() {
  const job = installJob('dictionary-import');
  dictionaryImportButton.classList.toggle('hidden', Boolean(job));
  dictionaryImportCancel?.classList.toggle('hidden', !job);
  if (dictionaryImportCancel) {
    dictionaryImportCancel.disabled = job?.state === 'cancelling';
    dictionaryImportCancel.textContent = job?.state === 'cancelling' ? 'Cancelling…' : 'Cancel';
  }
  if (job) status.textContent = job.state === 'queued'
    ? `Dictionary import queued #${job.position}.`
    : job.state === 'cancelling' ? 'Cancelling dictionary import…' : 'Importing dictionary…';
}

dictionaryImportButton.addEventListener('click', async () => {
  try {
    let command;
    let args;
    if (platformInfo.is_mobile) {
      const picked = await window.__TAURI__.dialog.open({ multiple: true });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      if (!paths.length) return;
      command = 'import_dictionary_files';
      args = { paths };
    } else {
      const path = await window.__TAURI__.dialog.open({
        multiple: false,
        filters: [
          { name: 'All Supported Dictionaries', extensions: ['mdx', 'ifo', 'dsl', 'dz', 'csv', 'tsv', 'json', 'gz'] },
          { name: 'MDict (.mdx)', extensions: ['mdx'] },
          { name: 'StarDict (.ifo)', extensions: ['ifo'] },
          { name: 'ABBYY Lingvo DSL (.dsl, .dsl.dz, .dsl.gz)', extensions: ['dsl', 'dz', 'gz'] },
          { name: 'Glossary (.csv, .tsv, .json)', extensions: ['csv', 'tsv', 'json'] },
          { name: 'HyDict Pack (.hydict.*.gz)', extensions: ['gz'] },
        ],
      });
      if (!path) return;
      command = 'import_dictionary';
      args = { path };
    }
    queueInstall({
      key: 'dictionary-import',
      onChange: renderDictionaryImportJob,
      run: () => invoke(command, args),
      cancel: () => invoke('cancel_dictionary_import'),
      onFinish(error, sources) {
        if (error) status.textContent = String(error).toLowerCase().includes('cancelled')
          ? 'Dictionary import cancelled.' : `Import failed: ${error}`;
        else {
          renderSources(sources);
          status.textContent = 'Imported ✓';
        }
      },
    });
  } catch (e) { status.textContent = `Import failed: ${e}`; }
});
dictionaryImportCancel?.addEventListener('click', () => {
  cancelInstall('dictionary-import').catch((e) => { status.textContent = `Cancel failed: ${e}`; });
});

// Open Dictionary Pack Center (OD-03)
// One queue covers both downloadable dictionaries and translation models. A queued
// item can be removed immediately; the active item asks Rust to stop its download.
const installQueue = [];
let activeInstall = null;

function installJob(key) {
  return activeInstall?.key === key ? activeInstall : installQueue.find((job) => job.key === key);
}

function refreshInstallQueue() {
  installQueue.forEach((job, index) => {
    job.position = index + 1;
    job.onChange?.();
  });
  activeInstall?.onChange?.();
  renderDictPacks();
  if (typeof offlineModelStatus !== 'undefined' && offlineModelStatus) renderOfflineModelStatus(offlineModelStatus);
  if (typeof renderOfflineImportJob === 'function' && typeof offlinePkgImport !== 'undefined') renderOfflineImportJob();
  if (typeof renderDictionaryImportJob === 'function') renderDictionaryImportJob();
}

function runNextInstall() {
  if (activeInstall || !installQueue.length) return;
  activeInstall = installQueue.shift();
  activeInstall.state = 'running';
  refreshInstallQueue();
  const job = activeInstall;
  let operation;
  try { operation = job.run(); } catch (error) { operation = Promise.reject(error); }
  Promise.resolve(operation).then(
    (result) => job.onFinish?.(null, result),
    (error) => job.onFinish?.(error),
  ).finally(() => {
    if (activeInstall === job) activeInstall = null;
    job.state = 'finished';
    refreshInstallQueue();
    runNextInstall();
    job.resolve?.();
  });
}

function queueInstall(job) {
  const existing = installJob(job.key);
  if (existing) return existing.promise;
  job.promise = new Promise((resolve) => { job.resolve = resolve; });
  job.state = 'queued';
  installQueue.push(job);
  refreshInstallQueue();
  runNextInstall();
  return job.promise;
}

async function cancelInstall(key) {
  const job = installJob(key);
  if (!job || job.state === 'cancelling') return;
  if (job.state === 'queued') {
    installQueue.splice(installQueue.indexOf(job), 1);
    job.state = 'finished';
    job.onFinish?.(new Error('Cancelled'));
    refreshInstallQueue();
    job.resolve?.();
    return;
  }
  job.state = 'cancelling';
  refreshInstallQueue();
  try {
    const accepted = await job.cancel();
    if (accepted === false && activeInstall === job) throw new Error('Install is still starting; try Cancel again.');
  } catch (error) {
    job.state = 'running';
    refreshInstallQueue();
    throw error;
  }
}

let dictPacks = [];
let activePackDomain = 'All';
const packProgressMap = new Map();
const packBusySet = new Set();
const packCancellingSet = new Set();
const packErrorMap = new Map();

function formatPackSize(bytes) {
  if (!bytes || bytes <= 0) return '—';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function renderDictPacks(list) {
  if (Array.isArray(list)) dictPacks = list;
  if (!packsListEl || !packsDomainFiltersEl) return;

  const domains = ['All'];
  for (const p of dictPacks) {
    if (p.domain && !domains.includes(p.domain)) domains.push(p.domain);
  }
  if (!domains.includes(activePackDomain)) activePackDomain = 'All';

  packsDomainFiltersEl.replaceChildren();
  for (const dom of domains) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'pack-filter-chip' + (dom === activePackDomain ? ' active' : '');
    btn.setAttribute('role', 'tab');
    btn.setAttribute('aria-selected', dom === activePackDomain ? 'true' : 'false');
    btn.textContent = dom;
    btn.addEventListener('click', () => {
      activePackDomain = dom;
      renderDictPacks();
    });
    packsDomainFiltersEl.append(btn);
  }

  packsListEl.replaceChildren();
  const visible = activePackDomain === 'All'
    ? dictPacks
    : dictPacks.filter((p) => p.domain === activePackDomain);

  if (visible.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'settings-hint';
    empty.style.padding = '10px 2px';
    empty.textContent = 'No open dictionary packs in this category.';
    packsListEl.append(empty);
    return;
  }

  for (const p of visible) {
    const card = document.createElement('div');
    card.className = 'pack-card';

    const head = document.createElement('div');
    head.className = 'pack-card-head';

    const info = document.createElement('div');
    info.className = 'pack-card-info';
    const titleRow = document.createElement('div');
    titleRow.className = 'pack-card-title-row';
    const title = document.createElement('span');
    title.className = 'pack-card-title';
    title.textContent = p.name;
    if (p.attribution_url) title.title = p.attribution_url;
    titleRow.append(title);

    const badges = document.createElement('div');
    badges.className = 'pack-badges';
    const domBadge = document.createElement('span');
    domBadge.className = 'pack-badge pack-badge-domain';
    domBadge.textContent = p.domain;
    const licBadge = document.createElement('span');
    licBadge.className = 'pack-badge pack-badge-license';
    licBadge.textContent = p.license;
    const sizeBadge = document.createElement('span');
    sizeBadge.className = 'pack-badge';
    sizeBadge.textContent = `${p.entry_count.toLocaleString()} entries · ${formatPackSize(p.size_bytes)}`;
    badges.append(domBadge, licBadge, sizeBadge);

    info.append(titleRow, badges);

    const actions = document.createElement('div');
    actions.className = 'pack-card-actions';
    const job = installJob(`dict:${p.id}`);
    const isBusy = packBusySet.has(p.id) || Boolean(job);

    if (p.installed) {
      const instPill = document.createElement('span');
      instPill.className = 'status-pill ok';
      instPill.textContent = 'Installed';
      const unBtn = document.createElement('button');
      unBtn.type = 'button';
      unBtn.className = 'btn-sm';
      unBtn.textContent = isBusy ? 'Removing…' : 'Uninstall';
      unBtn.disabled = isBusy;
      unBtn.addEventListener('click', async () => {
        packErrorMap.delete(p.id);
        packBusySet.add(p.id);
        renderDictPacks();
        try {
          const res = await invoke('uninstall_dict_pack', { packId: p.id });
          renderSources(res.sources);
          renderDictPacks(res.packs);
          if (packsStatusHint) packsStatusHint.textContent = `Uninstalled ${p.name}.`;
        } catch (e) {
          const errMsg = `Uninstall failed: ${e}`;
          packErrorMap.set(p.id, errMsg);
          if (packsStatusHint) packsStatusHint.textContent = errMsg;
        } finally {
          packBusySet.delete(p.id);
          renderDictPacks();
        }
      });
      actions.append(instPill, unBtn);
    } else if (job) {
      const isCancelling = job.state === 'cancelling';
      const cancelBtn = document.createElement('button');
      cancelBtn.type = 'button';
      cancelBtn.className = 'btn-sm pack-cancel-btn';
      cancelBtn.textContent = isCancelling ? 'Cancelling…' : 'Cancel';
      cancelBtn.disabled = isCancelling;
      cancelBtn.addEventListener('click', async () => {
        packCancellingSet.add(p.id);
        const cur = packProgressMap.get(p.id) || { phase: 'downloading', percent: 0 };
        packProgressMap.set(p.id, { ...cur, message: job.state === 'queued' ? 'Removing from queue…' : 'Cancelling…' });
        renderDictPacks();
        try {
          await cancelInstall(`dict:${p.id}`);
        } catch (e) {
          if (packsStatusHint) packsStatusHint.textContent = `Cancel failed: ${e}`;
        }
      });
      actions.append(cancelBtn);
    } else {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn-primary btn-sm';
      if (!p.installable) {
        btn.textContent = 'Coming Soon';
        btn.disabled = true;
        btn.title = 'Not yet published in the remote release manifest. Click Refresh Catalog to check for updates.';
      } else {
        btn.textContent = p.bundled_available ? 'Install' : 'Download & Install';
        btn.addEventListener('click', () => {
          packBusySet.add(p.id);
          packCancellingSet.delete(p.id);
          packProgressMap.set(p.id, { phase: 'queued', percent: 0, message: 'Queued…' });
          return queueInstall({
            key: `dict:${p.id}`,
            onChange() {
              if (this.state === 'queued') packProgressMap.set(p.id, { phase: 'queued', percent: 0, message: `Queued #${this.position}` });
              else if (this.state === 'running' && packProgressMap.get(p.id)?.phase === 'queued') packProgressMap.set(p.id, { phase: 'starting', percent: 0, message: 'Starting…' });
            },
            run: () => invoke('install_dict_pack', { packId: p.id }),
            cancel: () => invoke('cancel_dict_pack_install', { packId: p.id }),
            onFinish(error, res) {
              packProgressMap.delete(p.id);
              packBusySet.delete(p.id);
              packCancellingSet.delete(p.id);
              if (error) {
                const msg = String(error || '');
                packErrorMap.set(p.id, msg);
                renderDictPacks();
                if (packsStatusHint) packsStatusHint.textContent = msg.toLowerCase().includes('cancelled') ? `Cancelled ${p.name}.` : `Install failed: ${msg}`;
              } else {
                packErrorMap.delete(p.id);
                renderSources(res.sources);
                renderDictPacks(res.packs);
                if (packsStatusHint) packsStatusHint.textContent = `Installed ${p.name} ✓`;
              }
            },
          });
        });
      }
      actions.append(btn);
    }

    head.append(info, actions);
    card.append(head);

    const prog = packProgressMap.get(p.id);
    if (prog && job) {
      const pWrap = document.createElement('div');
      pWrap.className = 'pack-progress-wrap';
      const pBar = document.createElement('div');
      pBar.className = 'pack-progress-bar';
      const pFill = document.createElement('div');
      pFill.className = 'pack-progress-fill';
      pFill.style.width = `${Math.max(4, Math.min(100, prog.percent ?? 15))}%`;
      pBar.append(pFill);
      const pTxt = document.createElement('div');
      pTxt.className = 'settings-hint';
      pTxt.textContent = prog.message || 'Working…';
      pWrap.append(pBar, pTxt);
      card.append(pWrap);
    }

    const packErr = !isBusy ? packErrorMap.get(p.id) : null;
    if (packErr) {
      const errEl = document.createElement('div');
      errEl.className = 'pack-card-error';
      errEl.textContent = packErr;
      card.append(errEl);
    }

    packsListEl.append(card);
  }
}

async function loadDictPacks() {
  try {
    renderDictPacks(await invoke('list_dict_packs'));
  } catch (e) {
    if (packsStatusHint) packsStatusHint.textContent = `Could not load open dictionary catalog: ${e}`;
  }
}

if (packsRefreshBtn) {
  packsRefreshBtn.addEventListener('click', async () => {
    packsRefreshBtn.disabled = true;
    packsRefreshBtn.textContent = 'Refreshing…';
    packErrorMap.clear();
    try {
      const updated = await invoke('refresh_dict_packs_manifest');
      renderDictPacks(updated);
      if (packsStatusHint) packsStatusHint.textContent = 'Open dictionary catalog refreshed ✓';
    } catch (e) {
      if (packsStatusHint) packsStatusHint.textContent = `Using bundled catalog (refresh unavailable: ${e})`;
    } finally {
      packsRefreshBtn.disabled = false;
      packsRefreshBtn.textContent = 'Refresh Catalog';
    }
  });
}

if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('dict-pack-progress', (ev) => {
    const p = ev?.payload;
    if (!p || !p.pack_id) return;
    if (p.phase === 'done' || p.phase === 'cancelled') {
      packProgressMap.delete(p.pack_id);
    } else if (packCancellingSet.has(p.pack_id)) {
      packProgressMap.set(p.pack_id, { ...p, message: 'Cancelling…' });
    } else {
      packProgressMap.set(p.pack_id, p);
    }
    renderDictPacks();
  }).catch(() => {});
}

document.querySelectorAll('#modules-bar input[type="checkbox"]').forEach((cb) => {
  cb.addEventListener('change', async () => {
    modules[cb.dataset.mod] = cb.checked;
    applyModuleVisibility();
    try { await invoke('set_module_visibility', { modules }); } catch (_) {}
  });
});

// Multi-provider Online Translation Manager (mirrors AI Providers card pattern)
const TR_PRESETS = {
  mymemory: { name: 'MyMemory (Free)', kind: 'mymemory', endpoint: '', folder_id: '' },
  'google-free': { name: 'Google Translate (Free)', kind: 'google-free', endpoint: '', folder_id: '' },
  yandex: { name: 'Yandex Cloud Translate', kind: 'yandex', endpoint: '', folder_id: '' },
  deepl: { name: 'DeepL API', kind: 'deepl', endpoint: '', folder_id: '' },
  'ai-profile': { name: 'AI Profile (Reuse)', kind: 'ai-profile', endpoint: '', folder_id: '' },
  custom: { name: 'Custom HTTP', kind: 'custom', endpoint: '', folder_id: '' },
};

const TR_KIND_LABELS = {
  mymemory: 'MyMemory',
  'google-free': 'Google Free',
  yandex: 'Yandex Cloud',
  deepl: 'DeepL',
  'ai-profile': 'AI Profile',
  custom: 'Custom HTTP',
};

function syncActiveTrDropdown() {
  if (!trActiveSelect) return;
  trActiveSelect.replaceChildren();
  for (const p of (trConfig.online_profiles || [])) {
    const opt = document.createElement('option');
    opt.value = p.id;
    opt.textContent = p.name;
    trActiveSelect.append(opt);
  }
  if (trConfig.active_online_profile_id) {
    trActiveSelect.value = trConfig.active_online_profile_id;
  }
}

function trProfileBadgeInfo(p) {
  if (p.kind === 'deepl' || p.kind === 'yandex') {
    return p.has_api_key ? { text: 'Ready', tone: 'ok' } : { text: 'Needs key', tone: 'warn' };
  }
  if (p.kind === 'ai-profile') {
    if (!p.ai_profile_id) return { text: 'AI Active', tone: 'neutral' };
    const hit = (aiConfig.profiles || []).find((a) => a.id === p.ai_profile_id);
    return hit ? { text: hit.has_api_key ? 'Ready' : 'Needs key', tone: hit.has_api_key ? 'ok' : 'warn' } : { text: 'AI', tone: 'neutral' };
  }
  if (p.kind === 'custom') {
    return p.endpoint ? { text: 'Ready', tone: 'ok' } : { text: 'Needs URL', tone: 'warn' };
  }
  return { text: 'Ready', tone: 'ok' };
}

function applyTrConfig(cfg, expandAndFocusId = null) {
  if (!cfg) return;
  trConfig = cfg;
  if (platformInfo.supports_argos_local && cfg.offline_engine) {
    const hasOpt = Array.from(trOfflineEngine.options).some((o) => o.value === cfg.offline_engine);
    if (hasOpt) trOfflineEngine.value = cfg.offline_engine;
  }
  trOfflineEndpoint.value = cfg.offline_endpoint || '';
  trOfflineModel.value = cfg.offline_model || '';
  if (trModelMirror) trModelMirror.value = cfg.model_mirror_url || '';
  if (trDefaultTarget) trDefaultTarget.value = cfg.default_target_lang || 'auto';
  if (trForeignTarget) trForeignTarget.value = cfg.foreign_target_lang || 'en';
  trOnline.checked = Boolean(cfg.online_enabled);
  if (trAdvancedOfflineEl && ((cfg.offline_engine && cfg.offline_engine !== 'argos-local') || (cfg.model_mirror_url || '').trim())) {
    trAdvancedOfflineEl.open = true;
  }
  syncTrRows();
  syncActiveTrDropdown();
  renderTrProfileCards(expandAndFocusId);
  renderHomeReadiness();
  window.__hyPhotoDoc?.onTranslationSettingsChanged?.();
}

function renderTrProfileCards(expandAndFocusId = null) {
  if (!trProfilesList) return;
  syncActiveTrDropdown();
  trProfilesList.replaceChildren();
  if (expandAndFocusId) expandedTrIds.add(expandAndFocusId);

  const list = trConfig.online_profiles || [];
  const moveTrProfile = async (fromIdx, delta) => {
    const toIdx = fromIdx + delta;
    if (toIdx < 0 || toIdx >= list.length) return;
    const ids = list.map((item) => item.id);
    const [moved] = ids.splice(fromIdx, 1);
    ids.splice(toIdx, 0, moved);
    try {
      applyTrConfig(await invoke('reorder_tr_profiles', { ids }));
    } catch (e) { status.textContent = `Reorder error: ${e}`; }
  };

  list.forEach((p, idx) => {
    const isExpanded = expandedTrIds.has(p.id);
    const isActive = p.id === trConfig.active_online_profile_id;
    const card = document.createElement('div');
    card.className = `ai-card${isExpanded ? '' : ' collapsed'}${isActive ? ' tr-card-active' : ''}`;
    card.dataset.pid = p.id;
    card.dataset.dragId = p.id;

    const summary = document.createElement('div');
    summary.className = 'ai-card-summary';
    const grip = document.createElement('span');
    grip.className = 'drag-handle';
    grip.textContent = '⋮⋮';
    const chev = document.createElement('span');
    chev.className = 'ai-chev';
    chev.textContent = '▸';
    const titleEl = document.createElement('span');
    titleEl.className = 'ai-summary-title';
    titleEl.textContent = p.name;
    const pill = document.createElement('span');
    const applyTrBadge = (profileObj) => {
      const info = trProfileBadgeInfo(profileObj);
      pill.className = `ai-summary-model status-pill ${info.tone}`;
      pill.textContent = info.text;
    };
    applyTrBadge(p);

    const activeSlot = document.createElement(isActive ? 'span' : 'button');
    if (isActive) {
      activeSlot.className = 'tr-active-pill';
      activeSlot.textContent = 'Active ✓';
    } else {
      activeSlot.type = 'button';
      activeSlot.className = 'btn-sm';
      activeSlot.textContent = 'Use';
      activeSlot.addEventListener('click', async (ev) => {
        ev.stopPropagation();
        try {
          applyTrConfig(await invoke('set_active_tr_profile', { id: p.id }));
        } catch (e) { trMsg.textContent = String(e); }
      });
    }

    const reorderBtns = document.createElement('span');
    reorderBtns.className = 'card-reorder-btns';
    const upBtn = document.createElement('button');
    upBtn.type = 'button';
    upBtn.className = 'btn-sm';
    upBtn.textContent = '↑';
    upBtn.ariaLabel = 'Move provider up';
    upBtn.disabled = idx === 0;
    upBtn.addEventListener('click', (ev) => { ev.stopPropagation(); moveTrProfile(idx, -1); });
    const downBtn = document.createElement('button');
    downBtn.type = 'button';
    downBtn.className = 'btn-sm';
    downBtn.textContent = '↓';
    downBtn.ariaLabel = 'Move provider down';
    downBtn.disabled = idx === list.length - 1;
    downBtn.addEventListener('click', (ev) => { ev.stopPropagation(); moveTrProfile(idx, 1); });
    reorderBtns.append(upBtn, downBtn);

    const delBtn = document.createElement('button');
    delBtn.type = 'button';
    delBtn.className = 'btn-sm btn-danger-subtle';
    delBtn.textContent = 'Delete';
    delBtn.disabled = list.length <= 1;
    delBtn.addEventListener('click', async (ev) => {
      ev.stopPropagation();
      try {
        expandedTrIds.delete(p.id);
        applyTrConfig(await invoke('delete_tr_profile', { id: p.id }));
      } catch (e) { trMsg.textContent = String(e); }
    });
    summary.append(grip, chev, titleEl, pill, activeSlot, reorderBtns, delBtn);

    const toggleExpand = () => {
      const nowCollapsed = card.classList.toggle('collapsed');
      if (nowCollapsed) expandedTrIds.delete(p.id);
      else expandedTrIds.add(p.id);
    };
    summary.addEventListener('click', (ev) => {
      if (!platformInfo.is_mobile) return;
      if (ev.target.closest('button, select, input')) return;
      toggleExpand();
    });
    attachSmoothListDrag(trProfilesList, card, summary, '.ai-card', {
      onClick: toggleExpand,
      onCommit: async (ids) => {
        try {
          applyTrConfig(await invoke('reorder_tr_profiles', { ids }));
        } catch (e) { status.textContent = `Reorder error: ${e}`; }
      },
    });

    const body = document.createElement('div');
    body.className = 'ai-card-body';

    const makeField = (labelText, ...ctrls) => {
      const row = document.createElement('div');
      row.className = 'ai-field';
      const lbl = document.createElement('div');
      lbl.className = 'ai-field-label';
      lbl.textContent = labelText;
      const ctrl = document.createElement('div');
      ctrl.className = 'ai-field-ctrl';
      ctrl.append(...ctrls);
      row.append(lbl, ctrl);
      return row;
    };

    const nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.value = p.name;
    nameIn.placeholder = 'Provider Name';
    nameIn.addEventListener('input', () => { titleEl.textContent = nameIn.value.trim() || p.id; });
    const fName = makeField('Name', nameIn);

    const kindSel = document.createElement('select');
    for (const [k, label] of [
      ['mymemory', 'MyMemory (Free)'],
      ['google-free', 'Google Translate (Free · Unofficial)'],
      ['yandex', 'Yandex Cloud Translate (RU-friendly)'],
      ['deepl', 'DeepL API (Free / Pro)'],
      ['ai-profile', 'AI Profile (Reuse)'],
      ['custom', 'Custom HTTP'],
    ]) {
      const opt = document.createElement('option');
      opt.value = k;
      opt.textContent = label;
      kindSel.append(opt);
    }
    kindSel.value = p.kind || 'mymemory';
    const fKind = makeField('Type', kindSel);

    const epIn = document.createElement('input');
    epIn.type = 'url';
    epIn.value = p.endpoint || '';
    epIn.placeholder = 'https://example.com/translate';
    const fEp = makeField('Endpoint', epIn);

    const folderIn = document.createElement('input');
    folderIn.type = 'text';
    folderIn.value = p.folder_id || '';
    folderIn.placeholder = 'Optional Yandex Cloud Folder ID';
    const fFolder = makeField('Folder ID', folderIn);

    const aiSel = document.createElement('select');
    const autoOpt = document.createElement('option');
    autoOpt.value = '';
    autoOpt.textContent = 'Use active AI profile';
    aiSel.append(autoOpt);
    for (const ap of (aiConfig.profiles || [])) {
      const opt = document.createElement('option');
      opt.value = ap.id;
      opt.textContent = ap.model ? `${ap.name} · ${ap.model}` : ap.name;
      aiSel.append(opt);
    }
    aiSel.value = p.ai_profile_id || '';
    const fAi = makeField('AI Profile', aiSel);

    const keyIn = document.createElement('input');
    keyIn.type = 'password';
    keyIn.autocomplete = 'off';
    const updateKeyPlaceholder = (hasKey, kind) => {
      if (hasKey) keyIn.placeholder = 'Key saved ✓ (enter new to replace)';
      else if (kind === 'deepl') keyIn.placeholder = 'Enter DeepL key (:fx auto-detects Free)';
      else if (kind === 'yandex') keyIn.placeholder = 'Enter Yandex Cloud API Key (or IAM t1. token)';
      else keyIn.placeholder = 'Optional API key';
    };
    updateKeyPlaceholder(p.has_api_key, kindSel.value);
    const keySave = document.createElement('button');
    keySave.type = 'button';
    keySave.textContent = 'Save Key';
    const keyClear = document.createElement('button');
    keyClear.type = 'button';
    keyClear.textContent = 'Clear';
    const fKey = makeField('API Key', keyIn, keySave, keyClear);

    const keyHint = document.createElement('div');
    keyHint.className = 'settings-hint';

    const syncCardFields = () => {
      const k = kindSel.value;
      fEp.classList.toggle('hidden', k !== 'custom' && k !== 'yandex');
      epIn.placeholder = k === 'yandex'
        ? 'Optional proxy URL (default: translate.api.cloud.yandex.net)'
        : 'https://example.com/translate';
      fFolder.classList.toggle('hidden', k !== 'yandex');
      fAi.classList.toggle('hidden', k !== 'ai-profile');
      const needsKey = k === 'deepl' || k === 'yandex' || k === 'custom';
      fKey.classList.toggle('hidden', !needsKey);
      if (k === 'deepl') {
        keyHint.textContent = `Stored in ${platformInfo.secret_storage || 'OS credential storage'}; DeepL auto-detects Free (:fx) vs Pro.`;
        keyHint.classList.remove('hidden');
      } else if (k === 'yandex') {
        keyHint.textContent = `Stored in ${platformInfo.secret_storage || 'OS credential storage'}; works natively inside Russia without VPN.`;
        keyHint.classList.remove('hidden');
      } else {
        keyHint.classList.add('hidden');
      }
      updateKeyPlaceholder(p.has_api_key, k);
    };
    kindSel.addEventListener('change', syncCardFields);
    syncCardFields();

    const footRow = document.createElement('div');
    footRow.className = 'ai-card-foot';
    const msg = document.createElement('span');
    msg.className = 'settings-hint';
    const saveBtn = document.createElement('button');
    saveBtn.type = 'button';
    saveBtn.className = 'btn-primary';
    saveBtn.textContent = 'Save';
    footRow.append(msg, saveBtn);

    const persistTrProfile = async () => {
      const updated = {
        id: p.id,
        name: nameIn.value.trim() || p.id,
        kind: kindSel.value,
        endpoint: epIn.value.trim(),
        ai_profile_id: aiSel.value || '',
        folder_id: folderIn.value.trim(),
      };
      const next = await invoke('save_tr_profile', { profile: updated });
      trConfig = next;
      titleEl.textContent = updated.name;
      const savedView = (next.online_profiles || []).find((x) => x.id === p.id);
      if (savedView) {
        p.has_api_key = savedView.has_api_key;
        applyTrBadge(savedView);
      }
      syncActiveTrDropdown();
      window.__hyPhotoDoc?.onTranslationSettingsChanged?.();
      return next;
    };

    keySave.addEventListener('click', async () => {
      const k = keyIn.value.trim();
      if (!k) { msg.textContent = 'Enter a key first.'; return; }
      try {
        const next = await invoke('save_tr_profile_key', { profileId: p.id, apiKey: k });
        trConfig = next;
        p.has_api_key = true;
        keyIn.value = '';
        updateKeyPlaceholder(true, kindSel.value);
        applyTrBadge({ ...p, kind: kindSel.value, has_api_key: true });
        msg.textContent = `Key saved in ${platformInfo.secret_storage} ✓`;
        window.__hyPhotoDoc?.onTranslationSettingsChanged?.();
      } catch (e) { msg.textContent = String(e); }
    });

    keyClear.addEventListener('click', async () => {
      try {
        const next = await invoke('clear_tr_profile_key', { profileId: p.id });
        trConfig = next;
        p.has_api_key = false;
        keyIn.value = '';
        updateKeyPlaceholder(false, kindSel.value);
        applyTrBadge({ ...p, kind: kindSel.value, has_api_key: false });
        msg.textContent = 'Key cleared.';
        window.__hyPhotoDoc?.onTranslationSettingsChanged?.();
      } catch (e) { msg.textContent = String(e); }
    });

    saveBtn.addEventListener('click', async () => {
      try {
        await persistTrProfile();
        msg.textContent = 'Saved ✓';
        setTimeout(() => { msg.textContent = ''; }, 1600);
      } catch (e) { msg.textContent = String(e); }
    });

    body.append(fName, fKind, fEp, fFolder, fAi, fKey, keyHint, footRow);
    card.append(summary, body);
    trProfilesList.append(card);
    if (expandAndFocusId === p.id) {
      card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
      if (!platformInfo.is_mobile) nameIn.focus();
    }
  });
}

async function saveGeneralTranslationSettings(msgEl) {
  try {
    const saved = await invoke('set_translation_settings', {
      settings: {
        offline_engine: platformInfo.supports_argos_local ? trOfflineEngine.value : 'none',
        offline_endpoint: trOfflineEndpoint.value.trim(),
        offline_model: trOfflineModel.value.trim(),
        model_mirror_url: trModelMirror ? trModelMirror.value.trim() : '',
        default_target_lang: trDefaultTarget?.value || 'auto',
        foreign_target_lang: trForeignTarget?.value || 'en',
        online_enabled: trOnline.checked,
        active_online_profile_id: trConfig.active_online_profile_id || '',
        online_profiles: [],
      },
    });
    applyTrConfig(saved);
    if (msgEl) {
      msgEl.textContent = 'Saved ✓';
      setTimeout(() => {
        if (msgEl === trMsg) msgEl.textContent = 'Used only for online fallback or when you choose Try online.';
        else if (msgEl === trLangMsg) msgEl.textContent = 'Used when input is Chinese and Target is Auto (switch to RU for ZH ↔ RU mode).';
        else msgEl.textContent = '';
      }, 1500);
    }
  } catch (e) {
    if (msgEl) msgEl.textContent = `Error: ${e}`;
  }
}

document.getElementById('tr-offline-save').addEventListener('click', () => saveGeneralTranslationSettings(trOfflineMsg));
trDefaultTarget?.addEventListener('change', () => saveGeneralTranslationSettings(trLangMsg));
trForeignTarget?.addEventListener('change', () => saveGeneralTranslationSettings(trLangMsg));
trOnline.addEventListener('change', () => {
  syncTrRows();
  saveGeneralTranslationSettings(trMsg);
});
trActiveSelect.addEventListener('change', async () => {
  try {
    applyTrConfig(await invoke('set_active_tr_profile', { id: trActiveSelect.value }));
    trMsg.textContent = 'Active provider updated ✓';
    setTimeout(() => { trMsg.textContent = 'Used only for online fallback or when you choose Try online.'; }, 1500);
  } catch (e) { trMsg.textContent = `Error: ${e}`; }
});

document.getElementById('tr-add-profile').addEventListener('click', async () => {
  const presetKey = trPresetSelect.value;
  const preset = TR_PRESETS[presetKey] || TR_PRESETS.mymemory;
  const id = `${presetKey}_${Date.now()}`;
  const count = (trConfig.online_profiles || []).filter((p) => p.kind === preset.kind).length;
  const newProfile = {
    id,
    name: count > 0 ? `${preset.name} #${count + 1}` : preset.name,
    kind: preset.kind,
    endpoint: preset.endpoint,
    ai_profile_id: '',
    folder_id: preset.folder_id || '',
  };
  try {
    applyTrConfig(await invoke('save_tr_profile', { profile: newProfile }), id);
  } catch (e) { trMsg.textContent = `Add failed: ${e}`; }
});

// Clean Card-Based AI Profiles Editor (Items #12, #13, #14)
const PRESETS = {
  gemini: { name: 'Gemini (Google AI)', base_url: 'https://generativelanguage.googleapis.com/v1beta/openai' },
  zhipu_cn: { name: 'Zhipu AI (智谱 国内)', base_url: 'https://open.bigmodel.cn/api/paas/v4' },
  zhipu: { name: 'Zhipu AI (智谱 国际)', base_url: 'https://api.z.ai/api/paas/v4' },
  openrouter: { name: 'OpenRouter', base_url: 'https://openrouter.ai/api/v1' },
  openai: { name: 'OpenAI', base_url: 'https://api.openai.com/v1' },
  deepseek: { name: 'DeepSeek', base_url: 'https://api.deepseek.com/v1' },
  antigravity: { name: 'Antigravity', base_url: 'http://127.0.0.1:8045/v1' },
  ollama: { name: 'Ollama', base_url: 'http://127.0.0.1:11434/v1' },
  custom: { name: 'Custom', base_url: 'https://api.openai.com/v1' },
};

function syncActiveProfileDropdown() {
  aiActiveSelect.replaceChildren();
  for (const p of aiConfig.profiles) {
    const label = p.model ? `${p.name} · ${p.model}` : p.name;
    const opt = document.createElement('option');
    opt.value = p.id;
    opt.textContent = label;
    aiActiveSelect.append(opt);
  }
  aiActiveSelect.value = aiConfig.active_profile_id;
  window.__hyPhotoDoc?.syncAiProfiles?.(aiConfig);
}

function renderAiProfileCards(expandAndFocusId = null) {
  syncActiveProfileDropdown();
  if (trConfig.online_profiles?.length) renderTrProfileCards();
  aiProfilesList.replaceChildren();
  if (expandAndFocusId) expandedAiIds.add(expandAndFocusId);

  const moveAiProfile = async (fromIdx, delta) => {
    const toIdx = fromIdx + delta;
    if (toIdx < 0 || toIdx >= aiConfig.profiles.length) return;
    const ids = aiConfig.profiles.map((item) => item.id);
    const [moved] = ids.splice(fromIdx, 1);
    ids.splice(toIdx, 0, moved);
    try {
      aiConfig = await invoke('reorder_ai_profiles', { ids });
      renderAiProfileCards();
    } catch (e) { status.textContent = `Reorder error: ${e}`; }
  };

  aiConfig.profiles.forEach((p, idx) => {
    const isExpanded = expandedAiIds.has(p.id);
    const isActive = p.id === aiConfig.active_profile_id;
    const isLocalUrl = (u) => /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|0\.0\.0\.0|192\.168\.|10\.)/i.test((u || '').trim());
    const card = document.createElement('div');
    card.className = `ai-card${isExpanded ? '' : ' collapsed'}${isActive ? ' tr-card-active' : ''}`;
    card.dataset.pid = p.id;
    card.dataset.dragId = p.id;

    // Collapsed/Expanded Summary Header (draggable on desktop + ↑/↓ on mobile + click to toggle)
    const summary = document.createElement('div');
    summary.className = 'ai-card-summary';
    const grip = document.createElement('span');
    grip.className = 'drag-handle';
    grip.textContent = '⋮⋮';
    const chev = document.createElement('span');
    chev.className = 'ai-chev';
    chev.textContent = '▸';
    const titleEl = document.createElement('span');
    titleEl.className = 'ai-summary-title';
    titleEl.textContent = p.name;

    const badgesWrap = document.createElement('span');
    badgesWrap.className = 'ai-summary-badges';
    const keyPill = document.createElement('span');
    const syncKeyPill = (hasKey, baseUrl) => {
      if (hasKey || isLocalUrl(baseUrl)) setStatusPill(keyPill, 'Ready', 'ok');
      else setStatusPill(keyPill, 'Needs key', 'warn');
    };
    syncKeyPill(p.has_api_key, p.base_url);
    const modelPill = document.createElement('span');
    modelPill.className = 'ai-summary-model';
    modelPill.textContent = p.model || 'No model';
    badgesWrap.append(keyPill, modelPill);

    const activeSlot = document.createElement(isActive ? 'span' : 'button');
    if (isActive) {
      activeSlot.className = 'tr-active-pill';
      activeSlot.textContent = 'Active ✓';
    } else {
      activeSlot.type = 'button';
      activeSlot.className = 'btn-sm ai-use-btn';
      activeSlot.textContent = 'Use';
      activeSlot.addEventListener('click', async (ev) => {
        ev.stopPropagation();
        try {
          aiConfig = await invoke('set_active_ai_profile', { id: p.id });
          renderAiProfileCards();
        } catch (e) { status.textContent = String(e); }
      });
    }

    const reorderBtns = document.createElement('span');
    reorderBtns.className = 'card-reorder-btns';
    const upBtn = document.createElement('button');
    upBtn.type = 'button';
    upBtn.className = 'btn-sm';
    upBtn.textContent = '↑';
    upBtn.ariaLabel = 'Move AI provider up';
    upBtn.disabled = idx === 0;
    upBtn.addEventListener('click', (ev) => { ev.stopPropagation(); moveAiProfile(idx, -1); });
    const downBtn = document.createElement('button');
    downBtn.type = 'button';
    downBtn.className = 'btn-sm';
    downBtn.textContent = '↓';
    downBtn.ariaLabel = 'Move AI provider down';
    downBtn.disabled = idx === aiConfig.profiles.length - 1;
    downBtn.addEventListener('click', (ev) => { ev.stopPropagation(); moveAiProfile(idx, 1); });
    reorderBtns.append(upBtn, downBtn);
    const delBtn = document.createElement('button');
    delBtn.type = 'button';
    delBtn.className = 'btn-sm ai-del-btn btn-danger-subtle';
    delBtn.textContent = 'Delete';
    delBtn.addEventListener('click', async (ev) => {
      ev.stopPropagation();
      try {
        expandedAiIds.delete(p.id);
        aiConfig = await invoke('delete_ai_profile', { id: p.id });
        renderAiProfileCards();
      } catch (e) { msg.textContent = String(e); }
    });
    summary.append(grip, chev, titleEl, badgesWrap, activeSlot, reorderBtns, delBtn);

    const toggleExpand = () => {
      const nowCollapsed = card.classList.toggle('collapsed');
      if (nowCollapsed) expandedAiIds.delete(p.id);
      else expandedAiIds.add(p.id);
    };
    summary.addEventListener('click', (ev) => {
      if (!platformInfo.is_mobile) return;
      if (ev.target.closest('button, select, input')) return;
      toggleExpand();
    });
    attachSmoothListDrag(aiProfilesList, card, summary, '.ai-card', {
      onClick: toggleExpand,
      onCommit: async (ids) => {
        try {
          aiConfig = await invoke('reorder_ai_profiles', { ids });
          syncActiveProfileDropdown();
        } catch (e) { status.textContent = `Reorder error: ${e}`; }
      },
    });

    const body = document.createElement('div');
    body.className = 'ai-card-body';

    const makeField = (labelText, ...ctrls) => {
      const row = document.createElement('div');
      row.className = 'ai-field';
      const lbl = document.createElement('div');
      lbl.className = 'ai-field-label';
      lbl.textContent = labelText;
      const ctrl = document.createElement('div');
      ctrl.className = 'ai-field-ctrl';
      ctrl.append(...ctrls);
      row.append(lbl, ctrl);
      return row;
    };

    const nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.value = p.name;
    nameIn.placeholder = 'Provider Name';
    nameIn.addEventListener('input', () => { titleEl.textContent = nameIn.value.trim() || p.id; });
    const fName = makeField('Name', nameIn);

    const urlIn = document.createElement('input');
    urlIn.type = 'url';
    urlIn.value = p.base_url;
    urlIn.placeholder = 'https://api.openai.com/v1';
    const fUrl = makeField('Base URL', urlIn);

    const keyIn = document.createElement('input');
    keyIn.type = 'password';
    keyIn.autocomplete = 'off';
    keyIn.placeholder = p.has_api_key
      ? 'Key saved ✓ (enter new to replace)'
      : (isLocalUrl(p.base_url) ? 'Optional for local endpoint' : 'Enter API key');
    const keySave = document.createElement('button');
    keySave.type = 'button';
    keySave.textContent = 'Save Key';
    const keyClear = document.createElement('button');
    keyClear.type = 'button';
    keyClear.textContent = 'Clear';
    const fKey = makeField('API Key', keyIn, keySave, keyClear);

    const fetchBtn = document.createElement('button');
    fetchBtn.type = 'button';
    fetchBtn.textContent = 'Fetch';
    const modelSel = document.createElement('select');
    const initOpt = document.createElement('option');
    initOpt.value = p.model || '';
    initOpt.textContent = p.model || 'Select model…';
    modelSel.append(initOpt);
    const modelIn = document.createElement('input');
    modelIn.type = 'text';
    modelIn.value = p.model || '';
    modelIn.placeholder = 'Model ID';
    modelIn.addEventListener('input', () => { modelPill.textContent = modelIn.value.trim() || 'No model'; });
    const fModel = makeField('Model', fetchBtn, modelSel, modelIn);

    const footRow = document.createElement('div');
    footRow.className = 'ai-card-foot';
    const msg = document.createElement('span');
    msg.className = 'settings-hint';
    const saveBtn = document.createElement('button');
    saveBtn.type = 'button';
    saveBtn.className = 'btn-primary';
    saveBtn.textContent = 'Save';
    footRow.append(msg, saveBtn);

    const persistProfile = async () => {
      const updated = {
        id: p.id,
        name: nameIn.value.trim() || p.id,
        base_url: urlIn.value.trim(),
        model: modelIn.value.trim(),
        timeout_seconds: 60,
        max_tokens: 4096,
      };
      aiConfig = await invoke('save_ai_profile', { profile: updated });
      titleEl.textContent = updated.name;
      modelPill.textContent = updated.model || 'No model';
      syncActiveProfileDropdown();
      return updated;
    };

    keySave.addEventListener('click', async () => {
      if (!keyIn.value.trim()) {
        if (isLocalUrl(urlIn.value)) {
          try {
            aiConfig = await invoke('clear_ai_profile_key', { profileId: p.id });
            msg.textContent = 'Local endpoint — no API key required.';
          } catch (_) {}
          return;
        }
        msg.textContent = 'Enter a key first.';
        return;
      }
      try {
        aiConfig = await invoke('save_ai_profile_key', { profileId: p.id, apiKey: keyIn.value.trim() });
        p.has_api_key = true;
        keyIn.value = '';
        keyIn.placeholder = 'Key saved ✓ (enter new to replace)';
        syncKeyPill(true, urlIn.value);
        msg.textContent = 'Key saved.';
        syncActiveProfileDropdown();
      } catch (e) { msg.textContent = String(e); }
    });

    keyClear.addEventListener('click', async () => {
      try {
        aiConfig = await invoke('clear_ai_profile_key', { profileId: p.id });
        const cleared = aiConfig.profiles.find((item) => item.id === p.id);
        if (cleared?.has_api_key) throw new Error('Keychain still reports a saved key.');
        p.has_api_key = false;
        keyIn.value = '';
        keyIn.placeholder = isLocalUrl(urlIn.value) ? 'Optional for local endpoint' : 'Enter API key';
        syncKeyPill(false, urlIn.value);
        msg.textContent = 'Key cleared from secure storage.';
        syncActiveProfileDropdown();
        window.__hyPhotoDoc?.syncAiProfiles?.(aiConfig);
      } catch (e) { msg.textContent = String(e); }
    });

    fetchBtn.addEventListener('click', async () => {
      msg.textContent = 'Fetching…';
      try {
        await persistProfile();
        const models = await invoke('fetch_ai_models', { profileId: p.id });
        modelSel.replaceChildren();
        for (const m of models) {
          const o = document.createElement('option');
          o.value = m;
          o.textContent = m;
          modelSel.append(o);
        }
        if (modelIn.value && models.includes(modelIn.value)) modelSel.value = modelIn.value;
        else if (models.length) {
          modelSel.value = models[0];
          modelIn.value = models[0];
          modelPill.textContent = models[0];
        }
        msg.textContent = `Loaded ${models.length} models.`;
      } catch (e) { msg.textContent = String(e); }
    });

    modelSel.addEventListener('change', () => {
      if (modelSel.value) {
        modelIn.value = modelSel.value;
        modelPill.textContent = modelSel.value;
      }
    });

    saveBtn.addEventListener('click', async () => {
      try {
        await persistProfile();
        msg.textContent = 'Saved ✓';
      } catch (e) { msg.textContent = String(e); }
    });

    body.append(fName, fUrl, fKey, fModel, footRow);
    card.append(summary, body);
    aiProfilesList.append(card);
    if (expandAndFocusId === p.id) {
      card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
      if (!platformInfo.is_mobile) nameIn.focus();
    }
  });
}

document.getElementById('ai-add-profile').addEventListener('click', async () => {
  const presetKey = aiPresetSelect.value;
  const preset = PRESETS[presetKey] || PRESETS.custom;
  const id = `${presetKey}_${Date.now()}`;
  const profile = {
    id,
    name: preset.name,
    base_url: preset.base_url,
    model: '',
    timeout_seconds: 60,
    max_tokens: 4096,
  };
  try {
    aiConfig = await invoke('save_ai_profile', { profile });
    renderAiProfileCards(id);
  } catch (e) { status.textContent = `Error: ${e}`; }
});

aiActiveSelect.addEventListener('change', async () => {
  try {
    aiConfig = await invoke('set_active_ai_profile', { id: aiActiveSelect.value });
    renderAiProfileCards();
  } catch (_) {}
});

// Listen for real-time AI SSE stream chunks (per-tab background safe)
if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('ai-stream-chunk', ({ payload }) => {
    if (!payload?.stream_id || !payload?.delta) return;
    const t = tabs.find((x) => x.ai && x.ai.streamId === payload.stream_id && x.ai.state === 'loading');
    if (!t) return;
    t.ai.streamText = (t.ai.streamText || '') + payload.delta;
    if (t.id === activeTabId) {
      let live = aiResult.querySelector('.ai-stream-live');
      if (!live) {
        aiResult.replaceChildren();
        aiResult.classList.remove('hidden');
        live = document.createElement('div');
        live.className = 'ai-stream-live';
        aiResult.append(live);
      }
      live.textContent = t.ai.streamText;
    }
  });
}

aiRunBtn.addEventListener('click', async () => {
  const t = activeTab();
  const target = t.lookupQuery || q.value.trim();
  if (!target) return;
  const tasks = Array.from(document.querySelectorAll('#ai-tasks input:checked')).map((c) => c.value);
  if (tasks.length === 0) { status.textContent = 'Select at least one AI task.'; return; }

  if (!t.ai) t.ai = { state: 'idle', reqId: 0, streamId: '', streamText: '', res: null, error: null };
  const reqId = ++t.ai.reqId;
  const streamId = `tab_${t.id}_${reqId}_${Date.now()}`;
  t.ai.state = 'loading';
  t.ai.streamId = streamId;
  t.ai.streamText = '';
  t.ai.res = null;
  t.ai.error = null;
  if (t.id === activeTabId) renderTabAiState(t);
  renderTabs();

  try {
    const ctx = t.sentence && t.query && t.query !== target ? t.query : null;
    const res = await invoke('run_ai_supplement', {
      tasks,
      query: target,
      context: ctx,
      profileId: aiActiveSelect.value || null,
      streamId,
    });
    if (reqId !== t.ai.reqId) return;
    t.ai.state = 'done';
    t.ai.res = res;
  } catch (e) {
    if (reqId !== t.ai.reqId) return;
    t.ai.state = 'error';
    t.ai.error = String(e);
  } finally {
    if (reqId === t.ai.reqId) {
      if (t.id === activeTabId) renderTabAiState(t);
      renderTabs();
    }
  }
});

// Offline Translation Model Manager (Settings -> Translation)
const offlinePkgRow = document.getElementById('offline-pkg-row');
const offlinePkgPill = document.getElementById('offline-pkg-pill');
const offlinePkgDetail = document.getElementById('offline-pkg-detail');
const offlinePkgProgressWrap = document.getElementById('offline-pkg-progress-wrap');
const offlinePkgProgressBar = document.getElementById('offline-pkg-progress-bar');
const offlinePkgInstall = document.getElementById('offline-pkg-install');
const offlinePkgCancel = document.getElementById('offline-pkg-cancel');
const offlinePkgRemove = document.getElementById('offline-pkg-remove');
const offlineRuPkgRow = document.getElementById('offline-ru-pkg-row');
const offlineRuPkgPill = document.getElementById('offline-ru-pkg-pill');
const offlineRuPkgDetail = document.getElementById('offline-ru-pkg-detail');
const offlineRuPkgProgressWrap = document.getElementById('offline-ru-pkg-progress-wrap');
const offlineRuPkgProgressBar = document.getElementById('offline-ru-pkg-progress-bar');
const offlineRuPkgInstall = document.getElementById('offline-ru-pkg-install');
const offlineRuPkgCancel = document.getElementById('offline-ru-pkg-cancel');
const offlineRuPkgRemove = document.getElementById('offline-ru-pkg-remove');
const offlineDePkgRow = document.getElementById('offline-de-pkg-row');
const offlineDePkgPill = document.getElementById('offline-de-pkg-pill');
const offlineDePkgDetail = document.getElementById('offline-de-pkg-detail');
const offlineDePkgProgressWrap = document.getElementById('offline-de-pkg-progress-wrap');
const offlineDePkgProgressBar = document.getElementById('offline-de-pkg-progress-bar');
const offlineDePkgInstall = document.getElementById('offline-de-pkg-install');
const offlineDePkgCancel = document.getElementById('offline-de-pkg-cancel');
const offlineDePkgRemove = document.getElementById('offline-de-pkg-remove');
const offlinePkgImport = document.getElementById('offline-pkg-import');
const offlinePkgImportCancel = document.getElementById('offline-pkg-import-cancel');
const offlinePkgImportMsg = document.getElementById('offline-pkg-import-msg');
let offlineInstallTarget = 'en-zh';
let offlineModelStatus = null;
const offlineModelProgress = new Map();
const offlineModelErrors = new Map();

function setOfflineProgressUi(pack, percent, stage) {
  const wrap = pack === 'ru'
    ? offlineRuPkgProgressWrap
    : (pack === 'de' ? offlineDePkgProgressWrap : offlinePkgProgressWrap);
  const bar = pack === 'ru'
    ? offlineRuPkgProgressBar
    : (pack === 'de' ? offlineDePkgProgressBar : offlinePkgProgressBar);
  const pill = pack === 'ru'
    ? offlineRuPkgPill
    : (pack === 'de' ? offlineDePkgPill : offlinePkgPill);
  if (!wrap || !bar) return;
  if (stage === 'idle') {
    wrap.classList.add('hidden');
    bar.classList.remove('indeterminate');
    bar.style.width = '0%';
    wrap.setAttribute('aria-valuenow', '0');
    return;
  }
  wrap.classList.remove('hidden');
  if (typeof percent === 'number' && Number.isFinite(percent)) {
    const pct = Math.max(0, Math.min(100, Math.round(percent)));
    bar.classList.remove('indeterminate');
    bar.style.width = `${pct}%`;
    wrap.setAttribute('aria-valuenow', String(pct));
    if (pill) {
      if (stage === 'verifying') setStatusPill(pill, `Verifying ${pct}%`, 'warn');
      else if (stage === 'downloading') setStatusPill(pill, `Downloading ${pct}%`, 'warn');
      else if (stage === 'done') setStatusPill(pill, 'Ready offline', 'ok');
      else setStatusPill(pill, `Installing ${pct}%`, 'warn');
    }
  } else {
    bar.classList.add('indeterminate');
    if (pill) setStatusPill(pill, stage === 'verifying' ? 'Verifying…' : 'Installing…', 'warn');
  }
}

function renderOfflineModelStatus(st) {
  if (!st) return;
  setOfflineProgressUi('en-zh', null, 'idle');
  setOfflineProgressUi('ru', null, 'idle');
  setOfflineProgressUi('de', null, 'idle');
  offlineModelStatus = st;
  if (st.state === 'installed_appdata' || st.state === 'installed_dev') {
    setStatusPill(offlinePkgPill, 'Ready', 'ok');
    offlinePkgDetail.textContent = '';
    offlinePkgInstall.classList.toggle('hidden', st.state === 'installed_appdata');
    offlinePkgInstall.textContent = 'Install';
    offlinePkgRemove.classList.toggle('hidden', st.state !== 'installed_appdata');
  } else if (st.state === 'installed_partial') {
    setStatusPill(offlinePkgPill, 'Incomplete', 'warn');
    offlinePkgDetail.textContent = st.detail || 'Partial installation';
    offlinePkgInstall.textContent = 'Complete';
    offlinePkgInstall.classList.remove('hidden');
    offlinePkgRemove.classList.remove('hidden');
  } else if (st.state === 'unsupported_mobile') {
    setStatusPill(offlinePkgPill, 'Unavailable', 'err');
    offlinePkgDetail.textContent = st.detail || '';
    offlinePkgInstall.classList.add('hidden');
    offlinePkgRemove.classList.add('hidden');
  } else {
    setStatusPill(offlinePkgPill, 'Not installed', 'neutral');
    offlinePkgDetail.textContent = '';
    offlinePkgInstall.textContent = 'Install';
    offlinePkgInstall.classList.remove('hidden');
    offlinePkgRemove.classList.add('hidden');
  }

  if (offlineRuPkgRow && offlineRuPkgPill && offlineRuPkgDetail && offlineRuPkgInstall && offlineRuPkgRemove) {
    if (st.ru_state === 'installed') {
      setStatusPill(offlineRuPkgPill, 'Ready', 'ok');
      offlineRuPkgDetail.textContent = '';
      offlineRuPkgInstall.classList.add('hidden');
      offlineRuPkgRemove.classList.remove('hidden');
    } else if (st.ru_state === 'partial') {
      setStatusPill(offlineRuPkgPill, 'Incomplete', 'warn');
      offlineRuPkgDetail.textContent = st.ru_detail || 'Partial installation';
      offlineRuPkgInstall.textContent = 'Complete';
      offlineRuPkgInstall.classList.remove('hidden');
      offlineRuPkgRemove.classList.remove('hidden');
    } else if (st.ru_state === 'unsupported_mobile') {
      setStatusPill(offlineRuPkgPill, 'Unavailable', 'err');
      offlineRuPkgDetail.textContent = st.ru_detail || '';
      offlineRuPkgInstall.classList.add('hidden');
      offlineRuPkgRemove.classList.add('hidden');
    } else {
      setStatusPill(offlineRuPkgPill, 'Not installed', 'neutral');
      offlineRuPkgDetail.textContent = '';
      offlineRuPkgInstall.textContent = 'Install';
      offlineRuPkgInstall.classList.remove('hidden');
      offlineRuPkgRemove.classList.add('hidden');
    }
  }

  if (offlineDePkgRow && offlineDePkgPill && offlineDePkgDetail && offlineDePkgInstall && offlineDePkgRemove) {
    if (st.de_state === 'installed') {
      setStatusPill(offlineDePkgPill, 'Ready', 'ok');
      offlineDePkgDetail.textContent = '';
      offlineDePkgInstall.classList.add('hidden');
      offlineDePkgRemove.classList.remove('hidden');
    } else if (st.de_state === 'partial') {
      setStatusPill(offlineDePkgPill, 'Incomplete', 'warn');
      offlineDePkgDetail.textContent = st.de_detail || 'Partial installation';
      offlineDePkgInstall.textContent = 'Complete';
      offlineDePkgInstall.classList.remove('hidden');
      offlineDePkgRemove.classList.remove('hidden');
    } else if (st.de_state === 'unsupported_mobile') {
      setStatusPill(offlineDePkgPill, 'Unavailable', 'err');
      offlineDePkgDetail.textContent = st.de_detail || '';
      offlineDePkgInstall.classList.add('hidden');
      offlineDePkgRemove.classList.add('hidden');
    } else {
      setStatusPill(offlineDePkgPill, 'Not installed', 'neutral');
      offlineDePkgDetail.textContent = '';
      offlineDePkgInstall.textContent = 'Install';
      offlineDePkgInstall.classList.remove('hidden');
      offlineDePkgRemove.classList.add('hidden');
    }
  }
  renderOfflineInstallJobs();
  renderHomeReadiness();
  window.__hyVoice?.refreshStatus?.();
}

function renderOfflineInstallJobs() {
  for (const [pack, pill, detail, install, cancel, remove] of [
    ['en-zh', offlinePkgPill, offlinePkgDetail, offlinePkgInstall, offlinePkgCancel, offlinePkgRemove],
    ['ru', offlineRuPkgPill, offlineRuPkgDetail, offlineRuPkgInstall, offlineRuPkgCancel, offlineRuPkgRemove],
    ['de', offlineDePkgPill, offlineDePkgDetail, offlineDePkgInstall, offlineDePkgCancel, offlineDePkgRemove],
  ]) {
    if (!pill || !detail || !install || !cancel || !remove) continue;
    const job = installJob(`model:${pack}`);
    cancel.classList.toggle('hidden', !job);
    cancel.disabled = job?.state === 'cancelling';
    cancel.textContent = job?.state === 'cancelling' ? 'Cancelling…' : 'Cancel';
    if (job) {
      install.classList.add('hidden');
      remove.classList.add('hidden');
      if (job.state === 'queued') {
        setStatusPill(pill, `Queued #${job.position}`, 'warn');
        detail.textContent = 'Waiting for earlier installs…';
        setOfflineProgressUi(pack, null, 'idle');
      } else if (job.state === 'cancelling') {
        setStatusPill(pill, 'Cancelling…', 'warn');
        detail.textContent = 'Stopping download and cleaning up…';
      } else {
        const progress = offlineModelProgress.get(pack);
        if (progress) {
          detail.textContent = progress.message;
          setOfflineProgressUi(pack, progress.percent, progress.stage);
        } else {
          setStatusPill(pill, 'Downloading…', 'warn');
          detail.textContent = 'Preparing offline model package…';
          setOfflineProgressUi(pack, null, 'runtime');
        }
      }
    } else {
      setOfflineProgressUi(pack, null, 'idle');
      const error = offlineModelErrors.get(pack);
      if (error) {
        const wasCancelled = error.toLowerCase().includes('cancelled');
        setStatusPill(pill, wasCancelled ? 'Cancelled' : 'Failed', wasCancelled ? 'neutral' : 'err');
        detail.textContent = error;
      }
    }
  }
}

if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('offline-model-progress', ({ payload }) => {
    if (!payload) return;
    let pack = activeInstall?.key?.startsWith('model:') ? activeInstall.key.slice(6) : offlineInstallTarget;
    let message = '';
    let percent = null;
    let stage = 'runtime';
    if (typeof payload === 'string') {
      message = payload;
    } else if (typeof payload === 'object') {
      if (payload.pack === 'ru' || payload.pack === 'de' || payload.pack === 'en-zh') pack = payload.pack;
      message = String(payload.message || '');
      if (typeof payload.percent === 'number') percent = payload.percent;
      if (payload.stage) stage = String(payload.stage);
    }
    if (!message) return;
    offlineModelProgress.set(pack, { message, percent, stage });
    renderOfflineInstallJobs();
  });
  window.__TAURI__.event.listen('bridge-open-query', ({ payload }) => {
    const query = String(payload || '').trim();
    if (query) openInNewTab(query);
  });
}

// Browser Extension Loopback Bridge (Settings -> Browser Extension)
const bridgeStatusPill = document.getElementById('bridge-status-pill');
const bridgeUrlHint = document.getElementById('bridge-url-hint');
const bridgeEnabled = document.getElementById('bridge-enabled');
const bridgePort = document.getElementById('bridge-port');
const bridgeSave = document.getElementById('bridge-save');
const bridgeTokenInput = document.getElementById('bridge-token');
const bridgeTokenReveal = document.getElementById('bridge-token-reveal');
const bridgeTokenCopy = document.getElementById('bridge-token-copy');
const bridgeTokenRegen = document.getElementById('bridge-token-regen');
const bridgeMsg = document.getElementById('bridge-msg');
let currentBridgeToken = '';

function renderBridgeStatus(st) {
  if (!st) return;
  bridgeEnabled.checked = Boolean(st.enabled);
  if (st.port) bridgePort.value = String(st.port);
  currentBridgeToken = st.token || '';
  bridgeTokenInput.value = currentBridgeToken;
  if (st.running) {
    setStatusPill(bridgeStatusPill, 'Ready', 'ok');
    bridgeUrlHint.textContent = st.bind_url || '';
  } else if (st.error) {
    setStatusPill(bridgeStatusPill, 'Error', 'err');
    bridgeUrlHint.textContent = st.error;
  } else {
    setStatusPill(bridgeStatusPill, 'Stopped', 'neutral');
    bridgeUrlHint.textContent = '';
  }
}

async function saveBridgeConfig() {
  const port = Math.min(65535, Math.max(1024, parseInt(bridgePort.value, 10) || 18423));
  bridgePort.value = String(port);
  try {
    const st = await invoke('set_bridge_settings', { enabled: bridgeEnabled.checked, port });
    renderBridgeStatus(st);
    bridgeMsg.textContent = st.error ? `Error: ${st.error}` : 'Saved ✓';
    if (!st.error) setTimeout(() => { bridgeMsg.textContent = ''; }, 1800);
  } catch (e) {
    bridgeMsg.textContent = `Error: ${e}`;
  }
}

bridgeEnabled.addEventListener('change', saveBridgeConfig);
bridgeSave.addEventListener('click', saveBridgeConfig);
bridgeTokenReveal.addEventListener('click', () => {
  const showing = bridgeTokenInput.type === 'text';
  bridgeTokenInput.type = showing ? 'password' : 'text';
  bridgeTokenReveal.textContent = showing ? 'Show' : 'Hide';
});
bridgeTokenCopy.addEventListener('click', async () => {
  if (!currentBridgeToken) return;
  const ok = await copyText(currentBridgeToken);
  bridgeMsg.textContent = ok ? 'Token copied ✓' : 'Copy failed';
  setTimeout(() => { bridgeMsg.textContent = ''; }, 1800);
});
bridgeTokenRegen.addEventListener('click', async () => {
  try {
    const st = await invoke('regenerate_bridge_token');
    renderBridgeStatus(st);
    bridgeMsg.textContent = 'Token regenerated ✓ (update extension Options)';
  } catch (e) {
    bridgeMsg.textContent = `Error: ${e}`;
  }
});

function queueOfflineModel(pack) {
  offlineInstallTarget = pack;
  offlineModelErrors.delete(pack);
  offlineModelProgress.delete(pack);
  queueInstall({
    key: `model:${pack}`,
    onChange: renderOfflineInstallJobs,
    run: () => invoke('install_offline_model', { pack }),
    cancel: () => invoke('cancel_offline_model_install', { pack }),
    onFinish(error, result) {
      offlineModelProgress.delete(pack);
      if (error) offlineModelErrors.set(pack, String(error));
      else {
        offlineModelErrors.delete(pack);
        offlineModelStatus = result;
      }
    },
  });
}

offlinePkgInstall.addEventListener('click', () => queueOfflineModel('en-zh'));
offlinePkgCancel?.addEventListener('click', () => {
  cancelInstall('model:en-zh').catch((e) => { offlineModelErrors.set('en-zh', `Cancel failed: ${e}`); renderOfflineInstallJobs(); });
});

offlinePkgRemove.addEventListener('click', async () => {
  if (installJob('model:en-zh')) return;
  offlinePkgRemove.disabled = true;
  try {
    renderOfflineModelStatus(await invoke('remove_offline_model', { pack: null }));
  } catch (e) {
    offlinePkgDetail.textContent = String(e);
  } finally {
    offlinePkgRemove.disabled = false;
  }
});

offlineRuPkgInstall?.addEventListener('click', () => queueOfflineModel('ru'));
offlineRuPkgCancel?.addEventListener('click', () => {
  cancelInstall('model:ru').catch((e) => { offlineModelErrors.set('ru', `Cancel failed: ${e}`); renderOfflineInstallJobs(); });
});

offlineRuPkgRemove?.addEventListener('click', async () => {
  if (installJob('model:ru')) return;
  offlineRuPkgRemove.disabled = true;
  try {
    renderOfflineModelStatus(await invoke('remove_offline_model', { pack: 'ru' }));
  } catch (e) {
    offlineRuPkgDetail.textContent = String(e);
  } finally {
    offlineRuPkgRemove.disabled = false;
  }
});

offlineDePkgInstall?.addEventListener('click', () => queueOfflineModel('de'));
offlineDePkgCancel?.addEventListener('click', () => {
  cancelInstall('model:de').catch((e) => { offlineModelErrors.set('de', `Cancel failed: ${e}`); renderOfflineInstallJobs(); });
});

offlineDePkgRemove?.addEventListener('click', async () => {
  offlineDePkgRemove.disabled = true;
  try {
    renderOfflineModelStatus(await invoke('remove_offline_model', { pack: 'de' }));
  } catch (e) {
    offlineDePkgDetail.textContent = String(e);
  } finally {
    offlineDePkgRemove.disabled = false;
  }
});
function renderOfflineImportJob() {
  const job = installJob('model-import');
  offlinePkgImport?.classList.toggle('hidden', Boolean(job));
  offlinePkgImportCancel?.classList.toggle('hidden', !job);
  if (offlinePkgImportCancel) {
    offlinePkgImportCancel.disabled = job?.state === 'cancelling';
    offlinePkgImportCancel.textContent = job?.state === 'cancelling' ? 'Cancelling…' : 'Cancel';
  }
  if (job && offlinePkgImportMsg) {
    offlinePkgImportMsg.textContent = job.state === 'queued'
      ? `Queued #${job.position}: ${job.fileName}`
      : job.state === 'cancelling' ? 'Cancelling import and cleaning up…'
        : `Importing & verifying ${job.fileName}…`;
  }
}

offlinePkgImport?.addEventListener('click', async () => {
  const openDialog = window.__TAURI__?.dialog?.open;
  if (!openDialog) {
    if (offlinePkgImportMsg) offlinePkgImportMsg.textContent = 'File dialog unavailable.';
    return;
  }
  const dialogOpts = platformInfo.is_mobile
    ? { multiple: false, title: 'Select .argosmodel file' }
    : {
        multiple: false,
        title: 'Select .argosmodel file',
        filters: [{ name: 'Argos Model', extensions: ['argosmodel', 'zip'] }],
      };
  let picked;
  try {
    picked = await openDialog(dialogOpts);
  } catch (e) {
    if (offlinePkgImportMsg) offlinePkgImportMsg.textContent = `Picker error: ${e}`;
    return;
  }
  const path = Array.isArray(picked) ? picked[0] : picked;
  if (!path) return;
  const fileName = String(path).split(/[\\/]/).pop() || '.argosmodel';
  queueInstall({
    key: 'model-import',
    fileName,
    onChange: renderOfflineImportJob,
    run: () => invoke('import_offline_model', { path: String(path) }),
    cancel: () => invoke('cancel_offline_model_import'),
    onFinish(error, res) {
      if (error) {
        if (offlinePkgImportMsg) offlinePkgImportMsg.textContent = String(error).toLowerCase().includes('cancelled')
          ? 'Import cancelled.' : `Import failed: ${error}`;
      } else {
        if (res?.status) renderOfflineModelStatus(res.status);
        const pairLabel = `${String(res?.from_code || '').toUpperCase()} → ${String(res?.to_code || '').toUpperCase()}`;
        if (offlinePkgImportMsg) offlinePkgImportMsg.textContent = `Imported ${pairLabel} offline ✓`;
      }
    },
  });
});
offlinePkgImportCancel?.addEventListener('click', () => {
  cancelInstall('model-import').catch((e) => {
    if (offlinePkgImportMsg) offlinePkgImportMsg.textContent = `Cancel failed: ${e}`;
  });
});

if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('hy-quick-lookup', ({ payload }) => {
    applyIncomingQuickLookup(payload);
    // Clear Android PendingLookupStore if this arrived via plugin push so foreground won't re-run it
    invoke('take_pending_lookup').catch(() => {});
  });
}

// Android / Mobile Back gesture closes open overlays or workspaces before exiting the app
window.addEventListener('popstate', () => {
  if (!platformInfo.is_mobile) return;
  if (!settingsModal.classList.contains('hidden')) {
    closeSettings(false);
    return;
  }
  if (!historyPopover.classList.contains('hidden')) {
    historyPopover.classList.add('hidden');
    return;
  }
  if (!previewPopover.classList.contains('hidden')) {
    hidePopover();
    return;
  }
  if (window.__hyVoice?.isActive?.()) {
    window.__hyVoice.showDictionary();
    return;
  }
  if (window.__hyPhotoDoc?.getActiveWorkspace && window.__hyPhotoDoc.getActiveWorkspace() !== 'dict') {
    window.__hyPhotoDoc.showDictionary();
  }
});

function applyPlatformInfo(info) {
  if (!info) return;
  platformInfo = {
    os: info.os || 'unknown',
    is_mobile: Boolean(info.is_mobile),
    supports_argos_local: info.supports_argos_local !== false,
    supports_offline_voice: Boolean(info.supports_offline_voice),
    ct2_available: Boolean(info.ct2_available),
    supports_clipboard_watch: info.supports_clipboard_watch !== false,
    secret_storage: info.secret_storage || 'OS credential storage',
    has_native_ocr: Boolean(info.has_native_ocr),
    native_ocr_label: info.native_ocr_label || '',
  };
  document.body.classList.toggle('is-mobile', platformInfo.is_mobile);
  syncMobileEmptyGuide();
  if (!platformInfo.supports_clipboard_watch) {
    if (mobileClipEnabled) pollMobileClipboardOnce();
  }
  syncClipboardBtn();
  if (sourcesHint && platformInfo.is_mobile) {
    sourcesHint.textContent = '';
  }
  if (trProfilesHint && platformInfo.is_mobile) {
    trProfilesHint.textContent = '';
  }
  if (aiProfilesHint && platformInfo.is_mobile) {
    aiProfilesHint.textContent = '';
  }
  if (platformInfo.is_mobile) {
    if (document.activeElement === q) q.blur();
    if (!platformInfo.supports_argos_local) {
      // iOS uses system language packs; Argos controls do not apply.
      if (trOfflineGroup) trOfflineGroup.classList.add('hidden');
      if (trOnlineTitle) trOnlineTitle.textContent = 'Online Fallback';
      if (trOnlineHint) trOnlineHint.textContent = '';
      const argosOpt = trOfflineEngine.querySelector('option[value="argos-local"]');
      if (argosOpt) argosOpt.remove();
    } else {
      // Android: native CTranslate2 on-device offline translation + multi-provider online failover!
      if (trOfflineGroup) trOfflineGroup.classList.remove('hidden');
      const argosOpt = trOfflineEngine.querySelector('option[value="argos-local"]');
      if (argosOpt) argosOpt.textContent = 'Offline NMT (CTranslate2)';
      if (trOnlineTitle) trOnlineTitle.textContent = 'Online Fallback';
      if (trOnlineHint) trOnlineHint.textContent = '';
    }
    // Remove desktop-only localhost AI presets on mobile (Custom still supports any URL).
    for (const localKey of ['antigravity', 'ollama']) {
      const opt = aiPresetSelect.querySelector(`option[value="${localKey}"]`);
      if (opt) opt.remove();
    }
    syncTrRows();
  }
  if (trConfig.online_profiles?.length) renderTrProfileCards();
  window.__hyPhotoDoc?.syncPlatformInfo?.(platformInfo);
  window.__hyVoice?.syncPlatformInfo?.(platformInfo);
}

invoke('get_platform_info').then(applyPlatformInfo).catch(() => {});
checkPendingQuickLookup();

invoke('get_offline_model_status').then(renderOfflineModelStatus).catch(() => {});
invoke('get_bridge_settings').then(renderBridgeStatus).catch(() => {});

invoke('list_sources').then(renderSources).catch((e) => { status.textContent = `Error: ${e}`; });
loadDictPacks();
invoke('get_module_visibility').then((m) => {
  modules = m;
  document.querySelectorAll('#modules-bar input[type="checkbox"]').forEach((cb) => {
    cb.checked = Boolean(modules[cb.dataset.mod]);
  });
  applyModuleVisibility();
}).catch(() => {});
invoke('get_ai_config').then((cfg) => { aiConfig = cfg; renderAiProfileCards(); }).catch(() => {});
invoke('get_history').then((h) => { historyState = h; renderHistory(); }).catch(() => {});
invoke('get_translation_settings').then((s) => applyTrConfig(s)).catch(() => {});
window.__hyUi = {
  invoke,
  copyText,
  appendClickableText,
  showSelectionPreview,
  hidePopover,
  openSettings,
  setHeaderCollapsed,
  openInNewTab,
  queueInstall,
  cancelInstall,
  installJob,
  getAiConfig: () => aiConfig,
  getPlatformInfo: () => platformInfo,
};
renderTabs();
syncHomeGuide();
syncMobileEmptyGuide();
if (!platformInfo.is_mobile && window.innerWidth > 720) {
  q.focus();
}
