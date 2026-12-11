#!/usr/bin/env node
/**
 * Convert open-source dictionary sources into WeChat CloudBase DB JSONL files.
 *
 * Supported formats:
 *   - ecdict   : skywind3000/ECDICT CSV (MIT License) -> dict_ecdict collection
 *   - cedict   : MDBG CC-CEDICT cedict_ts.u8 (CC BY-SA 4.0) -> dict_cedict collection
 *   - glossary : 2-6 column CSV (headword,translation,definition,domain,phonetic,pos) -> dict_domain collection
 *
 * Usage:
 *   node scripts/convert_ecdict_to_jsonl.mjs --format ecdict --input ecdict.csv --output dict_ecdict.jsonl
 *   node scripts/convert_ecdict_to_jsonl.mjs --format cedict --input cedict_ts.u8 --output dict_cedict.jsonl
 *   node scripts/convert_ecdict_to_jsonl.mjs --format glossary --input cs_terms.csv --output dict_domain.jsonl --source "CS Glossary" --license "MIT"
 */

import fs from 'node:fs';
import readline from 'node:readline';

export function parseCsvLine(line) {
  const fields = [];
  let current = '';
  let inQuotes = false;

  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (inQuotes) {
      if (ch === '"') {
        if (line[i + 1] === '"') {
          current += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        current += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ',') {
      fields.push(current);
      current = '';
    } else {
      current += ch;
    }
  }
  fields.push(current);
  return fields;
}

export function ecdictRowToRecord(row, headers) {
  const obj = {};
  headers.forEach((h, i) => {
    obj[h] = row[i] !== undefined ? row[i] : '';
  });
  const word = String(obj.word || '').trim();
  if (!word) return null;

  return {
    word,
    word_lower: word.toLowerCase(),
    phonetic: String(obj.phonetic || '').trim(),
    definition: String(obj.definition || '').trim(),
    translation: String(obj.translation || '').trim(),
    pos: String(obj.pos || '').trim(),
    tag: String(obj.tag || '').trim(),
    exchange: String(obj.exchange || '').trim(),
    collins: Number(obj.collins) || 0,
    oxford: Number(obj.oxford) || 0,
    frq: Number(obj.frq) || 0,
    lang: 'en',
    source: 'ECDICT',
    license: 'MIT',
  };
}

export function cedictLineToRecord(line) {
  const trimmed = String(line || '').trim();
  if (!trimmed || trimmed.startsWith('#')) return null;
  const match = trimmed.match(/^(\S+)\s+(\S+)\s+\[([^\]]+)\]\s+\/(.+)\/$/);
  if (!match) return null;

  const [, traditional, simplified, pinyin, defs] = match;
  const senses = defs
    .split('/')
    .map((d) => d.trim())
    .filter(Boolean);
  if (senses.length === 0) return null;

  return {
    word: simplified,
    word_lower: simplified.toLowerCase(),
    traditional,
    phonetic: pinyin.trim(),
    translation: senses.join('; '),
    definition: traditional !== simplified ? `Traditional: ${traditional}` : '',
    lang: 'zh',
    source: 'CC-CEDICT',
    license: 'CC BY-SA 4.0',
  };
}

export function glossaryRowToRecord(row, headers, meta = {}) {
  const obj = {};
  headers.forEach((h, i) => {
    obj[h.toLowerCase().trim()] = row[i] !== undefined ? String(row[i]).trim() : '';
  });
  const word = obj.headword || obj.word || obj.term || '';
  if (!word) return null;

  const pos = obj.pos || 'term';
  const zh = obj.translation || obj.zh || '';
  const en = obj.definition || obj.en || '';
  return {
    word,
    word_lower: word.toLowerCase(),
    phonetic: obj.phonetic || '',
    translation: zh ? `${pos ? `${pos} ` : ''}${zh}` : '',
    definition: en,
    domain: obj.domain || obj.domain_or_note || '',
    tag: obj.domain || '',
    lang: obj.lang || 'en',
    source: meta.source || 'Open Domain Glossary',
    license: meta.license || 'MIT',
  };
}

export async function convertFile({
  format,
  inputPath,
  outputPath,
  limit = 0,
  tagsOnly = false,
  source = '',
  license = '',
}) {
  const rl = readline.createInterface({
    input: fs.createReadStream(inputPath, { encoding: 'utf8' }),
    crlfDelay: Infinity,
  });
  const out = fs.createWriteStream(outputPath, { encoding: 'utf8' });

  let headers = null;
  let written = 0;

  for await (const rawLine of rl) {
    const line = rawLine.replace(/^\uFEFF/, '');
    if (!line.trim()) continue;

    let record = null;
    if (format === 'ecdict') {
      const cols = parseCsvLine(line);
      if (!headers) {
        headers = cols.map((h) => h.trim().toLowerCase());
        continue;
      }
      record = ecdictRowToRecord(cols, headers);
      if (record && tagsOnly && !record.tag && !record.oxford && !record.collins) {
        record = null;
      }
    } else if (format === 'cedict') {
      record = cedictLineToRecord(line);
    } else if (format === 'glossary') {
      const cols = parseCsvLine(line);
      if (!headers) {
        headers = cols.map((h) => h.trim().toLowerCase());
        continue;
      }
      record = glossaryRowToRecord(cols, headers, { source, license });
    } else {
      throw new Error(`Unsupported format: ${format}`);
    }

    if (!record) continue;
    out.write(`${JSON.stringify(record)}\n`);
    written += 1;
    if (limit > 0 && written >= limit) break;
  }

  await new Promise((resolve, reject) => {
    out.on('finish', resolve);
    out.on('error', reject);
    out.end();
  });

  return { written };
}

function parseCliArgs(argv) {
  const opts = { format: 'ecdict', inputPath: '', outputPath: '', limit: 0, tagsOnly: false, source: '', license: '' };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--format') opts.format = argv[++i];
    else if (arg === '--input') opts.inputPath = argv[++i];
    else if (arg === '--output') opts.outputPath = argv[++i];
    else if (arg === '--limit') opts.limit = Number(argv[++i]) || 0;
    else if (arg === '--tags-only') opts.tagsOnly = true;
    else if (arg === '--source') opts.source = argv[++i];
    else if (arg === '--license') opts.license = argv[++i];
  }
  return opts;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const opts = parseCliArgs(process.argv.slice(2));
  if (!opts.inputPath || !opts.outputPath) {
    console.error('Usage: node scripts/convert_ecdict_to_jsonl.mjs --format <ecdict|cedict|glossary> --input <path> --output <path> [--limit N] [--tags-only]');
    process.exit(1);
  }
  convertFile(opts)
    .then(({ written }) => {
      console.log(`Converted ${written} records (${opts.format}) -> ${opts.outputPath}`);
    })
    .catch((err) => {
      console.error(err.message || err);
      process.exit(1);
    });
}
