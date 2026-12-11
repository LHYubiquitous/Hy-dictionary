/**
 * Pure core logic for translateText cloud function (EN / RU / ZH).
 * Supports DeepL API, Tencent Cloud TMT (TC3-HMAC-SHA256), MyMemory, and OpenAI-compatible AI.
 * API keys are read strictly from CloudBase environment variables (never hardcoded).
 */

const crypto = require('crypto');
const { getDefaultFetch } = require('./httpFetch');

const MAX_TEXT_CHARS = 8000;
const ABBREVIATIONS = new Set([
  'mr', 'mrs', 'ms', 'dr', 'prof', 'sr', 'jr', 'st', 'vs', 'etc',
  'fig', 'no', 'vol', 'pp', 'al', 'eg', 'ie', 'e.g', 'i.e', 'u.s', 'u.k',
]);

function detectScript(text) {
  const s = String(text || '');
  let cjk = 0;
  let cyrillic = 0;
  let latin = 0;
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if ((code >= 0x4e00 && code <= 0x9fff) || (code >= 0x3400 && code <= 0x4dbf)) cjk += 1;
    else if (code >= 0x0400 && code <= 0x04ff) cyrillic += 1;
    else if ((code >= 0x41 && code <= 0x5a) || (code >= 0x61 && code <= 0x7a) || (code >= 0xc0 && code <= 0x024f)) latin += 1;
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
        const m = before.match(/([A-Za-z.]+)$/);
        if (m) {
          const tok = m[1].toLowerCase().replace(/^\.+/, '');
          if (ABBREVIATIONS.has(tok) || tok.length === 1) continue;
        }
        if (i > 0 && /\d/.test(trimmed[i - 1]) && next && /\d/.test(next)) continue;
      }
    }

    let end = i + 1;
    while (end < trimmed.length && /["'”’)\]]/.test(trimmed[end])) end += 1;
    const part = trimmed.slice(start, end).trim();
    if (part) sentences.push(part);
    while (end < trimmed.length && /\s/.test(trimmed[end])) end += 1;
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
  const lines = String(text || '').replace(/\r\n?/g, '\n').split('\n');
  const segments = [];
  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;
    const m = trimmed.match(/^((?:[-*•·▪▸]|(?:\d{1,3}[.)])|(?:\([a-zA-Z0-9]+\)))\s+)(.*)$/);
    const prefix = m ? m[1] : '';
    const body = m ? m[2].trim() : trimmed;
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

function mapDeepLLang(code) {
  if (code === 'zh') return 'ZH';
  if (code === 'ru') return 'RU';
  return 'EN';
}

function mapMyMemoryLang(code) {
  if (code === 'zh') return 'zh-CN';
  if (code === 'ru') return 'ru';
  return 'en';
}

function langEnglishName(code) {
  if (code === 'zh') return 'Simplified Chinese';
  if (code === 'ru') return 'Russian (Русский)';
  return 'English';
}

async function fetchWithTimeout(fetchImpl, url, options, timeoutMs) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetchImpl(url, Object.assign({}, options, { signal: controller.signal }));
  } finally {
    clearTimeout(timer);
  }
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

function clampUtf8Bytes(str, maxBytes) {
  const input = String(str || '');
  if (Buffer.byteLength(input, 'utf8') <= maxBytes) return input;
  let bytes = 0;
  let end = 0;
  for (const ch of input) {
    const chBytes = Buffer.byteLength(ch, 'utf8');
    if (bytes + chBytes > maxBytes) break;
    bytes += chBytes;
    end += ch.length;
  }
  return input.slice(0, end);
}

