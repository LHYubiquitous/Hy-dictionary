import test from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { nodeHttpFetch } = require('../cloudfunctions/translateText/lib/httpFetch.js');

function createMockTransport(handler) {
  return {
    request(reqOpts, onResponse) {
      const req = new EventEmitter();
      let written = '';
      req.write = (chunk) => {
        written += String(chunk);
      };
      req.destroy = (err) => {
        if (err) queueMicrotask(() => req.emit('error', err));
      };
      req.end = () => {
        queueMicrotask(() => handler(reqOpts, written, req, onResponse));
      };
      return req;
    },
  };
}

test('nodeHttpFetch handles JSON POST responses and Content-Length for Node 16 CloudBase', async () => {
  let capturedOpts = null;
  let capturedBody = '';
  const transport = createMockTransport((opts, body, _req, onResponse) => {
    capturedOpts = opts;
    capturedBody = body;
    const res = new EventEmitter();
    res.statusCode = 200;
    res.headers = { 'content-type': 'application/json' };
    onResponse(res);
    res.emit('data', Buffer.from(JSON.stringify({ ok: true, echo: JSON.parse(body) })));
    res.emit('end');
  });

  const payload = JSON.stringify({ text: 'привет 世界' });
  const resp = await nodeHttpFetch('https://api.example.com/v1/test?x=1', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: payload,
    _transport: transport,
  });

  assert.equal(resp.ok, true);
  assert.equal(resp.status, 200);
  assert.equal(capturedOpts.hostname, 'api.example.com');
  assert.equal(capturedOpts.path, '/v1/test?x=1');
  assert.equal(capturedOpts.headers['Content-Length'], Buffer.byteLength(payload, 'utf8'));
  assert.equal(capturedBody, payload);
  assert.deepEqual(await resp.json(), { ok: true, echo: { text: 'привет 世界' } });
});

test('nodeHttpFetch respects AbortSignal cancellation cleanly', async () => {
  const transport = createMockTransport(() => {
    // Intentionally hang until aborted
  });
  const controller = new AbortController();
  setTimeout(() => controller.abort(), 10);

  await assert.rejects(
    () => nodeHttpFetch('https://api.example.com/slow', { signal: controller.signal, _transport: transport }),
    (err) => err && err.name === 'AbortError'
  );
});
