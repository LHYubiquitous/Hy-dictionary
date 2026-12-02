// Structured primary view (Phase 2) + sentence interaction (Phase 3) +
// sanitized iframe & lossless raw textContent fallback (Phase 1).
const { invoke } = window.__TAURI__.core;
const q = document.getElementById('q');
const status = document.getElementById('status');
const results = document.getElementById('results');
const sourcesEl = document.getElementById('sources');
const sourcesSummary = document.getElementById('sources-summary');
const sentenceBox = document.getElementById('sentence-box');
const queryMode = document.getElementById('query-mode');
const trOnline = document.getElementById('tr-online');
const trProvider = document.getElementById('tr-provider');
const trEndpoint = document.getElementById('tr-endpoint');

let latest = 0; // request id: older responses are dropped (cancellation)
let modules = { phonetics: true, pos: true, definitions: true, examples: true, etymology: true, phrases: true };

function clearResults(message, keepSentence = false) {
  latest += 1;
  results.replaceChildren();
  if (!keepSentence) {
    sentenceBox.replaceChildren();
    sentenceBox.classList.add('hidden');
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

function makeControl(labelText, input) {
  const label = document.createElement('label');
  label.className = 'source-ctrl';
  label.append(labelText, input);
  return label;
}

function renderSources(list) {
  sourcesSummary.textContent = `Dictionaries (${list.length})`;
  sourcesEl.replaceChildren();
  for (const s of list) {
    const li = document.createElement('li');
    li.className = 'source-row';

    const name = document.createElement('span');
    name.className = 'source-name';
    name.textContent = s.name;

    const meta = document.createElement('span');
    meta.className = 'source-meta';
    const parts = [`${s.entry_count} entries`, s.has_mdd ? `${s.resource_count} resources` : 'no MDD'];
    if (s.error) parts.push(`ERROR: ${s.error}`);
    meta.textContent = parts.join(' · ');

    const retrieve = document.createElement('input');
    retrieve.type = 'checkbox';
    retrieve.checked = s.retrieve_enabled;

    const display = document.createElement('input');
    display.type = 'checkbox';
    display.checked = s.display_enabled;

    const priority = document.createElement('input');
    priority.type = 'number';
    priority.value = String(s.priority);

    const topN = document.createElement('input');
    topN.type = 'number';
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
        if (q.value.trim()) runLookup(q.value.trim(), true);
      } catch (e) {
        status.textContent = `Error: ${e}`;
      }
    };

    retrieve.addEventListener('change', saveControls);
    display.addEventListener('change', saveControls);
    priority.addEventListener('change', saveControls);
    topN.addEventListener('change', saveControls);

    const rm = document.createElement('button');
    rm.type = 'button';
    rm.textContent = 'Remove';
    rm.addEventListener('click', async () => {
      try { renderSources(await invoke('remove_source', { id: s.id })); clearResults('Removed'); }
      catch (e) { status.textContent = `Error: ${e}`; }
    });

    li.append(
      name,
      meta,
      makeControl('Search', retrieve),
      makeControl('Display', display),
      makeControl('Priority', priority),
      makeControl('Top N', topN),
      rm,
    );
    sourcesEl.append(li);
  }
  if (list.length === 0) status.textContent = 'No dictionary imported. Click “Import…” and choose an .mdx file.';
}

