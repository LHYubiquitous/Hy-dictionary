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

function renderSources(list) {
  sourcesSummary.textContent = `Dictionaries (${list.length})`;
  sourcesEl.replaceChildren();
  for (const s of list) {
    const li = document.createElement('li');
    const parts = [s.name, `${s.entry_count} entries`, s.has_mdd ? `${s.resource_count} resources` : 'no MDD'];
    if (s.error) parts.push(`ERROR: ${s.error}`);
    li.textContent = parts.join(' · ') + ' ';
    const rm = document.createElement('button');
    rm.type = 'button';
    rm.textContent = 'Remove';
    rm.addEventListener('click', async () => {
      try { renderSources(await invoke('remove_source', { id: s.id })); clearResults('Removed'); }
      catch (e) { status.textContent = `Error: ${e}`; }
    });
    li.append(rm);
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
    const errs = res.source_errors.length ? ` · ${res.source_errors.join('; ')}` : '';
    status.textContent = (res.hits.length === 0 ? 'No result' : `${res.hits.length} result(s)`) + errs;
    for (const hit of res.hits) {
      const box = document.createElement('section');
      box.className = 'hit';
      const h = document.createElement('h2');
      let title = `${hit.headword} — ${hit.source_name}`;
      if (hit.match_kind === 'inflection') title += ` [inflection → ${hit.matched_via}]`;
      else if (hit.match_kind === 'phrase_fallback') title += ` [phrase fallback → ${hit.matched_via}]`;
      if (hit.redirect === 'followed') title += ` (from ${hit.redirected_from})`;
      else if (hit.redirect !== 'none') title += ` [redirect: ${hit.redirect}]`;
      h.textContent = title;
      const pre = document.createElement('pre');
      pre.textContent = hit.raw;
      box.append(h, pre);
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
