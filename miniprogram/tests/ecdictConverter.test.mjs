import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  convertFile,
  cedictLineToRecord,
  parseCsvLine,
} from '../scripts/convert_ecdict_to_jsonl.mjs';

test('parseCsvLine handles quoted commas and escaped quotes', () => {
  const row = parseCsvLine('run,"rʌn","v. ""move fast"", operate","v. 跑，运行"');
  assert.deepEqual(row, ['run', 'rʌn', 'v. "move fast", operate', 'v. 跑，运行']);
});

test('cedictLineToRecord parses CC-CEDICT entries with CC BY-SA 4.0 attribution', () => {
  const rec = cedictLineToRecord('詞典 词典 [ci2 dian3] /dictionary/lexicon/');
  assert.equal(rec.word, '词典');
  assert.equal(rec.traditional, '詞典');
  assert.equal(rec.phonetic, 'ci2 dian3');
  assert.equal(rec.translation, 'dictionary; lexicon');
  assert.equal(rec.source, 'CC-CEDICT');
  assert.equal(rec.license, 'CC BY-SA 4.0');
});

test('convertFile converts ECDICT CSV and domain glossary CSV to CloudBase JSONL', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'hy-mp-conv-'));
  try {
    const ecdictCsv = path.join(tmpDir, 'ecdict.csv');
    const ecdictOut = path.join(tmpDir, 'ecdict.jsonl');
    fs.writeFileSync(
      ecdictCsv,
      [
        'word,phonetic,definition,translation,pos,collins,oxford,tag,bnc,frq,exchange',
        'Algorithm,ˈælɡərɪðəm,n. step-by-step procedure,n. 算法,n:100,2,1,cet6 ielts,5000,4500,',
        'obscureword,,n. rare,n. 罕见词,,0,0,,0,0,',
      ].join('\n'),
      'utf8'
    );

    const res1 = await convertFile({
      format: 'ecdict',
      inputPath: ecdictCsv,
      outputPath: ecdictOut,
      tagsOnly: true,
    });
    assert.equal(res1.written, 1);
    const lines1 = fs.readFileSync(ecdictOut, 'utf8').trim().split('\n').map((l) => JSON.parse(l));
    assert.equal(lines1[0].word, 'Algorithm');
    assert.equal(lines1[0].word_lower, 'algorithm');
    assert.equal(lines1[0].license, 'MIT');

    const glossCsv = path.join(tmpDir, 'glossary.csv');
    const glossOut = path.join(tmpDir, 'glossary.jsonl');
    fs.writeFileSync(
      glossCsv,
      'headword,translation,definition,domain,phonetic,pos\nattention mechanism,注意力机制,Weighted focus over sequence tokens,AI/ML,,n.\n',
      'utf8'
    );
    const res2 = await convertFile({
      format: 'glossary',
      inputPath: glossCsv,
      outputPath: glossOut,
      source: 'ML Glossary',
      license: 'MIT',
    });
    assert.equal(res2.written, 1);
    const lines2 = fs.readFileSync(glossOut, 'utf8').trim().split('\n').map((l) => JSON.parse(l));
    assert.equal(lines2[0].word_lower, 'attention mechanism');
    assert.equal(lines2[0].source, 'ML Glossary');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
