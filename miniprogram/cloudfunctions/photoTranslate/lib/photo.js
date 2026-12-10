/**
 * Pure core logic for photoTranslate cloud function.
 * Accepts compressed image via CloudBase fileID or base64, invokes server-side VLM,
 * and returns structured bilingual segments for EN / RU / ZH photos.
 */

const { getDefaultFetch } = require('./httpFetch');

const MAX_BASE64_BYTES = Math.floor(5.5 * 1024 * 1024);
const ALLOWED_MIMES = new Set(['image/jpeg', 'image/jpg', 'image/png', 'image/webp']);
const VALID_KINDS = new Set(['heading', 'list', 'paragraph', 'caption', 'code']);

function normalizeMime(mime) {
  const clean = String(mime || 'image/jpeg').trim().toLowerCase();
  if (clean === 'image/jpg') return 'image/jpeg';
  return ALLOWED_MIMES.has(clean) ? clean : 'image/jpeg';
}

function stripDataUrlPrefix(b64) {
  const str = String(b64 || '').trim();
  const m = str.match(/^data:(image\/[a-zA-Z0-9.+-]+);base64,([\s\S]+)$/);
  if (m) {
    return { mimeType: normalizeMime(m[1]), base64: m[2].replace(/\s+/g, '') };
  }
  return { mimeType: null, base64: str.replace(/\s+/g, '') };
}

