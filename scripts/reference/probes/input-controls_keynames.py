#!/usr/bin/env python3
"""DIK code -> name shown on the button mapping screen (0x4ca610), read from the exe jump table 0x4ca298; and the axis names 0x4cb200.
usage: input-controls_keynames.py"""

import struct
import sys
import os
import re

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
B = open(
    os.path.dirname(os.path.abspath(__file__)) + "/../../../game/fr3.exe", "rb"
).read()
import importlib

tx = importlib.import_module("save-profile_text")
code = lambda v: v - 0x401000 + 0x400


def name(dik):
    i = dik - 1
    if not 0 <= i <= 0xDC:
        return None
    t = struct.unpack_from("<I", B, code(0x4CA298) + 4 * i)[0]
    o = code(t)
    if t == 0x4CB10F:
        return ("", None)
    v = struct.unpack_from("<I", B, o + 1)[0]
    if B[o] != 0xB8 and B[o] != 0x68:
        return ("?%x" % t, None)
    if v >= 0x544000:
        return (tx.ws(v), None)
    return (tx.T.get(tx.name(v)), v)


if __name__ == "__main__":
    for d in range(1, 0xDE):
        n = name(d)
        if n != ("", None):
            print(f"{d:02x}", repr(n[0]), "" if n[1] is None else hex(n[1]))
