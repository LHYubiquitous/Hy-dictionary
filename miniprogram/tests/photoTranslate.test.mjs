import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const {
  handlePhotoTranslate,
  extractVlmPayload,
  MAX_BASE64_BYTES,
} = require('../cloudfunctions/photoTranslate/lib/photo.js');

const ENV = {
  VLM_BASE_URL: 'https://api.example.com/v1',
  VLM_API_KEY: 'mock-vlm-key',
  VLM_MODEL: 'vision-test-model',
};

test('extractVlmPayload strips think blocks and parses fenced JSON bilingual segments', () => {
  const raw = `<think>reading image...</think>
\`\`\`json
{
  "detected_lang": "ru",
  "segments": [
    { "kind": "heading", "prefix": "", "source": "Глава 1", "translation": "第一章", "line_break": true },
    { "kind": "paragraph", "prefix": "1. ", "source": "Словарь помогает в учебе.", "translation": "词典有助于学习。", "line_break": true }
  ]
}
\`\`\``;

  const parsed = extractVlmPayload(raw);
  assert.equal(parsed.detectedLang, 'ru');
  assert.equal(parsed.segments.length, 2);
  assert.equal(parsed.segments[0].kind, 'heading');
  assert.equal(parsed.segments[1].prefix, '1. ');
});

test('photoTranslate processes compressed base64 image and returns structured bilingual output', async () => {
  const mockFetch = async (_url, opts) => {
    const body = JSON.parse(opts.body);
    assert.equal(body.model, 'vision-test-model');
    assert.ok(body.messages[1].content[1].image_url.url.startsWith('data:image/jpeg;base64,'));
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          choices: [
            {
              message: {
                content: JSON.stringify({
                  detected_lang: 'en',
                  segments: [
                    { kind: 'paragraph', prefix: '', source: 'Back out of the deal.', translation: '退出这笔交易。', line_break: true },
                  ],
                }),
              },
            },
          ],
        };
      },
    };
  };

  const res = await handlePhotoTranslate(
    {
      imageBase64: Buffer.from('fake-jpeg-bytes').toString('base64'),
      mimeType: 'image/jpeg',
      targetLang: 'zh',
    },
    { env: ENV, fetchImpl: mockFetch }
  );

  assert.equal(res.ok, true);
  assert.equal(res.detectedLang, 'en');
  assert.equal(res.segments.length, 1);
  assert.equal(res.sourceText, 'Back out of the deal.');
  assert.equal(res.translationText, '退出这笔交易。');
  assert.equal(res.dataBoundary, 'vlm_photo_translation');
});

test('photoTranslate downloads CloudBase fileID and cleans up transient file when requested', async () => {
  let deletedList = null;
  const res = await handlePhotoTranslate(
    {
      fileID: 'cloud://env-123/tmp/photo.jpg',
      cleanupTempFile: true,
      targetLang: 'ru',
    },
    {
      env: ENV,
      downloadFile: async ({ fileID }) => {
        assert.equal(fileID, 'cloud://env-123/tmp/photo.jpg');
        return { fileContent: Buffer.from('jpeg-data') };
      },
      deleteFile: async ({ fileList }) => {
        deletedList = fileList;
      },
      fetchImpl: async () => ({
        ok: true,
        status: 200,
        async json() {
          return {
            choices: [{ message: { content: '{"detected_lang":"zh","segments":[{"kind":"paragraph","source":"你好","translation":"Привет"}]}' } }],
          };
        },
      }),
    }
  );

  assert.equal(res.ok, true);
  assert.deepEqual(deletedList, ['cloud://env-123/tmp/photo.jpg']);
  assert.equal(res.translationText, 'Привет');
});

test('photoTranslate enforces feature flag, missing image, and payload size ceiling', async () => {
  const disabled = await handlePhotoTranslate(
    { imageBase64: 'YWJj' },
    { env: Object.assign({}, ENV, { ENABLE_PHOTO_VLM: 'false' }) }
  );
  assert.equal(disabled.ok, false);
  assert.equal(disabled.code, 'PHOTO_VLM_DISABLED');

  const missing = await handlePhotoTranslate({}, { env: ENV });
  assert.equal(missing.ok, false);
  assert.equal(missing.code, 'INVALID_IMAGE');

  const oversized = await handlePhotoTranslate(
    { imageBase64: 'A'.repeat(MAX_BASE64_BYTES + 10) },
    { env: ENV }
  );
  assert.equal(oversized.ok, false);
  assert.equal(oversized.code, 'INVALID_IMAGE');
});

test('photoTranslate cleans up transient fileID even on early config error and supports array message.content', async () => {
  let deleted = null;
  const early = await handlePhotoTranslate(
    { fileID: 'cloud://env/tmp/orphan.jpg', cleanupTempFile: true },
    {
      env: {},
      deleteFile: async ({ fileList }) => {
        deleted = fileList;
      },
    }
  );
  assert.equal(early.ok, false);
  assert.equal(early.code, 'VLM_NOT_CONFIGURED');
  assert.deepEqual(deleted, ['cloud://env/tmp/orphan.jpg']);

  const parsedArr = extractVlmPayload([
    { type: 'text', text: '{"detected_lang":"zh","segments":[{"kind":"paragraph","source":"词典","translation":"dictionary"}]}' },
  ]);
  assert.equal(parsedArr.detectedLang, 'zh');
  assert.equal(parsedArr.segments[0].translation, 'dictionary');
});
