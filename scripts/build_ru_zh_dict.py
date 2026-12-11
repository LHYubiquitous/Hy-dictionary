#!/usr/bin/env python3
"""Build open-source Russian -> Chinese dictionaries from WikDict/FreeDict & Kaikki/Wiktionary (CC BY-SA 4.0).

Outputs:
  1. `<prefix>.hydict.tsv.gz` — Hy-dictionary compact TSV pack (`# hydict-tsv-v1`)
  2. `<prefix>.dsl.gz`        — ABBYY Lingvo UTF-8 DSL archive (readable by `hy_core::dsl`)
  3. `<prefix>.manifest.json` — SHA-256, entry counts, sizes, and CC BY-SA 4.0 attribution

Sources (all CC BY-SA 4.0):
  - FreeDict + WikDict TEI P5 (`rus-zho.tei`, ~2 MB, ~6,090 Russian headwords):
    Fast download with Russian monolingual `<def>`, POS, gender, and Chinese translations.
  - Chinese Wiktionary (`zh-extract.jsonl.gz`, filtered to `lang_code == "ru"`):
    Native Chinese definitions, stress marks, IPA, POS, and bilingual examples.
  - English Wiktionary (`kaikki.org-dictionary-Russian.jsonl.gz`):
    Rich IPA, canonical stressed headwords, English glosses, and `zh`/`cmn` translations.

Python 3.9+ standard library only (zero external dependencies).
"""

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import time
import urllib.request
import xml.etree.ElementTree as ET
from collections import OrderedDict
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Tuple

WIKDICT_TEI_URL = "https://download.wikdict.com/dictionaries/tei/recommended/rus-zho.tei"
ZH_WIKTIONARY_URL = "https://kaikki.org/dictionary/downloads/zh/zh-extract.jsonl.gz"
EN_WIKTIONARY_URL = "https://kaikki.org/dictionary/Russian/kaikki.org-dictionary-Russian.jsonl.gz"

LICENSE_ID = "CC BY-SA 4.0"
ATTRIBUTION_URL = "https://www.wikdict.com/ · https://kaikki.org/dictionary/Russian/"

POS_TO_RU_LABEL = {
    "n": "сущ.",
    "pn": "имя собств.",
    "v": "гл.",
    "noun": "сущ.",
    "verb": "гл.",
    "adj": "прил.",
    "adv": "нареч.",
    "pron": "мест.",
    "prep": "предл.",
    "conj": "союз",
    "intj": "межд.",
    "particle": "част.",
    "num": "числ.",
    "name": "имя собств.",
    "phrase": "выраж.",
    "proverb": "посл.",
    "det": "опред.",
    "abbrev": "сокр.",
    "prefix": "прист.",
    "suffix": "суф.",
}

TEI_GENDER_LABELS = {
    "masc": "阳性",
    "fem": "阴性",
    "neut": "中性",
}

CYRILLIC_RE = re.compile(r"[\u0400-\u04FF]")
CJK_RE = re.compile(r"[\u3400-\u4DBF\u4E00-\u9FFF]")
STRESS_RE = re.compile("[\u0301\u0300]")
WS_RE = re.compile(r"\s+")

# Entries that are purely grammatical inflection pointers (e.g. "xxx 的复数形式")
# are skipped when we already have lemmas + runtime Russian lemmatization in hy-core.
FORM_OF_TAGS = {
    "form-of",
    "inflection-of",
    "plural",
    "genitive",
    "dative",
    "accusative",
    "instrumental",
    "prepositional",
    "vocative",
    "past",
    "present",
    "future",
    "imperative",
    "participle",
    "gerund",
    "comparative",
    "superlative",
    "short-form",
    "first-person",
    "second-person",
    "third-person",
}


def strip_stress(text: str) -> str:
    return STRESS_RE.sub("", text)


def clean_ws(text: str) -> str:
    return WS_RE.sub(" ", text).strip()


def escape_tsv(text: str) -> str:
    return (
        text.replace("\\", "\\\\")
        .replace("\t", "\\t")
        .replace("\r", "")
        .replace("\n", "\\n")
    )


