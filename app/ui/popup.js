const { invoke } = window.__TAURI__.core;

const titleEl = document.getElementById('pop-title');
const bodyEl = document.getElementById('pop-body');
const sourceEl = document.getElementById('pop-source');
const pinBtn = document.getElementById('pop-pin');
const langSel = document.getElementById('pop-lang');
const openTabBtn = document.getElementById('pop-open-tab');
const closeBtn = document.getElementById('pop-close');

let currentQuery = '';
let reqSeq = 0;
let pinned = false;
let popTargetLang = localStorage.getItem('hy_popup_target_lang') || 'auto';
if (langSel && ['auto', 'zh', 'en', 'ru', 'de'].includes(popTargetLang)) {
  langSel.value = popTargetLang;
}
langSel?.addEventListener('change', () => {
  popTargetLang = langSel.value || 'auto';
  localStorage.setItem('hy_popup_target_lang', popTargetLang);
  if (currentQuery) runPopupLookup(currentQuery);
});

function setPinUI() {
  pinBtn.classList.toggle('active', pinned);
  pinBtn.setAttribute('aria-pressed', pinned ? 'true' : 'false');
  pinBtn.title = pinned ? 'Pinned (click to unpin)' : 'Pin window (keep open)';
}

pinBtn.addEventListener('click', async () => {
  pinned = !pinned;
  setPinUI();
  try { await invoke('set_popup_pinned', { pinned }); } catch (_) {}
});

openTabBtn.addEventListener('click', async () => {
  if (!currentQuery) return;
  try { await invoke('open_in_main_tab', { query: currentQuery }); } catch (_) {}
});

closeBtn.addEventListener('click', async () => {
  try { await invoke('hide_popup'); } catch (_) {}
});

document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape') {
    invoke('hide_popup').catch(() => {});
  } else if (ev.key === 'Enter' && currentQuery) {
    ev.preventDefault();
    invoke('open_in_main_tab', { query: currentQuery }).catch(() => {});
  }
});

function renderTranslationCard(tr) {
  const box = document.createElement('div');
  box.className = 'pop-tr-box';

  const head = document.createElement('div');
  head.className = 'pop-tr-head';
  const tag = document.createElement('span');
  tag.className = 'pop-tr-tag';
  if (tr.source_lang && tr.target_lang) {
    const dirEl = document.createElement('span');
    dirEl.className = 'pop-pill';
    dirEl.textContent = `${tr.source_lang.toUpperCase()} → ${tr.target_lang.toUpperCase()}`;
    tag.append(dirEl);
  }
  const netEl = document.createElement('span');
  const isOffline = String(tr.network || '').toLowerCase() === 'offline';
  netEl.className = `pop-pill ${tr.translation ? (isOffline ? 'ok' : '') : 'err'}`;
  netEl.textContent = isOffline ? 'Offline' : 'Online';
  tag.append(netEl);
  head.append(tag);

  if (tr.translation) {
    const copyBtn = document.createElement('button');
    copyBtn.type = 'button';
    copyBtn.className = 'pop-copy-btn';
    copyBtn.textContent = 'Copy';
    copyBtn.addEventListener('click', async () => {
      try {
        await invoke('write_clipboard', { text: tr.translation });
        copyBtn.textContent = 'Copied';
        setTimeout(() => { copyBtn.textContent = 'Copy'; }, 1200);
      } catch (_) {}
    });
    head.append(copyBtn);
  }
  box.append(head);

  if (tr.translation && Array.isArray(tr.segments) && tr.segments.length > 1) {
    for (const seg of tr.segments) {
      const item = document.createElement('div');
      item.className = 'pop-bi-item';
      const src = document.createElement('div');
      src.className = 'pop-bi-src';
      src.textContent = `${seg.prefix || ''}${seg.source}`;
      const zh = document.createElement('div');
      zh.className = 'pop-bi-zh';
      zh.textContent = seg.translation;
      item.append(src, zh);
      box.append(item);
    }
  } else {
    const txt = document.createElement('div');
    txt.className = 'pop-tr-text';
    txt.textContent = tr.translation || tr.message || tr.status;
    box.append(txt);
  }
  return box;
}

