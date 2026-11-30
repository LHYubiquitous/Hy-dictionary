"""Phase 0 adapter for one original XHTML fixture schema with exact raw fallback."""

from __future__ import annotations

import html
import re
import xml.etree.ElementTree as ET
from dataclasses import dataclass, field

MAX_PARSE_BYTES = 128 * 1024
SCHEMA = "hy-fixture-v1"
FORBIDDEN_DECLARATION = re.compile(r"<!\s*(?:DOCTYPE|ENTITY)\b", re.IGNORECASE)


@dataclass(frozen=True)
class SourceRecord:
    source_id: str
    ordinal: int
    raw_markup: str = field(repr=False)


@dataclass(frozen=True)
class DictionaryField:
    value: str
    source_id: str
    ordinal: int
    provenance: str = "dictionary-authored"


@dataclass(frozen=True)
class Sense:
    part_of_speech: DictionaryField
    definition: DictionaryField
    examples: tuple[DictionaryField, ...]


@dataclass(frozen=True)
class AdaptedEntry:
    source: SourceRecord = field(repr=False)
    headword: DictionaryField | None
    senses: tuple[Sense, ...]
    status: str

    def raw_source_as_html(self) -> str:
        """Display the complete source as text, never as executable markup."""
        return '<pre class="raw-entry-source">' + html.escape(
            self.source.raw_markup, quote=True
        ) + "</pre>"


def _text(element: ET.Element) -> str:
    return " ".join("".join(element.itertext()).split())


def _field(value: str, source: SourceRecord) -> DictionaryField:
    return DictionaryField(value=value, source_id=source.source_id, ordinal=source.ordinal)


def _raw_only(source: SourceRecord) -> AdaptedEntry:
    return AdaptedEntry(source=source, headword=None, senses=(), status="raw_only")


def _valid_shape(root: ET.Element) -> bool:
    if root.tag != "article" or root.attrib != {"data-schema": SCHEMA}:
        return False
    if root.text and root.text.strip():
        return False
    for element in root.iter():
        if element.tail and element.tail.strip():
            return False
        if element.tag == "article":
            if element is not root:
                return False
        elif element.tag == "h1":
            if element.attrib != {"class": "headword"} or element not in root:
                return False
        elif element.tag == "section":
            if element.get("class") != "sense" or set(element.attrib) != {"class", "data-pos"}:
                return False
            if element not in root or not element.get("data-pos", "").strip():
                return False
            if element.text and element.text.strip():
                return False
        elif element.tag == "p":
            if element.get("class") not in {"definition", "example"} or set(element.attrib) != {"class"}:
                return False
            if any(child.tag not in {"em", "strong", "span"} for child in element.iter() if child is not element):
                return False
        elif element.tag in {"em", "strong", "span"}:
            if element.attrib:
                return False
        else:
            return False
    return all(child.tag in {"h1", "section"} for child in root)


def adapt(source: SourceRecord) -> AdaptedEntry:
    if not source.source_id or source.ordinal < 0:
        raise ValueError("invalid source identity")
    try:
        raw_bytes = source.raw_markup.encode("utf-8")
    except UnicodeEncodeError:
        return _raw_only(source)
    if len(raw_bytes) > MAX_PARSE_BYTES or FORBIDDEN_DECLARATION.search(source.raw_markup):
        return _raw_only(source)
    try:
        root = ET.fromstring(raw_bytes)
    except ET.ParseError:
        return _raw_only(source)
    if not _valid_shape(root):
        return _raw_only(source)

    headings = root.findall("./h1")
    sections = root.findall("./section")
    if len(headings) != 1 or not sections or not _text(headings[0]):
        return _raw_only(source)
    senses: list[Sense] = []
    for section in sections:
        if any(child.tag != "p" for child in section):
            return _raw_only(source)
        definitions = [child for child in section if child.get("class") == "definition"]
        examples = [child for child in section if child.get("class") == "example"]
        if len(definitions) != 1 or not _text(definitions[0]) or any(not _text(example) for example in examples):
            return _raw_only(source)
        senses.append(
            Sense(
                part_of_speech=_field(section.attrib["data-pos"], source),
                definition=_field(_text(definitions[0]), source),
                examples=tuple(_field(_text(example), source) for example in examples),
            )
        )
    return AdaptedEntry(
        source=source,
        headword=_field(_text(headings[0]), source),
        senses=tuple(senses),
        status="structured_with_raw",
    )
