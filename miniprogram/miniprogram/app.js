const storage = require('./utils/storage');

/**
 * Default CloudBase environment ID.
 * Leave empty to use the WeChat DevTools default CloudBase environment,
 * or configure your specific env ID in Settings / here before upload.
 */
const DEFAULT_CLOUD_ENV = '';

App({
  globalData: {
    cloudReady: false,
    cloudEnvId: '',
    cloudError: '',
    pendingLookupQuery: '',
    settings: storage.getSettings(),
  },

  onLaunch() {
    const settings = storage.getSettings();
    this.globalData.settings = settings;
    this.initCloud(settings.cloudEnvId || DEFAULT_CLOUD_ENV);
  },

  initCloud(envId) {
    if (typeof wx === 'undefined' || !wx.cloud) {
      this.globalData.cloudReady = false;
      this.globalData.cloudError = 'WeChat CloudBase SDK unavailable (requires base library >= 2.2.3)';
      return false;
    }

    const trimmedEnv = String(envId || '').trim();
    try {
      const opts = { traceUser: true };
      if (trimmedEnv) {
        opts.env = trimmedEnv;
      }
      wx.cloud.init(opts);
      this.globalData.cloudReady = true;
      this.globalData.cloudEnvId = trimmedEnv;
      this.globalData.cloudError = '';
      return true;
    } catch (err) {
      this.globalData.cloudReady = false;
      this.globalData.cloudError = err && err.message ? err.message : String(err);
      return false;
    }
  },

  refreshSettings() {
    const settings = storage.getSettings();
    this.globalData.settings = settings;
    return settings;
  },

  setPendingLookup(query) {
    this.globalData.pendingLookupQuery = String(query || '').trim();
  },

  consumePendingLookup() {
    const q = this.globalData.pendingLookupQuery || '';
    this.globalData.pendingLookupQuery = '';
    return q;
  },
});
