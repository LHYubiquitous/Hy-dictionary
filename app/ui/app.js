// Structured primary view (Phase 2) + sentence interaction (Phase 3) +
// multi-profile manual AI (Phase 4) + clipboard watch + debounced auto-search.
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
const trOnline = document.getElementById('tr-online');
const trProvider = document.getElementById('tr-provider');
const trEndpoint = document.getElementById('tr-endpoint');

// AI UI elements
const aiActiveSelect = document.getElementById('ai-active-profile');
const aiEditSelect = document.getElementById('ai-edit-select');
const aiProfName = document.getElementById('ai-prof-name');
const aiBaseUrl = document.getElementById('ai-base-url');
const aiModelSelect = document.getElementById('ai-model-select');
const aiModel = document.getElementById('ai-model');
const aiKeyInput = document.getElementById('ai-key-input');
const aiKeyStatus = document.getElementById('ai-key-status');
const aiEditorMsg = document.getElementById('ai-editor-msg');
const aiBar = document.getElementById('ai-bar');
const aiRunBtn = document.getElementById('ai-run');
const aiResult = document.getElementById('ai-result');

let latest = 0;
let debounceTimer = null;
let currentLookupQuery = '';
let currentSentenceContext = '';
let defaultView = localStorage.getItem('hy_default_view') || 'structured';
defaultViewSelect.value = defaultView;
let modules = { phonetics: true, pos: true, definitions: true, examples: true, etymology: true, phrases: true };
let aiConfig = { active_profile_id: 'openai', profiles: [] };

// Clipboard watch (opt-in only, off by default per PRD §9.2)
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
      runSearch();
    } catch (_) {}
  }, 800);
}
function stopClipboardWatch() {
  if (clipTimer) { clearInterval(clipTimer); clipTimer = null; }
}
clipboardWatchCb.addEventListener('change', () => {
  localStorage.setItem('hy_clipboard_watch', clipboardWatchCb.checked ? '1' : '0');
  if (clipboardWatchCb.checked) {
    startClipboardWatch();
    status.textContent = 'Clipboard Watch enabled (copies will auto-search)';
  } else {
    stopClipboardWatch();
    status.textContent = 'Clipboard Watch disabled';
  }
});
if (clipboardWatchCb.checked) startClipboardWatch();

// Settings modal open/close
document.getElementById('settings-open').addEventListener('click', () => {
  settingsModal.classList.remove('hidden');
});
document.getElementById('settings-close').addEventListener('click', () => {
  settingsModal.classList.add('hidden');
});
settingsModal.addEventListener('click', (ev) => {
  if (ev.target === settingsModal) settingsModal.classList.add('hidden');
});
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape' && !settingsModal.classList.contains('hidden')) {
    settingsModal.classList.add('hidden');
  }
});
defaultViewSelect.addEventListener('change', () => {
  defaultView = defaultViewSelect.value;
  localStorage.setItem('hy_default_view', defaultView);
  if (currentLookupQuery && !currentSentenceContext) runLookup(currentLookupQuery, false);
});

function resetAiResult() {
  aiResult.replaceChildren();
  aiResult.classList.add('hidden');
}

