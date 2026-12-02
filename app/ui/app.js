// Raw source text only, inserted via textContent (never innerHTML).
const { invoke } = window.__TAURI__.core;
const q = document.getElementById('q');
const status = document.getElementById('status');
const results = document.getElementById('results');
const sourcesEl = document.getElementById('sources');
const sourcesSummary = document.getElementById('sources-summary');
let latest = 0; // request id: older responses are dropped (cancellation)

function clearResults(message) {
  latest += 1;
  results.replaceChildren();
  status.textContent = message || '';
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
        if (q.value.trim()) runSearch();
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

async function runSearch() {
  const query = q.value.trim();
  if (!query) { clearResults(''); return; }
  const id = ++latest;
  status.textContent = 'Searching…';
  try {
    const res = await invoke('search', { query });
    if (id !== latest) return;
    results.replaceChildren();
    const hidden = res.hidden_hits > 0 ? ` (${res.hidden_hits} hidden)` : '';
    const errs = res.source_errors.length ? ` · ${res.source_errors.join('; ')}` : '';
    status.textContent = (res.hits.length === 0 ? 'No result' : `${res.hits.length} result(s)`) + hidden + errs;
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
      h.textContent = title;

      const toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.className = 'hit-toggle';
      toggle.textContent = 'Raw';
      head.append(h, toggle);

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
      pre.className = 'hidden';
      pre.textContent = hit.raw;

      toggle.addEventListener('click', () => {
        const showRaw = pre.classList.contains('hidden');
        pre.classList.toggle('hidden', !showRaw);
        frame.classList.toggle('hidden', showRaw);
        toggle.textContent = showRaw ? 'Rendered' : 'Raw';
      });

      box.append(head, frame, pre);
      results.append(box);
    }
  } catch (e) {
    if (id !== latest) return;
    results.replaceChildren();
    status.textContent = `Error: ${e}`;
  }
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
invoke('list_sources').then(renderSources).catch((e) => { status.textContent = `Error: ${e}`; });
q.focus();
