/**
 * Local storage helpers for search history, saved vocabulary, and user preferences.
 * Supports dependency-injected storage backend for deterministic Node unit testing.
 */

const KEYS = {
  HISTORY: 'hy_mp_history_v1',
  VOCAB: 'hy_mp_vocab_v1',
  SETTINGS: 'hy_mp_settings_v1',
};

const DEFAULT_SETTINGS = {
  targetLang: 'auto', // 'auto' | 'zh' | 'en' | 'ru'
  foreignTargetLang: 'en', // 'en' | 'ru' (used when input is Chinese in auto mode)
  provider: 'auto', // 'auto' | 'deepl' | 'tmt' | 'mymemory' | 'ai'
  fontSize: 'md', // 'sm' | 'md' | 'lg'
  cloudEnvId: '',
  aiEnabled: true, // Manual-only AI supplement visibility (never auto-triggered)
  photoTargetLang: 'auto', // 'auto' | 'zh' | 'en' | 'ru'
  photoDisplayMode: 'bilingual', // 'bilingual' | 'source' | 'translation'
  historyLimit: 100,
};

function createDefaultBackend() {
  const mem = new Map();
  if (typeof wx !== 'undefined' && typeof wx.getStorageSync === 'function') {
    return {
      get(key) {
        try {
          const val = wx.getStorageSync(key);
          return val === '' || val === undefined ? null : val;
        } catch (_err) {
          return null;
        }
      },
      set(key, value) {
        try {
          wx.setStorageSync(key, value);
        } catch (_err) {
          // Ignore storage quota errors cleanly
        }
      },
    };
  }
  return {
    get(key) {
      return mem.has(key) ? mem.get(key) : null;
    },
    set(key, value) {
      mem.set(key, value);
    },
  };
}

function createStorage(backend = createDefaultBackend()) {
  function getSettings() {
    const raw = backend.get(KEYS.SETTINGS);
    const parsed = raw && typeof raw === 'object' ? raw : {};
    return Object.assign({}, DEFAULT_SETTINGS, parsed);
  }

  function saveSettings(partial) {
    const next = Object.assign({}, getSettings(), partial || {});
    if (!['auto', 'zh', 'en', 'ru'].includes(next.targetLang)) next.targetLang = 'auto';
    if (!['en', 'ru'].includes(next.foreignTargetLang)) next.foreignTargetLang = 'en';
    if (!['auto', 'deepl', 'tmt', 'mymemory', 'ai'].includes(next.provider)) next.provider = 'auto';
    if (!['sm', 'md', 'lg'].includes(next.fontSize)) next.fontSize = 'md';
    if (!['auto', 'zh', 'en', 'ru'].includes(next.photoTargetLang)) next.photoTargetLang = 'auto';
    if (!['bilingual', 'source', 'translation'].includes(next.photoDisplayMode)) {
      next.photoDisplayMode = 'bilingual';
    }
    next.historyLimit = Math.max(10, Math.min(500, Number(next.historyLimit) || 100));
    next.cloudEnvId = String(next.cloudEnvId || '').trim();
    next.aiEnabled = Boolean(next.aiEnabled);
    backend.set(KEYS.SETTINGS, next);
    return next;
  }

  function getHistory() {
    const raw = backend.get(KEYS.HISTORY);
    return Array.isArray(raw) ? raw : [];
  }

  function addHistory(entry, now = Date.now()) {
    const query = String(entry && entry.query ? entry.query : entry || '').trim();
    if (!query) return getHistory();

    const summary = typeof entry === 'object' && entry && entry.summary
      ? String(entry.summary).slice(0, 120)
      : '';
    const lang = typeof entry === 'object' && entry && entry.lang ? String(entry.lang) : '';
    const kind = typeof entry === 'object' && entry && entry.kind ? String(entry.kind) : 'word';

    const limit = getSettings().historyLimit;
    const normalizedKey = query.toLowerCase();
    const list = getHistory().filter((item) => String(item.query || '').toLowerCase() !== normalizedKey);
    list.unshift({
      query,
      summary,
      lang,
      kind,
      timestamp: now,
    });
    const trimmed = list.slice(0, limit);
    backend.set(KEYS.HISTORY, trimmed);
    return trimmed;
  }

  function removeHistory(query) {
    const target = String(query || '').trim().toLowerCase();
    const next = getHistory().filter((item) => String(item.query || '').toLowerCase() !== target);
    backend.set(KEYS.HISTORY, next);
    return next;
  }

  function clearHistory() {
    backend.set(KEYS.HISTORY, []);
    return [];
  }

  function getVocabulary() {
    const raw = backend.get(KEYS.VOCAB);
    return Array.isArray(raw) ? raw : [];
  }

  function isSavedWord(headword) {
    const key = String(headword || '').trim().toLowerCase();
    if (!key) return false;
    return getVocabulary().some((item) => String(item.headword || '').toLowerCase() === key);
  }

  function toggleVocabulary(item, now = Date.now()) {
    const headword = String(item && item.headword ? item.headword : item || '').trim();
    if (!headword) return { saved: false, list: getVocabulary() };

    const key = headword.toLowerCase();
    const current = getVocabulary();
    const exists = current.some((v) => String(v.headword || '').toLowerCase() === key);

    let next;
    let saved;
    if (exists) {
      next = current.filter((v) => String(v.headword || '').toLowerCase() !== key);
      saved = false;
    } else {
      next = [
        {
          headword,
          phonetic: item && item.phonetic ? String(item.phonetic) : '',
          brief: item && item.brief ? String(item.brief).slice(0, 160) : '',
          source: item && item.source ? String(item.source) : '',
          lang: item && item.lang ? String(item.lang) : '',
          savedAt: now,
        },
        ...current,
      ].slice(0, 500);
      saved = true;
    }

    backend.set(KEYS.VOCAB, next);
    return { saved, list: next };
  }

  function removeVocabulary(headword) {
    const key = String(headword || '').trim().toLowerCase();
    const next = getVocabulary().filter((v) => String(v.headword || '').toLowerCase() !== key);
    backend.set(KEYS.VOCAB, next);
    return next;
  }

  return {
    KEYS,
    DEFAULT_SETTINGS,
    getSettings,
    saveSettings,
    getHistory,
    addHistory,
    removeHistory,
    clearHistory,
    getVocabulary,
    isSavedWord,
    toggleVocabulary,
    removeVocabulary,
  };
}

const defaultInstance = createStorage();
defaultInstance.createStorage = createStorage;

module.exports = defaultInstance;
