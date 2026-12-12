/**
 * Pure core logic for dictLookup cloud function.
 * Separated from wx-server-sdk so `node --test` can thoroughly verify all paths locally.
 */

const { getDefaultFetch } = require('./httpFetch');

const IRREGULAR_EN = {
  was: 'be', were: 'be', been: 'be', went: 'go', gone: 'go', goes: 'go',
  ran: 'run', did: 'do', done: 'do', had: 'have', made: 'make',
  took: 'take', taken: 'take', gave: 'give', given: 'give',
  saw: 'see', seen: 'see', wrote: 'write', written: 'write',
  spoke: 'speak', spoken: 'speak', bought: 'buy', brought: 'bring',
  thought: 'think', caught: 'catch', taught: 'teach', found: 'find',
  kept: 'keep', left: 'leave', felt: 'feel', held: 'hold', built: 'build',
  sent: 'send', spent: 'spend', began: 'begin', begun: 'begin',
  broke: 'break', broken: 'break', chose: 'choose', chosen: 'choose',
  drove: 'drive', driven: 'drive', fell: 'fall', fallen: 'fall',
  flew: 'fly', flown: 'fly', forgot: 'forget', forgotten: 'forget',
  got: 'get', gotten: 'get', grew: 'grow', grown: 'grow',
  knew: 'know', known: 'know', paid: 'pay', said: 'say', sold: 'sell',
  stood: 'stand', understood: 'understand', won: 'win', wore: 'wear', worn: 'wear',
  better: 'good', best: 'good', worse: 'bad', worst: 'bad',
  children: 'child', men: 'man', women: 'woman',
  indices: 'index', matrices: 'matrix', analyses: 'analysis',
};

const ALLOWED_AI_TASKS = {
  term: 'Core definition & domain terminology explanation',
  context: 'Contextual nuance & usage notes',
  synonyms: 'Key synonyms / near-synonyms with differences',
  etymology: 'Word roots, morphology, or etymology',
  sentence: 'Grammar breakdown & natural phrasing',
};

function normalizeQuery(text) {
  return String(text || '').replace(/\s+/g, ' ').trim();
}

function detectScript(text) {
  const s = String(text || '');
  let cjk = 0;
  let cyrillic = 0;
  let latin = 0;
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if ((code >= 0x4e00 && code <= 0x9fff) || (code >= 0x3400 && code <= 0x4dbf)) cjk += 1;
    else if (code >= 0x0400 && code <= 0x04ff) cyrillic += 1;
    else if ((code >= 0x41 && code <= 0x5a) || (code >= 0x61 && code <= 0x7a)) latin += 1;
  }
  if (cyrillic >= cjk && cyrillic >= latin && cyrillic > 0) return 'ru';
  if (cjk > 0 && cjk * 2 >= latin) return 'zh';
  if (latin > 0) return 'en';
  return 'other';
}

