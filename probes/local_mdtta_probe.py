"""Stream a private local MDX/MDD pair and report only sanitized counts."""

from __future__ import annotations

import argparse
import collections
import hashlib
import time
from pathlib import Path

from mdtta.reader import MDD, MDX


def fingerprint(path: Path) -> tuple[int, str]:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return path.stat().st_size, digest.hexdigest()[:12]


def paired_files(directory: Path) -> tuple[Path, Path]:
    mdx_files = list(directory.glob("*.mdx"))
    if len(mdx_files) != 1:
        raise ValueError("expected exactly one MDX in sample directory")
    mdx = mdx_files[0]
    mdd = mdx.with_suffix(".mdd")
    if not mdd.is_file():
        raise ValueError("paired MDD not found")
    return mdx, mdd


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample_dir", type=Path)
    args = parser.parse_args()
    mdx, mdd = paired_files(args.sample_dir)
    for kind, path in (("MDX", mdx), ("MDD", mdd)):
        size, sha_prefix = fingerprint(path)
        print(f"{kind}: bytes={size} sha256_prefix={sha_prefix}")

    targets = {"run", "went", "back out of"}
    matches: dict[str, list[tuple[int, bool]]] = {key: [] for key in targets}
    headwords = collections.Counter()
    redirect_total = 0
    started = time.perf_counter()
    mdx_count = 0
    for key, record in MDX(str(mdx)).items():
        mdx_count += 1
        headword = key.decode("utf-8", errors="replace")
        headwords[headword] += 1
        is_link = record.lstrip().startswith(b"@@@LINK")
        redirect_total += is_link
        if headword in targets:
            matches[headword].append((len(record), is_link))
    print(f"mdx_scan_seconds={time.perf_counter() - started:.3f}")
    print(
        f"entries={mdx_count} "
        f"duplicate_headword_groups={sum(n > 1 for n in headwords.values())} "
        f"redirect_records={redirect_total}"
    )
    for word in sorted(targets):
        rows = matches[word]
        print(
            f"lookup={word!r} count={len(rows)} "
            f"redirects={sum(is_link for _, is_link in rows)} "
            f"bytes={[size for size, _ in rows]}"
        )

    classes = collections.Counter()
    representative: dict[str, int] = {}
    started = time.perf_counter()
    for key, record in MDD(str(mdd)).items():
        suffix = Path(key.decode("utf-8", errors="replace").replace("\\", "/")).suffix.lower()
        kind = (
            "css" if suffix == ".css" else
            "image" if suffix in {".png", ".jpg", ".jpeg", ".gif", ".svg"} else
            "audio" if suffix in {".mp3", ".wav", ".ogg", ".spx"} else
            "other"
        )
        classes[kind] += 1
        representative.setdefault(kind, len(record))
    print(f"mdd_scan_seconds={time.perf_counter() - started:.3f}")
    print(f"resources={sum(classes.values())} classes={dict(classes)}")
    print(f"representative_resource_bytes={representative}")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"probe_error={type(exc).__name__}")
        raise SystemExit(1) from None