function clearResults(message, keepSentence = false) {
  latest += 1;
  results.replaceChildren();
  resetAiResult();
  if (!keepSentence) {
    sentenceBox.replaceChildren();
    sentenceBox.classList.add('hidden');
    currentSentenceContext = '';
    currentLookupQuery = '';
    aiBar.classList.add('hidden');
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

// Render Dictionaries Table (Item #1 alias + Item #2 table)
function renderSources(list) {
  sourcesSummary.textContent = `Dictionaries 词典管理 (${list.length})`;
  sourcesEl.replaceChildren();
  if (list.length === 0) {
    const tr = document.createElement('tr');
    const td = document.createElement('td');
    td.colSpan = 7;
    td.className = 'source-meta';
    td.textContent = 'No dictionary imported yet. Click “Import .mdx…” above.';
    tr.append(td);
    sourcesEl.append(tr);
    status.textContent = 'No dictionary imported. Open ⚙ Settings to import an .mdx file.';
    return;
  }

  for (const s of list) {
    const tr = document.createElement('tr');

    // Alias / Name cell
    const tdName = document.createElement('td');
    const aliasInput = document.createElement('input');
    aliasInput.type = 'text';
    aliasInput.className = 'alias-input';
    aliasInput.value = s.alias || '';
    aliasInput.placeholder = s.name;
    aliasInput.title = `Original: ${s.name}`;
    aliasInput.addEventListener('change', async () => {
      try {
        const updated = await invoke('rename_source', {
          id: s.id,
          alias: aliasInput.value.trim() || null,
        });
        renderSources(updated);
        if (currentLookupQuery) runLookup(currentLookupQuery, Boolean(currentSentenceContext));
      } catch (e) { status.textContent = `Rename error: ${e}`; }
    });
    tdName.append(aliasInput);

    // Entries / MDD cell
    const tdMeta = document.createElement('td');
    tdMeta.className = 'source-meta';
    tdMeta.textContent = s.error ? `ERR: ${s.error}` : `${s.entry_count.toLocaleString()}`;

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
        const updated = await invoke('update_source_controls', {
          id: s.id,
          retrieveEnabled: retrieve.checked,
          displayEnabled: display.checked,
          priority: Number.isNaN(parsedPrio) ? 0 : parsedPrio,
          topN: parsedTop,
        });
        renderSources(updated);
        if (currentLookupQuery) runLookup(currentLookupQuery, Boolean(currentSentenceContext));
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
    rm.textContent = 'Remove';
    rm.addEventListener('click', async () => {
      try { renderSources(await invoke('remove_source', { id: s.id })); clearResults('Removed'); }
      catch (e) { status.textContent = `Error: ${e}`; }
    });
    tdAct.append(rm);

    tr.append(tdName, tdMeta, tdRet, tdDisp, tdPrio, tdTop, tdAct);
    sourcesEl.append(tr);
  }
}

function playSound(sourceId, key) {
  const cleanKey = key.replace(/^\/+/, '');
  const url = `hyres://localhost/${sourceId}/${cleanKey}`;
  const audio = new Audio(url);
  audio.play().catch(() => {
    status.textContent = `Audio unavailable or unsupported format in MDD: ${cleanKey}`;
  });
}

function buildStructuredView(s, sourceId) {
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
      cnt.textContent = `${group.senses.length} sense${group.senses.length === 1 ? '' : 's'}`;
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
      more.textContent = `Show all ${group.senses.length} senses (+${extraItems.length})`;
      let expanded = false;
      more.addEventListener('click', () => {
        expanded = !expanded;
        extraItems.forEach((el) => el.classList.toggle('hidden', !expanded));
        more.textContent = expanded
          ? 'Show fewer'
          : `Show all ${group.senses.length} senses (+${extraItems.length})`;
      });
      gEl.append(more);
    }
    wrap.append(gEl);
  }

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
      if (ph.sound) {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'sound-btn';
        btn.textContent = '🔊';
        btn.title = `Play ${ph.sound}`;
        btn.addEventListener('click', () => playSound(sourceId, ph.sound));
        chip.append(btn);
      }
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

// Item #8: Expand partial drag-selection to full word boundaries!
function expandSelectionToWholeWords(container) {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return '';
  const range = sel.getRangeAt(0);
  if (!container.contains(range.commonAncestorContainer)) return '';

  const findToken = (node) => {
    const el = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
    return el?.closest?.('.tok-word, .tok-phrase') || null;
  };
  const startTok = findToken(range.startContainer);
  const endTok = findToken(range.endContainer);

  const expanded = document.createRange();
  if (startTok) expanded.setStartBefore(startTok);
  else expanded.setStart(range.startContainer, range.startOffset);
  if (endTok) expanded.setEndAfter(endTok);
  else expanded.setEnd(range.endContainer, range.endOffset);

  sel.removeAllRanges();
  sel.addRange(expanded);
  return sel.toString().replace(/\s+/g, ' ').trim();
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
    span.className = tok.kind === 'phrase' ? 'tok-phrase' : 'tok-word';
    span.textContent = tok.text;
    span.title = tok.kind === 'phrase' ? `Look up phrase: ${tok.lookup}` : `Look up: ${tok.lookup}`;
    span.addEventListener('click', () => {
      const sel = window.getSelection()?.toString().trim() || '';
      if (sel.length > 0 && sel !== tok.text) return;
      tokRow.querySelectorAll('.tok-active').forEach((el) => el.classList.remove('tok-active'));
      span.classList.add('tok-active');
      runLookup(tok.lookup, true);
    });
    tokRow.append(span);
  }
  sentenceBox.append(tokRow);

  const selBar = document.createElement('div');
  selBar.className = 'sel-lookup hidden';
  const selLookupBtn = document.createElement('button');
  selLookupBtn.type = 'button';
  const selTranslateBtn = document.createElement('button');
  selTranslateBtn.type = 'button';
  const selTrOut = document.createElement('div');
  selTrOut.className = 'sel-tr-out hidden';
  selBar.append(selLookupBtn, selTranslateBtn, selTrOut);
  sentenceBox.append(selBar);

  tokRow.addEventListener('mouseup', () => {
    const sel = expandSelectionToWholeWords(tokRow);
    if (sel.length >= 2 && sel.length <= 140) {
      selLookupBtn.textContent = `Look up 查词 “${sel}”`;
      selLookupBtn.onclick = () => runLookup(sel, true);
      selTranslateBtn.textContent = `Translate 翻译 “${sel}”`;
      selTrOut.classList.add('hidden');
      selTrOut.textContent = '';
      selTranslateBtn.onclick = async () => {
        selTrOut.textContent = 'Translating phrase…';
        selTrOut.classList.remove('hidden');
        try {
          const sub = await invoke('analyze_sentence', { query: sel, forceSentence: true });
          const tr = sub.translation;
          selTrOut.textContent = tr && tr.translation
            ? `“${sel}” → ${tr.translation}`
            : (tr?.message || 'Translation unavailable');
        } catch (e) {
          selTrOut.textContent = `Error: ${e}`;
        }
      };
      selBar.classList.remove('hidden');
    } else {
      selBar.classList.add('hidden');
    }
  });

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

async function runLookup(query, keepSentence = false) {
  const id = ++latest;
  currentLookupQuery = query;
  resetAiResult();
  aiBar.classList.remove('hidden');
  status.textContent = 'Searching…';
  try {
    const res = await invoke('search', { query });
    if (id !== latest) return;
    results.replaceChildren();
    const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : '';
    const errs = res.source_errors.length ? ` · ${res.source_errors.join('; ')}` : '';
    status.textContent = (res.hits.length === 0 ? `No result for “${query}”` : `${res.hits.length} result(s) for “${query}”`) + hidden + errs;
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
      const structView = hasStructured ? buildStructuredView(hit.structured, hit.source_id) : null;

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
            if (a.dataset.entryLink) {
              q.value = a.dataset.entryLink;
              runSearch();
              window.scrollTo(0, 0);
            } else if (a.dataset.externalLink) {
              status.textContent = `Blocked external link: ${a.dataset.externalLink}`;
            } else if (a.dataset.soundLink) {
              playSound(hit.source_id, a.dataset.soundLink);
            }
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
  } catch (e) {
    if (id !== latest) return;
    results.replaceChildren();
    status.textContent = `Error: ${e}`;
  }
}

async function runSearch() {
  if (debounceTimer) { clearTimeout(debounceTimer); debounceTimer = null; }
  const query = q.value.trim();
  if (!query) { clearResults(''); return; }
  const mode = queryMode.value;
  if (mode === 'word') {
    clearResults('', false);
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
      currentSentenceContext = query;
      currentLookupQuery = query;
      renderSentencePanel(analysis);
      results.replaceChildren();
      resetAiResult();
      aiBar.classList.remove('hidden');
      status.textContent = 'Click any word/phrase above, or drag across words to select a phrase.';
      return;
    }
  } catch (e) {
    if (id !== latest) return;
    status.textContent = `Error: ${e}`;
  }
  clearResults('', false);
  runLookup(query, false);
}