def escape_dsl(text: str) -> str:
    return (
        text.replace("\\", "\\\\")
        .replace("[", "\\[")
        .replace("]", "\\]")
        .replace("{", "\\{")
        .replace("}", "\\}")
        .replace("\r", "")
        .replace("\n", " ")
    )


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def download_file(url: str, dest: Path) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists() and dest.stat().st_size > 1024:
        print(f"[cache] reusing {dest} ({dest.stat().st_size / (1024 * 1024):.1f} MiB)", file=sys.stderr)
        return dest
    tmp = dest.with_suffix(dest.suffix + ".part")
    print(f"[download] {url} -> {dest}", file=sys.stderr)
    # Prefer curl when available (resumes cleanly and avoids urllib TLS/UA quirks).
    curl_ok = False
    try:
        res = subprocess.run(
            ["curl", "-fL", "--retry", "3", "--connect-timeout", "20", "-o", str(tmp), url],
            check=False,
        )
        curl_ok = res.returncode == 0
    except FileNotFoundError:
        curl_ok = False
    if not curl_ok:
        req = urllib.request.Request(url, headers={"User-Agent": "Hy-dictionary-builder/1.0"})
        with urllib.request.urlopen(req, timeout=60) as resp, tmp.open("wb") as out:
            while True:
                chunk = resp.read(1024 * 1024)
                if not chunk:
                    break
                out.write(chunk)
    os.replace(tmp, dest)
    return dest


def extract_canonical_stressed(obj: dict, word: str) -> str:
    forms = obj.get("forms")
    if isinstance(forms, list):
        for form in forms:
            if not isinstance(form, dict):
                continue
            tags = form.get("tags") or []
            val = form.get("form")
            if isinstance(val, str) and "canonical" in tags:
                cleaned = clean_ws(val)
                if cleaned and CYRILLIC_RE.search(cleaned):
                    return cleaned
    return word


def extract_ipa(obj: dict) -> str:
    sounds = obj.get("sounds")
    if not isinstance(sounds, list):
        return ""
    for s in sounds:
        if not isinstance(s, dict):
            continue
        ipa = s.get("ipa")
        if isinstance(ipa, str) and ipa.strip():
            return clean_ws(ipa)
    return ""


def extract_grammar_note(obj: dict) -> str:
    notes: List[str] = []
    head_templates = obj.get("head_templates")
    if isinstance(head_templates, list):
        for ht in head_templates[:1]:
            if isinstance(ht, dict):
                exp = ht.get("expansion")
                if isinstance(exp, str):
                    for marker, label in (
                        (" m ", "阳性"),
                        (" f ", "阴性"),
                        (" n ", "中性"),
                        (" impf", "未完成体"),
                        (" pf", "完成体"),
                        (" anim", "动物名词"),
                        (" inan", "非动物名词"),
                    ):
                        if marker in f" {exp} " and label not in notes:
                            notes.append(label)
    forms = obj.get("forms")
    if isinstance(forms, list):
        for form in forms:
            if not isinstance(form, dict):
                continue
            tags = set(form.get("tags") or [])
            if "canonical" in tags:
                if "masculine" in tags and "阳性" not in notes:
                    notes.append("阳性")
                if "feminine" in tags and "阴性" not in notes:
                    notes.append("阴性")
                if "neuter" in tags and "中性" not in notes:
                    notes.append("中性")
                if "imperfective" in tags and "未完成体" not in notes:
                    notes.append("未完成体")
                if "perfective" in tags and "完成体" not in notes:
                    notes.append("完成体")
    return " · ".join(notes[:3])


def is_pure_form_of_sense(sense: dict) -> bool:
    if sense.get("form_of") or sense.get("alt_of"):
        return True
    tags = set(sense.get("tags") or [])
    if "form-of" in tags or "alt-of" in tags:
        return True
    return False


