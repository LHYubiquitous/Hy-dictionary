const lang = require('../../utils/lang');
const storage = require('../../utils/storage');
const cloud = require('../../utils/cloud');

const TARGET_LANG_OPTIONS = [
  { value: 'auto', label: 'Auto (EN/RU ↔ ZH)', shortLabel: 'Auto' },
  { value: 'zh', label: '→ 中文 (Chinese)', shortLabel: '→ 中文' },
  { value: 'en', label: '→ English', shortLabel: '→ EN' },
  { value: 'ru', label: '→ Русский (Russian)', shortLabel: '→ RU' },
];

const DISPLAY_MODE_OPTIONS = [
  { value: 'bilingual', label: 'Bilingual' },
  { value: 'source', label: 'Source' },
  { value: 'translation', label: 'Translation' },
];

const MAX_EDGE_PX = 1280;
const JPEG_QUALITY = 0.72;
// CloudBase callFunction payload cap is ~1 MB; switch to cloud.uploadFile above 450 KB base64
const INLINE_BASE64_LIMIT_BYTES = 450 * 1024;

Page({
  data: {
    fontSize: 'md',
    targetLangOptions: TARGET_LANG_OPTIONS,
    targetLangIndex: 0,
    displayModeOptions: DISPLAY_MODE_OPTIONS,
    displayMode: 'bilingual',
    imagePath: '',
    imageMeta: '',
    loading: false,
    statusText: '',
    errorMessage: '',
    result: null,
    quickLookup: {
      visible: false,
      word: '',
      phonetic: '',
      loading: false,
      entry: null,
      senses: [],
      saved: false,
    },
  },

  _compressedTempPath: '',
  _compressedBase64: '',
  _compressedMime: 'image/jpeg',
  _reqId: 0,
  _lookupReqId: 0,

  onLoad() {
    this.syncSettings();
  },

  onShow() {
    this.syncSettings();
  },

  syncSettings() {
    const settings = storage.getSettings();
    const idx = Math.max(0, TARGET_LANG_OPTIONS.findIndex((o) => o.value === settings.photoTargetLang));
    this.setData({
      fontSize: settings.fontSize || 'md',
      targetLangIndex: idx,
      displayMode: settings.photoDisplayMode || 'bilingual',
    });
  },

  onTakePhoto() {
    this.pickMedia(['camera']);
  },

  onChooseAlbum() {
    this.pickMedia(['album']);
  },

  pickMedia(sourceType) {
    wx.chooseMedia({
      count: 1,
      mediaType: ['image'],
      sourceType,
      sizeType: ['compressed'],
      success: (res) => {
        const file = res && res.tempFiles && res.tempFiles[0];
        if (!file || !file.tempFilePath) return;
        this.processAndAutoTranslate(file.tempFilePath);
      },
      fail: (err) => {
        if (err && String(err.errMsg || '').includes('cancel')) return;
        this.setData({ errorMessage: (err && err.errMsg) || 'Could not access camera or album.' });
      },
    });
  },

  async processAndAutoTranslate(tempFilePath) {
    const reqId = (this._reqId += 1);
    this._compressedTempPath = '';
    this._compressedBase64 = '';

    this.setData({
      imagePath: tempFilePath,
      imageMeta: 'Compressing image…',
      loading: true,
      statusText: 'Compressing…',
      errorMessage: '',
      result: null,
    });

    try {
      const compressed = await this.compressImageToBase64(tempFilePath);
      if (reqId !== this._reqId) return;

      this._compressedTempPath = compressed.tempFilePath || tempFilePath;
      this._compressedBase64 = compressed.base64;
      this._compressedMime = compressed.mimeType;
      const kb = Math.max(1, Math.round((compressed.base64.length * 3) / 4 / 1024));
      this.setData({
        imageMeta: `${compressed.width ? `${compressed.width}×${compressed.height} · ` : ''}${kb} KB`,
      });

      // Auto-translate immediately on upload / capture
      await this.runPhotoTranslate(reqId);
    } catch (err) {
      if (reqId !== this._reqId) return;
      this.setData({
        loading: false,
        statusText: 'Failed',
        errorMessage: err && err.message ? err.message : String(err),
      });
    }
  },

  compressImageToBase64(filePath) {
    return new Promise((resolve, reject) => {
      wx.getImageInfo({
        src: filePath,
        success: (info) => {
          const origW = info.width || 1000;
          const origH = info.height || 1000;
          const scale = Math.min(1, MAX_EDGE_PX / Math.max(origW, origH));
          const targetW = Math.max(1, Math.round(origW * scale));
          const targetH = Math.max(1, Math.round(origH * scale));

          const query = wx.createSelectorQuery().in(this);
          query
            .select('#photoCompressCanvas')
            .fields({ node: true, size: true })
            .exec((res) => {
              const canvas = res && res[0] && res[0].node;
              if (!canvas) {
                this.fallbackCompress(filePath, targetW, targetH).then(resolve).catch(reject);
                return;
              }
              try {
                canvas.width = targetW;
                canvas.height = targetH;
                const ctx = canvas.getContext('2d');
                const img = canvas.createImage();
                img.onload = () => {
                  ctx.clearRect(0, 0, targetW, targetH);
                  ctx.drawImage(img, 0, 0, targetW, targetH);
                  wx.canvasToTempFilePath({
                    canvas,
                    destWidth: targetW,
                    destHeight: targetH,
                    fileType: 'jpg',
                    quality: JPEG_QUALITY,
                    success: (out) => {
                      this.readFileBase64(out.tempFilePath)
                        .then((base64) => resolve({
                          tempFilePath: out.tempFilePath,
                          base64,
                          mimeType: 'image/jpeg',
                          width: targetW,
                          height: targetH,
                        }))
                        .catch(() => this.fallbackCompress(filePath, targetW, targetH).then(resolve).catch(reject));
                    },
                    fail: () => {
                      this.fallbackCompress(filePath, targetW, targetH).then(resolve).catch(reject);
                    },
                  });
                };
                img.onerror = () => {
                  this.fallbackCompress(filePath, targetW, targetH).then(resolve).catch(reject);
                };
                img.src = filePath;
              } catch (_err) {
                this.fallbackCompress(filePath, targetW, targetH).then(resolve).catch(reject);
              }
            });
        },
        fail: () => {
          this.fallbackCompress(filePath, 0, 0).then(resolve).catch(reject);
        },
      });
    });
  },

  inferMimeFromPath(path) {
    const lower = String(path || '').toLowerCase();
    if (lower.endsWith('.png')) return 'image/png';
    if (lower.endsWith('.webp')) return 'image/webp';
    return 'image/jpeg';
  },

  fallbackCompress(filePath, width, height) {
    return new Promise((resolve, reject) => {
      const doneRead = (path) => {
        this.readFileBase64(path)
          .then((base64) => resolve({
            tempFilePath: path,
            base64,
            mimeType: this.inferMimeFromPath(path),
            width,
            height,
          }))
          .catch(reject);
      };
      if (typeof wx.compressImage === 'function') {
        wx.compressImage({
          src: filePath,
          quality: 75,
          success: (res) => doneRead(res.tempFilePath || filePath),
          fail: () => doneRead(filePath),
        });
      } else {
        doneRead(filePath);
      }
    });
  },

  readFileBase64(filePath) {
    return new Promise((resolve, reject) => {
      const fs = wx.getFileSystemManager();
      fs.readFile({
        filePath,
        encoding: 'base64',
        success: (res) => resolve(res.data || ''),
        fail: (err) => reject(new Error((err && err.errMsg) || 'Failed to read image bytes')),
      });
    });
  },

  async runPhotoTranslate(existingReqId) {
    if (!this._compressedBase64 && !this._compressedTempPath) return;
    const reqId = existingReqId || (this._reqId += 1);
    const settings = storage.getSettings();
    const chosenLang = (TARGET_LANG_OPTIONS[this.data.targetLangIndex] || TARGET_LANG_OPTIONS[0]).value;

    this.setData({
      loading: true,
      statusText: 'Translating photo…',
      errorMessage: '',
    });

    try {
      let payload;
      if (this._compressedBase64 && this._compressedBase64.length <= INLINE_BASE64_LIMIT_BYTES) {
        payload = {
          imageBase64: this._compressedBase64,
          mimeType: this._compressedMime,
          targetLang: chosenLang,
          foreignTargetLang: settings.foreignTargetLang,
        };
      } else {
        this.setData({ statusText: 'Uploading photo…' });
        const fileID = await cloud.uploadTempPhoto(this._compressedTempPath || this.data.imagePath);
        if (reqId !== this._reqId) return;
        this.setData({ statusText: 'Translating photo…' });
        payload = {
          fileID,
          mimeType: this._compressedMime,
          targetLang: chosenLang,
          foreignTargetLang: settings.foreignTargetLang,
          cleanupTempFile: true,
        };
      }

      const res = await cloud.translatePhoto(payload);

      if (reqId !== this._reqId) return;

      if (!res || !res.ok) {
        this.setData({
          loading: false,
          statusText: 'Error',
          errorMessage: (res && res.message) || 'Photo translation failed (configure CloudBase VLM env vars).',
        });
        return;
      }

      const segments = (res.segments || []).map((seg, idx) => ({
        id: `pseg_${idx}`,
        kind: seg.kind || 'paragraph',
        prefix: seg.prefix || '',
        source: seg.source || '',
        translation: seg.translation || '',
        tokens: lang.tokenizeForLookup(seg.source || ''),
      }));

      const langMeta = `${lang.langLabel(res.detectedLang || 'auto')} → ${lang.langLabel(chosenLang)}`;

      this.setData({
        loading: false,
        statusText: `${segments.length} block${segments.length === 1 ? '' : 's'} translated`,
        result: {
          model: res.model || 'VLM',
          detectedLang: res.detectedLang || 'auto',
          langMeta,
          segments,
          sourceText: res.sourceText || segments.map((s) => `${s.prefix}${s.source}`).join('\n'),
          translationText: res.translationText || segments.map((s) => `${s.prefix}${s.translation}`).join('\n'),
        },
      });
    } catch (err) {
      if (reqId !== this._reqId) return;
      this.setData({
        loading: false,
        statusText: 'Offline',
        errorMessage: (err && err.message) || 'CloudBase photoTranslate unavailable.',
      });
    }
  },

  onTargetLangChange(e) {
    const idx = Number(e.detail.value) || 0;
    const chosen = TARGET_LANG_OPTIONS[idx] || TARGET_LANG_OPTIONS[0];
    storage.saveSettings({ photoTargetLang: chosen.value });
    this.setData({ targetLangIndex: idx });
    // Auto-refresh immediately on target language switch when a photo is loaded
    if (this._compressedBase64 || this._compressedTempPath) {
      this.runPhotoTranslate();
    }
  },

  onDisplayModeChange(e) {
    const mode = e.currentTarget.dataset.mode;
    if (!['bilingual', 'source', 'translation'].includes(mode)) return;
    storage.saveSettings({ photoDisplayMode: mode });
    this.setData({ displayMode: mode });
  },

  onClearPhoto() {
    this._reqId += 1;
    this._compressedTempPath = '';
    this._compressedBase64 = '';
    this.setData({
      imagePath: '',
      imageMeta: '',
      loading: false,
      statusText: '',
      errorMessage: '',
      result: null,
    });
  },

  onPreviewImage() {
    if (!this.data.imagePath) return;
    wx.previewImage({ urls: [this.data.imagePath] });
  },

  formatCopyText(type) {
    const res = this.data.result;
    if (!res) return '';
    if (type === 'source') return res.sourceText;
    if (type === 'translation') return res.translationText;
    return res.segments
      .map((s) => `${s.prefix}${s.source}\n${s.prefix}${s.translation}`)
      .join('\n\n');
  },

  onCopyResult() {
    const text = this.formatCopyText(this.data.displayMode);
    if (!text) return;
    wx.setClipboardData({
      data: text,
      success() {
        wx.showToast({ title: 'Copied', icon: 'success' });
      },
    });
  },

  onCopySpecific(e) {
    const type = e.currentTarget.dataset.type || 'bilingual';
    const text = this.formatCopyText(type);
    if (!text) return;
    wx.setClipboardData({
      data: text,
      success() {
        wx.showToast({ title: `Copied ${type}`, icon: 'success' });
      },
    });
  },

  async onTapWord(e) {
    const word = String(e.currentTarget.dataset.word || '').trim();
    if (!word) return;

    const lookupId = (this._lookupReqId += 1);
    this.setData({
      quickLookup: {
        visible: true,
        word,
        phonetic: '',
        loading: true,
        entry: null,
        senses: [],
        saved: storage.isSavedWord(word),
      },
    });

    let res;
    try {
      res = await cloud.lookupDictionary(word);
    } catch (_err) {
      res = { hits: [] };
    }
    if (lookupId !== this._lookupReqId) return;

    const entry = res && Array.isArray(res.hits) && res.hits[0] ? res.hits[0] : null;
    const senses = [];
    if (entry && Array.isArray(entry.posGroups)) {
      let sCount = 0;
      entry.posGroups.forEach((grp) => {
        (grp.senses || []).slice(0, 2).forEach((s) => {
          const text = [s.zh, s.en].filter(Boolean).join(' · ');
          if (text) senses.push({ id: `qs_${sCount += 1}`, pos: grp.pos || '', text });
        });
      });
    }

    this.setData({
      quickLookup: {
        visible: true,
        word: entry ? entry.headword : word,
        phonetic: entry && entry.phonetics && entry.phonetics[0] ? entry.phonetics[0].ipa : '',
        loading: false,
        entry,
        senses: senses.slice(0, 4),
        saved: storage.isSavedWord(entry ? entry.headword : word),
      },
    });
  },

  onCloseQuickLookup() {
    this.setData({ 'quickLookup.visible': false });
  },

  onNoop() {},

  onToggleSaveQuick() {
    const q = this.data.quickLookup;
    if (!q.entry) return;
    const brief = q.senses[0] ? q.senses[0].text : '';
    const { saved } = storage.toggleVocabulary({
      headword: q.entry.headword,
      phonetic: q.phonetic,
      brief,
      source: q.entry.source,
      lang: q.entry.lang,
    });
    this.setData({ 'quickLookup.saved': saved });
    wx.showToast({ title: saved ? 'Saved' : 'Removed', icon: 'none' });
  },

  onOpenQuickInSearch() {
    const word = this.data.quickLookup.word;
    this.setData({ 'quickLookup.visible': false });
    if (!word) return;
    const app = getApp();
    if (app && typeof app.setPendingLookup === 'function') {
      app.setPendingLookup(word);
    }
    wx.switchTab({ url: '/pages/index/index' });
  },
});
