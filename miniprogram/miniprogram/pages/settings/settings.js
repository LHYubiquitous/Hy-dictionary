const storage = require('../../utils/storage');
const cloud = require('../../utils/cloud');

const TARGET_LANG_OPTIONS = [
  { value: 'auto', label: 'Auto (EN/RU ↔ ZH)' },
  { value: 'zh', label: '中文 (Chinese)' },
  { value: 'en', label: 'English' },
  { value: 'ru', label: 'Русский (Russian)' },
];

const PROVIDER_OPTIONS = [
  { value: 'auto', label: 'Auto (Recommended)' },
  { value: 'deepl', label: 'DeepL API' },
  { value: 'tmt', label: 'Tencent TMT' },
  { value: 'mymemory', label: 'MyMemory (Free)' },
  { value: 'ai', label: 'AI Model' },
];

Page({
  data: {
    settings: storage.DEFAULT_SETTINGS,
    targetLangOptions: TARGET_LANG_OPTIONS,
    targetLangIndex: 0,
    providerOptions: PROVIDER_OPTIONS,
    providerIndex: 0,
    envInput: '',
    testingCloud: false,
    cloudStatus: {
      ok: false,
      collections: [],
      collectionsText: '',
      message: 'Tap Test CloudBase Connection to verify cloud functions.',
    },
  },

  onShow() {
    this.loadSettings();
  },

  loadSettings() {
    const settings = storage.getSettings();
    const targetLangIndex = Math.max(0, TARGET_LANG_OPTIONS.findIndex((o) => o.value === settings.targetLang));
    const providerIndex = Math.max(0, PROVIDER_OPTIONS.findIndex((o) => o.value === settings.provider));
    const app = getApp();
    const initReady = Boolean(app && app.globalData && app.globalData.cloudReady);
    const initErr = (app && app.globalData && app.globalData.cloudError) || '';

    this.setData({
      settings,
      targetLangIndex,
      providerIndex,
      envInput: settings.cloudEnvId || '',
      cloudStatus: Object.assign({}, this.data.cloudStatus, {
        message: initReady
          ? (this.data.cloudStatus.ok ? this.data.cloudStatus.message : 'CloudBase SDK initialized. Tap Test to verify functions.')
          : (initErr || 'Offline starter mode active.'),
      }),
    });
  },

  updateSettings(partial) {
    const next = storage.saveSettings(partial);
    const app = getApp();
    if (app && typeof app.refreshSettings === 'function') {
      app.refreshSettings();
    }
    this.loadSettings();
    return next;
  },

  onTargetLangChange(e) {
    const idx = Number(e.detail.value) || 0;
    const chosen = TARGET_LANG_OPTIONS[idx] || TARGET_LANG_OPTIONS[0];
    this.updateSettings({ targetLang: chosen.value });
  },

  onForeignLangTap(e) {
    const code = e.currentTarget.dataset.lang;
    if (code === 'en' || code === 'ru') {
      this.updateSettings({ foreignTargetLang: code });
    }
  },

  onProviderChange(e) {
    const idx = Number(e.detail.value) || 0;
    const chosen = PROVIDER_OPTIONS[idx] || PROVIDER_OPTIONS[0];
    this.updateSettings({ provider: chosen.value });
  },

  onFontSizeTap(e) {
    const size = e.currentTarget.dataset.size;
    if (['sm', 'md', 'lg'].includes(size)) {
      this.updateSettings({ fontSize: size });
    }
  },

  onAiToggle(e) {
    this.updateSettings({ aiEnabled: Boolean(e.detail.value) });
  },

  onEnvInput(e) {
    this.setData({ envInput: e.detail.value });
  },

  onApplyEnv() {
    const envId = String(this.data.envInput || '').trim();
    const app = getApp();
    if (app && typeof app.initCloud === 'function') {
      app.initCloud(envId);
    }
    this.updateSettings({ cloudEnvId: envId });
    wx.showToast({ title: 'Cloud Env saved', icon: 'success' });
    this.onTestCloud();
  },

  async onTestCloud() {
    if (this.data.testingCloud) return;
    this.setData({ testingCloud: true });
    const res = await cloud.checkCloudHealth();
    this.setData({
      testingCloud: false,
      cloudStatus: {
        ok: res.ok,
        collections: res.collections || [],
        collectionsText: (res.collections || []).join(', '),
        message: res.message,
      },
    });
  },
});