class EntryRecord:
    __slots__ = ("headword", "display_headword", "ipa", "pos", "zh_glosses", "en_glosses", "note", "examples")

    def __init__(self, headword: str, display_headword: str, ipa: str, pos: str, note: str):
        self.headword = headword
        self.display_headword = display_headword
        self.ipa = ipa
        self.pos = pos
        self.zh_glosses: List[str] = []
        self.en_glosses: List[str] = []
        self.note = note
        self.examples: List[str] = []

    def add_zh(self, text: str) -> None:
        t = clean_ws(text)
        if t and t not in self.zh_glosses and len(self.zh_glosses) < 8:
            self.zh_glosses.append(t)

    def add_en(self, text: str) -> None:
        t = clean_ws(text)
        if t and t not in self.en_glosses and len(self.en_glosses) < 4:
            self.en_glosses.append(t)

    def add_example(self, ru_text: str, zh_text: str = "") -> None:
        ru = clean_ws(ru_text)
        zh = clean_ws(zh_text)
        if not ru or len(self.examples) >= 3:
            return
        formatted = f"{ru} — {zh}" if zh else ru
        if formatted not in self.examples:
            self.examples.append(formatted)


def iter_jsonl_gz(path: Path) -> Iterable[dict]:
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            try:
                yield json.loads(line)
            except json.JSONDecodeError:
                continue


def ingest_wikdict_tei(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    tei_path: Path,
) -> int:
    """Ingest FreeDict+WikDict TEI P5 XML (`rus-zho.tei`, CC BY-SA 4.0)."""
    ns = {"t": "http://www.tei-c.org/ns/1.0"}
    tree = ET.parse(str(tei_path))
    root = tree.getroot()
    added = 0

    for entry in root.findall(".//t:entry", ns):
        orth = clean_ws(entry.findtext("t:form/t:orth", "", ns))
        if not orth or not CYRILLIC_RE.search(orth) or len(orth) > 64:
            continue
        headword = strip_stress(orth)
        pron = clean_ws(entry.findtext("t:form/t:pron", "", ns))
        pos_raw = clean_ws(entry.findtext("t:gramGrp/t:pos", "", ns)).lower()
        pos = POS_TO_RU_LABEL.get(pos_raw, pos_raw)
        gen_raw = clean_ws(entry.findtext("t:gramGrp/t:gen", "", ns)).lower()
        note = TEI_GENDER_LABELS.get(gen_raw, "")

        zh_quotes: List[str] = []
        ru_defs: List[str] = []
        for sense in entry.findall("t:sense", ns):
            for q in sense.findall("t:cit[@type='trans']/t:quote", ns):
                text = clean_ws(q.text or "")
                # Strip redundant trailing pinyin annotation `[...]` if base Chinese already present
                base = clean_ws(re.sub(r"\s*\[[^\]]+\]\s*$", "", text))
                chosen = base if base and CJK_RE.search(base) else text
                if chosen and CJK_RE.search(chosen) and chosen not in zh_quotes:
                    zh_quotes.append(chosen)
            for d in sense.findall(".//t:def", ns):
                d_text = clean_ws(d.text or "")
                if d_text and d_text not in ru_defs:
                    ru_defs.append(d_text)

        if not zh_quotes:
            continue

        key = (headword.lower(), pos)
        rec = records.get(key)
        if rec is None:
            rec = EntryRecord(headword, orth, pron, pos, note)
            records[key] = rec
        else:
            if pron and not rec.ipa:
                rec.ipa = pron
            if note and not rec.note:
                rec.note = note

        for z in zh_quotes:
            rec.add_zh(z)
        for d in ru_defs:
            rec.add_en(d)
        added += 1

    return added


