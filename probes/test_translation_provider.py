import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from translation_provider import translate_local


class TranslationProviderTests(unittest.TestCase):
    def test_disabled_does_not_open_provider(self):
        with patch("translation_provider.subprocess.run") as run:
            result = translate_local("An original sentence.", enabled=False, model_root=Path("missing"))
        self.assertEqual(result["status"], "disabled")
        self.assertEqual(result["source"], "An original sentence.")
        run.assert_not_called()

    def test_missing_offline_model_does_not_download(self):
        with TemporaryDirectory() as directory, patch("translation_provider.subprocess.run") as run:
            result = translate_local("An original sentence.", enabled=True, model_root=Path(directory))
        self.assertEqual(result["status"], "offline_model_missing")
        run.assert_not_called()

    def test_timeout_and_provider_error_keep_source(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            package = root / "argos-packages" / "translate-en_zh-1_9"
            package.mkdir(parents=True)
            (package / "metadata.json").write_text("{}")
            splitter = root / "argos-data" / "argos-translate" / "minisbd"
            splitter.mkdir(parents=True)
            (splitter / "en.onnx").write_bytes(b"fixture")
            with patch("translation_provider.subprocess.run", side_effect=subprocess.TimeoutExpired("worker", 1)):
                timed = translate_local("An original sentence.", enabled=True, model_root=root)
            with patch("translation_provider.subprocess.run", return_value=subprocess.CompletedProcess([], 1, "", "secret")):
                failed = translate_local("An original sentence.", enabled=True, model_root=root)
        self.assertEqual(timed["status"], "timeout")
        self.assertEqual(failed["status"], "provider_error")
        self.assertEqual(timed["source"], failed["source"])
        self.assertNotIn("secret", str(failed))


if __name__ == "__main__":
    unittest.main()
