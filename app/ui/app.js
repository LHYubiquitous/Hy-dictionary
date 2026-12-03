const { invoke } = window.__TAURI__.core;
const q = document.getElementById('q');
const status = document.getElementById('status');
const results = document.getElementById('results');
const sourcesEl = document.getElementById('sources');
const sourcesSummary = document.getElementById('sources-summary');
const sentenceBox = document.getElementById('sentence-box');
const queryMode = document.getElementById('query-mode');
const defaultViewSelect = document.getElementById('default-view');
const clipboardWatchCb = document.getElementById('clipboard-watch');
const settingsModal = document.getElementById('settings-modal');
const tabBar = document.getElementById('tab-bar');
const trOnline = document.getElementById('tr-online');
const trProvider = document.getElementById('tr-provider');
const trEndpoint = document.getElementById('tr-endpoint');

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
defaultViewSelect.value = defaultView;
let modules = { phonetics: true, pos: true, definitions: true, examples: true, etymology: true, phrases: true };
let aiConfig = { active_profile_id: 'gemini', profiles: [] };

// In-app Tabs state
let nextTabId = 1;
let tabs = [{ id: nextTabId++, title: 'New', query: '', mode: 'auto', sentence: null, lookupQuery: '', searchRes: null }];
let activeTabId = tabs[0].id;

function activeTab() {
  return tabs.find((t) => t.id === activeTabId) || tabs[0];
}

function renderTabs() {
  tabBar.replaceChildren();
  for (const t of tabs) {
    const el = document.createElement('div');
    el.className = `tab-item${t.id === activeTabId ? ' active' : ''}`;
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
    tabs.push({ id, title: 'New Tab', query: '', mode: 'auto', sentence: null, lookupQuery: '', searchRes: null });
    activeTabId = id;
    restoreActiveTab();
    renderTabs();
    renderTabs();
q.focus();
  });
  tabBar.append(addBtn);
}

function openInNewTab(query) {
  hidePopover();
  const id = nextTabId++;
  tabs.push({ id, title: query.slice(0, 22), query, mode: 'auto', sentence: null, lookupQuery: query, searchRes: null });
  activeTabId = id;
  q.value = query;
  autoGrowInput();
  queryMode.value = 'auto';
  renderTabs();
  runSearch();
}

function restoreActiveTab() {
  hidePopover();
  const t = activeTab();
  q.value = t.query || '';
  autoGrowInput();
  queryMode.value = t.mode || 'auto';
  resetAiResult();
  if (t.sentence) renderSentencePanel(t.sentence);
  else { sentenceBox.replaceChildren(); sentenceBox.classList.add('hidden'); }
  if (t.searchRes) renderSearchHits(t.lookupQuery, t.searchRes);
  else { results.replaceChildren(); status.textContent = t.sentence ? '' : ''; }
  aiBar.classList.toggle('hidden', !(t.query || t.lookupQuery));
}

// Auto-expand textarea for long input (Item #2)
function autoGrowInput() {
  q.style.height = 'auto';
  q.style.height = `${Math.min(140, Math.max(36, q.scrollHeight))}px`;
}

// Clipboard watch (opt-in only)
let clipTimer = null;
let lastClipText = '';
clipboardWatchCb.checked = localStorage.getItem('hy_clipboard_watch') === '1';

async function startClipboardWatch() {
  if (clipTimer) return;
  try { lastClipText = (await invoke('read_clipboard') || '').trim(); } catch (_) {}
  clipTimer = setInterval(async () => {
    try {
      const txt = (await invoke('read_clipboard') || '').trim();
      if (!txt || txt === lastClipText || txt.length > 300) return;
      lastClipText = txt;
      q.value = txt;
      autoGrowInput();
      runSearch();
    } catch (_) {}
  }, 800);
}
function stopClipboardWatch() {
  if (clipTimer) { clearInterval(clipTimer); clipTimer = null; }
}
clipboardWatchCb.addEventListener('change', () => {
  localStorage.setItem('hy_clipboard_watch', clipboardWatchCb.checked ? '1' : '0');
  if (clipboardWatchCb.checked) startClipboardWatch();
  else stopClipboardWatch();
});
if (clipboardWatchCb.checked) startClipboardWatch();

