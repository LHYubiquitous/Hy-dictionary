#!/usr/bin/env python3
"""Build open-source German -> Chinese dictionaries from WikDict/FreeDict & Kaikki/Wiktionary (CC BY-SA 4.0).

Outputs:
  1. `<prefix>.hydict.tsv.gz` — Hy-dictionary compact TSV pack (`# hydict-tsv-v1`)
  2. `<prefix>.dsl.gz`        — ABBYY Lingvo UTF-8 DSL archive (readable by `hy_core::dsl`)
  3. `<prefix>.manifest.json` — SHA-256, entry counts, sizes, and CC BY-SA 4.0 attribution

Sources:
  - FreeDict + WikDict TEI P5 (`deu-zho.tei`, CC BY-SA 4.0):
    German headwords, IPA, POS, noun gender (`der`/`die`/`das`), and Chinese translations.
  - Chinese Wiktionary (`zh-extract.jsonl.gz`, filtered to `lang_code == "de"`, CC BY-SA 4.0):
    Native Chinese definitions, IPA, POS, noun gender, and bilingual examples.
  - Kaikki / English Wiktionary (`kaikki.org-dictionary-German.jsonl.gz`, CC BY-SA 4.0):
    Rich IPA, noun gender/plural forms, English glosses, and `zh`/`cmn` translations.
  - Optional local HanDeDict CEDICT-format file (`--input-handedict`, CC BY-SA 2.0/3.0).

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

WIKDICT_TEI_URL = "https://download.wikdict.com/dictionaries/tei/recommended/deu-zho.tei"
WIKDICT_ZH_DE_URL = "https://download.wikdict.com/dictionaries/tei/recommended/zho-deu.tei"
ZH_WIKTIONARY_URL = "https://kaikki.org/dictionary/downloads/zh/zh-extract.jsonl.gz"
EN_WIKTIONARY_URL = "https://kaikki.org/dictionary/German/kaikki.org-dictionary-German.jsonl.gz"

LICENSE_ID = "CC BY-SA 4.0"
ATTRIBUTION_URL = "https://www.wikdict.com/ · https://kaikki.org/dictionary/German/"

POS_TO_DE_LABEL = {
    "n": "Subst.",
    "pn": "Eigenname",
    "v": "Verb",
    "noun": "Subst.",
    "verb": "Verb",
    "adj": "Adj.",
    "adv": "Adv.",
    "pron": "Pron.",
    "prep": "Präp.",
    "conj": "Konj.",
    "intj": "Interj.",
    "particle": "Part.",
    "num": "Num.",
    "name": "Eigenname",
    "phrase": "Wendung",
    "proverb": "Sprichwort",
    "det": "Art.",
    "article": "Art.",
    "abbrev": "Abk.",
    "prefix": "Präf.",
    "suffix": "Suff.",
}

TEI_GENDER_LABELS = {
    "masc": "der (m)",
    "m": "der (m)",
    "fem": "die (f)",
    "f": "die (f)",
    "neut": "das (n)",
    "n": "das (n)",
}

LATIN_RE = re.compile(r"[A-Za-z\u00C0-\u024F]")
CJK_RE = re.compile(r"[\u3400-\u4DBF\u4E00-\u9FFF]")
WS_RE = re.compile(r"\s+")
CEDICT_LINE_RE = re.compile(r"^(\S+)\s+(\S+)\s+\[([^\]]+)\]\s+/(.+)/\s*$")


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
                    padded = f" {exp} "
                    for marker, label in (
                        (" m ", "der (m)"),
                        (" f ", "die (f)"),
                        (" n ", "das (n)"),
                        (" pl ", "Pl."),
                    ):
                        if marker in padded and label not in notes:
                            notes.append(label)
    forms = obj.get("forms")
    if isinstance(forms, list):
        for form in forms:
            if not isinstance(form, dict):
                continue
            tags = set(form.get("tags") or [])
            if "canonical" in tags:
                if "masculine" in tags and "der (m)" not in notes:
                    notes.append("der (m)")
                if "feminine" in tags and "die (f)" not in notes:
                    notes.append("die (f)")
                if "neuter" in tags and "das (n)" not in notes:
                    notes.append("das (n)")
            if "plural" in tags and "nominative" in tags:
                pl_form = clean_ws(str(form.get("form") or ""))
                if pl_form and len(pl_form) <= 40:
                    tag = f"Pl. {pl_form}"
                    if tag not in notes:
                        notes.append(tag)
    return " · ".join(notes[:3])


def is_pure_form_of_sense(sense: dict) -> bool:
    if sense.get("form_of") or sense.get("alt_of"):
        return True
    tags = set(sense.get("tags") or [])
    if "form-of" in tags or "alt-of" in tags:
        return True
    return False


class EntryRecord:
    __slots__ = ("headword", "ipa", "pos", "zh_glosses", "en_glosses", "note", "examples")

    def __init__(self, headword: str, ipa: str, pos: str, note: str):
        self.headword = headword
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

    def add_example(self, de_text: str, zh_text: str = "") -> None:
        de = clean_ws(de_text)
        zh = clean_ws(zh_text)
        if not de or len(self.examples) >= 3:
            return
        formatted = f"{de} — {zh}" if zh else de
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
    """Ingest FreeDict+WikDict TEI P5 XML (`deu-zho.tei`, CC BY-SA 4.0)."""
    ns = {"t": "http://www.tei-c.org/ns/1.0"}
    tree = ET.parse(str(tei_path))
    root = tree.getroot()
    added = 0

    for entry in root.findall(".//t:entry", ns):
        orth = clean_ws(entry.findtext("t:form/t:orth", "", ns))
        if not orth or not LATIN_RE.search(orth) or len(orth) > 80:
            continue
        pron = clean_ws(entry.findtext("t:form/t:pron", "", ns))
        pos_raw = clean_ws(entry.findtext("t:gramGrp/t:pos", "", ns)).lower()
        pos = POS_TO_DE_LABEL.get(pos_raw, pos_raw)
        gen_raw = clean_ws(entry.findtext("t:gramGrp/t:gen", "", ns)).lower()
        note = TEI_GENDER_LABELS.get(gen_raw, "")

        zh_quotes: List[str] = []
        de_defs: List[str] = []
        for sense in entry.findall("t:sense", ns):
            for q in sense.findall("t:cit[@type='trans']/t:quote", ns):
                text = clean_ws(q.text or "")
                base = clean_ws(re.sub(r"\s*\[[^\]]+\]\s*$", "", text))
                chosen = base if base and CJK_RE.search(base) else text
                if chosen and CJK_RE.search(chosen) and chosen not in zh_quotes:
                    zh_quotes.append(chosen)
            for d in sense.findall(".//t:def", ns):
                d_text = clean_ws(d.text or "")
                if d_text and d_text not in de_defs:
                    de_defs.append(d_text)

        if not zh_quotes:
            continue

        key = (orth.lower(), pos)
        rec = records.get(key)
        if rec is None:
            rec = EntryRecord(orth, pron, pos, note)
            records[key] = rec
        else:
            if pron and not rec.ipa:
                rec.ipa = pron
            if note and not rec.note:
                rec.note = note

        for z in zh_quotes:
            rec.add_zh(z)
        for d in de_defs:
            rec.add_en(d)
        added += 1

    return added


def ingest_wikdict_zh_de_tei(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    tei_path: Path,
) -> int:
    """Ingest FreeDict+WikDict TEI P5 XML (`zho-deu.tei`, CC BY-SA 4.0) by inverting DE glosses -> ZH."""
    ns = {"t": "http://www.tei-c.org/ns/1.0"}
    tree = ET.parse(str(tei_path))
    root = tree.getroot()
    added = 0

    for entry in root.findall(".//t:entry", ns):
        orth_zh = clean_ws(entry.findtext("t:form/t:orth", "", ns))
        if not orth_zh or not CJK_RE.search(orth_zh):
            continue
        pos_raw = clean_ws(entry.findtext("t:gramGrp/t:pos", "", ns)).lower()
        pos = POS_TO_DE_LABEL.get(pos_raw, pos_raw)

        for sense in entry.findall("t:sense", ns):
            for q in sense.findall("t:cit[@type='trans']/t:quote", ns):
                de_text = clean_ws(q.text or "")
                if not de_text or not LATIN_RE.search(de_text) or len(de_text) > 64 or len(de_text.split()) > 4:
                    continue
                key = (de_text.lower(), pos)
                rec = records.get(key)
                if rec is None:
                    rec = EntryRecord(de_text, "", pos, "")
                    records[key] = rec
                    added += 1
                rec.add_zh(orth_zh)

    return added


def ingest_zh_wiktionary(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    objs: Iterable[dict],
    include_form_of: bool = False,
) -> int:
    """Ingest German entries (`lang_code == 'de'`) from Chinese Wiktionary (`zh-extract`)."""
    added_or_updated = 0
    for obj in objs:
        if obj.get("lang_code") != "de":
            continue
        raw_word = clean_ws(str(obj.get("word") or ""))
        if not raw_word or not LATIN_RE.search(raw_word) or len(raw_word) > 80:
            continue
        pos_raw = str(obj.get("pos") or "").strip().lower()
        pos = POS_TO_DE_LABEL.get(pos_raw, pos_raw)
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
                    ex_de = clean_ws(str(ex.get("text") or ""))
                    ex_zh = clean_ws(str(ex.get("translation") or ""))
                    if ex_de and LATIN_RE.search(ex_de):
                        examples.append((ex_de, ex_zh))

        if not glosses:
            continue

        ipa = extract_ipa(obj)
        note = extract_grammar_note(obj)
        key = (raw_word.lower(), pos)
        rec = records.get(key)
        if rec is None:
            rec = EntryRecord(raw_word, ipa, pos, note)
            records[key] = rec
        else:
            if ipa and not rec.ipa:
                rec.ipa = ipa
            if note and not rec.note:
                rec.note = note

        for g in glosses:
            rec.add_zh(g)
        for ex_de, ex_zh in examples:
            rec.add_example(ex_de, ex_zh)
        added_or_updated += 1
    return added_or_updated


def ingest_en_wiktionary(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    objs: Iterable[dict],
    include_form_of: bool = False,
) -> int:
    """Ingest German entries from Kaikki/English Wiktionary with `zh`/`cmn` translations."""
    touched = 0
    for obj in objs:
        if obj.get("lang_code") not in (None, "de"):
            continue
        raw_word = clean_ws(str(obj.get("word") or ""))
        if not raw_word or not LATIN_RE.search(raw_word) or len(raw_word) > 80:
            continue
        pos_raw = str(obj.get("pos") or "").strip().lower()
        pos = POS_TO_DE_LABEL.get(pos_raw, pos_raw)
        key = (raw_word.lower(), pos)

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

        ipa = extract_ipa(obj)
        note = extract_grammar_note(obj)
        if existing is None:
            existing = EntryRecord(raw_word, ipa, pos, note)
            records[key] = existing
        else:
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


def _strip_parentheticals(raw: str) -> str:
    """Remove parenthetical grammar/domain notes like `(S)`, `(u.E.)`, `(Adj)` cleanly."""
    out = []
    depth = 0
    for ch in raw:
        if ch == "(":
            depth += 1
        elif ch == ")":
            if depth > 0:
                depth -= 1
        elif depth == 0:
            out.append(ch)
    return clean_ws("".join(out))


def ingest_handedict(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    path: Path,
) -> int:
    """Ingest local HanDeDict CEDICT-format file (CC BY-SA 2.0/3.0) by inverting DE glosses -> ZH
    with scored ranking so sole/first short primary Chinese translations outrank rare compounds."""
    opener = gzip.open if str(path).endswith(".gz") else open
    # key_lower -> (preferred_display_hw, [(score_tuple, zh_simp), ...])
    candidates: "OrderedDict[str, Tuple[str, List[Tuple[Tuple[int, int, int, int], str]]]]" = OrderedDict()

    with opener(path, "rt", encoding="utf-8", errors="replace") as fh:
        for line_idx, raw_line in enumerate(fh):
            line = raw_line.strip()
            if not line or line.startswith("#"):
                continue
            m = CEDICT_LINE_RE.match(line)
            if not m:
                continue
            _trad, simp, _pinyin, glosses_str = m.groups()
            if not CJK_RE.search(simp):
                continue
            zh_len = len(simp)

            for gloss_idx, raw_gloss in enumerate(glosses_str.split("/")):
                cleaned = _strip_parentheticals(raw_gloss)
                if not cleaned:
                    continue
                low_cleaned = cleaned.lower()
                if low_cleaned.startswith(("s. ", "vgl. ", "siehe ")):
                    continue

                subs = [s.strip(" -–—…!?.") for s in re.split(r"[,;]", cleaned)]
                subs = [clean_ws(s) for s in subs if clean_ws(s)]
                if not subs:
                    continue
                is_multi_sub = 1 if len(subs) > 1 else 0

                for sub in subs:
                    if not LATIN_RE.search(sub) or len(sub) > 48 or len(sub.split()) > 3:
                        continue
                    low_sub = sub.lower()
                    if low_sub.startswith(("s. ", "vgl. ", "siehe ")):
                        continue
                    score = (is_multi_sub, min(gloss_idx, 10), zh_len, line_idx)
                    bucket = candidates.get(low_sub)
                    if bucket is None:
                        candidates[low_sub] = (sub, [(score, simp)])
                    else:
                        disp, items = bucket
                        if sub[:1].isupper() and not disp[:1].isupper():
                            bucket = (sub, items)
                            candidates[low_sub] = bucket
                        bucket[1].append((score, simp))

    existing_by_hw: Dict[str, EntryRecord] = {}
    for (rec_hw, _rec_pos), rec in records.items():
        existing_by_hw.setdefault(rec_hw, rec)

    added = 0
    for low_key, (display_hw, scored_items) in candidates.items():
        scored_items.sort(key=lambda pair: pair[0])
        existing_rec = existing_by_hw.get(low_key)
        if existing_rec is None:
            existing_rec = EntryRecord(display_hw, "", "", "HanDeDict")
            records[(low_key, "")] = existing_rec
            existing_by_hw[low_key] = existing_rec
            added += 1

        # Add top 6 ranked Chinese glosses without duplicating or overwriting higher-priority WikDict glosses
        added_zh = 0
        for _score, zh_simp in scored_items:
            if zh_simp not in existing_rec.zh_glosses:
                existing_rec.add_zh(zh_simp)
                added_zh += 1
                if added_zh >= 6:
                    break

    return added


def write_outputs(
    records: "OrderedDict[Tuple[str, str], EntryRecord]",
    out_dir: Path,
    prefix: str,
    sources_used: List[str],
    max_entries: Optional[int] = None,
) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    items = [r for r in records.values() if r.zh_glosses]
    items.sort(key=lambda r: (r.headword.lower(), r.pos))
    if max_entries is not None and max_entries > 0:
        items = items[:max_entries]

    tsv_gz_path = out_dir / f"{prefix}.hydict.tsv.gz"
    dsl_gz_path = out_dir / f"{prefix}.dsl.gz"
    manifest_path = out_dir / f"{prefix}.manifest.json"

    has_handedict = any(Path(source).name == "handedict.u8" for source in sources_used)
    name = "WikDict + HanDeDict German-Chinese (CC BY-SA 4.0)" if has_handedict else "Wiktionary German-Chinese (CC BY-SA 4.0)"
    attribution_url = (
        "https://github.com/LHYubiquitous/Hy-dictionary/blob/main/LICENSE_AUDIT.md"
        if has_handedict else "https://www.wikdict.com/"
    )
    meta = {
        "name": name,
        "license": LICENSE_ID,
        "attribution_url": attribution_url,
        "domain": "de-zh",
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
                row = [
                    escape_tsv(r.headword),
                    escape_tsv(r.ipa),
                    escape_tsv(r.pos),
                    escape_tsv(en_joined),
                    escape_tsv(zh_joined),
                    escape_tsv(r.note),
                    escape_tsv(ex_joined),
                ]
                tf.write("\t".join(row) + "\n")

    # 2. Write ABBYY Lingvo `.dsl.gz` (grouped by lowercased headword)
    grouped: "OrderedDict[str, List[EntryRecord]]" = OrderedDict()
    for r in items:
        grouped.setdefault(r.headword.lower(), []).append(r)

    with gzip.GzipFile(filename=str(dsl_gz_path), mode="wb", compresslevel=9, mtime=0) as raw_gz:
        with io.TextIOWrapper(raw_gz, encoding="utf-8", newline="\n") as df:
            df.write('#NAME "Wiktionary German-Chinese (CC BY-SA 4.0)"\n')
            df.write('#INDEX_LANGUAGE "German"\n')
            df.write('#CONTENTS_LANGUAGE "Chinese"\n\n')
            for recs in grouped.values():
                primary = recs[0]
                # Prefer capitalized noun form as primary display headword when present
                display_hw = primary.headword
                for r in recs:
                    if r.headword[:1].isupper():
                        display_hw = r.headword
                        break
                df.write(f"{escape_dsl(display_hw)}\n")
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

    attribution = "Wiktionary contributors via WikDict (CC BY-SA 4.0)"
    if has_handedict:
        attribution += "; HanDeDict contributors (CC BY-SA 3.0), adapted and combined under CC BY-SA 4.0"
    manifest = {
        "schema_version": 1,
        "id": prefix,
        "name": meta["name"],
        "license": LICENSE_ID,
        "attribution": attribution,
        "attribution_url": attribution_url,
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
    """Offline synthetic smoke test verifying TEI, zh/en Wiktionary, HanDeDict, and DSL/TSV outputs."""
    import tempfile

    sample_zh = [
        {
            "lang_code": "de",
            "word": "Straße",
            "pos": "noun",
            "forms": [{"form": "Straße", "tags": ["canonical", "feminine"]}],
            "sounds": [{"ipa": "[ˈʃtʁaːsə]"}],
            "senses": [
                {
                    "glosses": ["街道，马路"],
                    "examples": [{"text": "Die Straße ist breit.", "translation": "这条街道很宽。"}],
                }
            ],
        },
        {
            "lang_code": "de",
            "word": "aufmachen",
            "pos": "verb",
            "sounds": [{"ipa": "[ˈaʊ̯fˌmaxn̩]"}],
            "senses": [{"glosses": ["打开，开启"]}],
        },
        {
            "lang_code": "en",
            "word": "street",
            "pos": "noun",
            "senses": [{"glosses": ["街道"]}],
        },
    ]
    sample_en = [
        {
            "lang_code": "de",
            "word": "Straße",
            "pos": "noun",
            "forms": [
                {"form": "Straße", "tags": ["canonical", "feminine"]},
                {"form": "Straßen", "tags": ["nominative", "plural"]},
            ],
            "senses": [{"glosses": ["street, road"]}],
            "translations": [{"code": "zh", "word": "大街"}],
        },
        {
            "lang_code": "de",
            "word": "Übung",
            "pos": "noun",
            "forms": [{"form": "Übung", "tags": ["canonical", "feminine"]}],
            "sounds": [{"ipa": "[ˈyːbʊŋ]"}],
            "senses": [{"glosses": ["exercise, practice"]}],
            "translations": [{"code": "cmn", "word": "练习"}],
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
            '<entry><form><orth>Haus</orth><pron>haʊ̯s</pron></form><gramGrp><pos>n</pos><gen>neut</gen></gramGrp>'
            '<sense><cit type="trans" xml:lang="zh"><quote>房子</quote><quote>房屋 [fáng wū]</quote></cit>'
            '<sense><def>Gebäude zum Wohnen</def></sense></sense></entry>'
            '</body></text></TEI>\n',
            encoding="utf-8",
        )
        assert ingest_wikdict_tei(records, sample_tei) == 1

        sample_hd = Path(td) / "handedict.u8"
        sample_hd.write_text(
            "# HanDeDict sample\n"
            "水電煤 水电煤 [shui3 dian4 mei2] /Wasser, Strom und Gas/Wasser (S)/\n"
            "大小 大小 [da4 xiao3] /Größe (u.E.)/Format/\n"
            "水 水 [shui3] /Wasser (S)/\n",
            encoding="utf-8",
        )
        assert ingest_handedict(records, sample_hd) == 4
        assert records[("wasser", "")].zh_glosses[0] == "水", records[("wasser", "")].zh_glosses
        assert "水电煤" in records[("wasser", "")].zh_glosses

        sample_zh_de_tei = Path(td) / "sample-zh-de.tei"
        sample_zh_de_tei.write_text(
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            '<TEI xmlns="http://www.tei-c.org/ns/1.0"><text><body>'
            '<entry><form><orth>时间</orth></form><gramGrp><pos>n</pos></gramGrp>'
            '<sense><cit type="trans" xml:lang="de"><quote>Zeit</quote></cit></sense></entry>'
            '</body></text></TEI>\n',
            encoding="utf-8",
        )
        assert ingest_wikdict_zh_de_tei(records, sample_zh_de_tei) == 1

        manifest = write_outputs(records, Path(td), "de-zh-test", ["synthetic-self-test"])
        assert manifest["entry_count"] == 9, manifest
        assert manifest["unique_headwords"] == 9, manifest
        with gzip.open(Path(td) / "de-zh-test.hydict.tsv.gz", "rt", encoding="utf-8") as f:
            tsv_text = f.read()
        assert tsv_text.startswith("# hydict-tsv-v1\t")
        assert '"domain":"de-zh"' in tsv_text
        assert "Straße" in tsv_text and "街道，马路；大街" in tsv_text
        assert "Übung" in tsv_text and "练习" in tsv_text
        assert "Haus" in tsv_text and "房子；房屋" in tsv_text
        assert "Größe" in tsv_text and "大小" in tsv_text
        assert "Wasser" in tsv_text and "\t水；水电煤\t" in tsv_text
        assert "Zeit" in tsv_text and "时间" in tsv_text
        with gzip.open(Path(td) / "de-zh-test.dsl.gz", "rt", encoding="utf-8") as f:
            dsl_text = f.read()
        assert '#INDEX_LANGUAGE "German"' in dsl_text
        assert "[trn]街道，马路；大街[/trn]" in dsl_text
        assert "[trn]房子；房屋[/trn]" in dsl_text
    print("build_de_zh_dict.py self-test OK (9 synthetic entries across TEI + zh/de TEI + zh/en Wiktionary + scored HanDeDict verified).")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--source",
        choices=(
            "wikdict-tei",
            "zh-wiktionary",
            "en-wiktionary",
            "handedict",
            "wikdict-handedict",
            "both",
            "all",
        ),
        default="wikdict-tei",
        help="Open-source dictionary source(s) to ingest (default: wikdict-tei).",
    )
    parser.add_argument("--input-tei", type=Path, default=None, help="Local deu-zho.tei path.")
    parser.add_argument("--input-tei-zh-de", type=Path, default=None, help="Optional local zho-deu.tei path.")
    parser.add_argument("--input-zh", type=Path, default=None, help="Local zh-extract.jsonl.gz path.")
    parser.add_argument("--input-en", type=Path, default=None, help="Local kaikki.org-dictionary-German.jsonl.gz path.")
    parser.add_argument("--input-handedict", type=Path, default=None, help="Local HanDeDict CEDICT-format file path.")
    parser.add_argument("--cache-dir", type=Path, default=Path(".tools/scratch/wikdict-cache"), help="Download cache dir.")
    parser.add_argument("--out-dir", type=Path, default=Path(".tools/scratch/de-zh-dist"), help="Output directory.")
    parser.add_argument("--prefix", default="de-zh-wiktionary", help="Output filename prefix.")
    parser.add_argument("--max-entries", type=int, default=None, help="Optional cap on emitted entries.")
    parser.add_argument("--include-form-of", action="store_true", help="Keep inflected form-of entries.")
    parser.add_argument("--self-test", action="store_true", help="Run offline synthetic self-test and exit.")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    records: "OrderedDict[Tuple[str, str], EntryRecord]" = OrderedDict()
    sources_used: List[str] = []

    if args.source in ("wikdict-tei", "wikdict-handedict", "all"):
        tei_path = args.input_tei or download_file(WIKDICT_TEI_URL, args.cache_dir / "deu-zho.tei")
        t0 = time.time()
        n_tei = ingest_wikdict_tei(records, tei_path)
        print(f"[wikdict-tei] ingested {n_tei} German entries in {time.time() - t0:.2f}s", file=sys.stderr)
        sources_used.append(WIKDICT_TEI_URL)

    if args.input_tei_zh_de is not None:
        t0 = time.time()
        n_zh_de = ingest_wikdict_zh_de_tei(records, args.input_tei_zh_de)
        print(f"[wikdict-zh-de-tei] ingested {n_zh_de} German entries in {time.time() - t0:.2f}s", file=sys.stderr)
        sources_used.append(WIKDICT_ZH_DE_URL)

    if args.source in ("zh-wiktionary", "both", "all"):
        zh_path = args.input_zh or download_file(ZH_WIKTIONARY_URL, args.cache_dir / "zh-extract.jsonl.gz")
        t0 = time.time()
        n_zh = ingest_zh_wiktionary(records, iter_jsonl_gz(zh_path), include_form_of=args.include_form_of)
        print(f"[zh-wiktionary] ingested {n_zh} German entries in {time.time() - t0:.1f}s", file=sys.stderr)
        sources_used.append(ZH_WIKTIONARY_URL)

    if args.source in ("en-wiktionary", "both", "all"):
        en_path = args.input_en or download_file(EN_WIKTIONARY_URL, args.cache_dir / "kaikki.org-dictionary-German.jsonl.gz")
        t0 = time.time()
        n_en = ingest_en_wiktionary(records, iter_jsonl_gz(en_path), include_form_of=args.include_form_of)
        print(f"[en-wiktionary] enriched/added {n_en} German entries in {time.time() - t0:.1f}s", file=sys.stderr)
        sources_used.append(EN_WIKTIONARY_URL)

    if args.input_handedict is not None or args.source in ("handedict", "wikdict-handedict"):
        if args.input_handedict is None:
            parser.error(f"--input-handedict is required when --source {args.source}")
        t0 = time.time()
        n_hd = ingest_handedict(records, args.input_handedict)
        print(f"[handedict] ingested {n_hd} German entries in {time.time() - t0:.2f}s", file=sys.stderr)
        sources_used.append(str(args.input_handedict.name))

    manifest = write_outputs(records, args.out_dir, args.prefix, sources_used, max_entries=args.max_entries)
    print(json.dumps(manifest, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
