"""Protect the Windows font workaround without a build-time fontTools dependency."""

from hashlib import sha256
from pathlib import Path
import struct
import unittest

from scripts import build_windows_ui_font as builder


ROOT = Path(__file__).resolve().parents[2]


def tables(data: bytes) -> dict[bytes, bytes]:
    result = {}
    for index in range(int.from_bytes(data[4:6], "big")):
        tag, _, offset, length = struct.unpack_from(">4sIII", data, 12 + index * 16)
        result[tag] = data[offset:offset + length]
    return result


class WindowsUiFontTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.original = (ROOT / "assets/fonts/GeistVF.ttf").read_bytes()
        cls.windows = (ROOT / "assets/fonts/GeistVF-Windows.ttf").read_bytes()

    def test_compatibility_face_preserves_every_other_font_table(self):
        before, after = tables(self.original), tables(self.windows)
        self.assertEqual(set(before) - set(after), {b"MVAR"})
        self.assertEqual(set(after) - set(before), set())
        for tag, data in after.items():
            with self.subTest(table=tag):
                if tag == b"head":
                    self.assertEqual(data[:8] + data[12:], before[tag][:8] + before[tag][12:])
                else:
                    self.assertEqual(data, before[tag])
        for tag in (b"fvar", b"gvar", b"HVAR", b"glyf", b"hmtx", b"name"):
            self.assertIn(tag, after)
        self.assertEqual(struct.unpack_from(">hhh", after[b"hhea"], 4), (1005, -295, 0))

    def test_output_is_reproducible_and_has_valid_sfnt_checksums(self):
        self.assertEqual(builder.build(self.original), self.windows)
        self.assertEqual(sha256(self.original).hexdigest(), builder.SOURCE_SHA256)
        words = struct.unpack(f">{len(self.windows) // 4}I", self.windows)
        self.assertEqual(sum(words) & 0xFFFFFFFF, 0xB1B0AFBA)
        for index, (tag, data) in enumerate(tables(self.windows).items()):
            with self.subTest(table=tag):
                stored = struct.unpack_from(">I", self.windows, 12 + index * 16 + 4)[0]
                if tag == b"head":
                    data = data[:8] + bytes(4) + data[12:]
                padded = data + bytes((-len(data)) % 4)
                words = struct.unpack(f">{len(padded) // 4}I", padded)
                self.assertEqual(sum(words) & 0xFFFFFFFF, stored)

    def test_unreviewed_source_is_rejected(self):
        for source in (b"", self.original[:-1], self.windows):
            with self.assertRaises(ValueError):
                builder.build(source)


if __name__ == "__main__":
    unittest.main()
