#!/usr/bin/env python3
"""Validate a generated PNG preview's chunks, checksums, and image dimensions."""

from __future__ import annotations

import argparse
import struct
import sys
import zlib
from pathlib import Path

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_FILE_BYTES = 128 * 1024 * 1024


def validate_png(path: Path, expected_width: int, expected_height: int) -> None:
    data = path.read_bytes()
    if len(data) > MAX_FILE_BYTES:
        raise ValueError(f"PNG exceeds {MAX_FILE_BYTES} bytes")
    if len(data) < 33 or data[:8] != PNG_SIGNATURE:
        raise ValueError("invalid or truncated PNG signature/header")

    offset = 8
    seen_header = False
    seen_image_data = False
    seen_end = False
    width = height = 0
    compressed_bytes = 0

    while offset < len(data):
        if offset + 12 > len(data):
            raise ValueError("truncated PNG chunk header")
        length = struct.unpack_from(">I", data, offset)[0]
        chunk_type = data[offset + 4 : offset + 8]
        end = offset + 12 + length
        if end > len(data):
            raise ValueError(f"truncated {chunk_type.decode('ascii', 'replace')} chunk")

        payload_start = offset + 8
        payload_end = payload_start + length
        payload = data[payload_start:payload_end]
        expected_crc = struct.unpack_from(">I", data, payload_end)[0]
        actual_crc = zlib.crc32(data[offset + 4 : payload_end]) & 0xFFFFFFFF
        if actual_crc != expected_crc:
            raise ValueError(f"CRC mismatch in {chunk_type.decode('ascii', 'replace')} chunk")

        if not seen_header:
            if chunk_type != b"IHDR" or length != 13:
                raise ValueError("IHDR must be the first PNG chunk")
            width, height, bit_depth, color_type, compression, filtering, interlace = struct.unpack(
                ">IIBBBBB", payload
            )
            if width <= 0 or height <= 0:
                raise ValueError("PNG dimensions must be positive")
            if bit_depth != 8 or color_type != 6:
                raise ValueError("preview must be 8-bit RGBA")
            if compression != 0 or filtering != 0 or interlace != 0:
                raise ValueError("preview must use standard non-interlaced PNG encoding")
            seen_header = True
        elif chunk_type == b"IDAT":
            if seen_end:
                raise ValueError("IDAT chunk appears after IEND")
            seen_image_data = True
            compressed_bytes += length
        elif chunk_type == b"IEND":
            if length != 0:
                raise ValueError("IEND chunk must be empty")
            if not seen_image_data:
                raise ValueError("PNG contains no image data")
            seen_end = True
            offset = end
            break
        offset = end

    if not seen_header or not seen_image_data or not seen_end:
        raise ValueError("PNG is missing a required chunk")
    if offset != len(data):
        raise ValueError("unexpected data after IEND")
    if (width, height) != (expected_width, expected_height):
        raise ValueError(
            f"unexpected dimensions {width}x{height}; expected {expected_width}x{expected_height}"
        )
    if compressed_bytes == 0:
        raise ValueError("PNG has an empty image data stream")

    print(f"PASS: {path} is a valid {width}x{height} RGBA PNG ({len(data)} bytes)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    parser.add_argument("--width", type=int, default=640)
    parser.add_argument("--height", type=int, default=480)
    args = parser.parse_args()
    try:
        validate_png(args.path, args.width, args.height)
    except (OSError, ValueError, struct.error) as error:
        print(f"PNG validation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