// Item #10: Debounced auto-search (650ms after typing stops), Enter searches immediately
q.addEventListener('input', () => {
  if (debounceTimer) clearTimeout(debounceTimer);
  const val = q.value.trim();
  if (!val) { clearResults(''); return; }
  debounceTimer = setTimeout(() => { runSearch(); }, 650);
});
q.addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter') { ev.preventDefault(); runSearch(); }
  else if (ev.key === 'Escape') { q.value = ''; clearResults(''); }
});
document.getElementById('clear').addEventListener('click', () => {
  q.value = ''; clearResults(''); q.focus();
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
  } catch (e) {
    status.textContent = `Import failed: ${e}`;
  }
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
    status.textContent = 'Translation settings saved';
  } catch (e) {
    status.textContent = `Error: ${e}`;
  }
});

// Multi-Profile AI Settings & Model Fetcher (Items #4, #5, #6)
function fillProfileEditor(profileId) {
  const p = aiConfig.profiles.find((x) => x.id === profileId) || aiConfig.profiles[0];
  if (!p) return;
  aiEditSelect.value = p.id;
  aiProfName.value = p.name;
  aiBaseUrl.value = p.base_url;
  aiModel.value = p.model || '';
  aiKeyInput.value = '';
  aiKeyStatus.textContent = p.has_api_key ? 'Key saved in Keychain ✓' : 'No key saved';
  aiEditorMsg.textContent = '';
}

