/**
 * CloudBase client bridge with automatic offline starter_sample.json fallback.
 * Guardrail: ZERO direct third-party HTTP calls (wx.request) from client code;
 * all network translation / OCR / AI runs exclusively through CloudBase functions.
 */

const lang = require('./lang');
const storage = require('./storage');
const starterData = require('../data/starter_sample.json');

const STARTER_INDEX = new Map();
(starterData.entries || []).forEach((entry) => {
  const key = String(entry.headword || '').trim().toLowerCase();
  if (key) STARTER_INDEX.set(key, entry);
});

function buildRawText(entry) {
  if (entry.rawText) return entry.rawText;
  const lines = [entry.headword];
  if (Array.isArray(entry.phonetics) && entry.phonetics.length > 0) {
    lines.push(entry.phonetics.map((p) => `${p.region ? `${p.region} ` : ''}${p.ipa}`).join('  '));
  }
  if (Array.isArray(entry.posGroups)) {
    entry.posGroups.forEach((group) => {
      if (group.pos) lines.push(`[${group.pos}]`);
      (group.senses || []).forEach((s, idx) => {
        const parts = [`${idx + 1}.`];
        if (s.zh) parts.push(s.zh);
        if (s.en) parts.push(s.en);
        lines.push(parts.join(' '));
        if (s.exampleEn) lines.push(`   e.g. ${s.exampleEn}`);
        if (s.exampleZh) lines.push(`        ${s.exampleZh}`);
      });
    });
  }
  if (entry.exchange) lines.push(`Forms: ${entry.exchange}`);
  lines.push(`Source: ${entry.source || 'Starter Sample'} (${entry.license || 'MIT'})`);
  return lines.join('\n');
}

function formatStarterHit(entry, matchKind, matchedFrom) {
  return {
    headword: entry.headword,
    lang: entry.lang || lang.detectScript(entry.headword),
    phonetics: Array.isArray(entry.phonetics) ? entry.phonetics : [],
    tags: Array.isArray(entry.tags) ? entry.tags : [],
    exchange: entry.exchange || '',
    posGroups: Array.isArray(entry.posGroups) ? entry.posGroups : [],
    rawText: buildRawText(entry),
    source: entry.source || 'Hy-Core Starter Sample',
    license: entry.license || 'MIT',
    matchKind,
    matchedFrom: matchedFrom || entry.headword,
    dataBoundary: 'dictionary',
  };
}

function lookupOfflineStarter(query) {
  const normalized = lang.normalizeQuery(query);
  if (!normalized) {
    return {
      ok: true,
      mode: 'offline_starter',
      query: '',
      hits: [],
      hasExactHit: false,
      aiFeatureEnabled: false,
      notice: '',
    };
  }

  const hits = [];
  const seen = new Set();
  const addHit = (entry, matchKind, matchedFrom) => {
    const k = entry.headword.toLowerCase();
    if (seen.has(k)) return;
    seen.add(k);
    hits.push(formatStarterHit(entry, matchKind, matchedFrom));
  };

  const lower = normalized.toLowerCase();
  if (STARTER_INDEX.has(lower)) {
    addHit(STARTER_INDEX.get(lower), 'exact', normalized);
  }

  if (hits.length === 0 && !lower.includes(' ')) {
    const candidates = lang.englishInflectionCandidates(lower);
    for (const cand of candidates) {
      if (STARTER_INDEX.has(cand)) {
        addHit(STARTER_INDEX.get(cand), 'inflection', normalized);
      }
    }
  }

  if (hits.length === 0 && lower.includes(' ')) {
    const prefixes = lang.phrasePrefixCandidates(normalized);
    for (const pref of prefixes) {
      if (STARTER_INDEX.has(pref.toLowerCase())) {
        addHit(STARTER_INDEX.get(pref.toLowerCase()), 'phrase_fallback', normalized);
      }
    }
  }

  const hasExactHit = hits.some((h) => h.matchKind === 'exact' || h.matchKind === 'inflection');

  return {
    ok: true,
    mode: 'offline_starter',
    query: normalized,
    hits,
    hasExactHit,
    aiFeatureEnabled: true,
    notice: 'Offline starter sample active (connect CloudBase for full ECDICT / CC-CEDICT).',
  };
}

function getCloudEnvConfig() {
  const settings = storage.getSettings();
  const env = String(settings.cloudEnvId || '').trim();
  return env ? { env } : undefined;
}

