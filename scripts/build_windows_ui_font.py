#!/usr/bin/env python3
"""Build Geist's Windows compatibility face using only the Python standard library.

Windows 1809 DirectWrite misreads Geist's MVAR table as a nonzero line gap.
Keep the variable outlines, advances and all other tables byte-for-byte.
"""

from __future__ import annotations

from hashlib import sha256
from pathlib import Path
import struct


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "assets/fonts/GeistVF.ttf"
OUTPUT = ROOT / "assets/fonts/GeistVF-Windows.ttf"
SOURCE_SHA256 = "73894e0448cae90a92b6c2f8732b7bb9acb7b94c418bff559dad4a18e1de9659"


def checksum(data: bytes | bytearray) -> int:
    padded = data + bytes((-len(data)) % 4)
    return sum(value[0] for value in struct.iter_unpack(">I", padded)) & 0xFFFFFFFF


def build(source: bytes) -> bytes:
    if sha256(source).hexdigest() != SOURCE_SHA256:
        raise ValueError("Review the source font and native metrics before regenerating Geist")
    count = struct.unpack_from(">H", source, 4)[0]
    tables = []
    for index in range(count):
        tag, _, offset, length = struct.unpack_from(">4sIII", source, 12 + 16 * index)
        if tag != b"MVAR":
            data = bytearray(source[offset:offset + length])
            if tag == b"head":
                struct.pack_into(">I", data, 8, 0)
            tables.append((tag, data))
    if len(tables) != count - 1:
        raise ValueError("The pinned source must have exactly one MVAR table")
    count = len(tables)
    selector = count.bit_length() - 1
    search_range = 16 * (1 << selector)
    result = bytearray(struct.pack(">4sHHHH", source[:4], count, search_range,
                                   selector, count * 16 - search_range))
    result.extend(bytes(count * 16))
    head_offset = None
    for index, (tag, data) in enumerate(tables):
        offset = len(result)
        struct.pack_into(">4sIII", result, 12 + 16 * index,
                         tag, checksum(data), offset, len(data))
        if tag == b"head":
            head_offset = offset
        result.extend(data)
        result.extend(bytes((-len(result)) % 4))
    if head_offset is None:
        raise ValueError("The pinned source must contain a head table")
    struct.pack_into(">I", result, head_offset + 8,
                     (0xB1B0AFBA - checksum(result)) & 0xFFFFFFFF)
    return bytes(result)


def main() -> None:
    data = build(SOURCE.read_bytes())
    OUTPUT.write_bytes(data)
    print(f"{OUTPUT.name}: {len(data)} bytes, SHA256 {sha256(data).hexdigest()}")


if __name__ == "__main__":
    main()
