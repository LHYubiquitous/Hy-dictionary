/**
 * Shared language detection, routing, inflection, tokenization, and sentence helpers.
 * Pure CommonJS module — runs identically in WeChat Mini Program and Node tests.
 */

const IRREGULAR_EN = {
  was: 'be', were: 'be', been: 'be', am: 'be', is: 'be', are: 'be',
  went: 'go', gone: 'go', goes: 'go',
  ran: 'run',
  did: 'do', done: 'do', does: 'do',
  had: 'have', has: 'have',
  made: 'make',
  took: 'take', taken: 'take',
  gave: 'give', given: 'give',
  saw: 'see', seen: 'see',
  wrote: 'write', written: 'write',
  spoke: 'speak', spoken: 'speak',
  bought: 'buy', brought: 'bring', thought: 'think',
  caught: 'catch', taught: 'teach',
  found: 'find', kept: 'keep', left: 'leave', felt: 'feel',
  held: 'hold', built: 'build', sent: 'send', spent: 'spend',
  began: 'begin', begun: 'begin',
  broke: 'break', broken: 'break',
  chose: 'choose', chosen: 'choose',
  drove: 'drive', driven: 'drive',
  fell: 'fall', fallen: 'fall',
  flew: 'fly', flown: 'fly',
  forgot: 'forget', forgotten: 'forget',
  got: 'get', gotten: 'get',
  grew: 'grow', grown: 'grow',
  knew: 'know', known: 'know',
  paid: 'pay', said: 'say', sold: 'sell',
  stood: 'stand', understood: 'understand',
  won: 'win', wore: 'wear', worn: 'wear',
  better: 'good', best: 'good',
  worse: 'bad', worst: 'bad',
  children: 'child', men: 'man', women: 'woman',
  mice: 'mouse', teeth: 'tooth', feet: 'foot',
  indices: 'index', matrices: 'matrix', analyses: 'analysis',
};

const ABBREVIATIONS = new Set([
  'mr', 'mrs', 'ms', 'dr', 'prof', 'sr', 'jr', 'st', 'vs', 'etc',
  'fig', 'no', 'vol', 'pp', 'al', 'eg', 'ie', 'e.g', 'i.e', 'u.s', 'u.k',
]);

function normalizeQuery(text) {
  return String(text || '')
    .replace(/\r\n?/g, '\n')
    .replace(/[ \t]+/g, ' ')
    .trim();
}

function detectScript(text) {
  const s = String(text || '');
  let cjk = 0;
  let cyrillic = 0;
  let latin = 0;

  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if (
      (code >= 0x4e00 && code <= 0x9fff) ||
      (code >= 0x3400 && code <= 0x4dbf)
    ) {
      cjk += 1;
    } else if (code >= 0x0400 && code <= 0x04ff) {
      cyrillic += 1;
    } else if (
      (code >= 0x41 && code <= 0x5a) ||
      (code >= 0x61 && code <= 0x7a) ||
      (code >= 0xc0 && code <= 0x024f)
    ) {
      latin += 1;
    }
  }

  const total = cjk + cyrillic + latin;
  if (total === 0) return 'other';
  if (cyrillic >= cjk && cyrillic >= latin && cyrillic > 0) return 'ru';
  if (cjk > 0 && cjk * 2 >= latin) return 'zh';
  if (latin > 0) return 'en';
  return 'other';
}

function resolveLangPair(text, targetLang = 'auto', foreignTargetLang = 'en') {
  const detected = detectScript(text);
  const sourceLang = detected === 'other' ? 'en' : detected;
  const preferredForeign = foreignTargetLang === 'ru' ? 'ru' : 'en';

  if (targetLang === 'zh' || targetLang === 'en' || targetLang === 'ru') {
    return { sourceLang, targetLang, detected };
  }

  if (sourceLang === 'zh') {
    return { sourceLang: 'zh', targetLang: preferredForeign, detected };
  }
  if (sourceLang === 'ru') {
    return { sourceLang: 'ru', targetLang: 'zh', detected };
  }
  return { sourceLang: 'en', targetLang: 'zh', detected };
}

function isSentenceQuery(text, mode = 'auto') {
  const normalized = normalizeQuery(text);
  if (!normalized) return false;
  if (mode === 'word') return false;
  if (mode === 'sentence') return true;

  if (normalized.includes('\n')) return true;

  const hasSentencePunct = /[.!?。！？;；,，]/.test(normalized);
  const script = detectScript(normalized);

  if (script === 'zh') {
    const cjkChars = (normalized.match(/[\u3400-\u9fff]/g) || []).length;
    if (cjkChars >= 8) return true;
    if (hasSentencePunct && normalized.length >= 6) return true;
    return false;
  }

  const words = normalized.split(/\s+/).filter(Boolean);
  if (words.length >= 4) return true;
  if (hasSentencePunct && words.length >= 2) return true;
  return false;
}

