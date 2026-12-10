import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const {
  handleTranslateText,
  buildTencentTc3Headers,
  clampUtf8Bytes,
} = require('../cloudfunctions/translateText/lib/translator.js');

test('translateText routes RU->ZH via DeepL Free endpoint (:fx) in batch', async () => {
  let seenUrl = '';
  let seenBody = null;
  const mockFetch = async (url, opts) => {
    seenUrl = url;
    seenBody = JSON.parse(opts.body);
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          translations: [
            { text: '词义取决于上下文。' },
            { text: '高效的算法能加快搜索。' },
          ],
        };
      },
    };
  };

  const res = await handleTranslateText(
    {
      text: 'Значение слова зависит от контекста.\nЭффективный алгоритм ускоряет поиск.',
      targetLang: 'auto',
      provider: 'deepl',
    },
    {
      env: { DEEPL_API_KEY: 'mock-key:fx' },
      fetchImpl: mockFetch,
    }
  );

  assert.equal(res.ok, true);
  assert.equal(res.provider, 'deepl');
  assert.equal(res.sourceLang, 'ru');
  assert.equal(res.targetLang, 'zh');
  assert.equal(seenUrl, 'https://api-free.deepl.com/v2/translate');
  assert.equal(seenBody.source_lang, 'RU');
  assert.equal(seenBody.target_lang, 'ZH');
  assert.equal(res.segments.length, 2);
  assert.equal(res.segments[0].translation, '词义取决于上下文。');
});

test('translateText routes ZH->RU via Tencent TMT with valid TC3 headers', async () => {
  let seenHeaders = null;
  const mockFetch = async (_url, opts) => {
    seenHeaders = opts.headers;
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          Response: {
            Source: 'zh',
            Target: 'ru',
            TargetTextList: ['Привет, мир!'],
          },
        };
      },
    };
  };

  const res = await handleTranslateText(
    {
      text: '你好，世界！',
      targetLang: 'auto',
      foreignTargetLang: 'ru',
      provider: 'tmt',
    },
    {
      env: {
        TENCENT_SECRET_ID: 'AKIDtest123',
        TENCENT_SECRET_KEY: 'SECRETkey456',
        TENCENT_REGION: 'ap-shanghai',
      },
      fetchImpl: mockFetch,
      nowSec: 1733800000,
    }
  );

  assert.equal(res.ok, true);
  assert.equal(res.provider, 'tmt');
  assert.equal(res.sourceLang, 'zh');
  assert.equal(res.targetLang, 'ru');
  assert.equal(res.fullTranslation, 'Привет, мир!');
  assert.ok(seenHeaders.Authorization.startsWith('TC3-HMAC-SHA256 Credential=AKIDtest123/'));
  assert.equal(seenHeaders['X-TC-Action'], 'TextTranslateBatch');
  assert.equal(seenHeaders['X-TC-Region'], 'ap-shanghai');

  // Verify deterministic TC3 header signature format
  const headers2 = buildTencentTc3Headers({
    secretId: 'AKIDtest123',
    secretKey: 'SECRETkey456',
    payloadStr: '{}',
    timestamp: 1733800000,
    region: 'ap-shanghai',
  });
  assert.match(headers2.Authorization, /Signature=[0-9a-f]{64}$/);
});

test('translateText auto mode falls back from DeepL failure to MyMemory cleanly', async () => {
  const calls = [];
  const mockFetch = async (url) => {
    calls.push(url);
    if (url.includes('deepl.com')) {
      return {
        ok: false,
        status: 456,
        async json() {
          return { message: 'Quota exceeded' };
        },
      };
    }
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          responseStatus: 200,
          responseData: { translatedText: '她决定退出这笔交易。' },
        };
      },
    };
  };

  const res = await handleTranslateText(
    { text: 'She decided to back out of the deal.', targetLang: 'zh', provider: 'auto' },
    { env: { DEEPL_API_KEY: 'mock:fx' }, fetchImpl: mockFetch }
  );

  assert.equal(res.ok, true);
  assert.equal(res.provider, 'mymemory');
  assert.equal(calls.length, 2);
  assert.ok(calls[1].includes('langpair=en%7Czh-CN'));
  assert.equal(res.fullTranslation, '她决定退出这笔交易。');
});

test('translateText handles AI provider structured JSON and rejects empty text', async () => {
  const emptyRes = await handleTranslateText({ text: '   ' }, {});
  assert.equal(emptyRes.ok, false);
  assert.equal(emptyRes.code, 'EMPTY_TEXT');

  const mockFetch = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {
        choices: [
          {
            message: {
              content: '{"translations":["Dictionary","Translation"]}',
            },
          },
        ],
      };
    },
  });

  const aiRes = await handleTranslateText(
    { text: 'Словарь\nПеревод', targetLang: 'en', provider: 'ai' },
    {
      env: { AI_BASE_URL: 'https://api.example.com/v1', AI_API_KEY: 'k', AI_MODEL: 'm' },
      fetchImpl: mockFetch,
    }
  );
  assert.equal(aiRes.ok, true);
  assert.equal(aiRes.provider, 'ai');
  assert.equal(aiRes.dataBoundary, 'ai_translation');
  assert.equal(aiRes.segments[0].translation, 'Dictionary');
  assert.equal(aiRes.segments[1].translation, 'Translation');
});

test('clampUtf8Bytes bounds CJK and Cyrillic text safely by UTF-8 bytes without splitting characters', () => {
  const longZh = '汉'.repeat(300); // 900 UTF-8 bytes
  const clamped = clampUtf8Bytes(longZh, 480);
  assert.equal(Buffer.byteLength(clamped, 'utf8'), 480);
  assert.equal(clamped.length, 160);
  assert.equal(clamped.includes('\uFFFD'), false);
});
