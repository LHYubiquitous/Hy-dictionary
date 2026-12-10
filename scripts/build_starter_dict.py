#!/usr/bin/env python3
"""
Reproducible builder for Hy-dictionary's built-in open-source starter dictionary.

Source: skywind3000/ECDICT (MIT License)
        https://github.com/skywind3000/ECDICT

Filters ECDICT down to a clean core starter vocabulary (~35k-50k high-frequency +
Oxford 3000 + Collins + CET4/6 + IELTS + TOEFL + GRE + ZK/GK/KY words), keeping
the gzipped `.hydict.tsv.gz` payload strictly <= 4 MiB while preserving phonetics,
English definitions, Chinese translations, and exam/frequency tags.

Usage:
  python3 scripts/build_starter_dict.py \
    --input /path/to/ecdict.csv \
    --output app/src-tauri/resources/starter-en-zh.hydict.tsv.gz \
    --meta app/src-tauri/resources/starter-en-zh.meta.json
"""

from __future__ import annotations

import argparse
import csv
import gzip
import hashlib
import json
import os
import sys
import urllib.request
from pathlib import Path

ECDICT_RAW_URL = "https://raw.githubusercontent.com/skywind3000/ECDICT/master/ecdict.csv"
ECDICT_LICENSE_URL = "https://github.com/skywind3000/ECDICT/blob/master/LICENSE"
ECDICT_REPO_URL = "https://github.com/skywind3000/ECDICT"

MAX_GZIP_BYTES = 4 * 1024 * 1024  # 4 MiB hard cap per PLAN_OPEN_DICT_PACKS.md

TAG_LABELS = {
    "zk": "中考",
    "gk": "高考",
    "cet4": "CET4",
    "cet6": "CET6",
    "ky": "考研",
    "toefl": "TOEFL",
    "ielts": "IELTS",
    "gre": "GRE",
}

MUST_INCLUDE = {
    "run",
    "algorithm",
    "ephemeral",
    "go",
    "went",
    "back out of",
    "heuristic",
    "ubiquitous",
    "paradigm",
    "recursion",
    "latency",
    "throughput",
}


def parse_int(val: str) -> int:
    try:
        return int(val.strip())
    except (ValueError, AttributeError):
        return 0


def escape_tsv(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace("\t", "\\t")
        .replace("\r", "")
        .replace("\n", "\\n")
    )


def normalize_multiline(raw: str) -> str:
    if not raw:
        return ""
    # ECDICT stores literal `\n` inside CSV fields.
    text = raw.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\r\n", "\n")
    lines = [line.strip() for line in text.split("\n") if line.strip()]
    return "\n".join(lines)


def format_domain_note(oxford: str, collins: int, tag: str) -> str:
    parts = []
    if oxford.strip() == "1":
        parts.append("Oxford 3000")
    if 1 <= collins <= 5:
        parts.append(f"Collins ★{collins}")
    for tok in (tag or "").split():
        label = TAG_LABELS.get(tok.lower())
        if label and label not in parts:
            parts.append(label)
    return " · ".join(parts)


def score_row(row: dict) -> tuple[bool, int]:
    """
    Returns (include, priority_score). Higher score = higher priority if trimmed
    to stay below MAX_GZIP_BYTES.
    """
    word = (row.get("word") or "").strip()
    if not word or len(word) > 64:
        return False, 0
    # Skip entries without any Chinese translation or English definition.
    trans = normalize_multiline(row.get("translation") or "")
    defn = normalize_multiline(row.get("definition") or "")
    if not trans and not defn:
        return False, 0

    low = word.lower()
    oxford = (row.get("oxford") or "").strip() == "1"
    collins = parse_int(row.get("collins") or "")
    tag = (row.get("tag") or "").strip()
    bnc = parse_int(row.get("bnc") or "")
    frq = parse_int(row.get("frq") or "")

    score = 0
    if low in MUST_INCLUDE:
        score += 100_000
    if oxford:
        score += 50_000
    if collins > 0:
        score += collins * 6_000
    if tag:
        score += 15_000 + len(tag.split()) * 2_000
    if 1 <= frq <= 50_000:
        score += max(0, 51_000 - frq)
    if 1 <= bnc <= 50_000:
        score += max(0, 51_000 - bnc)

    include = (
        low in MUST_INCLUDE
        or oxford
        or collins >= 1
        or bool(tag)
        or (1 <= frq <= 45_000)
        or (1 <= bnc <= 45_000)
    )
    # Require Chinese translation for general core words unless must-include
    if not trans and low not in MUST_INCLUDE:
        return False, 0
    return include, score


def download_ecdict(dest: Path) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    print(f"Downloading ECDICT from {ECDICT_RAW_URL} -> {dest} ...", file=sys.stderr)
    urllib.request.urlretrieve(ECDICT_RAW_URL, dest)
    return dest


def write_pack(out_path: Path, entries: list[tuple[str, str, str, str, str, str]]) -> tuple[int, str]:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    meta_header = json.dumps(
        {
            "name": "Hy-Core Open English-Chinese · MIT",
            "license": "MIT",
            "attribution_url": ECDICT_REPO_URL,
            "domain": "General",
        },
        ensure_ascii=False,
        separators=(",", ":"),
    )
    tmp_path = out_path.with_suffix(out_path.suffix + ".tmp")
    with open(tmp_path, "wb") as raw_f:
        # mtime=0 for byte-for-byte reproducible gzip output!
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, compresslevel=9, mtime=0) as gz:
            gz.write(f"# hydict-tsv-v1\t{meta_header}\n".encode("utf-8"))
            gz.write(b"headword\tphonetic\tpos\tdefinition\ttranslation\tdomain_or_note\n")
            for hw, phon, pos, defn, trans, note in entries:
                line = (
                    f"{escape_tsv(hw)}\t{escape_tsv(phon)}\t{escape_tsv(pos)}\t"
                    f"{escape_tsv(defn)}\t{escape_tsv(trans)}\t{escape_tsv(note)}\n"
                )
                gz.write(line.encode("utf-8"))
    os.replace(tmp_path, out_path)
    data = out_path.read_bytes()
    sha = hashlib.sha256(data).hexdigest()
    return len(data), sha