function englishInflectionCandidates(word) {
  const lower = String(word || '').trim().toLowerCase();
  if (!lower || !/^[a-z'-]+$/.test(lower)) return [];
  const out = [];
  const push = (w) => {
    if (w && w !== lower && !out.includes(w)) out.push(w);
  };
  if (IRREGULAR_EN[lower]) push(IRREGULAR_EN[lower]);
  if (lower.endsWith('ies') && lower.length > 4) push(`${lower.slice(0, -3)}y`);
  if (lower.endsWith('ied') && lower.length > 4) push(`${lower.slice(0, -3)}y`);
  if (lower.endsWith('ing') && lower.length > 5) {
    const stem = lower.slice(0, -3);
    push(stem);
    push(`${stem}e`);
    if (stem.length >= 2 && stem[stem.length - 1] === stem[stem.length - 2]) {
      push(stem.slice(0, -1));
    }
  }
  if (lower.endsWith('ed') && lower.length > 4) {
    const stem = lower.slice(0, -2);
    push(stem);
    push(`${stem}e`);
    if (stem.length >= 2 && stem[stem.length - 1] === stem[stem.length - 2]) {
      push(stem.slice(0, -1));
    }
  }
  if (lower.endsWith('es') && lower.length > 4) {
    push(lower.slice(0, -2));
    push(lower.slice(0, -1));
  }
  if (lower.endsWith('s') && lower.length > 3 && !lower.endsWith('ss')) {
    push(lower.slice(0, -1));
  }
  return out;
}

function phrasePrefixCandidates(query) {
  const cleaned = normalizeQuery(query).replace(/[.!?,;:]+$/g, '');
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length < 2) return [];
  const out = [];
  const push = (val) => {
    const v = val.trim();
    if (v && v.toLowerCase() !== cleaned.toLowerCase() && !out.includes(v)) out.push(v);
  };
  const firstLemmas = englishInflectionCandidates(words[0]);
  for (const lemma of firstLemmas) {
    push([lemma, ...words.slice(1)].join(' '));
  }
  for (let len = words.length - 1; len >= 2; len -= 1) {
    const slice = words.slice(0, len);
    push(slice.join(' '));
    for (const lemma of firstLemmas) {
      push([lemma, ...slice.slice(1)].join(' '));
    }
  }
  return out;
}

function isAiEnabled(env = process.env) {
  const flag = String(env.ENABLE_AI_SUPPLEMENT || 'true').trim().toLowerCase();
  if (flag === 'false' || flag === '0' || flag === 'off' || flag === 'no') {
    return false;
  }
  return Boolean(String(env.AI_BASE_URL || '').trim() && String(env.AI_MODEL || '').trim());
}

function parseEcdictPosLines(translationText, definitionText) {
  const zhLines = String(translationText || '')
    .split(/\\n|\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const enLines = String(definitionText || '')
    .split(/\\n|\n/)
    .map((l) => l.trim())
    .filter(Boolean);

  const grouped = new Map();
  const ensureGroup = (pos) => {
    const key = pos || 'def.';
    if (!grouped.has(key)) grouped.set(key, []);
    return grouped.get(key);
  };

  zhLines.forEach((line, idx) => {
    const m = line.match(/^([a-zA-Z]{1,6}\.)\s*(.+)$/);
    const pos = m ? m[1] : 'def.';
    const zh = m ? m[2].trim() : line;
    const enMatch = enLines[idx] ? enLines[idx].replace(/^[a-zA-Z]{1,6}\.\s*/, '').trim() : '';
    ensureGroup(pos).push({ zh, en: enMatch });
  });

  if (grouped.size === 0 && enLines.length > 0) {
    enLines.forEach((line) => {
      const m = line.match(/^([a-zA-Z]{1,6}\.)\s*(.+)$/);
      ensureGroup(m ? m[1] : 'def.').push({ zh: '', en: m ? m[2].trim() : line });
    });
  }

  return Array.from(grouped.entries()).map(([pos, senses]) => ({ pos, senses }));
}

function formatRecord(doc, collectionMeta, matchKind, matchedFrom) {
  const headword = String(doc.headword || doc.word || '').trim();
  const source = doc.source || collectionMeta.source;
  const license = doc.license || collectionMeta.license;

  let phonetics = [];
  if (Array.isArray(doc.phonetics)) {
    phonetics = doc.phonetics;
  } else if (doc.phonetic) {
    const rawPh = String(doc.phonetic).trim();
    if (rawPh) {
      const region = collectionMeta.defaultPhoneticRegion || 'IPA';
      const formattedPh = region === 'IPA' && !rawPh.startsWith('/') ? `/${rawPh}/` : rawPh;
      phonetics = [{ region, ipa: formattedPh }];
    }
  }

  const posGroups = Array.isArray(doc.posGroups) && doc.posGroups.length > 0
    ? doc.posGroups
    : parseEcdictPosLines(doc.translation, doc.definition);

  const tags = Array.isArray(doc.tags)
    ? doc.tags
    : String(doc.tag || '')
        .split(/\s+/)
        .map((t) => t.trim())
        .filter(Boolean);

  const rawLines = [headword];
  if (phonetics.length > 0) {
    rawLines.push(phonetics.map((p) => `${p.region ? `${p.region} ` : ''}${p.ipa}`).join('  '));
  }
  if (doc.rawText) {
    rawLines.push(String(doc.rawText));
  } else {
    if (doc.translation) rawLines.push(String(doc.translation).replace(/\\n/g, '\n'));
    if (doc.definition) rawLines.push(String(doc.definition).replace(/\\n/g, '\n'));
    if (doc.exchange) rawLines.push(`Exchange: ${doc.exchange}`);
    if (doc.domain) rawLines.push(`Domain: ${doc.domain}`);
  }
  rawLines.push(`Source: ${source} (${license})`);

  return {
    headword,
    lang: doc.lang || detectScript(headword),
    phonetics,
    tags,
    exchange: doc.exchange || '',
    posGroups,
    rawText: doc.rawText || rawLines.join('\n'),
    source,
    license,
    matchKind,
    matchedFrom,
    dataBoundary: 'dictionary',
  };
}

function getCollectionConfigs(env = process.env) {
  return [
    {
      name: String(env.DICT_COLLECTION_DOMAIN || 'dict_domain').trim(),
      source: 'Domain Glossary Pack',
      license: 'MIT / CC BY-SA 4.0',
      defaultPhoneticRegion: 'IPA',
    },
    {
      name: String(env.DICT_COLLECTION_ECDICT || 'dict_ecdict').trim(),
      source: 'ECDICT',
      license: 'MIT',
      defaultPhoneticRegion: 'IPA',
    },
    {
      name: String(env.DICT_COLLECTION_CEDICT || 'dict_cedict').trim(),
      source: 'CC-CEDICT',
      license: 'CC BY-SA 4.0',
      defaultPhoneticRegion: 'Pinyin',
    },
  ].filter((c) => c.name);
}

async function queryCollectionByTerm(db, collectionName, term, limit = 5) {
  if (!db || typeof db.collection !== 'function') return [];
  const lower = term.toLowerCase();
  try {
    const col = db.collection(collectionName);
    let res = await col.where({ word_lower: lower }).limit(limit).get();
    if (res && Array.isArray(res.data) && res.data.length > 0) {
      return res.data;
    }
    res = await col.where({ word: term }).limit(limit).get();
    if (res && Array.isArray(res.data) && res.data.length > 0) {
      return res.data;
    }
    if (lower !== term) {
      res = await col.where({ word: lower }).limit(limit).get();
      if (res && Array.isArray(res.data) && res.data.length > 0) {
        return res.data;
      }
    }
  } catch (_err) {
    // Missing collection or index should not crash other collections (source isolation)
  }
  return [];
}

async function runDictionaryLookup(query, { db, env = process.env } = {}) {
  const normalized = normalizeQuery(query);
  if (!normalized) {
    return {
      ok: true,
      query: '',
      hits: [],
      hasExactHit: false,
      aiFeatureEnabled: isAiEnabled(env),
    };
  }

  const collections = getCollectionConfigs(env);
  const hits = [];
  const seen = new Set();

  const collectForTerm = async (term, matchKind) => {
    for (const meta of collections) {
      const docs = await queryCollectionByTerm(db, meta.name, term, 5);
      for (const doc of docs) {
        const formatted = formatRecord(doc, meta, matchKind, normalized);
        const dedupKey = `${formatted.source}::${formatted.headword.toLowerCase()}`;
        if (!formatted.headword || seen.has(dedupKey)) continue;
        seen.add(dedupKey);
        hits.push(formatted);
      }
    }
  };

  // 1. Exact lookup (case-normalized via word_lower)
  await collectForTerm(normalized, 'exact');

  // 2. Single-word English inflection fallback
  if (hits.length === 0 && !normalized.includes(' ')) {
    const candidates = englishInflectionCandidates(normalized);
    for (const cand of candidates) {
      await collectForTerm(cand, 'inflection');
      if (hits.length > 0) break;
    }
  }

  // 3. Multi-word phrase fallback (>= 2 words)
  if (hits.length === 0 && normalized.includes(' ')) {
    const prefixes = phrasePrefixCandidates(normalized);
    for (const pref of prefixes) {
      await collectForTerm(pref, 'phrase_fallback');
      if (hits.length > 0) break;
    }
  }

  const hasExactHit = hits.some((h) => h.matchKind === 'exact' || h.matchKind === 'inflection');

  return {
    ok: true,
    query: normalized,
    hits,
    hasExactHit,
    aiFeatureEnabled: isAiEnabled(env),
  };
}

function extractMessageText(content) {
  if (typeof content === 'string') return content;
  if (Array.isArray(content)) {
    return content
      .map((part) => (typeof part === 'string' ? part : (part && part.text ? String(part.text) : '')))
      .filter(Boolean)
      .join('\n');
  }
  return '';
}

function stripThinkAndParseJson(rawContent) {
  const cleaned = extractMessageText(rawContent)
    .replace(/<think>[\s\S]*?<\/think>/gi, '')
    .trim();

  const fenced = cleaned.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenced ? fenced[1].trim() : cleaned;
  const start = candidate.indexOf('{');
  const end = candidate.lastIndexOf('}');
  if (start !== -1 && end > start) {
    try {
      const parsed = JSON.parse(candidate.slice(start, end + 1));
      if (parsed && typeof parsed === 'object') return parsed;
    } catch (_err) {
      // Fall through to plain-text fallback
    }
  }
  return {
    summary: cleaned,
    sections: [{ key: 'note', title: 'AI Notes', content: cleaned }],
  };
}

async function runManualAiSupplement(event, { env = process.env, fetchImpl = getDefaultFetch() } = {}) {
  // Defensive D-03 gate: AI must never run without explicit user action
  if (event.userTriggered !== true) {
    return {
      ok: false,
      code: 'MANUAL_TRIGGER_REQUIRED',
      message: 'AI Supplement requires explicit user action (Ask AI).',
    };
  }

  const flag = String(env.ENABLE_AI_SUPPLEMENT || 'true').trim().toLowerCase();
  if (flag === 'false' || flag === '0' || flag === 'off' || flag === 'no') {
    return {
      ok: false,
      code: 'AI_DISABLED',
      message: 'AI Supplement is disabled by server feature flag (ENABLE_AI_SUPPLEMENT=false).',
    };
  }

  const baseUrl = String(env.AI_BASE_URL || '').trim().replace(/\/+$/, '');
  const apiKey = String(env.AI_API_KEY || '').trim();
  const model = String(env.AI_MODEL || '').trim();
  if (!baseUrl || !model) {
    return {
      ok: false,
      code: 'AI_NOT_CONFIGURED',
      message: 'CloudBase AI_BASE_URL / AI_MODEL environment variables are not configured.',
    };
  }
  if (!apiKey && !/^https?:\/\/(127\.0\.0\.1|localhost)/i.test(baseUrl)) {
    return {
      ok: false,
      code: 'AI_KEY_MISSING',
      message: 'CloudBase AI_API_KEY environment variable is not configured.',
    };
  }

  const query = normalizeQuery(event.query);
  if (!query) {
    return { ok: false, code: 'EMPTY_QUERY', message: 'Query text is required.' };
  }

  const requestedTasks = Array.isArray(event.tasks) && event.tasks.length > 0
    ? event.tasks.filter((t) => Object.prototype.hasOwnProperty.call(ALLOWED_AI_TASKS, t))
    : ['term', 'context'];
  const tasks = requestedTasks.length > 0 ? requestedTasks : ['term', 'context'];

  const targetLang = event.targetLang || 'auto';
  const foreignLang = event.foreignTargetLang === 'ru' ? 'Russian (Русский)' : 'English';
  let explanationLang = 'Simplified Chinese (with concise English/Russian examples where helpful)';
  if (targetLang === 'ru') explanationLang = 'Russian (Русский) with Chinese/English cross-references where helpful';
  else if (targetLang === 'en') explanationLang = 'English with concise Chinese/Russian cross-references where helpful';
  else if (detectScript(query) === 'zh') explanationLang = `${foreignLang} and Simplified Chinese`;

  const taskInstructions = tasks.map((t) => `- "${t}": ${ALLOWED_AI_TASKS[t]}`).join('\n');
  const systemPrompt = [
    'You are a concise bilingual linguistic assistant for Hy-dictionary.',
    `Explain clearly in ${explanationLang}.`,
    'Return strict JSON only: {"summary":"1-line concise overview","sections":[{"key":"task_key","title":"Short Title","content":"Clear concise explanation"}]}.',
    'Never fabricate citations or pretend to be an official published dictionary.',
  ].join(' ');

  const userPrompt = [
    `Query: "${query}"`,
    event.context ? `Context: "${String(event.context).slice(0, 400)}"` : '',
    `Requested sections:\n${taskInstructions}`,
  ].filter(Boolean).join('\n');

  const controller = new AbortController();
  const timeoutMs = Number(env.AI_TIMEOUT_MS) || 35000;
  const timer = setTimeout(() => controller.abort(), timeoutMs);

  try {
    const endpoint = baseUrl.endsWith('/chat/completions') ? baseUrl : `${baseUrl}/chat/completions`;
    const headers = { 'Content-Type': 'application/json' };
    if (apiKey) headers.Authorization = `Bearer ${apiKey}`;

    const resp = await fetchImpl(endpoint, {
      method: 'POST',
      headers,
      signal: controller.signal,
      body: JSON.stringify({
        model,
        temperature: 0.2,
        max_tokens: 1200,
        messages: [
          { role: 'system', content: systemPrompt },
          { role: 'user', content: userPrompt },
        ],
      }),
    });

    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      const errMsg = (data && data.error && (data.error.message || data.error)) || `HTTP ${resp.status}`;
      return { ok: false, code: 'AI_HTTP_ERROR', message: String(errMsg) };
    }

    const content = extractMessageText(
      data && data.choices && data.choices[0] && data.choices[0].message
        ? data.choices[0].message.content
        : ''
    );
    const parsed = stripThinkAndParseJson(content);
    const sections = Array.isArray(parsed.sections) && parsed.sections.length > 0
      ? parsed.sections.map((s) => ({
          key: String(s.key || 'note'),
          title: String(s.title || 'Notes'),
          content: String(s.content || '').trim(),
        })).filter((s) => s.content)
      : [{ key: 'summary', title: 'Explanation', content: String(parsed.summary || content || '').trim() }];

    return {
      ok: true,
      query,
      model,
      summary: String(parsed.summary || '').trim(),
      sections,
      dataBoundary: 'ai_supplement',
      disclaimer: 'AI Supplement · Not dictionary text',
    };
  } catch (err) {
    const isAbort = err && err.name === 'AbortError';
    return {
      ok: false,
      code: isAbort ? 'AI_TIMEOUT' : 'AI_NETWORK_ERROR',
      message: isAbort ? 'AI request timed out.' : (err && err.message ? err.message : String(err)),
    };
  } finally {
    clearTimeout(timer);
  }
}

async function handleDictLookup(event = {}, deps = {}) {
  const action = String(event.action || 'lookup');
  const env = deps.env || process.env;

  if (action === 'health') {
    return {
      ok: true,
      service: 'dictLookup',
      collections: getCollectionConfigs(env).map((c) => c.name),
      aiFeatureEnabled: isAiEnabled(env),
      message: 'CloudBase dictLookup ready',
    };
  }

  if (action === 'ai_supplement') {
    return runManualAiSupplement(event, deps);
  }

  return runDictionaryLookup(event.query, deps);
}

module.exports = {
  normalizeQuery,
  englishInflectionCandidates,
  phrasePrefixCandidates,
  parseEcdictPosLines,
  formatRecord,
  isAiEnabled,
  runDictionaryLookup,
  runManualAiSupplement,
  handleDictLookup,
};
