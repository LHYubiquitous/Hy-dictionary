const lang = require('../../utils/lang');
const storage = require('../../utils/storage');
const cloud = require('../../utils/cloud');

const TARGET_LANG_OPTIONS = [
  { value: 'auto', label: 'Auto (EN/RU ↔ ZH)', shortLabel: 'Auto' },
  { value: 'zh', label: '→ 中文 (Chinese)', shortLabel: '→ 中文' },
  { value: 'en', label: '→ English', shortLabel: '→ EN' },
  { value: 'ru', label: '→ Русский (Russian)', shortLabel: '→ RU' },
];

const MODE_OPTIONS = [
  { value: 'auto', label: 'Auto' },
  { value: 'word', label: 'Word' },
  { value: 'sentence', label: 'Sentence' },
];

const QUICK_SAMPLES = [
  { label: 'run', query: 'run' },
  { label: 'back out of', query: 'back out of' },
  { label: 'ephemeral', query: 'ephemeral' },
  { label: 'словарь', query: 'словарь' },
  { label: 'алгоритм', query: 'алгоритм' },
  { label: '算法', query: '算法' },
  { label: 'EN sentence', query: 'She decided to back out of the deal.' },
  { label: 'RU sentence', query: 'Значение слова зависит от контекста.' },
];

const DEFAULT_AI_TASKS = [
  { key: 'term', label: 'Term 术语', selected: true },
  { key: 'context', label: 'Context 语境', selected: true },
  { key: 'synonyms', label: 'Synonyms 同义', selected: false },
  { key: 'etymology', label: 'Etymology 词源', selected: false },
  { key: 'sentence', label: 'Sentence 拆解', selected: false },
];

const INITIAL_SENSES_SHOWN = 4;

function decorateEntries(hits) {
  return (hits || []).map((hit, idx) => {
    const posGroups = (hit.posGroups || []).map((grp, gIdx) => {
      const senses = (Array.isArray(grp.senses) ? grp.senses : []).map((s, sIdx) =>
        Object.assign({ id: `s_${gIdx}_${sIdx}` }, s)
      );
      const hasMore = senses.length > INITIAL_SENSES_SHOWN;
      return {
        id: `g_${gIdx}_${grp.pos || 'def'}`,
        pos: grp.pos || 'def.',
        senses,
        visibleSenses: hasMore ? senses.slice(0, INITIAL_SENSES_SHOWN) : senses,
        expanded: !hasMore,
        hasMore,
      };
    });

    let matchBadge = '';
    if (hit.matchKind === 'inflection') {
      matchBadge = `Inflection of ${hit.matchedFrom || ''}`;
    } else if (hit.matchKind === 'phrase_fallback') {
      matchBadge = 'Phrase match';
    }

    return Object.assign({}, hit, {
      uid: `${hit.source || 'dict'}::${hit.headword || idx}::${idx}`,
      posGroups,
      matchBadge,
      showRaw: false,
      saved: storage.isSavedWord(hit.headword),
    });
  });
}

function decorateTranslation(res) {
  const segments = (res.segments || []).map((seg, idx) => ({
    id: `tseg_${idx}`,
    prefix: seg.prefix || '',
    source: seg.source || '',
    translation: seg.translation || '',
    lineBreak: seg.lineBreak !== false,
    tokens: lang.tokenizeForLookup(seg.source || ''),
  }));

  const providerMap = {
    deepl: 'DeepL API',
    tmt: 'Tencent TMT',
    mymemory: 'MyMemory',
    ai: 'AI Model',
    passthrough: 'Same Language',
  };

  return {
    provider: res.provider || 'auto',
    providerLabel: providerMap[res.provider] || res.provider || 'CloudBase',
    pairLabel: `${lang.langLabel(res.sourceLang)} → ${lang.langLabel(res.targetLang)}`,
    segments,
    fullTranslation: res.fullTranslation || segments.map((s) => s.translation).join('\n'),
    dataBoundary: res.dataBoundary === 'ai_translation' ? 'AI Translation' : 'Machine Translation',
  };
}

