import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const source = fs.readFileSync(path.join(root, 'ui', 'app.js'), 'utf8');
const match = source.match(/function onlineTranslationControl\(tr, cfg\) \{[\s\S]*?\n\}/);
assert.ok(match, 'translation control decision must remain testable');
const decide = vm.runInNewContext(`${match[0]}; onlineTranslationControl`);
const emptyMatch = source.match(/function shouldShowMobileEmptyGuide\(tab, input, platform\) \{[\s\S]*?\n\}/);
assert.ok(emptyMatch, 'mobile empty-state decision must remain testable');
const showGuide = vm.runInNewContext(`${emptyMatch[0]}; shouldShowMobileEmptyGuide`);

const profiles = [{ id: 'mymemory', name: 'MyMemory (Free)' }];
const enabled = { online_enabled: true, online_profiles: profiles };
const disabled = { online_enabled: false, online_profiles: profiles };
const offline = { network: 'offline', status: 'translated' };
const online = { network: 'online', status: 'translated' };

assert.equal(decide(offline, enabled), 'try-online', 'offline result must not display an online provider as its source');
assert.equal(decide(offline, disabled), 'none', 'offline-only setting must not prompt for an online service');
assert.equal(decide(online, enabled), 'provider', 'online result can switch online providers');
assert.equal(decide(online, disabled), 'none');
assert.equal(decide({ network: 'offline', status: 'failed' }, enabled), 'none');
assert.equal(decide(null, enabled), 'none');

const html = fs.readFileSync(path.join(root, 'ui', 'index.html'), 'utf8');
assert.match(html, /Online Fallback \(Optional\)/);
assert.match(html, /id="tr-online-provider-row"/);
assert.match(source, /tr-online-provider-row'\)\?\.classList\.toggle\('hidden', !trOnline\.checked\)/);
assert.match(source, /tr-online-profiles'\)\?\.classList\.toggle\('hidden', !trOnline\.checked\)/);
assert.match(source, /providerId,\s*targetLang:/, 'Try online must pass the chosen provider explicitly');
const emptyTab = { query: '', lookupQuery: '', sentence: null, searchRes: null };
assert.equal(showGuide(emptyTab, '', { is_mobile: true, os: 'android' }), true);
assert.equal(showGuide(emptyTab, 'hello', { is_mobile: true, os: 'android' }), false, 'typing hides guidance immediately');
assert.equal(showGuide({ ...emptyTab, query: 'hello' }, '', { is_mobile: true, os: 'android' }), false);
assert.equal(showGuide({ ...emptyTab, searchRes: { hits: [] } }, '', { is_mobile: true, os: 'android' }), false);
assert.equal(showGuide(emptyTab, '', { is_mobile: true, os: 'ios' }), false, 'iOS has no Android pack flow');
assert.match(html, /id="mobile-guide-settings"[^>]*>Open Settings to download dictionaries and offline translation packs/);
assert.match(source, /mobile-guide-settings'\)\.addEventListener\('click', \(\) => openSettings\('dictionaries'\)\)/);
console.log('Translation controls: offline, online, disabled, and failure cases passed.');