function englishInflectionCandidates(word) {
  const lower = String(word || '').trim().toLowerCase();
  if (!lower || !/^[a-z'-]+$/.test(lower)) return [];

  const out = [];
  const push = (w) => {
    if (w && w !== lower && !out.includes(w)) out.push(w);
  };

  if (IRREGULAR_EN[lower]) {
    push(IRREGULAR_EN[lower]);
  }

  if (lower.endsWith('ies') && lower.length > 4) {
    push(`${lower.slice(0, -3)}y`);
  }
  if (lower.endsWith('ied') && lower.length > 4) {
    push(`${lower.slice(0, -3)}y`);
  }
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
  if (lower.endsWith('er') && lower.length > 4) {
    push(lower.slice(0, -2));
    push(`${lower.slice(0, -2)}e`);
  }
  if (lower.endsWith('est') && lower.length > 5) {
    push(lower.slice(0, -3));
    push(`${lower.slice(0, -3)}e`);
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
    if (v && v.toLowerCase() !== cleaned.toLowerCase() && !out.includes(v)) {
      out.push(v);
    }
  };

  // First-word lemmatized full phrase (e.g. "backed out of" -> "back out of")
  const firstLemmas = englishInflectionCandidates(words[0]);
  for (const lemma of firstLemmas) {
    push([lemma, ...words.slice(1)].join(' '));
  }

  // Multi-word prefixes only (>= 2 words) to avoid single-word false positives
  for (let len = words.length - 1; len >= 2; len -= 1) {
    const slice = words.slice(0, len);
    push(slice.join(' '));
    for (const lemma of firstLemmas) {
      push([lemma, ...slice.slice(1)].join(' '));
    }
  }

  return out;
}

function tokenizeForLookup(text) {
  const input = String(text || '');
  if (!input) return [];

  const tokens = [];
  const regex = /([A-Za-zÀ-ÖØ-öø-ÿ]+(?:['’-][A-Za-zÀ-ÖØ-öø-ÿ]+)*|[\u0400-\u04FF]+(?:-[\u0400-\u04FF]+)*|[\u3400-\u9FFF]+|[^\sA-Za-zÀ-ÖØ-öø-ÿ\u0400-\u04FF\u3400-\u9FFF]+|\s+)/g;
  let match;
  let id = 0;

  while ((match = regex.exec(input)) !== null) {
    const piece = match[0];
    const isWord = /^[A-Za-zÀ-ÖØ-öø-ÿ\u0400-\u04FF\u3400-\u9FFF]/.test(piece);
    tokens.push({
      id: id += 1,
      text: piece,
      lookupWord: isWord ? piece.replace(/’/g, "'") : '',
      clickable: isWord,
    });
  }

  return tokens;
}

function splitLineSentences(line) {
  const trimmed = line.trim();
  if (!trimmed) return [];

  const sentences = [];
  let start = 0;

  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i];
    const isCjkEnd = ch === '。' || ch === '！' || ch === '？';
    const isAsciiEnd = ch === '.' || ch === '!' || ch === '?';
    if (!isCjkEnd && !isAsciiEnd) continue;

    if (isAsciiEnd) {
      const next = trimmed[i + 1];
      if (next && !/\s|["'”’)\]]/.test(next)) continue;

      if (ch === '.') {
        const before = trimmed.slice(start, i);
        const lastWordMatch = before.match(/([A-Za-z.]+)$/);
        if (lastWordMatch) {
          const token = lastWordMatch[1].toLowerCase().replace(/^\.+/, '');
          if (ABBREVIATIONS.has(token) || token.length === 1) continue;
        }
        // Avoid splitting decimal numbers like 3.14
        if (i > 0 && /\d/.test(trimmed[i - 1]) && next && /\d/.test(next)) continue;
      }
    }

    let end = i + 1;
    while (end < trimmed.length && /["'”’)\]]/.test(trimmed[end])) {
      end += 1;
    }

    const part = trimmed.slice(start, end).trim();
    if (part) sentences.push(part);

    while (end < trimmed.length && /\s/.test(trimmed[end])) {
      end += 1;
    }
    start = end;
    i = end - 1;
  }

  if (start < trimmed.length) {
    const tail = trimmed.slice(start).trim();
    if (tail) sentences.push(tail);
  }

  return sentences.length > 0 ? sentences : [trimmed];
}

function splitIntoSegments(text) {
  const normalized = String(text || '').replace(/\r\n?/g, '\n');
  const lines = normalized.split('\n');
  const segments = [];

  for (let li = 0; li < lines.length; li += 1) {
    const rawLine = lines[li];
    const trimmed = rawLine.trim();
    if (!trimmed) continue;

    const prefixMatch = trimmed.match(/^((?:[-*•·▪▸]|(?:\d{1,3}[.)])|(?:\([a-zA-Z0-9]+\)))\s+)(.*)$/);
    const prefix = prefixMatch ? prefixMatch[1] : '';
    const body = prefixMatch ? prefixMatch[2].trim() : trimmed;
    if (!body) continue;

    const parts = splitLineSentences(body);
    parts.forEach((part, idx) => {
      segments.push({
        prefix: idx === 0 ? prefix : '',
        source: part,
        lineBreak: idx === parts.length - 1,
      });
    });
  }

  return segments;
}

function langLabel(code) {
  switch (code) {
    case 'zh': return '中文';
    case 'en': return 'English';
    case 'ru': return 'Русский';
    case 'auto': return 'Auto';
    default: return String(code || 'Auto');
  }
}

function formatRelativeTime(timestamp, now = Date.now()) {
  const diffSec = Math.max(0, Math.floor((now - Number(timestamp || 0)) / 1000));
  if (diffSec < 60) return 'just now';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  if (diffSec < 86400 * 7) return `${Math.floor(diffSec / 86400)}d ago`;
  const d = new Date(timestamp);
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  return `${mm}-${dd}`;
}

module.exports = {
  normalizeQuery,
  detectScript,
  resolveLangPair,
  isSentenceQuery,
  englishInflectionCandidates,
  phrasePrefixCandidates,
  tokenizeForLookup,
  splitIntoSegments,
  langLabel,
  formatRelativeTime,
};