function renderAiConfig(cfg) {
  aiConfig = cfg;
  const prevEdit = aiEditSelect.value || cfg.active_profile_id;
  aiActiveSelect.replaceChildren();
  aiEditSelect.replaceChildren();
  for (const p of cfg.profiles) {
    const opt1 = document.createElement('option');
    opt1.value = p.id;
    opt1.textContent = p.model ? `${p.name} (${p.model})` : `${p.name} (no model)`;
    aiActiveSelect.append(opt1);

    const opt2 = document.createElement('option');
    opt2.value = p.id;
    opt2.textContent = p.name;
    aiEditSelect.append(opt2);
  }
  aiActiveSelect.value = cfg.active_profile_id;
  fillProfileEditor(cfg.profiles.some((p) => p.id === prevEdit) ? prevEdit : cfg.active_profile_id);
}

aiEditSelect.addEventListener('change', () => fillProfileEditor(aiEditSelect.value));
aiActiveSelect.addEventListener('change', async () => {
  try { renderAiConfig(await invoke('set_active_ai_profile', { id: aiActiveSelect.value })); } catch (_) {}
});

document.getElementById('ai-add-profile').addEventListener('click', async () => {
  const id = `custom_${Date.now()}`;
  const profile = {
    id,
    name: 'Custom API',
    base_url: 'https://api.openai.com/v1',
    model: '',
    timeout_seconds: 25,
    max_tokens: 900,
  };
  try {
    renderAiConfig(await invoke('save_ai_profile', { profile }));
    fillProfileEditor(id);
    aiEditorMsg.textContent = 'New profile created — enter Base URL, Key, then Fetch Models.';
  } catch (e) { aiEditorMsg.textContent = `Error: ${e}`; }
});

document.getElementById('ai-del-profile').addEventListener('click', async () => {
  try {
    renderAiConfig(await invoke('delete_ai_profile', { id: aiEditSelect.value }));
    aiEditorMsg.textContent = 'Profile deleted.';
  } catch (e) { aiEditorMsg.textContent = `Error: ${e}`; }
});

document.getElementById('ai-save').addEventListener('click', async () => {
  const id = aiEditSelect.value;
  const profile = {
    id,
    name: aiProfName.value.trim() || id,
    base_url: aiBaseUrl.value.trim(),
    model: aiModel.value.trim(),
    timeout_seconds: 25,
    max_tokens: 900,
  };
  try {
    renderAiConfig(await invoke('save_ai_profile', { profile }));
    aiEditorMsg.textContent = 'Profile saved ✓';
  } catch (e) { aiEditorMsg.textContent = `Error: ${e}`; }
});

document.getElementById('ai-key-save').addEventListener('click', async () => {
  const key = aiKeyInput.value.trim();
  if (!key) { aiEditorMsg.textContent = 'Enter an API key first.'; return; }
  try {
    renderAiConfig(await invoke('save_ai_profile_key', { profileId: aiEditSelect.value, apiKey: key }));
    aiKeyInput.value = '';
    aiEditorMsg.textContent = 'API key saved securely to macOS Keychain ✓';
  } catch (e) { aiEditorMsg.textContent = `Keychain error: ${e}`; }
});