function buildStructuredView(s) {
  const wrap = document.createElement('div');
  wrap.className = 'structured-body';

  if (s.phonetics.length) {
    const p = document.createElement('div');
    p.className = 'mod-phonetics';
    p.textContent = s.phonetics.join(' · ');
    wrap.append(p);
  }
  for (const sense of s.senses) {
    const item = document.createElement('div');
    item.className = 'sense-item';
    const defLine = document.createElement('div');
    if (sense.pos) {
      const pos = document.createElement('span');
      pos.className = 'mod-pos';
      pos.textContent = sense.pos;
      defLine.append(pos);
    }
    const def = document.createElement('span');
    def.className = 'mod-definitions';
    def.textContent = sense.definition;
    defLine.append(def);
    item.append(defLine);
    if (sense.examples.length) {
      const ul = document.createElement('ul');
      ul.className = 'mod-examples';
      for (const ex of sense.examples) {
        const li = document.createElement('li');
        li.textContent = ex;
        ul.append(li);
      }
      item.append(ul);
    }
    wrap.append(item);
  }
  if (s.etymology.length) {
    const et = document.createElement('div');
    et.className = 'mod-etymology';
    et.textContent = `Etymology: ${s.etymology.join(' · ')}`;
    wrap.append(et);
  }
  if (s.phrases.length) {
    const ph = document.createElement('div');
    ph.className = 'mod-phrases';
    ph.textContent = `Phrases: ${s.phrases.join(' · ')}`;
    wrap.append(ph);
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
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = tok.kind === 'phrase' ? 'tok-phrase' : 'tok-word';
    btn.textContent = tok.text;
    btn.title = tok.kind === 'phrase' ? `Look up phrase: ${tok.lookup}` : `Look up: ${tok.lookup}`;
    btn.addEventListener('click', () => {
      tokRow.querySelectorAll('.tok-active').forEach((el) => el.classList.remove('tok-active'));
      btn.classList.add('tok-active');
      runLookup(tok.lookup, true);
    });
    tokRow.append(btn);
  }
  sentenceBox.append(tokRow);

  if (analysis.translation) {
    const tr = analysis.translation;
    const trDiv = document.createElement('div');
    trDiv.className = 'sentence-tr';
    const badge = document.createElement('span');
    badge.className = 'tr-badge';
    badge.textContent = `[${tr.provenance} · ${tr.provider} · ${tr.network}]`;
    const body = document.createElement('span');
    body.className = 'tr-text';
    body.textContent = tr.translation ? tr.translation : (tr.message || tr.status);
    trDiv.append(badge, body);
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
      trDiv.append(copyBtn);
    }
    sentenceBox.append(trDiv);
  }

  const selBar = document.createElement('div');
  selBar.className = 'sel-lookup hidden';
  const selBtn = document.createElement('button');
  selBtn.type = 'button';
  selBar.append(selBtn);
  sentenceBox.append(selBar);

  tokRow.addEventListener('mouseup', () => {
    const sel = window.getSelection()?.toString().trim() || '';
    if (sel.length >= 2 && sel.length <= 80 && sel.includes(' ')) {
      selBtn.textContent = `Look up selected: “${sel}”`;
      selBtn.onclick = () => runLookup(sel, true);
      selBar.classList.remove('hidden');
    } else {
      selBar.classList.add('hidden');
    }
  });

  sentenceBox.classList.remove('hidden');
}

async function runLookup(query, keepSentence = false) {
  const id = ++latest;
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
      let title = `${hit.headword} — ${hit.source_name}`;
      if (hit.match_kind === 'inflection') title += ` [inflection → ${hit.matched_via}]`;
      else if (hit.match_kind === 'phrase_fallback') title += ` [phrase fallback → ${hit.matched_via}]`;
      if (hit.redirect === 'followed') title += ` (from ${hit.redirected_from})`;
      else if (hit.redirect !== 'none') title += ` [redirect: ${hit.redirect}]`;
      if (hit.structured.status === 'raw_only') title += ' [raw fallback]';
      h.textContent = title;

      const actions = document.createElement('div');
      actions.className = 'hit-actions';

      const hasStructured = hit.structured.status === 'structured';
      const structView = hasStructured ? buildStructuredView(hit.structured) : null;

      const frame = document.createElement('iframe');
      frame.className = 'entry-frame';
      frame.sandbox = 'allow-same-origin';
      frame.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:4px 0;font-family:-apple-system,system-ui,sans-serif;line-height:1.45;color:CanvasText;background:transparent;}img{max-width:100%;height:auto;}</style></head><body>${hit.rendered_html}</body></html>`;
      frame.addEventListener('load', () => {
        try {
          const doc = frame.contentDocument;
          if (!doc) return;
          frame.style.height = `${Math.max(80, doc.documentElement.scrollHeight + 12)}px`;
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
              status.textContent = `Audio link: ${a.dataset.soundLink}`;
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
          frame.style.height = `${Math.max(80, frame.contentDocument.documentElement.scrollHeight + 12)}px`;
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
      box.append(head);
      if (structView) box.append(structView);
      box.append(frame, pre);
      results.append(box);
      setMode(hasStructured ? 'structured' : 'rendered');
    }
    applyModuleVisibility();
  } catch (e) {
    if (id !== latest) return;
    results.replaceChildren();
    status.textContent = `Error: ${e}`;
  }
}

async function runSearch() {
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
      renderSentencePanel(analysis);
      results.replaceChildren();
      status.textContent = 'Click any highlighted phrase or word above (or drag-select a phrase) to look it up.';
      return;
    }
  } catch (e) {
    if (id !== latest) return;
    status.textContent = `Error: ${e}`;
  }
  clearResults('', false);
  runLookup(query, false);
}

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

invoke('list_sources').then(renderSources).catch((e) => { status.textContent = `Error: ${e}`; });
invoke('get_module_visibility').then((m) => {
  modules = m;
  document.querySelectorAll('#modules-bar input[type="checkbox"]').forEach((cb) => {
    cb.checked = Boolean(modules[cb.dataset.mod]);
  });
  applyModuleVisibility();
}).catch(() => {});
invoke('get_translation_settings').then((s) => {
  trOnline.checked = Boolean(s.online_enabled);
  trProvider.value = s.online_provider || 'mymemory';
  trEndpoint.value = s.online_endpoint || '';
}).catch(() => {});
q.focus();
