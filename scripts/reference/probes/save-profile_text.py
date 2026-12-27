#!/usr/bin/env python3
"""Text id (hex) -> TXT_ name and English/ADDON text.  usage: save-profile_text.py 2d3 2d7 ... | -g REGEX"""

import struct
import sys
import re
import os

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
B = open(R + "/game/fr3.exe", "rb").read()


def off(v):
    return v - 0x544000 + 0x141E00


def ws(v):
    o = off(v)
    r = ""
    while B[o : o + 2] != b"\0\0":
        r += B[o : o + 2].decode("utf-16le")
        o += 2
    return r


T = {}
for f in ("ADDON", "TLATE_EN"):
    for line in (
        open(f"{R}/game/LANGUAGE/{f}.DAT", "rb").read().decode("utf-16").splitlines()
    ):
        m = re.match(r"\s*(TXT_\w+)[ \t]+(.*?)\s*$", line)
        if m:
            T[m[1]] = m[2]


def name(i):
    return ws(struct.unpack_from("<I", B, off(0x592E90) + 4 * i)[0])


if __name__ == "__main__":
    a = sys.argv[1:]
    ids = [int(x, 16) for x in a] if a and a[0] != "-g" else []
    if not ids:
        i = 0
        while True:
            try:
                n = name(i)
            except Exception:
                break
            if not n.startswith("TXT_"):
                break
            if re.search(a[1], n + " " + T.get(n, ""), re.I):
                ids.append(i)
            i += 1
    for i in ids:
        print(hex(i), name(i), "|", T.get(name(i)))