function renderTopDictHit(hits) {
  const frag = document.createDocumentFragment();
  const top = hits[0];

  const head = document.createElement('div');
  head.className = 'pop-dict-head';
  const hw = document.createElement('span');
  hw.className = 'pop-headword';
  hw.textContent = top.headword;
  head.append(hw);

  if (top.structured?.phonetics?.length) {
    const ipa = document.createElement('span');
    ipa.className = 'pop-ipa';
    ipa.textContent = top.structured.phonetics
      .slice(0, 2)
      .map((p) => `${p.label ? `${p.label} ` : ''}/${p.ipa.replace(/^\/|\/$/g, '')}/`)
      .join('  ');
    head.append(ipa);
  }
  frag.append(head);

  if (top.structured?.status === 'structured' && top.structured.groups?.length) {
    let shown = 0;
    let total = 0;
    for (const g of top.structured.groups) {
      total += g.senses.length;
      if (shown >= 5) continue;
      if (g.pos) {
        const pos = document.createElement('span');
        pos.className = 'pop-pos';
        pos.textContent = g.pos;
        const wrap = document.createElement('div');
        wrap.append(pos);
        frag.append(wrap);
      }
      for (const s of g.senses) {
        if (shown >= 5) break;
        const row = document.createElement('div');
        row.className = 'pop-sense';
        if (s.definition_en) {
          const en = document.createElement('div');
          en.className = 'pop-sense-en';
          en.textContent = `${shown + 1}. ${s.definition_en}`;
          row.append(en);
        }
        if (s.definition_zh) {
          const zh = document.createElement('div');
          zh.className = 'pop-sense-zh';
          zh.textContent = s.definition_zh;
          row.append(zh);
        }
        frag.append(row);
        shown += 1;
      }
    }
    if (total > shown) {
      const more = document.createElement('button');
      more.type = 'button';
      more.className = 'pop-more';
      more.textContent = `View all ${total} senses in main window ↗`;
      more.addEventListener('click', () => {
        invoke('open_in_main_tab', { query: currentQuery }).catch(() => {});
      });
      frag.append(more);
    }
  } else {
    const rawSnippet = document.createElement('div');
    rawSnippet.className = 'pop-muted';
    rawSnippet.textContent = (top.raw || '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 260);
    frag.append(rawSnippet);
  }

  if (hits.length > 1) {
    const others = document.createElement('div');
    others.className = 'pop-other-dicts';
    const names = [...new Set(hits.slice(1).map((h) => h.source_name))];
    others.textContent = `Also in: ${names.join(' · ')}`;
    frag.append(others);
  }
  return frag;
}

async function runPopupLookup(rawQuery) {
  const query = String(rawQuery || '').trim();
  if (!query) return;
  const id = ++reqSeq;
  currentQuery = query;
  titleEl.textContent = query;
  titleEl.title = query;
  sourceEl.textContent = '';
  bodyEl.replaceChildren();
  const loading = document.createElement('div');
  loading.className = 'pop-muted';
  loading.textContent = 'Looking up…';
  bodyEl.append(loading);

  // Record in shared history (non-blocking)
  invoke('record_history', { query, mode: 'auto' }).catch(() => {});

  try {
    const targetOverride = popTargetLang === 'auto' ? null : popTargetLang;
    // 1. Check sentence first
    const sent = await invoke('analyze_sentence', {
      query,
      forceSentence: null,
      targetLang: targetOverride,
    });
    if (id !== reqSeq) return;
    if (sent.is_sentence && sent.translation) {
      bodyEl.replaceChildren(renderTranslationCard(sent.translation));
      sourceEl.textContent = 'Sentence translation';
      return;
    }

    // 2. Dictionary lookup
    const res = await invoke('search', { query });
    if (id !== reqSeq) return;
    bodyEl.replaceChildren();

    const hasDirectHit = res.hits.some((h) => h.match_kind === 'exact' || h.match_kind === 'inflection');
    const isMultiWord = query.split(/\s+/).length >= 2;

    // Multi-word unmatched phrase: also show whole-phrase translation at top
    if (isMultiWord && !hasDirectHit) {
      const trRes = await invoke('analyze_sentence', {
        query,
        forceSentence: true,
        targetLang: targetOverride,
      });
      if (id !== reqSeq) return;
      if (trRes.translation) {
        bodyEl.append(renderTranslationCard(trRes.translation));
      }
    }

    if (res.hits.length > 0) {
      bodyEl.append(renderTopDictHit(res.hits));
      sourceEl.textContent = res.hits[0].source_name;
    } else if (!isMultiWord) {
      const card = document.createElement('div');
      card.className = 'pop-empty-card';
      const title = document.createElement('strong');
      title.textContent = `No local entry for “${query}”`;
      const desc = document.createElement('div');
      desc.className = 'pop-muted';
      desc.textContent = 'Open in the main window to translate, ask AI, or install additional dictionaries.';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'pop-primary-btn';
      btn.textContent = 'Open in Main Window ↗';
      btn.addEventListener('click', () => {
        invoke('open_in_main_tab', { query }).catch(() => {});
      });
      card.append(title, desc, btn);
      bodyEl.append(card);
      sourceEl.textContent = 'No local match';
    } else {
      sourceEl.textContent = 'Phrase translation';
    }
  } catch (e) {
    if (id !== reqSeq) return;
    bodyEl.replaceChildren();
    const card = document.createElement('div');
    card.className = 'pop-empty-card';
    const title = document.createElement('strong');
    title.textContent = 'Lookup could not complete';
    const err = document.createElement('div');
    err.className = 'pop-muted';
    err.textContent = String(e);
    const retryBtn = document.createElement('button');
    retryBtn.type = 'button';
    retryBtn.className = 'pop-primary-btn';
    retryBtn.textContent = 'Retry';
    retryBtn.addEventListener('click', () => runPopupLookup(query));
    card.append(title, err, retryBtn);
    bodyEl.append(card);
  }
}

let lastPopupAt = 0;

function handleIncomingPopupQuery(raw) {
  const q = String(raw || '').trim();
  if (!q) return;
  const now = Date.now();
  if (q === currentQuery && now - lastPopupAt < 500) return;
  lastPopupAt = now;
  invoke('take_pending_popup_query').catch(() => {});
  runPopupLookup(q);
}

if (window.__TAURI__?.event?.listen) {
  window.__TAURI__.event.listen('popup-query', ({ payload }) => {
    handleIncomingPopupQuery(payload);
  });
}

invoke('take_pending_popup_query')
  .then((pending) => {
    if (pending) handleIncomingPopupQuery(pending);
  })
  .catch(() => {});
