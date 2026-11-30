import unittest

from resource_policy import resolve_resource


class ResourcePolicyTests(unittest.TestCase):
    def setUp(self):
        self.keys = {"/style.css", "/img/symbol.png"}

    def test_same_source_known_resources(self):
        for url, expected in (
            ("style.css", "/style.css"),
            ("/img/symbol.png", "/img/symbol.png"),
            ("\\img\\symbol.png", "/img/symbol.png"),
        ):
            with self.subTest(url=url):
                result = resolve_resource(url, "fixture-a", self.keys)
                self.assertEqual((result.status, result.source_id, result.key),
                                 ("ready", "fixture-a", expected))

    def test_untrusted_urls_never_resolve(self):
        for url in (
            "https://example.invalid/img/symbol.png",
            "file:///C:/img/symbol.png",
            "data:image/svg+xml,<svg>",
            "javascript:alert(1)",
            "//example.invalid/style.css",
            "\\\\server\\style.css",
            "../style.css",
            "%2e%2e/style.css",
            "%252e%252e/style.css",
            "img/../style.css",
            "img//symbol.png",
            "style.css?version=1",
            "style.css#part",
            "style.css%00",
        ):
            with self.subTest(url=url):
                self.assertEqual(resolve_resource(url, "fixture-a", self.keys).status, "blocked")

    def test_unknown_key_and_source_are_not_substituted(self):
        missing = resolve_resource("img/absent.png", "fixture-a", self.keys)
        self.assertEqual((missing.status, missing.key), ("missing_resource", None))
        invalid = resolve_resource("style.css", "../fixture-b", self.keys)
        self.assertEqual((invalid.status, invalid.source_id, invalid.key),
                         ("invalid_source", None, None))

    def test_size_and_invalid_unicode_are_blocked(self):
        self.assertEqual(resolve_resource("a" * 2049, "fixture-a", self.keys).status, "blocked")
        self.assertEqual(resolve_resource("\ud800", "fixture-a", self.keys).status, "blocked")


if __name__ == "__main__":
    unittest.main()
