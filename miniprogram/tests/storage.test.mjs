import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { createStorage } = require('../miniprogram/utils/storage.js');

function makeMemBackend() {
  const map = new Map();
  return {
    get: (k) => (map.has(k) ? map.get(k) : null),
    set: (k, v) => map.set(k, v),
  };
}

test('settings persist and validate bounds cleanly', () => {
  const store = createStorage(makeMemBackend());
  const defaults = store.getSettings();
  assert.equal(defaults.targetLang, 'auto');
  assert.equal(defaults.foreignTargetLang, 'en');
  assert.equal(defaults.aiEnabled, true);

  const saved = store.saveSettings({
    targetLang: 'ru',
    foreignTargetLang: 'ru',
    fontSize: 'lg',
    provider: 'deepl',
    aiEnabled: false,
    historyLimit: 9999,
  });
  assert.equal(saved.targetLang, 'ru');
  assert.equal(saved.foreignTargetLang, 'ru');
  assert.equal(saved.fontSize, 'lg');
  assert.equal(saved.provider, 'deepl');
  assert.equal(saved.aiEnabled, false);
  assert.equal(saved.historyLimit, 500);
});

test('history deduplicates case-insensitively and enforces limit', () => {
  const store = createStorage(makeMemBackend());
  store.saveSettings({ historyLimit: 10 });

  store.addHistory({ query: 'Run', summary: '跑', lang: 'en', kind: 'word' }, 100);
  store.addHistory({ query: 'словарь', summary: '词典', lang: 'ru', kind: 'word' }, 200);
  store.addHistory({ query: 'run', summary: '跑；运行', lang: 'en', kind: 'word' }, 300);

  const list = store.getHistory();
  assert.equal(list.length, 2);
  assert.equal(list[0].query, 'run');
  assert.equal(list[0].timestamp, 300);
  assert.equal(list[1].query, 'словарь');

  store.removeHistory('словарь');
  assert.equal(store.getHistory().length, 1);

  store.clearHistory();
  assert.equal(store.getHistory().length, 0);
});

test('vocabulary toggles save/remove cleanly', () => {
  const store = createStorage(makeMemBackend());
  assert.equal(store.isSavedWord('ephemeral'), false);

  const res1 = store.toggleVocabulary({ headword: 'ephemeral', brief: '短暂的', source: 'ECDICT' }, 1000);
  assert.equal(res1.saved, true);
  assert.equal(store.isSavedWord('Ephemeral'), true);

  const res2 = store.toggleVocabulary({ headword: 'ephemeral' }, 2000);
  assert.equal(res2.saved, false);
  assert.equal(store.isSavedWord('ephemeral'), false);
});