function targetInstruction(targetLang, foreignTargetLang) {
  if (targetLang === 'zh') {
    return 'Translate every recognized text segment into natural Simplified Chinese (简体中文).';
  }
  if (targetLang === 'en') {
    return 'Translate every recognized text segment into natural English.';
  }
  if (targetLang === 'ru') {
    return 'Translate every recognized text segment into natural Russian (Русский).';
  }
  const foreignName = foreignTargetLang === 'ru' ? 'Russian (Русский)' : 'English';
  return `Auto-detect the primary language in the image: if it is English, Russian, or another foreign language, translate into Simplified Chinese; if it is Chinese, translate into ${foreignName}.`;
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

function extractVlmPayload(rawText) {
  const cleaned = extractMessageText(rawText)
    .replace(/<think>[\s\S]*?<\/think>/gi, '')
    .trim();

  const fenced = cleaned.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenced ? fenced[1].trim() : cleaned;
  const start = candidate.indexOf('{');
  const end = candidate.lastIndexOf('}');
  if (start === -1 || end <= start) {
    throw new Error('VLM response did not contain a valid JSON object');
  }

  const parsed = JSON.parse(candidate.slice(start, end + 1));
  if (!parsed || typeof parsed !== 'object') {
    throw new Error('VLM JSON payload is invalid');
  }

  const rawSegments = Array.isArray(parsed.segments) ? parsed.segments : [];
  const segments = rawSegments
    .map((seg) => {
      const source = String((seg && seg.source) || '').trim();
      const translation = String((seg && seg.translation) || '').trim();
      if (!source && !translation) return null;
      const rawKind = String((seg && seg.kind) || 'paragraph').trim().toLowerCase();
      return {
        kind: VALID_KINDS.has(rawKind) ? rawKind : 'paragraph',
        prefix: String((seg && seg.prefix) || ''),
        source,
        translation,
        lineBreak: seg && seg.line_break === false ? false : true,
      };
    })
    .filter(Boolean);

  return {
    detectedLang: String(parsed.detected_lang || parsed.detectedLang || 'auto').trim().toLowerCase() || 'auto',
    segments,
  };
}

async function resolveImageDataUrl(event, { downloadFile }) {
  const rawBase64 = String(event.imageBase64 || '').trim();
  if (rawBase64) {
    const parsed = stripDataUrlPrefix(rawBase64);
    if (!parsed.base64) {
      throw new Error('Empty imageBase64 payload');
    }
    if (Buffer.byteLength(parsed.base64, 'utf8') > MAX_BASE64_BYTES) {
      throw new Error('Image payload exceeds maximum size limit (4 MB)');
    }
    const mime = parsed.mimeType || normalizeMime(event.mimeType);
    return `data:${mime};base64,${parsed.base64}`;
  }

  const fileID = String(event.fileID || '').trim();
  if (fileID) {
    if (typeof downloadFile !== 'function') {
      throw new Error('CloudBase downloadFile handler unavailable');
    }
    const downloaded = await downloadFile({ fileID });
    const buf = downloaded && downloaded.fileContent;
    if (!buf || !Buffer.isBuffer(buf) || buf.length === 0) {
      throw new Error('Downloaded cloud file is empty');
    }
    const b64 = buf.toString('base64');
    if (Buffer.byteLength(b64, 'utf8') > MAX_BASE64_BYTES) {
      throw new Error('Downloaded image exceeds maximum size limit (4 MB)');
    }
    const mime = normalizeMime(event.mimeType);
    return `data:${mime};base64,${b64}`;
  }

  throw new Error('Either imageBase64 or fileID is required');
}

async function handlePhotoTranslate(event = {}, deps = {}) {
  const env = deps.env || process.env;
  const fetchImpl = deps.fetchImpl || getDefaultFetch();
  const downloadFile = deps.downloadFile;
  const deleteFile = deps.deleteFile;

  let timer = null;
  try {
    const flag = String(env.ENABLE_PHOTO_VLM || 'true').trim().toLowerCase();
    if (flag === 'false' || flag === '0' || flag === 'off' || flag === 'no') {
      return {
        ok: false,
        code: 'PHOTO_VLM_DISABLED',
        message: 'Photo VLM translation is disabled by server feature flag (ENABLE_PHOTO_VLM=false).',
      };
    }

    const baseUrl = String(env.VLM_BASE_URL || env.AI_BASE_URL || '').trim().replace(/\/+$/, '');
    const apiKey = String(env.VLM_API_KEY || env.AI_API_KEY || '').trim();
    const model = String(env.VLM_MODEL || env.AI_MODEL || '').trim();

    if (!baseUrl || !model) {
      return {
        ok: false,
        code: 'VLM_NOT_CONFIGURED',
        message: 'CloudBase VLM_BASE_URL/AI_BASE_URL and VLM_MODEL/AI_MODEL are not configured.',
      };
    }
    if (!apiKey && !/^https?:\/\/(127\.0\.0\.1|localhost)/i.test(baseUrl)) {
      return {
        ok: false,
        code: 'VLM_KEY_MISSING',
        message: 'CloudBase VLM_API_KEY/AI_API_KEY is not configured.',
      };
    }

    let dataUrl;
    try {
      dataUrl = await resolveImageDataUrl(event, { downloadFile });
    } catch (err) {
      return {
        ok: false,
        code: 'INVALID_IMAGE',
        message: err && err.message ? err.message : String(err),
      };
    }

    const targetLang = ['auto', 'zh', 'en', 'ru'].includes(event.targetLang) ? event.targetLang : 'auto';
    const foreignTargetLang = event.foreignTargetLang === 'ru' ? 'ru' : 'en';

    const systemPrompt = [
      'You are an accurate multilingual OCR and translation assistant for Hy-dictionary (supporting English, Russian/Cyrillic, and Chinese).',
      'Extract all readable text from the image in natural reading order, preserving headings, list prefixes, and paragraphs.',
      targetInstruction(targetLang, foreignTargetLang),
      'Return ONLY strict JSON with no extra commentary:',
      '{"detected_lang":"en|ru|zh|mixed","segments":[{"kind":"heading|list|paragraph|caption|code","prefix":"","source":"exact source text","translation":"translated text","line_break":true}]}',
      'If no readable text exists in the image, return {"detected_lang":"none","segments":[]}.',
    ].join(' ');

    const controller = new AbortController();
    const timeoutMs = Number(env.VLM_TIMEOUT_MS) || 45000;
    timer = setTimeout(() => controller.abort(), timeoutMs);

    const endpoint = baseUrl.endsWith('/chat/completions') ? baseUrl : `${baseUrl}/chat/completions`;
    const headers = { 'Content-Type': 'application/json' };
    if (apiKey) headers.Authorization = `Bearer ${apiKey}`;

    const resp = await fetchImpl(endpoint, {
      method: 'POST',
      headers,
      signal: controller.signal,
      body: JSON.stringify({
        model,
        temperature: 0.1,
        max_tokens: 3000,
        messages: [
          { role: 'system', content: systemPrompt },
          {
            role: 'user',
            content: [
              { type: 'text', text: 'Extract and translate all legible text in this image into structured JSON segments.' },
              { type: 'image_url', image_url: { url: dataUrl } },
            ],
          },
        ],
      }),
    });

    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      const errMsg = (data && data.error && (data.error.message || data.error)) || `VLM HTTP ${resp.status}`;
      return { ok: false, code: 'VLM_HTTP_ERROR', message: String(errMsg) };
    }

    const content = extractMessageText(
      data && data.choices && data.choices[0] && data.choices[0].message
        ? data.choices[0].message.content
        : ''
    );
    const extracted = extractVlmPayload(content);

    const sourceText = extracted.segments.map((s) => `${s.prefix}${s.source}`).join('\n');
    const translationText = extracted.segments.map((s) => `${s.prefix}${s.translation}`).join('\n');

    return {
      ok: true,
      provider: 'vlm',
      model,
      detectedLang: extracted.detectedLang,
      targetLang,
      segments: extracted.segments,
      sourceText,
      translationText,
      dataBoundary: 'vlm_photo_translation',
    };
  } catch (err) {
    const isAbort = err && err.name === 'AbortError';
    return {
      ok: false,
      code: isAbort ? 'VLM_TIMEOUT' : 'VLM_PARSE_OR_NETWORK_ERROR',
      message: isAbort ? 'Photo translation timed out.' : (err && err.message ? err.message : String(err)),
    };
  } finally {
    if (timer) clearTimeout(timer);
    if (event.fileID && event.cleanupTempFile && typeof deleteFile === 'function') {
      try {
        await deleteFile({ fileList: [event.fileID] });
      } catch (_err) {
        // Best-effort cleanup of transient uploaded image
      }
    }
  }
}

module.exports = {
  MAX_BASE64_BYTES,
  normalizeMime,
  stripDataUrlPrefix,
  extractVlmPayload,
  handlePhotoTranslate,
};
