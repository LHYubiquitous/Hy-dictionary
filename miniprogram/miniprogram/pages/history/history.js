const lang = require('../../utils/lang');
const storage = require('../../utils/storage');

Page({
  data: {
    fontSize: 'md',
    activeTab: 'history',
    filterText: '',
    historyCount: 0,
    vocabCount: 0,
    filteredHistory: [],
    filteredVocab: [],
  },

  onShow() {
    this.reload();
  },

  reload() {
    const settings = storage.getSettings();
    const history = storage.getHistory();
    const vocab = storage.getVocabulary();
    const q = String(this.data.filterText || '').trim().toLowerCase();
    const now = Date.now();

    const filteredHistory = history
      .filter((item) => !q || String(item.query || '').toLowerCase().includes(q) || String(item.summary || '').toLowerCase().includes(q))
      .map((item) => Object.assign({}, item, {
        timeLabel: lang.formatRelativeTime(item.timestamp, now),
      }));

    const filteredVocab = vocab
      .filter((item) => !q || String(item.headword || '').toLowerCase().includes(q) || String(item.brief || '').toLowerCase().includes(q))
      .map((item) => Object.assign({}, item, {
        timeLabel: lang.formatRelativeTime(item.savedAt, now),
      }));

    this.setData({
      fontSize: settings.fontSize || 'md',
      historyCount: history.length,
      vocabCount: vocab.length,
      filteredHistory,
      filteredVocab,
    });
  },

  onSwitchTab(e) {
    const tab = e.currentTarget.dataset.tab;
    if (tab === 'history' || tab === 'vocab') {
      this.setData({ activeTab: tab });
    }
  },

  onFilterInput(e) {
    this.setData({ filterText: e.detail.value }, () => this.reload());
  },

  onClearFilter() {
    this.setData({ filterText: '' }, () => this.reload());
  },

  onOpenQuery(e) {
    const query = e.currentTarget.dataset.query;
    if (!query) return;
    const app = getApp();
    if (app && typeof app.setPendingLookup === 'function') {
      app.setPendingLookup(query);
    }
    wx.switchTab({ url: '/pages/index/index' });
  },

  onRemoveHistory(e) {
    const query = e.currentTarget.dataset.query;
    if (!query) return;
    storage.removeHistory(query);
    this.reload();
  },

  onRemoveVocab(e) {
    const word = e.currentTarget.dataset.word;
    if (!word) return;
    storage.removeVocabulary(word);
    this.reload();
  },

  onClearHistory() {
    wx.showModal({
      title: 'Clear History',
      content: 'Remove all locally saved search history? Your Vocabulary list will be kept.',
      confirmColor: '#7E1322',
      success: (res) => {
        if (res.confirm) {
          storage.clearHistory();
          this.reload();
        }
      },
    });
  },

  onCopyVocab() {
    const list = storage.getVocabulary();
    if (list.length === 0) return;
    const text = list
      .map((item) => `${item.headword}${item.phonetic ? ` ${item.phonetic}` : ''}${item.brief ? ` — ${item.brief}` : ''}`)
      .join('\n');
    wx.setClipboardData({
      data: text,
      success() {
        wx.showToast({ title: 'Vocabulary copied', icon: 'success' });
      },
    });
  },
});