function callCloudFunction(name, data) {
  return new Promise((resolve, reject) => {
    if (typeof wx === 'undefined' || !wx.cloud || typeof wx.cloud.callFunction !== 'function') {
      reject(new Error('CloudBase unavailable in current runtime'));
      return;
    }
    const opts = {
      name,
      data,
      success(res) {
        resolve(res && res.result ? res.result : {});
      },
      fail(err) {
        const msg = err && (err.errMsg || err.message) ? (err.errMsg || err.message) : String(err);
        reject(new Error(msg));
      },
    };
    const config = getCloudEnvConfig();
    if (config) opts.config = config;
    wx.cloud.callFunction(opts);
  });
}

function uploadTempPhoto(filePath) {
  return new Promise((resolve, reject) => {
    if (typeof wx === 'undefined' || !wx.cloud || typeof wx.cloud.uploadFile !== 'function') {
      reject(new Error('CloudBase uploadFile unavailable'));
      return;
    }
    const rand = Math.random().toString(36).slice(2, 8);
    const opts = {
      cloudPath: `hy-photo-tmp/${Date.now()}-${rand}.jpg`,
      filePath,
      success(res) {
        if (res && res.fileID) resolve(res.fileID);
        else reject(new Error('CloudBase uploadFile returned empty fileID'));
      },
      fail(err) {
        const msg = err && (err.errMsg || err.message) ? (err.errMsg || err.message) : String(err);
        reject(new Error(msg));
      },
    };
    const config = getCloudEnvConfig();
    if (config) opts.config = config;
    wx.cloud.uploadFile(opts);
  });
}

async function lookupDictionary(query) {
  const normalized = lang.normalizeQuery(query);
  if (!normalized) {
    return { ok: true, mode: 'empty', query: '', hits: [], hasExactHit: false };
  }

  try {
    const res = await callCloudFunction('dictLookup', {
      action: 'lookup',
      query: normalized,
    });
    if (res && res.ok && Array.isArray(res.hits) && res.hits.length > 0) {
      return Object.assign({ mode: 'cloud' }, res);
    }
    // If cloud DB is empty or hasn't been seeded yet, supplement with offline starter sample
    const offline = lookupOfflineStarter(normalized);
    if (offline.hits.length > 0) {
      return Object.assign({}, offline, {
        mode: res && res.ok ? 'cloud_plus_starter' : 'offline_starter',
        aiFeatureEnabled: res && typeof res.aiFeatureEnabled === 'boolean' ? res.aiFeatureEnabled : true,
        notice: res && res.ok
          ? 'Shown from offline starter sample (import ECDICT/CC-CEDICT into Cloud DB for full coverage).'
          : offline.notice,
      });
    }
    return Object.assign({ mode: 'cloud', hits: [], hasExactHit: false }, res);
  } catch (err) {
    const offline = lookupOfflineStarter(normalized);
    offline.cloudError = err.message;
    return offline;
  }
}

/**
 * Manual-only AI Supplement (D-03).
 * Must ONLY be invoked directly from an explicit user tap on "Ask AI".
 */
async function requestAiSupplement({ query, tasks, targetLang, foreignTargetLang, context }) {
  return callCloudFunction('dictLookup', {
    action: 'ai_supplement',
    userTriggered: true,
    query: lang.normalizeQuery(query),
    tasks: Array.isArray(tasks) && tasks.length > 0 ? tasks : ['term', 'context'],
    targetLang: targetLang || 'auto',
    foreignTargetLang: foreignTargetLang || 'en',
    context: context || '',
  });
}

async function translateText({ text, targetLang, foreignTargetLang, provider }) {
  return callCloudFunction('translateText', {
    text: String(text || ''),
    targetLang: targetLang || 'auto',
    foreignTargetLang: foreignTargetLang || 'en',
    provider: provider || 'auto',
  });
}

async function translatePhoto({ fileID, imageBase64, mimeType, targetLang, foreignTargetLang, cleanupTempFile }) {
  return callCloudFunction('photoTranslate', {
    fileID: fileID || '',
    imageBase64: imageBase64 || '',
    mimeType: mimeType || 'image/jpeg',
    targetLang: targetLang || 'auto',
    foreignTargetLang: foreignTargetLang || 'en',
    cleanupTempFile: Boolean(cleanupTempFile),
  });
}

async function checkCloudHealth() {
  try {
    const res = await callCloudFunction('dictLookup', { action: 'health' });
    return {
      ok: Boolean(res && res.ok),
      aiFeatureEnabled: Boolean(res && res.aiFeatureEnabled),
      collections: (res && res.collections) || [],
      message: (res && res.message) || 'CloudBase connected',
    };
  } catch (err) {
    return {
      ok: false,
      aiFeatureEnabled: false,
      collections: [],
      message: err.message || 'CloudBase unavailable',
    };
  }
}

module.exports = {
  STARTER_INDEX,
  lookupOfflineStarter,
  lookupDictionary,
  requestAiSupplement,
  translateText,
  uploadTempPhoto,
  translatePhoto,
  checkCloudHealth,
};
