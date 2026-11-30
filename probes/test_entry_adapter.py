import html
from pathlib import Path
import unittest

from entry_adapter import MAX_PARSE_BYTES, SourceRecord, adapt


FIXTURES = Path(__file__).with_name("fixtures")


class EntryAdapterTest(unittest.TestCase):
    def record(self, filename: str) -> SourceRecord:
        return SourceRecord("original-fixture", 7, (FIXTURES / filename).read_text(encoding="utf-8"))

    def test_known_schema_preserves_raw_and_provenance(self):
        source = self.record("structured_entry.xhtml")
        result = adapt(source)
        self.assertEqual(result.status, "structured_with_raw")
        self.assertEqual(result.source.raw_markup, source.raw_markup)
        self.assertEqual(result.headword.value, "orbit")
        self.assertEqual(len(result.senses), 2)
        self.assertEqual(result.senses[0].part_of_speech.value, "noun")
        self.assertEqual(result.senses[1].definition.value, "To travel around a central body.")
        self.assertEqual(result.senses[1].examples[0].provenance, "dictionary-authored")
        self.assertEqual(result.senses[1].examples[0].source_id, "original-fixture")
        self.assertEqual(result.senses[1].examples[0].ordinal, 7)

    def test_unknown_schema_keeps_complete_escaped_raw(self):
        source = self.record("complex_raw_entry.html")
        result = adapt(source)
        self.assertEqual(result.status, "raw_only")
        self.assertIsNone(result.headword)
        self.assertEqual(result.senses, ())
        self.assertEqual(result.source.raw_markup, source.raw_markup)
        safe = result.raw_source_as_html()
        self.assertIn("&lt;script&gt;", safe)
        self.assertIn("&lt;img", safe)
        self.assertNotIn("<script", safe)
        self.assertNotIn("<img", safe)
        self.assertNotIn("onclick=\"", safe)
        escaped_body = safe.removeprefix('<pre class="raw-entry-source">').removesuffix("</pre>")
        self.assertEqual(html.unescape(escaped_body), source.raw_markup)

    def test_known_schema_with_extra_script_falls_back(self):
        source = self.record("structured_entry.xhtml")
        hostile = source.raw_markup.replace("</article>", "<script>bad()</script></article>")
        result = adapt(SourceRecord(source.source_id, source.ordinal, hostile))
        self.assertEqual(result.status, "raw_only")
        self.assertEqual(result.source.raw_markup, hostile)

    def test_unmapped_text_or_nested_paragraph_falls_back(self):
        source = self.record("structured_entry.xhtml")
        extra = source.raw_markup.replace(
            '<section class="sense" data-pos="noun">',
            '<section class="sense" data-pos="noun">unmapped text',
        )
        self.assertEqual(adapt(SourceRecord("fixture", 0, extra)).status, "raw_only")
        nested = source.raw_markup.replace(
            "A path traced around a central body.",
            "A path <p class=\"example\">nested</p> around a central body.",
        )
        self.assertEqual(adapt(SourceRecord("fixture", 0, nested)).status, "raw_only")

    def test_unbounded_or_malformed_markup_falls_back(self):
        self.assertEqual(adapt(SourceRecord("fixture", 0, "<article")).status, "raw_only")
        self.assertEqual(
            adapt(SourceRecord("fixture", 0, "x" * (MAX_PARSE_BYTES + 1))).status,
            "raw_only",
        )
        self.assertEqual(
            adapt(SourceRecord("fixture", 0, '<!DOCTYPE a [<!ENTITY x "boom">]><article/>')).status,
            "raw_only",
        )
        self.assertEqual(adapt(SourceRecord("fixture", 0, "\ud800")).status, "raw_only")


if __name__ == "__main__":
    unittest.main()