// Settings modal
document.getElementById('settings-open').addEventListener('click', () => settingsModal.classList.remove('hidden'));
document.getElementById('settings-close').addEventListener('click', () => settingsModal.classList.add('hidden'));
settingsModal.addEventListener('click', (ev) => {
  if (ev.target === settingsModal) settingsModal.classList.add('hidden');
});
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape') {
    hidePopover();
    if (!settingsModal.classList.contains('hidden')) settingsModal.classList.add('hidden');
  }
});
defaultViewSelect.addEventListener('change', () => {
  defaultView = defaultViewSelect.value;
  localStorage.setItem('hy_default_view', defaultView);
  const t = activeTab();
  if (t.searchRes) renderSearchHits(t.lookupQuery, t.searchRes);
});

function resetAiResult() {
  aiReqId += 1;
  aiRunBtn.disabled = false;
  aiResult.replaceChildren();
  aiResult.classList.add('hidden');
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
  const expandLeft = (node, offset) => {
    if (node.nodeType !== Node.TEXT_NODE) return offset;
    const text = node.textContent || '';
    let i = offset;
    while (i > 0 && /[A-Za-z0-9'-]/.test(text[i - 1])) i -= 1;
    return i;
  };
  const expandRight = (node, offset) => {
    if (node.nodeType !== Node.TEXT_NODE) return offset;
    const text = node.textContent || '';
    let i = offset;
    while (i < text.length && /[A-Za-z0-9'-]/.test(text[i])) i += 1;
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

  const top = Math.min(window.innerHeight - 250, Math.max(60, rect.bottom + 8));
  const left = Math.min(window.innerWidth - 416, Math.max(16, rect.left));
  popover.style.top = `${top}px`;
  popover.style.left = `${left}px`;
  popover.classList.remove('hidden');

  try {
    const [dictRes, trRes] = await Promise.all([
      invoke('search', { query: text }).catch(() => ({ hits: [] })),
      text.includes(' ')
        ? invoke('analyze_sentence', { query: text, forceSentence: true }).catch(() => null)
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
  const inSelectable = ev.target.closest?.('.sentence-tokens, .structured-body');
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

// Dictionaries Table
function renderSources(list) {
  sourcesSummary.textContent = `Dictionaries (${list.length})`;
  sourcesEl.replaceChildren();
  if (list.length === 0) {
    const tr = document.createElement('tr');
    const td = document.createElement('td');
    td.colSpan = 7;
    td.className = 'source-meta';
    td.textContent = 'No dictionaries imported.';
    tr.append(td);
    sourcesEl.append(tr);
    status.textContent = 'No dictionary imported. Open ⚙ Settings to import an .mdx file.';
    return;
  }

  for (const s of list) {
    const tr = document.createElement('tr');

    const tdName = document.createElement('td');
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
    tdName.append(aliasInput);

    const tdMeta = document.createElement('td');
    tdMeta.className = 'source-meta';
    tdMeta.textContent = s.error ? `ERR` : `${s.entry_count.toLocaleString()}`;

    const retrieve = document.createElement('input');
    retrieve.type = 'checkbox';
    retrieve.checked = s.retrieve_enabled;

    const display = document.createElement('input');
    display.type = 'checkbox';
    display.checked = s.display_enabled;

    const priority = document.createElement('input');
    priority.type = 'number';
    priority.className = 'num-input';
    priority.value = String(s.priority);

    const topN = document.createElement('input');
    topN.type = 'number';
    topN.className = 'num-input';
    topN.min = '1';
    topN.placeholder = 'all';
    topN.value = s.top_n == null ? '' : String(s.top_n);

    const saveControls = async () => {
      const parsedTop = topN.value.trim() === '' ? null : Math.max(1, parseInt(topN.value, 10) || 1);
      const parsedPrio = parseInt(priority.value, 10);
      try {
        renderSources(await invoke('update_source_controls', {
          id: s.id,
          retrieveEnabled: retrieve.checked,
          displayEnabled: display.checked,
          priority: Number.isNaN(parsedPrio) ? 0 : parsedPrio,
          topN: parsedTop,
        }));
      } catch (e) { status.textContent = `Error: ${e}`; }
    };

    retrieve.addEventListener('change', saveControls);
    display.addEventListener('change', saveControls);
    priority.addEventListener('change', saveControls);
    topN.addEventListener('change', saveControls);

    const tdRet = document.createElement('td'); tdRet.className = 'center'; tdRet.append(retrieve);
    const tdDisp = document.createElement('td'); tdDisp.className = 'center'; tdDisp.append(display);
    const tdPrio = document.createElement('td'); tdPrio.append(priority);
    const tdTop = document.createElement('td'); tdTop.append(topN);

    const tdAct = document.createElement('td');
    const rm = document.createElement('button');
    rm.type = 'button';
    rm.className = 'btn-sm';
    rm.textContent = 'Remove';
    rm.addEventListener('click', async () => {
      try { renderSources(await invoke('remove_source', { id: s.id })); }
      catch (e) { status.textContent = `Error: ${e}`; }
    });
    tdAct.append(rm);

    tr.append(tdName, tdMeta, tdRet, tdDisp, tdPrio, tdTop, tdAct);
    sourcesEl.append(tr);
  }
}

function buildStructuredView(s) {
  const wrap = document.createElement('div');
  wrap.className = 'structured-body';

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
      const en = document.createElement('div');
      en.className = 'sense-en';
      en.textContent = sense.definition_en;
      defWrap.append(en);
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

  // Phonetics only (no speaker button per Item #4), placed below definitions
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
  return wrap;
}

function renderSentencePanel(analysis) {
  sentenceBox.replaceChildren();
  const tokRow = document.createElement('div');
  tokRow.className = 'sentence-tokens';
  for (const tok of analysis.tokens) {
    if (tok.kind === 'separator') {
      tokRow.append(document.createTextNode(tok.text));
      continue;
    }
    const span = document.createElement('span');
    span.setAttribute('role', 'button');
    span.tabIndex = 0;
    // Uniform clean word spans (no automatic blue phrase highlights; click or drag-select any phrase)
    span.className = 'tok-word';
    span.textContent = tok.text;
    span.addEventListener('click', () => {
      const sel = window.getSelection()?.toString().trim() || '';
      if (sel.length > 0 && sel !== tok.text) return;
      tokRow.querySelectorAll('.tok-active').forEach((el) => el.classList.remove('tok-active'));
      span.classList.add('tok-active');
      showSelectionPreview(tok.lookup, span.getBoundingClientRect());
    });
    tokRow.append(span);
  }
  sentenceBox.append(tokRow);

  if (analysis.translation) {
    const tr = analysis.translation;
    const trDiv = document.createElement('div');
    trDiv.className = 'sentence-tr';
    const mainRow = document.createElement('div');
    mainRow.className = 'tr-main-row';
    const body = document.createElement('div');
    body.className = 'tr-text';
    body.textContent = tr.translation ? tr.translation : (tr.message || tr.status);
    mainRow.append(body);
    if (tr.translation) {
      const copyBtn = document.createElement('button');
      copyBtn.type = 'button';
      copyBtn.className = 'btn-sm';
      copyBtn.textContent = 'Copy';
      copyBtn.addEventListener('click', () => {
        navigator.clipboard?.writeText(tr.translation).then(() => {
          copyBtn.textContent = 'Copied';
          setTimeout(() => { copyBtn.textContent = 'Copy'; }, 1200);
        }).catch(() => {});
      });
      mainRow.append(copyBtn);
    }
    const foot = document.createElement('div');
    foot.className = 'tr-foot';
    foot.textContent = `${tr.provenance} · ${tr.provider} · ${tr.network}`;
    trDiv.append(mainRow, foot);
    sentenceBox.append(trDiv);
  }
  sentenceBox.classList.remove('hidden');
}

function renderSearchHits(query, res) {
  results.replaceChildren();
  const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : '';
  const errs = res.source_errors.length ? ` · ${res.source_errors.join('; ')}` : '';
  status.textContent = (res.hits.length === 0 ? `No result for “${query}”` : `${res.hits.length} result(s)`) + hidden + errs;

  for (const hit of res.hits) {
    const box = document.createElement('section');
    box.className = 'hit';

    const head = document.createElement('div');
    head.className = 'hit-head';
    const h = document.createElement('h2');
    h.textContent = hit.headword;

    const actions = document.createElement('div');
    actions.className = 'hit-actions';

    const hasStructured = hit.structured.status === 'structured';
    const structView = hasStructured ? buildStructuredView(hit.structured) : null;

    const frame = document.createElement('iframe');
    frame.className = 'entry-frame';
    frame.sandbox = 'allow-same-origin';
    frame.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:8px;font-family:-apple-system,system-ui,sans-serif;line-height:1.5;color:#111;background:#fff;}img{max-width:100%;height:auto;}</style></head><body>${hit.rendered_html}</body></html>`;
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

    const pre = document.createElement('pre');
    pre.textContent = hit.raw;

    const setMode = (mode) => {
      if (structView) structView.classList.toggle('hidden', mode !== 'structured');
      frame.classList.toggle('hidden', mode !== 'rendered');
      pre.classList.toggle('hidden', mode !== 'raw');
      actions.querySelectorAll('button').forEach((b) => {
        b.classList.toggle('active', b.dataset.mode === mode);
      });
      if (mode === 'rendered' && frame.contentDocument) {
        frame.style.height = `${Math.max(90, frame.contentDocument.documentElement.scrollHeight + 16)}px`;
      }
    };

    if (hasStructured) {
      const bStruct = document.createElement('button');
      bStruct.type = 'button';
      bStruct.className = 'hit-toggle';
      bStruct.dataset.mode = 'structured';
      bStruct.textContent = 'Structured';
      bStruct.addEventListener('click', () => setMode('structured'));
      actions.append(bStruct);
    }
    const bRend = document.createElement('button');
    bRend.type = 'button';
    bRend.className = 'hit-toggle';
    bRend.dataset.mode = 'rendered';
    bRend.textContent = 'Rendered';
    bRend.addEventListener('click', () => setMode('rendered'));

    const bRaw = document.createElement('button');
    bRaw.type = 'button';
    bRaw.className = 'hit-toggle';
    bRaw.dataset.mode = 'raw';
    bRaw.textContent = 'Raw';
    bRaw.addEventListener('click', () => setMode('raw'));

    actions.append(bRend, bRaw);
    head.append(h, actions);

    const foot = document.createElement('div');
    foot.className = 'hit-foot';
    const metaParts = [hit.source_name];
    if (hit.match_kind === 'inflection') metaParts.push(`inflection → ${hit.matched_via}`);
    else if (hit.match_kind === 'phrase_fallback') metaParts.push(`phrase fallback → ${hit.matched_via}`);
    if (hit.redirect === 'followed') metaParts.push(`from ${hit.redirected_from}`);
    else if (hit.redirect !== 'none') metaParts.push(`redirect: ${hit.redirect}`);
    if (!hasStructured) metaParts.push('raw fallback');
    foot.textContent = metaParts.join(' · ');

    box.append(head);
    if (structView) box.append(structView);
    box.append(frame, pre, foot);
    results.append(box);

    const initialMode = defaultView === 'raw'
      ? 'raw'
      : defaultView === 'rendered'
        ? 'rendered'
        : (hasStructured ? 'structured' : 'rendered');
    setMode(initialMode);
  }
  applyModuleVisibility();
}

async function runLookup(query, keepSentence = false) {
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
  } catch (e) {
    if (id !== latest) return;
    results.replaceChildren();
    status.textContent = `Error: ${e}`;
  }
}

async function runSearch() {
  if (debounceTimer) { clearTimeout(debounceTimer); debounceTimer = null; }
  hidePopover();
  const query = q.value.trim();
  if (!query) { clearResults(''); return; }
  const mode = queryMode.value;
  const t = activeTab();
  t.query = query;
  t.mode = mode;
  t.title = query.slice(0, 22);
  renderTabs();

  if (mode === 'word') {
    t.sentence = null;
    sentenceBox.replaceChildren();
    sentenceBox.classList.add('hidden');
    runLookup(query, false);
    return;
  }
  const id = ++latest;
  status.textContent = 'Analyzing…';
  try {
    const forceSentence = mode === 'sentence' ? true : null;
    const analysis = await invoke('analyze_sentence', { query, forceSentence });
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
  runLookup(query, false);
}

q.addEventListener('input', () => {
  autoGrowInput();
  if (debounceTimer) clearTimeout(debounceTimer);
  const val = q.value.trim();
  if (!val) { clearResults(''); return; }
  debounceTimer = setTimeout(() => { runSearch(); }, 700);
});
q.addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter' && !ev.shiftKey) { ev.preventDefault(); runSearch(); }
  else if (ev.key === 'Escape') { q.value = ''; autoGrowInput(); clearResults(''); }
});
document.getElementById('go').addEventListener('click', () => runSearch());
document.getElementById('clear').addEventListener('click', () => {
  q.value = ''; autoGrowInput(); clearResults(''); renderTabs();
q.focus();
});

document.getElementById('import').addEventListener('click', async () => {
  try {
    const path = await window.__TAURI__.dialog.open({
      multiple: false,
      filters: [{ name: 'MDict dictionary', extensions: ['mdx'] }],
    });
    if (!path) return;
    status.textContent = 'Importing…';
    renderSources(await invoke('import_dictionary', { path }));
    status.textContent = 'Imported';
  } catch (e) { status.textContent = `Import failed: ${e}`; }
});

document.querySelectorAll('#modules-bar input[type="checkbox"]').forEach((cb) => {
  cb.addEventListener('change', async () => {
    modules[cb.dataset.mod] = cb.checked;
    applyModuleVisibility();
    try { await invoke('set_module_visibility', { modules }); } catch (_) {}
  });
});

document.getElementById('tr-save').addEventListener('click', async () => {
  try {
    const saved = await invoke('set_translation_settings', {
      settings: {
        online_enabled: trOnline.checked,
        online_provider: trProvider.value,
        online_endpoint: trEndpoint.value.trim(),
      },
    });
    trOnline.checked = saved.online_enabled;
    trProvider.value = saved.online_provider || 'mymemory';
    trEndpoint.value = saved.online_endpoint;
    status.textContent = 'Saved';
  } catch (e) { status.textContent = `Error: ${e}`; }
});

// Clean Card-Based AI Profiles Editor (Items #12, #13, #14)
const PRESETS = {
  gemini: { name: 'Gemini (Google AI)', base_url: 'https://generativelanguage.googleapis.com/v1beta/openai' },
  openai: { name: 'OpenAI', base_url: 'https://api.openai.com/v1' },
  deepseek: { name: 'DeepSeek', base_url: 'https://api.deepseek.com/v1' },
  antigravity: { name: 'Antigravity', base_url: 'http://127.0.0.1:8045/v1' },
  ollama: { name: 'Ollama', base_url: 'http://127.0.0.1:11434/v1' },
  custom: { name: 'Custom', base_url: 'https://api.openai.com/v1' },
};

function syncActiveProfileDropdown() {
  aiActiveSelect.replaceChildren();
  for (const p of aiConfig.profiles) {
    const opt = document.createElement('option');
    opt.value = p.id;
    opt.textContent = p.model ? `${p.name} · ${p.model}` : p.name;
    aiActiveSelect.append(opt);
  }
  aiActiveSelect.value = aiConfig.active_profile_id;
}

function renderAiProfileCards(scrollToId = null) {
  syncActiveProfileDropdown();
  aiProfilesList.replaceChildren();

  for (const p of aiConfig.profiles) {
    const isActive = p.id === aiConfig.active_profile_id;
    const card = document.createElement('div');
    card.className = `ai-card${isActive ? ' active' : ''}`;
    card.dataset.pid = p.id;

    // Row 1: Name + Active/Use + Delete
    const r1 = document.createElement('div');
    r1.className = 'ai-card-row';
    const nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.value = p.name;
    nameIn.placeholder = 'Name';

    if (isActive) {
      const pill = document.createElement('span');
      pill.className = 'ai-active-pill';
      pill.textContent = 'Active';
      r1.append(nameIn, pill);
    } else {
      const useBtn = document.createElement('button');
      useBtn.type = 'button';
      useBtn.textContent = 'Use';
      useBtn.addEventListener('click', async () => {
        try {
          aiConfig = await invoke('set_active_ai_profile', { id: p.id });
          renderAiProfileCards();
        } catch (_) {}
      });
      r1.append(nameIn, useBtn);
    }

    const delBtn = document.createElement('button');
    delBtn.type = 'button';
    delBtn.textContent = 'Delete';
    delBtn.addEventListener('click', async () => {
      try {
        aiConfig = await invoke('delete_ai_profile', { id: p.id });
        renderAiProfileCards();
      } catch (e) { msg.textContent = String(e); }
    });
    r1.append(delBtn);

    // Row 2: Base URL
    const r2 = document.createElement('div');
    r2.className = 'ai-card-row';
    const urlIn = document.createElement('input');
    urlIn.type = 'url';
    urlIn.value = p.base_url;
    urlIn.placeholder = 'Base URL';
    r2.append(urlIn);

    // Row 3: API Key (optional for local endpoints like Ollama)
    const isLocalUrl = (u) => /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]|0\.0\.0\.0|192\.168\.|10\.)/i.test((u || '').trim());
    const r3 = document.createElement('div');
    r3.className = 'ai-card-row';
    const keyIn = document.createElement('input');
    keyIn.type = 'password';
    keyIn.autocomplete = 'off';
    keyIn.placeholder = p.has_api_key
      ? 'Key saved ✓ (enter new to replace)'
      : (isLocalUrl(p.base_url) ? 'API Key (optional for local)' : 'API Key');
    const keySave = document.createElement('button');
    keySave.type = 'button';
    keySave.textContent = 'Save Key';
    const keyClear = document.createElement('button');
    keyClear.type = 'button';
    keyClear.textContent = 'Clear';
    r3.append(keyIn, keySave, keyClear);

    // Row 4: Model Fetch + Select + Input + Save
    const r4 = document.createElement('div');
    r4.className = 'ai-card-row';
    const fetchBtn = document.createElement('button');
    fetchBtn.type = 'button';
    fetchBtn.textContent = 'Fetch Models';
    const modelSel = document.createElement('select');
    const initOpt = document.createElement('option');
    initOpt.value = p.model || '';
    initOpt.textContent = p.model || 'Select model…';
    modelSel.append(initOpt);
    const modelIn = document.createElement('input');
    modelIn.type = 'text';
    modelIn.value = p.model || '';
    modelIn.placeholder = 'Model ID';
    const saveBtn = document.createElement('button');
    saveBtn.type = 'button';
    saveBtn.className = 'btn-primary';
    saveBtn.textContent = 'Save';
    r4.append(fetchBtn, modelSel, modelIn, saveBtn);

    const msg = document.createElement('div');
    msg.className = 'source-meta';

    const persistProfile = async () => {
      const updated = {
        id: p.id,
        name: nameIn.value.trim() || p.id,
        base_url: urlIn.value.trim(),
        model: modelIn.value.trim(),
        timeout_seconds: 45,
        max_tokens: 4096,
      };
      aiConfig = await invoke('save_ai_profile', { profile: updated });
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
        keyIn.value = '';
        keyIn.placeholder = 'Key saved ✓ (enter new to replace)';
        msg.textContent = 'Key saved.';
      } catch (e) { msg.textContent = String(e); }
    });

    keyClear.addEventListener('click', async () => {
      try {
        aiConfig = await invoke('clear_ai_profile_key', { profileId: p.id });
        keyIn.placeholder = 'API Key';
        msg.textContent = 'Key cleared.';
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
        else if (models.length) { modelSel.value = models[0]; modelIn.value = models[0]; }
        msg.textContent = `Loaded ${models.length} models.`;
      } catch (e) { msg.textContent = String(e); }
    });

    modelSel.addEventListener('change', () => {
      if (modelSel.value) modelIn.value = modelSel.value;
    });

    saveBtn.addEventListener('click', async () => {
      try {
        await persistProfile();
        msg.textContent = 'Saved ✓';
      } catch (e) { msg.textContent = String(e); }
    });

    card.append(r1, r2, r3, r4, msg);
    aiProfilesList.append(card);
    if (scrollToId === p.id) {
      card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
      nameIn.focus();
    }
  }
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
    timeout_seconds: 25,
    max_tokens: 900,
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

aiRunBtn.addEventListener('click', async () => {
  const t = activeTab();
  const target = t.lookupQuery || q.value.trim();
  if (!target) return;
  const tasks = Array.from(document.querySelectorAll('#ai-tasks input:checked')).map((c) => c.value);
  if (tasks.length === 0) { status.textContent = 'Select at least one AI task.'; return; }
  const reqId = ++aiReqId;
  aiRunBtn.disabled = true;
  aiResult.replaceChildren();
  aiResult.classList.remove('hidden');
  const loading = document.createElement('div');
  loading.className = 'ai-notes';
  loading.textContent = 'Requesting AI…';
  aiResult.append(loading);
  try {
    const ctx = t.sentence && t.query && t.query !== target ? t.query : null;
    const res = await invoke('run_ai_supplement', {
      tasks,
      query: target,
      context: ctx,
      profileId: aiActiveSelect.value || null,
    });
    if (reqId !== aiReqId) return;
    aiResult.replaceChildren();
    if (res.status === 'ok' && res.output?.sections) {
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
      const copyBtn = document.createElement('button');
      copyBtn.type = 'button';
      copyBtn.className = 'btn-sm';
      copyBtn.textContent = 'Copy';
      copyBtn.addEventListener('click', () => {
        const plain = res.output.sections
          .map((s) => `${s.title}\n${s.summary}\n${(s.items || []).map((i) => `- ${i}`).join('\n')}`)
          .join('\n\n');
        navigator.clipboard?.writeText(plain).catch(() => {});
      });
      const badge = document.createElement('span');
      badge.textContent = `AI · ${res.profile_name} (${res.model})${res.cached ? ' · cached' : ''}`;
      foot.append(copyBtn, badge);
      aiResult.append(foot);
    } else {
      const err = document.createElement('div');
      err.className = 'ai-notes';
      err.textContent = res.message || `AI error: ${res.status}`;
      const cfgBtn = document.createElement('button');
      cfgBtn.type = 'button';
      cfgBtn.className = 'btn-sm';
      cfgBtn.textContent = 'Open Settings';
      cfgBtn.addEventListener('click', () => settingsModal.classList.remove('hidden'));
      aiResult.append(err, cfgBtn);
    }
  } catch (e) {
    if (reqId !== aiReqId) return;
    aiResult.replaceChildren();
    const err = document.createElement('div');
    err.className = 'ai-notes';
    err.textContent = `AI error: ${e}`;
    aiResult.append(err);
  } finally {
    if (reqId === aiReqId) aiRunBtn.disabled = false;
  }
});

invoke('list_sources').then(renderSources).catch((e) => { status.textContent = `Error: ${e}`; });
invoke('get_module_visibility').then((m) => {
  modules = m;
  document.querySelectorAll('#modules-bar input[type="checkbox"]').forEach((cb) => {
    cb.checked = Boolean(modules[cb.dataset.mod]);
  });
  applyModuleVisibility();
}).catch(() => {});
invoke('get_ai_config').then((cfg) => { aiConfig = cfg; renderAiProfileCards(); }).catch(() => {});
invoke('get_translation_settings').then((s) => {
  trOnline.checked = Boolean(s.online_enabled);
  trProvider.value = s.online_provider || 'mymemory';
  trEndpoint.value = s.online_endpoint || '';
}).catch(() => {});
renderTabs();
q.focus();