def ingest_zh_wiktionary(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    objs: Iterable[dict],
    include_form_of: bool = False,
) -> int:
    """Ingest Russian entries (`lang_code == 'ru'`) from Chinese Wiktionary (`zh-extract`)."""
    added_or_updated = 0
    for obj in objs:
        if obj.get("lang_code") != "ru":
            continue
        raw_word = clean_ws(str(obj.get("word") or ""))
        if not raw_word or not CYRILLIC_RE.search(raw_word):
            continue
        if len(raw_word) > 64:
            continue
        headword = strip_stress(raw_word)
        pos_raw = str(obj.get("pos") or "").strip().lower()
        pos = POS_TO_RU_LABEL.get(pos_raw, pos_raw)
        senses = obj.get("senses")
        if not isinstance(senses, list) or not senses:
            continue

        glosses: List[str] = []
        examples: List[Tuple[str, str]] = []
        for sense in senses:
            if not isinstance(sense, dict):
                continue
            if not include_form_of and is_pure_form_of_sense(sense):
                continue
            raw_glosses = sense.get("glosses") or sense.get("raw_glosses") or []
            if isinstance(raw_glosses, list):
                for g in raw_glosses:
                    if isinstance(g, str):
                        g_clean = clean_ws(g)
                        if g_clean and CJK_RE.search(g_clean) and g_clean not in glosses:
                            glosses.append(g_clean)
            raw_ex = sense.get("examples") or []
            if isinstance(raw_ex, list):
                for ex in raw_ex:
                    if not isinstance(ex, dict):
                        continue
                    ex_ru = clean_ws(str(ex.get("text") or ""))
                    ex_zh = clean_ws(str(ex.get("translation") or ""))
                    if ex_ru and CYRILLIC_RE.search(ex_ru):
                        examples.append((ex_ru, ex_zh))

        if not glosses:
            continue

        display_hw = extract_canonical_stressed(obj, raw_word)
        ipa = extract_ipa(obj)
        note = extract_grammar_note(obj)
        key = (headword.lower(), pos)
        rec = records.get(key)
        if rec is None:
            rec = EntryRecord(headword, display_hw, ipa, pos, note)
            records[key] = rec
        else:
            if "\u0301" in display_hw and "\u0301" not in rec.display_headword:
                rec.display_headword = display_hw
            if ipa and not rec.ipa:
                rec.ipa = ipa
            if note and not rec.note:
                rec.note = note

        for g in glosses:
            rec.add_zh(g)
        for ex_ru, ex_zh in examples:
            rec.add_example(ex_ru, ex_zh)
        added_or_updated += 1
    return added_or_updated


def ingest_en_wiktionary(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    objs: Iterable[dict],
    include_form_of: bool = False,
) -> int:
    """Ingest Russian entries from English Wiktionary that have `zh`/`cmn` translations,
    and enrich existing `zh-wiktionary` entries with IPA, stressed headword, and English gloss."""
    touched = 0
    for obj in objs:
        if obj.get("lang_code") not in (None, "ru"):
            continue
        raw_word = clean_ws(str(obj.get("word") or ""))
        if not raw_word or not CYRILLIC_RE.search(raw_word) or len(raw_word) > 64:
            continue
        headword = strip_stress(raw_word)
        pos_raw = str(obj.get("pos") or "").strip().lower()
        pos = POS_TO_RU_LABEL.get(pos_raw, pos_raw)
        key = (headword.lower(), pos)

        zh_translations: List[str] = []
        raw_trans = obj.get("translations") or []
        if isinstance(raw_trans, list):
            for tr in raw_trans:
                if not isinstance(tr, dict):
                    continue
                code = str(tr.get("code") or tr.get("lang_code") or "").lower()
                if code in ("zh", "cmn", "zh-hans", "zh-cn"):
                    w = clean_ws(str(tr.get("word") or ""))
                    if w and CJK_RE.search(w) and w not in zh_translations:
                        zh_translations.append(w)

        existing = records.get(key)
        if existing is None and not zh_translations:
            continue

        senses = obj.get("senses") or []
        en_glosses: List[str] = []
        if isinstance(senses, list):
            for sense in senses:
                if not isinstance(sense, dict):
                    continue
                if not include_form_of and is_pure_form_of_sense(sense):
                    continue
                for g in sense.get("glosses") or []:
                    if isinstance(g, str):
                        gc = clean_ws(g)
                        if gc and gc not in en_glosses:
                            en_glosses.append(gc)

        if existing is None and not en_glosses and not include_form_of:
            continue

        display_hw = extract_canonical_stressed(obj, raw_word)
        ipa = extract_ipa(obj)
        note = extract_grammar_note(obj)

        if existing is None:
            existing = EntryRecord(headword, display_hw, ipa, pos, note)
            records[key] = existing
        else:
            if "\u0301" in display_hw and "\u0301" not in existing.display_headword:
                existing.display_headword = display_hw
            if ipa and not existing.ipa:
                existing.ipa = ipa
            if note and not existing.note:
                existing.note = note

        for z in zh_translations:
            existing.add_zh(z)
        for e in en_glosses:
            existing.add_en(e)
        touched += 1
    return touched


