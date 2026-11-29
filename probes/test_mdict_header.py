import struct
import tempfile
import unittest
import zlib
from pathlib import Path

from mdict_header import inspect_header


class HeaderProbeTest(unittest.TestCase):
    def make_file(self, data: bytes, suffix: str = ".mdx") -> Path:
        self.addCleanup(self.temp.cleanup)
        path = Path(self.temp.name) / ("fixture" + suffix)
        path.write_bytes(data)
        return path

    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()

    def test_valid_header(self) -> None:
        raw = b'<Dictionary GeneratedByEngineVersion="2.0" Encoding="UTF-8"/>'.decode().encode("utf-16le")
        path = self.make_file(struct.pack(">I", len(raw)) + raw + struct.pack("<I", zlib.adler32(raw)))
        self.assertEqual(inspect_header(path)["generated_by_engine_version"], "2.0")

    def test_rejects_corrupt_checksum(self) -> None:
        raw = '<Dictionary/>'.encode("utf-16le")
        path = self.make_file(struct.pack(">I", len(raw)) + raw + b"\x00" * 4)
        with self.assertRaisesRegex(ValueError, "checksum"):
            inspect_header(path)

    def test_rejects_oversized_header(self) -> None:
        path = self.make_file(struct.pack(">I", 2**32 - 1))
        with self.assertRaisesRegex(ValueError, "size limit"):
            inspect_header(path)


if __name__ == "__main__":
    unittest.main()
