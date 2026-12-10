/**
 * Minimal zero-dependency fetch-compatible HTTP helper for WeChat CloudBase.
 * Uses globalThis.fetch on Node 18+, and falls back to built-in http/https on Node 16.
 */

const http = require('http');
const https = require('https');

function nodeHttpFetch(urlStr, options = {}) {
  return new Promise((resolve, reject) => {
    const parsed = new URL(urlStr);
    const transport = options._transport || (parsed.protocol === 'http:' ? http : https);
    const method = (options.method || 'GET').toUpperCase();
    const headers = Object.assign({}, options.headers || {});
    const bodyStr = options.body !== undefined && options.body !== null ? String(options.body) : '';

    if (bodyStr && !headers['Content-Length'] && !headers['content-length']) {
      headers['Content-Length'] = Buffer.byteLength(bodyStr, 'utf8');
    }

    const req = transport.request(
      {
        protocol: parsed.protocol,
        hostname: parsed.hostname,
        port: parsed.port || undefined,
        path: `${parsed.pathname}${parsed.search}`,
        method,
        headers,
      },
      (res) => {
        const chunks = [];
        res.on('data', (chunk) => chunks.push(chunk));
        res.on('end', () => {
          const text = Buffer.concat(chunks).toString('utf8');
          const status = res.statusCode || 0;
          resolve({
            ok: status >= 200 && status < 300,
            status,
            headers: res.headers,
            async text() {
              return text;
            },
            async json() {
              return JSON.parse(text);
            },
          });
        });
      }
    );

    const onAbort = () => {
      const err = new Error('The operation was aborted');
      err.name = 'AbortError';
      req.destroy(err);
    };

    if (options.signal) {
      if (options.signal.aborted) {
        onAbort();
        return;
      }
      options.signal.addEventListener('abort', onAbort, { once: true });
    }

    req.on('error', (err) => reject(err));
    if (bodyStr) req.write(bodyStr);
    req.end();
  });
}

function getDefaultFetch() {
  return typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : nodeHttpFetch;
}

module.exports = {
  nodeHttpFetch,
  getDefaultFetch,
};
