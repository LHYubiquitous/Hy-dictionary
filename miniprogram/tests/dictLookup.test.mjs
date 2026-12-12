import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { handleDictLookup } = require('../cloudfunctions/dictLookup/lib/lookup.js');
const cloudClient = require('../miniprogram/utils/cloud.js');

function createMockDb(collections) {
  return {
    collection(name) {
      if (collections[name] instanceof Error) {
        return {
          where() {
            return {
              limit() {
                return {
                  async get() {
                    throw collections[name];
                  },
                };
              },
            };
          },
        };
      }
      const rows = collections[name] || [];
      return {
        where(filter) {
          return {
            limit(n) {
              return {
                async get() {
                  const matched = rows
                    .filter((row) => Object.entries(filter).every(([k, v]) => row[k] === v))
                    .slice(0, n);
                  return { data: matched };
                },
              };
            },
          };
        },
      };
    },
  };
}

test('dictLookup resolves exact, inflection, and multi-word phrase matches from Cloud DB with source isolation', async () => {
  const db = createMockDb({
    dict_domain: new Error('Collection not created yet'),
    dict_ecdict: [
      {
        word: 'go',
        word_lower: 'go',
        phonetic: 'ɡoʊ',
        translation: 'v. 去；离开\\nn. 尝试',
        definition: 'v. move to another place\\nn. an attempt',
        tag: 'zk gk cet4',
        exchange: 'p:went/d:gone',
        source: 'ECDICT',
        license: 'MIT',
      },
      {
        word: 'back out of',
        word_lower: 'back out of',
        translation: 'phr. 退出；撤销承诺',
        definition: 'phr. withdraw from an agreement',
        source: 'ECDICT',
        license: 'MIT',
      },
    ],
    dict_cedict: [],
  });

  let aiCalls = 0;
  const fetchImpl = async () => {
    aiCalls += 1;
    throw new Error('AI must NEVER be called during dictionary lookup');
  };

  // Inflection lookup: went -> go
  const inflectionRes = await handleDictLookup(
    { action: 'lookup', query: 'went' },
    { db, env: { AI_BASE_URL: 'https://api.example.com/v1', AI_API_KEY: 'test', AI_MODEL: 'gpt-test' }, fetchImpl }
  );
  assert.equal(inflectionRes.ok, true);
  assert.equal(inflectionRes.hits.length, 1);
  assert.equal(inflectionRes.hits[0].headword, 'go');
  assert.equal(inflectionRes.hits[0].matchKind, 'inflection');
  assert.equal(inflectionRes.hits[0].posGroups.length, 2);
  assert.ok(inflectionRes.hits[0].rawText.includes('ECDICT'));
  assert.equal(aiCalls, 0);

  // Phrase fallback: backed out of the deal -> back out of
  const phraseRes = await handleDictLookup({ action: 'lookup', query: 'backed out of the deal' }, { db, env: {}, fetchImpl });
  assert.equal(phraseRes.ok, true);
  assert.equal(phraseRes.hits[0].headword, 'back out of');
  assert.equal(phraseRes.hits[0].matchKind, 'phrase_fallback');
  assert.equal(aiCalls, 0);

  // Empty result MUST NOT auto-trigger AI (D-03)
  const missRes = await handleDictLookup(
    { action: 'lookup', query: 'xyznotaword' },
    { db, env: { AI_BASE_URL: 'https://api.example.com/v1', AI_API_KEY: 'test', AI_MODEL: 'gpt-test' }, fetchImpl }
  );
  assert.equal(missRes.ok, true);
  assert.equal(missRes.hits.length, 0);
  assert.equal(aiCalls, 0);
});

test('dictLookup AI supplement enforces manual trigger, server feature flag, and strict provenance', async () => {
  const env = {
    AI_BASE_URL: 'https://api.example.com/v1',
    AI_API_KEY: 'dummy-key',
    AI_MODEL: 'test-model',
  };

  // Rejects without explicit userTriggered: true
  const rejected = await handleDictLookup(
    { action: 'ai_supplement', query: 'ephemeral' },
    { env }
  );
  assert.equal(rejected.ok, false);
  assert.equal(rejected.code, 'MANUAL_TRIGGER_REQUIRED');

  // Respects ENABLE_AI_SUPPLEMENT=false for WeChat review compliance
  const disabled = await handleDictLookup(
    { action: 'ai_supplement', userTriggered: true, query: 'ephemeral' },
    { env: Object.assign({}, env, { ENABLE_AI_SUPPLEMENT: 'false' }) }
  );
  assert.equal(disabled.ok, false);
  assert.equal(disabled.code, 'AI_DISABLED');

  // Succeeds when explicitly triggered, strips <think>, parses JSON sections
  const mockFetch = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {
        choices: [
          {
            message: {
              content: '<think>reasoning</think>\n```json\n{"summary":"短暂的","sections":[{"key":"term","title":"Term","content":"Lasting for a very short time."}]}\n```',
            },
          },
        ],
      };
    },
  });

  const okRes = await handleDictLookup(
    { action: 'ai_supplement', userTriggered: true, query: 'ephemeral', tasks: ['term'] },
    { env, fetchImpl: mockFetch }
  );
  assert.equal(okRes.ok, true);
  assert.equal(okRes.dataBoundary, 'ai_supplement');
  assert.equal(okRes.disclaimer, 'AI Supplement · Not dictionary text');
  assert.equal(okRes.summary, '短暂的');
  assert.equal(okRes.sections[0].title, 'Term');
});

test('offline starter sample supports EN, RU, ZH and English inflection without CloudBase', () => {
  const en = cloudClient.lookupOfflineStarter('went');
  assert.equal(en.hits[0].headword, 'go');
  assert.equal(en.hits[0].matchKind, 'inflection');

  const ru = cloudClient.lookupOfflineStarter('словарь');
  assert.equal(ru.hits[0].headword, 'словарь');
  assert.equal(ru.hits[0].lang, 'ru');

  const zh = cloudClient.lookupOfflineStarter('算法');
  assert.equal(zh.hits[0].headword, '算法');
  assert.equal(zh.hits[0].lang, 'zh');
});

test('dictLookup preserves clean Pinyin (without IPA slashes) for CC-CEDICT records', async () => {
  const db = createMockDb({
    dict_domain: [],
    dict_ecdict: [],
    dict_cedict: [
      {
        word: '算法',
        word_lower: '算法',
        phonetic: 'suan4 fa3',
        translation: 'algorithm; method of calculation',
        source: 'CC-CEDICT',
        license: 'CC BY-SA 4.0',
      },
    ],
  });
  const res = await handleDictLookup({ action: 'lookup', query: '算法' }, { db, env: {} });
  assert.equal(res.ok, true);
  assert.equal(res.hits[0].phonetics[0].region, 'Pinyin');
  assert.equal(res.hits[0].phonetics[0].ipa, 'suan4 fa3');
});