def write_outputs(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    out_dir: Path,
    prefix: str,
    sources_used: List[str],
    max_entries: Optional[int] = None,
) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    # Sort deterministically by lowercased headword then POS
    items = [r for r in records.values() if r.zh_glosses]
    items.sort(key=lambda r: (r.headword.lower(), r.pos))
    if max_entries is not None and max_entries > 0:
        items = items[:max_entries]

    tsv_gz_path = out_dir / f"{prefix}.hydict.tsv.gz"
    dsl_gz_path = out_dir / f"{prefix}.dsl.gz"
    manifest_path = out_dir / f"{prefix}.manifest.json"

    meta = {
        "name": "Wiktionary Russian-Chinese (CC BY-SA 4.0)",
        "license": LICENSE_ID,
        "attribution_url": ATTRIBUTION_URL,
        "domain": "ru-zh",
    }

    # 1. Write Hy-dictionary compact `.hydict.tsv.gz` (`# hydict-tsv-v1`)
    with gzip.GzipFile(filename=str(tsv_gz_path), mode="wb", compresslevel=9, mtime=0) as raw_gz:
        with io.TextIOWrapper(raw_gz, encoding="utf-8", newline="\n") as tf:
            tf.write("# hydict-tsv-v1\t" + json.dumps(meta, ensure_ascii=False, separators=(",", ":")) + "\n")
            tf.write("headword\tphonetic\tpos\tdefinition\ttranslation\tdomain_or_note\texamples\n")
            for r in items:
                zh_joined = "；".join(r.zh_glosses)
                en_joined = "; ".join(r.en_glosses)
                ex_joined = " | ".join(r.examples)
                # Store display headword with stress marks; core normalizer strips stress marks on lookup.
                row = [
                    escape_tsv(r.display_headword),
                    escape_tsv(r.ipa),
                    escape_tsv(r.pos),
                    escape_tsv(en_joined),
                    escape_tsv(zh_joined),
                    escape_tsv(r.note),
                    escape_tsv(ex_joined),
                ]
                tf.write("\t".join(row) + "\n")

    # 2. Write ABBYY Lingvo `.dsl.gz` (grouped by display headword so homographs share one DSL entry)
    grouped: "OrderedDict[str, List[EntryRecord]]" = OrderedDict()
    for r in items:
        grouped.setdefault(r.headword.lower(), []).append(r)

    with gzip.GzipFile(filename=str(dsl_gz_path), mode="wb", compresslevel=9, mtime=0) as raw_gz:
        with io.TextIOWrapper(raw_gz, encoding="utf-8", newline="\n") as df:
            df.write('#NAME "Wiktionary Russian-Chinese (CC BY-SA 4.0)"\n')
            df.write('#INDEX_LANGUAGE "Russian"\n')
            df.write('#CONTENTS_LANGUAGE "Chinese"\n\n')
            for recs in grouped.values():
                primary = recs[0]
                # Pick a stressed form as display headword if any POS record has one
                display_hw = primary.display_headword
                for r in recs:
                    if "\u0301" in r.display_headword:
                        display_hw = r.display_headword
                        break
                df.write(f"{escape_dsl(display_hw)}\n")
                if strip_stress(display_hw).lower() != display_hw.lower():
                    df.write(f"{escape_dsl(strip_stress(display_hw))}\n")
                ipa = next((r.ipa for r in recs if r.ipa), "")
                if ipa:
                    df.write(f"\t[t]{escape_dsl(ipa)}[/t]\n")
                for r in recs:
                    pos_prefix = f"[p]{escape_dsl(r.pos)}[/p] " if r.pos else ""
                    note_suffix = f" [i]({escape_dsl(r.note)})[/i]" if r.note else ""
                    zh_joined = "；".join(r.zh_glosses)
                    df.write(f"\t[m1]{pos_prefix}[trn]{escape_dsl(zh_joined)}[/trn]{note_suffix}[/m]\n")
                    if r.en_glosses:
                        df.write(f"\t[m2][i]{escape_dsl('; '.join(r.en_glosses))}[/i][/m]\n")
                    for ex in r.examples:
                        df.write(f"\t[m2][ex]{escape_dsl(ex)}[/ex][/m]\n")
                df.write("\n")

    attribution = (
        "Wiktionary contributors via FreeDict / WikDict (DBnary) and/or kaikki.org (CC BY-SA 4.0)"
    )
    manifest = {
        "schema_version": 1,
        "id": prefix,
        "name": meta["name"],
        "license": LICENSE_ID,
        "attribution": attribution,
        "attribution_url": ATTRIBUTION_URL,
        "sources": sources_used,
        "built_at_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "entry_count": len(items),
        "unique_headwords": len(grouped),
        "artifacts": {
            "hydict_tsv_gz": {
                "filename": tsv_gz_path.name,
                "size_bytes": tsv_gz_path.stat().st_size,
                "sha256": sha256_file(tsv_gz_path),
            },
            "dsl_gz": {
                "filename": dsl_gz_path.name,
                "size_bytes": dsl_gz_path.stat().st_size,
                "sha256": sha256_file(dsl_gz_path),
            },
        },
    }
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return manifest


