// P1-01 shell: raw source text only, inserted via textContent (never innerHTML).
// Structured and rich rendering come in later phases behind the resource policy.
const { invoke } = window.__TAURI__.core;
const q = document.getElementById('q');
const status = document.getElementById('status');
const results = document.getElementById('results');
let latest = 0; // request id: older responses are dropped (cancellation)

function clearResults(message) {
  latest += 1; // invalidates any in-flight search
  results.replaceChildren();
  status.textContent = message || '';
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
    if (res.hits.length === 0) { status.textContent = 'No result'; return; }
    status.textContent = `${res.hits.length} result(s)`;
    for (const hit of res.hits) {
      const box = document.createElement('section');
      box.className = 'hit';
      const h = document.createElement('h2');
      let title = hit.headword;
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
invoke('dictionary_status')
  .then((n) => { status.textContent = `${n} entries loaded`; })
  .catch((e) => { status.textContent = String(e); });
q.focus();