document.getElementById('ai-key-clear').addEventListener('click', async () => {
  try {
    renderAiConfig(await invoke('clear_ai_profile_key', { profileId: aiEditSelect.value }));
    aiEditorMsg.textContent = 'API key cleared.';
  } catch (e) { aiEditorMsg.textContent = `Keychain error: ${e}`; }
});

document.getElementById('ai-fetch-models').addEventListener('click', async () => {
  // Save Base URL first so fetch uses the latest URL
  const id = aiEditSelect.value;
  aiEditorMsg.textContent = 'Fetching /models…';
  try {
    await invoke('save_ai_profile', {
      profile: {
        id,
        name: aiProfName.value.trim() || id,
        base_url: aiBaseUrl.value.trim(),
        model: aiModel.value.trim(),
        timeout_seconds: 25,
        max_tokens: 900,
      },
    });
    const list = await invoke('fetch_ai_models', { profileId: id });
    aiModelSelect.replaceChildren();
    for (const m of list) {
      const opt = document.createElement('option');
      opt.value = m;
      opt.textContent = m;
      aiModelSelect.append(opt);
    }
    if (aiModel.value && list.includes(aiModel.value)) {
      aiModelSelect.value = aiModel.value;
    } else if (list.length > 0) {
      aiModelSelect.value = list[0];
      aiModel.value = list[0];
    }
    aiEditorMsg.textContent = `Loaded ${list.length} models — pick one and click Save Profile.`;
  } catch (e) {
    aiEditorMsg.textContent = `Fetch failed: ${e}`;
  }
});

aiModelSelect.addEventListener('change', () => {
  if (aiModelSelect.value) aiModel.value = aiModelSelect.value;
});

aiRunBtn.addEventListener('click', async () => {
  const target = currentLookupQuery || q.value.trim();
  if (!target) return;
  const tasks = Array.from(document.querySelectorAll('#ai-tasks input:checked')).map((c) => c.value);
  if (tasks.length === 0) {
    status.textContent = 'Select at least one AI task chip first.';
    return;
  }
  aiRunBtn.disabled = true;
  aiResult.replaceChildren();
  aiResult.classList.remove('hidden');
  const loading = document.createElement('div');
  loading.className = 'ai-notes';
  loading.textContent = 'Requesting AI supplement…';
  aiResult.append(loading);
  try {
    const res = await invoke('run_ai_supplement', {
      tasks,
      query: target,
      context: currentSentenceContext && currentSentenceContext !== target ? currentSentenceContext : null,
      profileId: aiActiveSelect.value || null,
    });
    aiResult.replaceChildren();
    if (res.status === 'ok' && res.output && res.output.sections) {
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
        if (sec.items && sec.items.length) {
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
      copyBtn.textContent = 'Copy AI';
      copyBtn.addEventListener('click', () => {
        const plain = res.output.sections
          .map((s) => `${s.title}\n${s.summary}\n${(s.items || []).map((i) => `- ${i}`).join('\n')}`)
          .join('\n\n');
        navigator.clipboard?.writeText(plain).catch(() => {});
      });
      const badge = document.createElement('span');
      badge.textContent = `AI Supplement · ${res.profile_name} (${res.model})${res.cached ? ' · cached' : ''} · Not dictionary text`;
      foot.append(copyBtn, badge);
      aiResult.append(foot);
    } else {
      const err = document.createElement('div');
      err.className = 'ai-notes';
      err.textContent = res.message || `AI error: ${res.status}`;
      const cfgBtn = document.createElement('button');
      cfgBtn.type = 'button';
      cfgBtn.textContent = 'Open ⚙ AI Settings';
      cfgBtn.addEventListener('click', () => settingsModal.classList.remove('hidden'));
      aiResult.append(err, cfgBtn);
    }
  } catch (e) {
    aiResult.replaceChildren();
    const err = document.createElement('div');
    err.className = 'ai-notes';
    err.textContent = `AI error: ${e}`;
    aiResult.append(err);
  } finally {
    aiRunBtn.disabled = false;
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
invoke('get_ai_config').then(renderAiConfig).catch(() => {});
invoke('get_translation_settings').then((s) => {
  trOnline.checked = Boolean(s.online_enabled);
  trProvider.value = s.online_provider || 'mymemory';
  trEndpoint.value = s.online_endpoint || '';
}).catch(() => {});
q.focus();
