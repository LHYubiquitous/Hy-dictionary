import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const lang = require('../miniprogram/utils/lang.js');

test('detectScript identifies CJK, Cyrillic, Latin, and other', () => {
  assert.equal(lang.detectScript('algorithm'), 'en');
  assert.equal(lang.detectScript('словарь и перевод'), 'ru');
  assert.equal(lang.detectScript('算法与词典'), 'zh');
  assert.equal(lang.detectScript('12345 !!!'), 'other');
});

test('resolveLangPair routes EN/RU/ZH cleanly in auto and explicit modes', () => {
  assert.deepEqual(lang.resolveLangPair('Hello world', 'auto', 'en'), {
    sourceLang: 'en',
    targetLang: 'zh',
    detected: 'en',
  });
  assert.deepEqual(lang.resolveLangPair('Привет мир', 'auto', 'en'), {
    sourceLang: 'ru',
    targetLang: 'zh',
    detected: 'ru',
  });
  assert.deepEqual(lang.resolveLangPair('你好世界', 'auto', 'en'), {
    sourceLang: 'zh',
    targetLang: 'en',
    detected: 'zh',
  });
  assert.deepEqual(lang.resolveLangPair('你好世界', 'auto', 'ru'), {
    sourceLang: 'zh',
    targetLang: 'ru',
    detected: 'zh',
  });
  assert.deepEqual(lang.resolveLangPair('Привет мир', 'en', 'en'), {
    sourceLang: 'ru',
    targetLang: 'en',
    detected: 'ru',
  });
});

test('isSentenceQuery separates single words/short phrases from sentences across EN/RU/ZH', () => {
  assert.equal(lang.isSentenceQuery('run', 'auto'), false);
  assert.equal(lang.isSentenceQuery('back out of', 'auto'), false);
  assert.equal(lang.isSentenceQuery('словарь', 'auto'), false);
  assert.equal(lang.isSentenceQuery('算法', 'auto'), false);

  assert.equal(lang.isSentenceQuery('She decided to back out of the deal.', 'auto'), true);
  assert.equal(lang.isSentenceQuery('Значение слова зависит от контекста.', 'auto'), true);
  assert.equal(lang.isSentenceQuery('今天天气非常好，我们一起去散步吧。', 'auto'), true);

  assert.equal(lang.isSentenceQuery('She decided to back out of the deal.', 'word'), false);
  assert.equal(lang.isSentenceQuery('run', 'sentence'), true);
});

test('englishInflectionCandidates and phrasePrefixCandidates handle irregulars and multi-word phrases', () => {
  assert.ok(lang.englishInflectionCandidates('went').includes('go'));
  assert.ok(lang.englishInflectionCandidates('running').includes('run'));
  assert.ok(lang.englishInflectionCandidates('generating').includes('generate'));
  assert.ok(lang.englishInflectionCandidates('studies').includes('study'));

  const prefixes = lang.phrasePrefixCandidates('backed out of the deal');
  assert.ok(prefixes.includes('back out of'));
  // Never emits single-word prefixes to avoid false positives
  assert.equal(prefixes.some((p) => !p.includes(' ')), false);
});

test('tokenizeForLookup produces clickable Latin, Cyrillic, and CJK tokens preserving punctuation', () => {
  const tokens = lang.tokenizeForLookup('Read "словарь" (词典)!');
  const words = tokens.filter((t) => t.clickable).map((t) => t.lookupWord);
  assert.deepEqual(words, ['Read', 'словарь', '词典']);
  assert.equal(tokens.map((t) => t.text).join(''), 'Read "словарь" (词典)!');
});

test('splitIntoSegments preserves list prefixes, newlines, and abbreviations', () => {
  const segs = lang.splitIntoSegments('- Dr. Smith arrived. He smiled.\n- Second item.');
  assert.equal(segs.length, 3);
  assert.equal(segs[0].prefix, '- ');
  assert.equal(segs[0].source, 'Dr. Smith arrived.');
  assert.equal(segs[0].lineBreak, false);
  assert.equal(segs[1].prefix, '');
  assert.equal(segs[1].source, 'He smiled.');
  assert.equal(segs[1].lineBreak, true);
  assert.equal(segs[2].prefix, '- ');
  assert.equal(segs[2].source, 'Second item.');
});