def load_seed_tsv(seed_path: Path) -> list[tuple[int, str, str, str, str, str, str]]:
    out: list[tuple[int, str, str, str, str, str, str]] = []
    with open(seed_path, "r", encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f, delimiter="\t")
        for row in reader:
            hw = (row.get("headword") or "").strip()
            if not hw:
                continue
            phon = (row.get("phonetic") or "").strip()
            pos = (row.get("pos") or "").strip()
            defn = normalize_multiline(row.get("definition") or "")
            trans = normalize_multiline(row.get("translation") or "")
            note = (row.get("domain_or_note") or "").strip()
            out.append((95_000, hw, phon, pos, defn, trans, note))
    return out


def build(
    input_csv: Path | None,
    seed_tsv: Path | None,
    out_path: Path,
    meta_path: Path,
    max_entries: int,
) -> None:
    candidates: list[tuple[int, str, str, str, str, str, str]] = []
    seen: set[str] = set()
    used_ecdict = False

    if input_csv and input_csv.is_file():
        used_ecdict = True
        with open(input_csv, "r", encoding="utf-8-sig", newline="") as f:
            reader = csv.DictReader(f)
            for row in reader:
                inc, score = score_row(row)
                if not inc:
                    continue
                hw = (row.get("word") or "").strip()
                key = hw.lower()
                if key in seen:
                    continue
                seen.add(key)

                phon = (row.get("phonetic") or "").strip()
                pos = ""  # ECDICT embeds pos prefixes directly per line; keep clean for POS grouping.
                defn = normalize_multiline(row.get("definition") or "")
                trans = normalize_multiline(row.get("translation") or "")
                note = format_domain_note(
                    row.get("oxford") or "",
                    parse_int(row.get("collins") or ""),
                    row.get("tag") or "",
                )
                candidates.append((score, hw, phon, pos, defn, trans, note))

    if seed_tsv and seed_tsv.is_file():
        for item in load_seed_tsv(seed_tsv):
            key = item[1].lower()
            if key not in seen:
                seen.add(key)
                candidates.append(item)

    if not candidates:
        raise SystemExit("No entries produced; provide --input ecdict.csv or --seed starter_seed_en_zh.tsv")

    # Keep top `max_entries` by priority score, then sort alphabetically for clean compression.
    candidates.sort(key=lambda x: (-x[0], x[1].lower()))
    ranked_pool = candidates[:max_entries]
    limit = len(ranked_pool)
    while True:
        cur = sorted(ranked_pool[:limit], key=lambda x: x[1].lower())
        rows = [(hw, phon, pos, defn, trans, note) for _, hw, phon, pos, defn, trans, note in cur]
        size_bytes, sha256 = write_pack(out_path, rows)
        if size_bytes <= MAX_GZIP_BYTES or limit <= 5_000:
            break
        ratio = (MAX_GZIP_BYTES * 0.96) / size_bytes
        limit = max(5_000, int(limit * ratio))

    meta = {
        "id": "hy-starter-en-zh",
        "name": "Hy-Core Open English-Chinese · MIT",
        "domain": "General",
        "format": "hydict",
        "filename": out_path.name,
        "entry_count": len(rows),
        "size_bytes": size_bytes,
        "license": "MIT",
        "attribution": (
            "ECDICT (skywind3000/ECDICT, MIT)"
            if used_ecdict
            else "Hy-dictionary Open Starter Seed (MIT; ECDICT-compatible schema)"
        ),
        "attribution_url": ECDICT_REPO_URL,
        "license_url": ECDICT_LICENSE_URL,
        "sha256": sha256,
    }
    meta_path.parent.mkdir(parents=True, exist_ok=True)
    meta_path.write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    print(
        f"Built {out_path}: {len(rows):,} entries, {size_bytes:,} bytes "
        f"({size_bytes / (1024 * 1024):.2f} MiB), sha256={sha256}"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Hy-dictionary MIT starter pack from ECDICT.")
    parser.add_argument("--input", type=Path, default=None, help="Path to local ecdict.csv")
    parser.add_argument(
        "--seed",
        type=Path,
        default=Path("scripts/starter_seed_en_zh.tsv"),
        help="MIT bilingual starter seed TSV (merged or used for offline reproducible builds)",
    )
    parser.add_argument(
        "--seed-only",
        action="store_true",
        help="Build offline strictly from --seed without attempting to download ecdict.csv",
    )
    parser.add_argument(
        "--cache",
        type=Path,
        default=Path(".tools/scratch/ecdict/ecdict.csv"),
        help="Download cache path when --input is omitted",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("app/src-tauri/resources/starter-en-zh.hydict.tsv.gz"),
    )
    parser.add_argument(
        "--meta",
        type=Path,
        default=Path("app/src-tauri/resources/starter-en-zh.meta.json"),
    )
    parser.add_argument("--max-entries", type=int, default=45_000)
    args = parser.parse_args()

    csv_path: Path | None = None
    if not args.seed_only:
        csv_path = args.input or args.cache
        if not csv_path.is_file():
            download_ecdict(csv_path)
    build(csv_path, args.seed, args.output, args.meta, args.max_entries)


if __name__ == "__main__":
    main()
