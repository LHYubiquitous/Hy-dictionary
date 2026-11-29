"""Bounded MDict header probe; deliberately does not claim entry support."""

from __future__ import annotations

import argparse
import json
import struct
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

MAX_HEADER_BYTES = 1024 * 1024


def inspect_header(path: Path) -> dict[str, object]:
    if path.suffix.lower() not in {".mdx", ".mdd"}:
        raise ValueError("expected .mdx or .mdd")
    with path.open("rb") as stream:
        length_bytes = stream.read(4)
        if len(length_bytes) != 4:
            raise ValueError("truncated header length")
        length = struct.unpack(">I", length_bytes)[0]
        if not 0 < length <= MAX_HEADER_BYTES:
            raise ValueError("header exceeds configured size limit")
        header = stream.read(length)
        checksum_bytes = stream.read(4)
        if len(header) != length or len(checksum_bytes) != 4:
            raise ValueError("truncated header")
        checksum = struct.unpack("<I", checksum_bytes)[0]
        if zlib.adler32(header) != checksum:
            raise ValueError("header checksum mismatch")
        try:
            root = ET.fromstring(header.decode("utf-16le").rstrip("\x00"))
        except (UnicodeError, ET.ParseError) as error:
            raise ValueError("invalid MDict header XML") from error
        if root.tag not in {"Dictionary", "Library_Data"}:
            raise ValueError("unexpected MDict root element")
        return {
            "kind": path.suffix.lower()[1:],
            "file_bytes": path.stat().st_size,
            "header_bytes": length,
            "header_checksum_ok": True,
            "generated_by_engine_version": root.get("GeneratedByEngineVersion"),
            "required_engine_version": root.get("RequiredEngineVersion"),
            "encoding": root.get("Encoding"),
            "encrypted": root.get("Encrypted"),
        }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    args = parser.parse_args()
    for path in args.files:
        try:
            print(json.dumps(inspect_header(path), ensure_ascii=False))
        except (OSError, ValueError) as error:
            print(json.dumps({"kind": path.suffix.lower()[1:], "error": str(error)}))
            raise SystemExit(1) from error


if __name__ == "__main__":
    main()