async function translateWithDeepL(segments, { sourceLang, targetLang, detected, env, fetchImpl, timeoutMs }) {
  const apiKey = String(env.DEEPL_API_KEY || '').trim();
  if (!apiKey) throw new Error('DEEPL_API_KEY is not configured');

  const isFree = apiKey.endsWith(':fx');
  const endpoint = String(env.DEEPL_BASE_URL || (isFree ? 'https://api-free.deepl.com/v2/translate' : 'https://api.deepl.com/v2/translate')).trim();

  const body = {
    text: segments.map((s) => s.source),
    target_lang: mapDeepLLang(targetLang),
  };
  if (detected && detected !== 'other' && sourceLang && sourceLang !== targetLang) {
    body.source_lang = mapDeepLLang(sourceLang);
  }

  const resp = await fetchWithTimeout(fetchImpl, endpoint, {
    method: 'POST',
    headers: {
      Authorization: `DeepL-Auth-Key ${apiKey}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(body),
  }, timeoutMs);

  const data = await resp.json().catch(() => ({}));
  if (!resp.ok) {
    throw new Error((data && data.message) || `DeepL HTTP ${resp.status}`);
  }
  const list = Array.isArray(data.translations) ? data.translations : [];
  if (list.length !== segments.length) {
    throw new Error('DeepL returned mismatched segment count');
  }
  return list.map((item) => String(item.text || '').trim());
}

function sha256Hex(str) {
  return crypto.createHash('sha256').update(str, 'utf8').digest('hex');
}

function hmacSha256(key, msg, encoding) {
  const h = crypto.createHmac('sha256', key).update(msg, 'utf8');
  return encoding ? h.digest(encoding) : h.digest();
}

function buildTencentTc3Headers({ secretId, secretKey, payloadStr, timestamp, region }) {
  const service = 'tmt';
  const host = 'tmt.tencentcloudapi.com';
  const action = 'TextTranslateBatch';
  const version = '2018-03-21';
  const date = new Date(timestamp * 1000).toISOString().slice(0, 10);

  const canonicalHeaders = `content-type:application/json; charset=utf-8\nhost:${host}\nx-tc-action:${action.toLowerCase()}\n`;
  const signedHeaders = 'content-type;host;x-tc-action';
  const canonicalRequest = [
    'POST',
    '/',
    '',
    canonicalHeaders,
    signedHeaders,
    sha256Hex(payloadStr),
  ].join('\n');

  const credentialScope = `${date}/${service}/tc3_request`;
  const stringToSign = [
    'TC3-HMAC-SHA256',
    String(timestamp),
    credentialScope,
    sha256Hex(canonicalRequest),
  ].join('\n');

  const secretDate = hmacSha256(`TC3${secretKey}`, date);
  const secretService = hmacSha256(secretDate, service);
  const secretSigning = hmacSha256(secretService, 'tc3_request');
  const signature = hmacSha256(secretSigning, stringToSign, 'hex');

  return {
    Authorization: `TC3-HMAC-SHA256 Credential=${secretId}/${credentialScope}, SignedHeaders=${signedHeaders}, Signature=${signature}`,
    'Content-Type': 'application/json; charset=utf-8',
    Host: host,
    'X-TC-Action': action,
    'X-TC-Version': version,
    'X-TC-Timestamp': String(timestamp),
    'X-TC-Region': region || 'ap-guangzhou',
  };
}

async function translateWithTencentTmt(segments, { sourceLang, targetLang, env, fetchImpl, timeoutMs, nowSec }) {
  const secretId = String(env.TENCENT_SECRET_ID || '').trim();
  const secretKey = String(env.TENCENT_SECRET_KEY || '').trim();
  if (!secretId || !secretKey) {
    throw new Error('TENCENT_SECRET_ID / TENCENT_SECRET_KEY are not configured');
  }

  const region = String(env.TENCENT_REGION || 'ap-guangzhou').trim();
  const payloadStr = JSON.stringify({
    Source: sourceLang || 'auto',
    Target: targetLang,
    ProjectId: Number(env.TENCENT_PROJECT_ID || 0),
    SourceTextList: segments.map((s) => s.source),
  });

  const timestamp = nowSec || Math.floor(Date.now() / 1000);
  const headers = buildTencentTc3Headers({ secretId, secretKey, payloadStr, timestamp, region });

  const resp = await fetchWithTimeout(fetchImpl, 'https://tmt.tencentcloudapi.com/', {
    method: 'POST',
    headers,
    body: payloadStr,
  }, timeoutMs);

  const data = await resp.json().catch(() => ({}));
  if (!resp.ok || (data && data.Response && data.Response.Error)) {
    const errMsg = data && data.Response && data.Response.Error
      ? `${data.Response.Error.Code}: ${data.Response.Error.Message}`
      : `Tencent TMT HTTP ${resp.status}`;
    throw new Error(errMsg);
  }
  const list = data && data.Response && Array.isArray(data.Response.TargetTextList)
    ? data.Response.TargetTextList
    : [];
  if (list.length !== segments.length) {
    throw new Error('Tencent TMT returned mismatched segment count');
  }
  return list.map((t) => String(t || '').trim());
}

async function translateWithMyMemory(segments, { sourceLang, targetLang, env, fetchImpl, timeoutMs }) {
  const langpair = `${mapMyMemoryLang(sourceLang)}|${mapMyMemoryLang(targetLang)}`;
  const email = String(env.MYMEMORY_EMAIL || '').trim();
  const results = [];

  for (const seg of segments) {
    const params = new URLSearchParams({
      q: clampUtf8Bytes(seg.source, 480),
      langpair,
    });
    if (email) params.set('de', email);

    const url = `https://api.mymemory.translated.net/get?${params.toString()}`;
    const resp = await fetchWithTimeout(fetchImpl, url, { method: 'GET' }, timeoutMs);
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(`MyMemory HTTP ${resp.status}`);
    }
    if (Number(data.responseStatus) && Number(data.responseStatus) !== 200) {
      throw new Error(data.responseDetails || `MyMemory error ${data.responseStatus}`);
    }
    const translated = data && data.responseData && data.responseData.translatedText
      ? String(data.responseData.translatedText).trim()
      : '';
    if (!translated) throw new Error('MyMemory returned empty translation');
    results.push(translated);
  }
  return results;
}

async function translateWithAi(segments, { sourceLang, targetLang, env, fetchImpl, timeoutMs }) {
  const flag = String(env.ENABLE_AI_TRANSLATE || env.ENABLE_AI_SUPPLEMENT || 'true').trim().toLowerCase();
  if (flag === 'false' || flag === '0' || flag === 'off' || flag === 'no') {
    throw new Error('AI translation is disabled by feature flag');
  }
  const baseUrl = String(env.AI_BASE_URL || '').trim().replace(/\/+$/, '');
  const apiKey = String(env.AI_API_KEY || '').trim();
  const model = String(env.AI_MODEL || '').trim();
  if (!baseUrl || !model) {
    throw new Error('AI_BASE_URL / AI_MODEL are not configured');
  }
  if (!apiKey && !/^https?:\/\/(127\.0\.0\.1|localhost)/i.test(baseUrl)) {
    throw new Error('AI_API_KEY is not configured');
  }

  const endpoint = baseUrl.endsWith('/chat/completions') ? baseUrl : `${baseUrl}/chat/completions`;
  const headers = { 'Content-Type': 'application/json' };
  if (apiKey) headers.Authorization = `Bearer ${apiKey}`;

  const systemPrompt = [
    `You are a professional translator translating from ${langEnglishName(sourceLang)} to ${langEnglishName(targetLang)}.`,
    'Translate each numbered input item accurately and naturally without adding explanations.',
    `Return ONLY strict JSON: {"translations":["..."]} with exactly ${segments.length} string(s) matching input order.`,
  ].join(' ');

  const resp = await fetchWithTimeout(fetchImpl, endpoint, {
    method: 'POST',
    headers,
    body: JSON.stringify({
      model,
      temperature: 0.1,
      max_tokens: 2048,
      messages: [
        { role: 'system', content: systemPrompt },
        { role: 'user', content: JSON.stringify({ items: segments.map((s) => s.source) }) },
      ],
    }),
  }, timeoutMs);

  const data = await resp.json().catch(() => ({}));
  if (!resp.ok) {
    const errMsg = (data && data.error && (data.error.message || data.error)) || `AI HTTP ${resp.status}`;
    throw new Error(String(errMsg));
  }

  const content = extractMessageText(
    data && data.choices && data.choices[0] && data.choices[0].message
      ? data.choices[0].message.content
      : ''
  ).replace(/<think>[\s\S]*?<\/think>/gi, '').trim();

  const fenced = content.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenced ? fenced[1].trim() : content;
  const start = candidate.indexOf('{');
  const end = candidate.lastIndexOf('}');
  if (start !== -1 && end > start) {
    const parsed = JSON.parse(candidate.slice(start, end + 1));
    if (parsed && Array.isArray(parsed.translations) && parsed.translations.length === segments.length) {
      return parsed.translations.map((t) => String(t || '').trim());
    }
  }
  if (segments.length === 1 && content) {
    return [content];
  }
  throw new Error('AI translation returned malformed JSON');
}

function buildProviderOrder(requestedProvider, env) {
  const req = String(requestedProvider || 'auto').trim().toLowerCase();
  if (['deepl', 'tmt', 'mymemory', 'ai'].includes(req)) {
    return [req];
  }
  const order = [];
  if (String(env.DEEPL_API_KEY || '').trim()) order.push('deepl');
  if (String(env.TENCENT_SECRET_ID || '').trim() && String(env.TENCENT_SECRET_KEY || '').trim()) order.push('tmt');
  order.push('mymemory');
  if (String(env.AI_BASE_URL || '').trim() && String(env.AI_MODEL || '').trim()) order.push('ai');
  return order;
}

function formatFullTranslation(translatedSegments) {
  const lines = [];
  let current = '';
  translatedSegments.forEach((seg) => {
    const piece = `${seg.prefix || ''}${seg.translation}`;
    current = current ? `${current} ${piece}` : piece;
    if (seg.lineBreak) {
      lines.push(current);
      current = '';
    }
  });
  if (current) lines.push(current);
  return lines.join('\n');
}

async function handleTranslateText(event = {}, deps = {}) {
  const env = deps.env || process.env;
  const fetchImpl = deps.fetchImpl || getDefaultFetch();
  const timeoutMs = Number(env.TRANSLATE_TIMEOUT_MS) || 20000;

  const rawText = String(event.text || '').trim();
  if (!rawText) {
    return { ok: false, code: 'EMPTY_TEXT', message: 'Text to translate is empty.' };
  }
  if (rawText.length > MAX_TEXT_CHARS) {
    return { ok: false, code: 'TEXT_TOO_LONG', message: `Text exceeds ${MAX_TEXT_CHARS} character limit.` };
  }

  const { sourceLang, targetLang, detected } = resolveLangPair(
    rawText,
    event.targetLang || 'auto',
    event.foreignTargetLang || 'en'
  );

  const segments = splitIntoSegments(rawText);
  if (segments.length === 0) {
    return { ok: false, code: 'EMPTY_TEXT', message: 'No translatable text found.' };
  }

  if (sourceLang === targetLang) {
    const passthrough = segments.map((s) => Object.assign({}, s, { translation: s.source }));
    return {
      ok: true,
      provider: 'passthrough',
      sourceLang,
      targetLang,
      detectedLang: detected,
      segments: passthrough,
      fullTranslation: formatFullTranslation(passthrough),
      dataBoundary: 'machine_translation',
    };
  }

  const providerOrder = buildProviderOrder(event.provider, env);
  const errors = [];

  for (const provider of providerOrder) {
    try {
      let translations;
      const ctx = { sourceLang, targetLang, detected, env, fetchImpl, timeoutMs, nowSec: deps.nowSec };
      if (provider === 'deepl') translations = await translateWithDeepL(segments, ctx);
      else if (provider === 'tmt') translations = await translateWithTencentTmt(segments, ctx);
      else if (provider === 'mymemory') translations = await translateWithMyMemory(segments, ctx);
      else if (provider === 'ai') translations = await translateWithAi(segments, ctx);
      else continue;

      const merged = segments.map((seg, idx) => ({
        prefix: seg.prefix,
        source: seg.source,
        translation: translations[idx] || '',
        lineBreak: seg.lineBreak,
      }));

      return {
        ok: true,
        provider,
        sourceLang,
        targetLang,
        detectedLang: detected,
        segments: merged,
        fullTranslation: formatFullTranslation(merged),
        dataBoundary: provider === 'ai' ? 'ai_translation' : 'machine_translation',
      };
    } catch (err) {
      errors.push(`${provider}: ${err && err.message ? err.message : String(err)}`);
    }
  }

  return {
    ok: false,
    code: 'ALL_PROVIDERS_FAILED',
    sourceLang,
    targetLang,
    message: errors.join(' | ') || 'Translation failed.',
  };
}

module.exports = {
  detectScript,
  resolveLangPair,
  splitIntoSegments,
  mapDeepLLang,
  mapMyMemoryLang,
  clampUtf8Bytes,
  buildTencentTc3Headers,
  buildProviderOrder,
  handleTranslateText,
};