Page({
  data: {
    fontSize: 'md',
    query: '',
    searchMode: 'auto',
    modeOptions: MODE_OPTIONS,
    targetLangOptions: TARGET_LANG_OPTIONS,
    targetLangIndex: 0,
    quickSamples: QUICK_SAMPLES,
    statusHint: 'EN ↔ ZH · RU ↔ ZH · Offline starter ready',
    loading: false,
    hasSearched: false,
    errorMessage: '',
    noticeMessage: '',
    entries: [],
    translation: null,
    translationError: '',
    transViewMode: 'bilingual',
    showAiCard: true,
    aiTaskOptions: DEFAULT_AI_TASKS,
    aiLoading: false,
    aiError: '',
    aiResult: null,
  },

  _requestId: 0,
  _aiRequestId: 0,
  _serverAiEnabled: true,

  onLoad() {
    this.syncSettings();
  },

  onShow() {
    this.syncSettings();
    const app = getApp();
    if (app && typeof app.consumePendingLookup === 'function') {
      const pending = app.consumePendingLookup();
      if (pending) {
        this.setData({ query: pending, searchMode: 'auto' });
        this.runSearch(pending);
      }
    }
    // Refresh saved star states if user modified Vocabulary tab
    if (this.data.entries.length > 0) {
      const updated = this.data.entries.map((item) =>
        Object.assign({}, item, { saved: storage.isSavedWord(item.headword) })
      );
      this.setData({ entries: updated });
    }
  },

  syncSettings() {
    const settings = storage.getSettings();
    const idx = Math.max(0, TARGET_LANG_OPTIONS.findIndex((o) => o.value === settings.targetLang));
    this.setData({
      fontSize: settings.fontSize || 'md',
      targetLangIndex: idx,
      showAiCard: Boolean(settings.aiEnabled) && this._serverAiEnabled,
    });
  },

  onQueryInput(e) {
    this.setData({ query: e.detail.value });
  },

  onClearTap() {
    this._requestId += 1;
    this._aiRequestId += 1;
    this.setData({
      query: '',
      loading: false,
      hasSearched: false,
      errorMessage: '',
      noticeMessage: '',
      entries: [],
      translation: null,
      translationError: '',
      aiLoading: false,
      aiError: '',
      aiResult: null,
    });
  },

  onSelectMode(e) {
    const mode = e.currentTarget.dataset.mode;
    if (!mode || mode === this.data.searchMode) return;
    this.setData({ searchMode: mode });
    if (lang.normalizeQuery(this.data.query)) {
      this.runSearch(this.data.query);
    }
  },

  onTargetLangChange(e) {
    const idx = Number(e.detail.value) || 0;
    const chosen = TARGET_LANG_OPTIONS[idx] || TARGET_LANG_OPTIONS[0];
    storage.saveSettings({ targetLang: chosen.value });
    this.setData({ targetLangIndex: idx });
    if (lang.normalizeQuery(this.data.query)) {
      this.runSearch(this.data.query);
    }
  },

  onQuickSampleTap(e) {
    const q = e.currentTarget.dataset.query;
    if (!q) return;
    this.setData({ query: q, searchMode: 'auto' });
    this.runSearch(q);
  },

  onSearchTap() {
    this.runSearch(this.data.query);
  },

  async runSearch(rawQuery) {
    const q = lang.normalizeQuery(rawQuery);
    if (!q) {
      this.setData({ errorMessage: 'Enter a word, phrase, or sentence to look up.' });
      return;
    }

    const reqId = (this._requestId += 1);
    this._aiRequestId += 1;

    const settings = storage.getSettings();
    const isSentence = lang.isSentenceQuery(q, this.data.searchMode);
    const detected = lang.detectScript(q);

    this.setData({
      query: q,
      loading: true,
      hasSearched: true,
      errorMessage: '',
      noticeMessage: '',
      translationError: '',
      aiLoading: false,
      aiError: '',
      aiResult: null,
      statusHint: isSentence
        ? `Translating (${lang.langLabel(detected)})…`
        : `Looking up "${q}"…`,
    });

    try {
      let dictRes = { hits: [], hasExactHit: false, notice: '' };
      let transRes = null;
      let translationError = '';

      if (this.data.searchMode === 'sentence') {
        try {
          transRes = await cloud.translateText({
            text: q,
            targetLang: settings.targetLang,
            foreignTargetLang: settings.foreignTargetLang,
            provider: settings.provider,
          });
          if (!transRes || !transRes.ok) {
            translationError = (transRes && transRes.message) || 'Translation service unavailable';
            transRes = null;
          }
        } catch (err) {
          translationError = err.message || 'CloudBase translateText unavailable';
        }
      } else if (this.data.searchMode === 'word') {
        dictRes = await cloud.lookupDictionary(q);
      } else {
        // Auto mode: lookup dictionary first; if sentence OR multi-word without exact hit, also translate
        if (isSentence) {
          try {
            transRes = await cloud.translateText({
              text: q,
              targetLang: settings.targetLang,
              foreignTargetLang: settings.foreignTargetLang,
              provider: settings.provider,
            });
            if (!transRes || !transRes.ok) {
              translationError = (transRes && transRes.message) || 'Translation service unavailable';
              transRes = null;
            }
          } catch (err) {
            translationError = err.message || 'CloudBase translateText unavailable';
          }
        } else {
          dictRes = await cloud.lookupDictionary(q);
          const isMultiWord = q.includes(' ');
          const shouldAlsoTranslate = (!dictRes.hasExactHit && isMultiWord) || (dictRes.hits || []).length === 0;
          if (shouldAlsoTranslate) {
            try {
              const maybeTrans = await cloud.translateText({
                text: q,
                targetLang: settings.targetLang,
                foreignTargetLang: settings.foreignTargetLang,
                provider: settings.provider,
              });
              if (maybeTrans && maybeTrans.ok) {
                transRes = maybeTrans;
              } else if ((dictRes.hits || []).length === 0 && maybeTrans && maybeTrans.message) {
                translationError = maybeTrans.message;
              }
            } catch (err) {
              if ((dictRes.hits || []).length === 0) {
                translationError = err.message || 'Connect CloudBase for online sentence translation';
              }
            }
          }
        }
      }

      if (reqId !== this._requestId) return;

      const entries = decorateEntries(dictRes.hits || []);
      const decoratedTrans = transRes ? decorateTranslation(transRes) : null;
      if (typeof dictRes.aiFeatureEnabled === 'boolean') {
        this._serverAiEnabled = dictRes.aiFeatureEnabled;
      }
      const showAiCard = Boolean(settings.aiEnabled) && this._serverAiEnabled;

      const summary = decoratedTrans
        ? decoratedTrans.fullTranslation
        : (entries[0] && entries[0].posGroups[0] && entries[0].posGroups[0].senses[0]
            ? (entries[0].posGroups[0].senses[0].zh || entries[0].posGroups[0].senses[0].en || '')
            : '');

      storage.addHistory({
        query: q,
        summary,
        lang: detected,
        kind: isSentence ? 'sentence' : 'word',
      });

      const statusParts = [];
      if (entries.length > 0) statusParts.push(`${entries.length} dictionary hit${entries.length > 1 ? 's' : ''}`);
      if (decoratedTrans) statusParts.push(`translated (${decoratedTrans.pairLabel})`);
      if (statusParts.length === 0) statusParts.push('No local hit');

      this.setData({
        loading: false,
        entries,
        translation: decoratedTrans,
        translationError,
        noticeMessage: dictRes.notice || '',
        showAiCard,
        statusHint: statusParts.join(' · '),
      });
    } catch (err) {
      if (reqId !== this._requestId) return;
      this.setData({
        loading: false,
        errorMessage: err && err.message ? err.message : String(err),
        statusHint: 'Lookup failed',
      });
    }
  },

  onTransViewChange(e) {
    const mode = e.currentTarget.dataset.mode;
    if (mode === 'bilingual' || mode === 'merged') {
      this.setData({ transViewMode: mode });
    }
  },

  onTapLookupWord(e) {
    const word = e.currentTarget.dataset.word;
    if (!word) return;
    this.setData({ query: word, searchMode: 'word' });
    this.runSearch(word);
  },

  onCopyTranslation() {
    if (!this.data.translation) return;
    const text = this.data.transViewMode === 'bilingual'
      ? this.data.translation.segments.map((s) => `${s.prefix}${s.source}\n${s.prefix}${s.translation}`).join('\n\n')
      : this.data.translation.fullTranslation;
    wx.setClipboardData({
      data: text,
      success() {
        wx.showToast({ title: 'Copied', icon: 'success' });
      },
    });
  },

  onToggleSaveEntry(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const entry = this.data.entries[idx];
    if (!entry) return;
    const firstSense = entry.posGroups[0] && entry.posGroups[0].senses[0];
    const brief = firstSense ? (firstSense.zh || firstSense.en || '') : '';
    const phonetic = entry.phonetics[0] ? entry.phonetics[0].ipa : '';

    const { saved } = storage.toggleVocabulary({
      headword: entry.headword,
      phonetic,
      brief,
      source: entry.source,
      lang: entry.lang,
    });

    this.setData({ [`entries[${idx}].saved`]: saved });
    wx.showToast({ title: saved ? 'Saved to Vocabulary' : 'Removed', icon: 'none' });
  },

  onToggleRawEntry(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const entry = this.data.entries[idx];
    if (!entry) return;
    this.setData({ [`entries[${idx}].showRaw`]: !entry.showRaw });
  },

  onExpandGroup(e) {
    const eIdx = Number(e.currentTarget.dataset.entry);
    const gIdx = Number(e.currentTarget.dataset.group);
    const entry = this.data.entries[eIdx];
    if (!entry || !entry.posGroups[gIdx]) return;
    const senses = entry.posGroups[gIdx].senses;
    this.setData({
      [`entries[${eIdx}].posGroups[${gIdx}].visibleSenses`]: senses,
      [`entries[${eIdx}].posGroups[${gIdx}].expanded`]: true,
      [`entries[${eIdx}].posGroups[${gIdx}].hasMore`]: false,
    });
  },

  onToggleAiTask(e) {
    const key = e.currentTarget.dataset.key;
    const next = this.data.aiTaskOptions.map((item) =>
      item.key === key ? Object.assign({}, item, { selected: !item.selected }) : item
    );
    if (!next.some((item) => item.selected)) {
      wx.showToast({ title: 'Select at least one task', icon: 'none' });
      return;
    }
    this.setData({ aiTaskOptions: next });
  },

  /**
   * Manual-only AI Supplement trigger (D-03).
   */
  async onAskAi() {
    const q = lang.normalizeQuery(this.data.query);
    if (!q || this.data.aiLoading) return;

    const aiReqId = (this._aiRequestId += 1);
    const settings = storage.getSettings();
    const tasks = this.data.aiTaskOptions.filter((t) => t.selected).map((t) => t.key);

    this.setData({
      aiLoading: true,
      aiError: '',
      aiResult: null,
    });

    try {
      const res = await cloud.requestAiSupplement({
        query: q,
        tasks,
        targetLang: settings.targetLang,
        foreignTargetLang: settings.foreignTargetLang,
      });
      if (aiReqId !== this._aiRequestId) return;

      if (!res || !res.ok) {
        this.setData({
          aiLoading: false,
          aiError: (res && res.message) || 'AI Supplement unavailable (configure CloudBase AI env vars).',
        });
        return;
      }

      const decoratedAi = Object.assign({}, res, {
        sections: (res.sections || []).map((s, idx) => Object.assign({ uid: `${s.key || 'sec'}_${idx}` }, s)),
      });

      this.setData({
        aiLoading: false,
        aiResult: decoratedAi,
      });
    } catch (err) {
      if (aiReqId !== this._aiRequestId) return;
      this.setData({
        aiLoading: false,
        aiError: err && err.message ? err.message : 'Failed to reach CloudBase AI function.',
      });
    }
  },

  onCopyAiResult() {
    const res = this.data.aiResult;
    if (!res) return;
    const lines = [];
    if (res.summary) lines.push(res.summary);
    (res.sections || []).forEach((s) => {
      lines.push(`\n${s.title}\n${s.content}`);
    });
    lines.push(`\n[${res.disclaimer || 'AI Supplement · Not dictionary text'}]`);
    wx.setClipboardData({
      data: lines.join('\n').trim(),
      success() {
        wx.showToast({ title: 'Copied', icon: 'success' });
      },
    });
  },
});