def run_self_test() -> int:
    """Offline synthetic smoke test verifying extraction + `.hydict.tsv.gz` + `.dsl.gz` output."""
    import tempfile

    sample_zh = [
        {
            "lang_code": "ru",
            "word": "привет",
            "pos": "intj",
            "forms": [{"form": "приве́т", "tags": ["canonical"]}],
            "sounds": [{"ipa": "[prʲɪˈvʲet]"}],
            "senses": [
                {
                    "glosses": ["你好，嗨"],
                    "examples": [{"text": "Привет, как дела?", "translation": "你好，最近怎么样？"}],
                }
            ],
        },
        {
            "lang_code": "ru",
            "word": "книга",
            "pos": "noun",
            "forms": [{"form": "кни́га", "tags": ["canonical", "feminine"]}],
            "sounds": [{"ipa": "[ˈknʲiɡə]"}],
            "senses": [{"glosses": ["书，书籍"]}],
        },
        {
            "lang_code": "en",
            "word": "book",
            "pos": "noun",
            "senses": [{"glosses": ["书"]}],
        },
    ]
    sample_en = [
        {
            "lang_code": "ru",
            "word": "книга",
            "pos": "noun",
            "forms": [{"form": "кни́га", "tags": ["canonical", "feminine"]}],
            "senses": [{"glosses": ["book"]}],
            "translations": [{"code": "zh", "word": "书本"}],
        },
        {
            "lang_code": "ru",
            "word": "алгоритм",
            "pos": "noun",
            "forms": [{"form": "алгори́тм", "tags": ["canonical", "masculine"]}],
            "sounds": [{"ipa": "[ɐɫɡɐˈrʲitm]"}],
            "senses": [{"glosses": ["algorithm"]}],
            "translations": [{"code": "cmn", "word": "算法"}],
        },
    ]

    records: "OrderedDict[Tuple[str, str], EntryRecord]" = OrderedDict()
    assert ingest_zh_wiktionary(records, sample_zh) == 2
    assert ingest_en_wiktionary(records, sample_en) == 2

    with tempfile.TemporaryDirectory() as td:
        sample_tei = Path(td) / "sample.tei"
        sample_tei.write_text(
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            '<TEI xmlns="http://www.tei-c.org/ns/1.0"><text><body>'
            '<entry><form><orth>мир</orth></form><gramGrp><pos>n</pos><gen>masc</gen></gramGrp>'
            '<sense><cit type="trans" xml:lang="zh"><quote>世界</quote><quote>和平 [hé píng]</quote></cit>'
            '<sense><def>пространство существования</def></sense></sense></entry>'
            '</body></text></TEI>\n',
            encoding="utf-8",
        )
        assert ingest_wikdict_tei(records, sample_tei) == 1
        manifest = write_outputs(records, Path(td), "ru-zh-test", ["synthetic-self-test"])
        assert manifest["entry_count"] == 4, manifest
        assert manifest["unique_headwords"] == 4, manifest
        with gzip.open(Path(td) / "ru-zh-test.hydict.tsv.gz", "rt", encoding="utf-8") as f:
            tsv_text = f.read()
        assert tsv_text.startswith("# hydict-tsv-v1\t")
        assert "приве́т" in tsv_text and "你好，嗨" in tsv_text
        assert "алгори́тм" in tsv_text and "算法" in tsv_text
        assert "мир" in tsv_text and "世界；和平" in tsv_text
        with gzip.open(Path(td) / "ru-zh-test.dsl.gz", "rt", encoding="utf-8") as f:
            dsl_text = f.read()
        assert '#INDEX_LANGUAGE "Russian"' in dsl_text
        assert "[trn]书，书籍；书本[/trn]" in dsl_text
    print("build_ru_zh_dict.py self-test OK (4 synthetic entries across TEI + zh/en Wiktionary verified).")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--source",
        choices=("wikdict-tei", "zh-wiktionary", "en-wiktionary", "both", "all"),
        default="wikdict-tei",
        help="Open-source CC BY-SA 4.0 dictionary source(s) to ingest (default: wikdict-tei).",
    )
    parser.add_argument("--input-tei", type=Path, default=None, help="Local rus-zho.tei path.")
    parser.add_argument("--input-zh", type=Path, default=None, help="Local zh-extract.jsonl.gz path.")
    parser.add_argument("--input-en", type=Path, default=None, help="Local kaikki.org-dictionary-Russian.jsonl.gz path.")
    parser.add_argument("--cache-dir", type=Path, default=Path(".tools/scratch/wikdict-cache"), help="Download cache dir.")
    parser.add_argument("--out-dir", type=Path, default=Path(".tools/scratch/ru-zh-dist"), help="Output directory.")
    parser.add_argument("--prefix", default="ru-zh-wiktionary", help="Output filename prefix.")
    parser.add_argument("--max-entries", type=int, default=None, help="Optional cap on emitted entries.")
    parser.add_argument("--include-form-of", action="store_true", help="Keep inflected form-of entries.")
    parser.add_argument("--self-test", action="store_true", help="Run offline synthetic self-test and exit.")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    records: "OrderedDict[Tuple[str, str], EntryRecord]" = OrderedDict()
    sources_used: List[str] = []

    if args.source in ("wikdict-tei", "all"):
        tei_path = args.input_tei or download_file(WIKDICT_TEI_URL, args.cache_dir / "rus-zho.tei")
        t0 = time.time()
        n_tei = ingest_wikdict_tei(records, tei_path)
        print(f"[wikdict-tei] ingested {n_tei} Russian entries in {time.time() - t0:.2f}s", file=sys.stderr)
        sources_used.append(WIKDICT_TEI_URL)

    if args.source in ("zh-wiktionary", "both", "all"):
        zh_path = args.input_zh or download_file(ZH_WIKTIONARY_URL, args.cache_dir / "zh-extract.jsonl.gz")
        t0 = time.time()
        n_zh = ingest_zh_wiktionary(records, iter_jsonl_gz(zh_path), include_form_of=args.include_form_of)
        print(f"[zh-wiktionary] ingested {n_zh} Russian entries in {time.time() - t0:.1f}s", file=sys.stderr)
        sources_used.append(ZH_WIKTIONARY_URL)

    if args.source in ("en-wiktionary", "both", "all"):
        en_path = args.input_en or download_file(EN_WIKTIONARY_URL, args.cache_dir / "kaikki.org-dictionary-Russian.jsonl.gz")
        t0 = time.time()
        n_en = ingest_en_wiktionary(records, iter_jsonl_gz(en_path), include_form_of=args.include_form_of)
        print(f"[en-wiktionary] enriched/added {n_en} Russian entries in {time.time() - t0:.1f}s", file=sys.stderr)
        sources_used.append(EN_WIKTIONARY_URL)

    manifest = write_outputs(records, args.out_dir, args.prefix, sources_used, max_entries=args.max_entries)
    print(json.dumps(manifest, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
