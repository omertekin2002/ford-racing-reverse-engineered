#!/usr/bin/env python3
"""Packs what menu_walk.py has recorded as test data of rust/crates/fr3-play/tests/menus.rs.

  menu_walk_pack.py OUT NAME [EVERY [WITHOUT,WITHOUT..]]     OUT: a folder of menu_walk.py; keeps the pictures of every EVERYth pass (a multiple of 10) and of those in which the page changes, but not those
                                                              of the passes WITHOUT (pictures over pictures, which the test does not draw one by one)"""

import os
import struct
import sys
import zlib

DATA = os.path.dirname(os.path.abspath(__file__)) + "/../../../rust/crates/fr3-play/tests/data/menus_"
SIZE = 32 * 24 * 3


def main(out, name, every="10", without=""):
    with open(out + "/recording", "rb") as f:
        data = f.read()
    at = 20
    at += 4 + 12 * struct.unpack_from("<I", data, at)[0]
    at += 4 + struct.unpack_from("<I", data, at)[0]
    packed, last, before, count = data[:at], bytes(SIZE), bytes(SIZE), 0
    leave = {int(n) for n in without.split(",") if n}
    while at < len(data):
        number = struct.unpack_from("<I", data, at)[0]
        now = bytes((a + b) & 255 for a, b in zip(last, data[at + 8 : at + 8 + SIZE], strict=True))
        if (number % int(every) == 0 or number % 10) and number not in leave:
            packed += data[at : at + 8] + bytes((a - b) & 255 for a, b in zip(now, before, strict=True))
            before, count = now, count + 1
        last = now
        at += 8 + SIZE
    packed = struct.pack("<I", len(packed)) + zlib.compress(packed, 9)
    with open(DATA + name + ".bin", "wb") as f:
        f.write(packed)
    print(name, count, "pictures,", len(packed), "bytes")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
