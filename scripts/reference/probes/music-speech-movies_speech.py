#!/usr/bin/env python3
"""Announcer sample table: enum name (exe 0x590ef8[id]) -> wav (english.vpc) and which files are missing / differ in German.
Prints TSV: id, enum name, English wav, seconds, German wav (when different)."""

import struct
import os

R = os.path.realpath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
)
G = R + "/game/"
E = open(G + "fr3.exe", "rb").read()
SEC = [
    (0x401000, 0x400, 0x140600),
    (0x542000, 0x140A00, 0x1400),
    (0x544000, 0x141E00, 0x57800),
    (0x8FE000, 0x199600, 0x16800),
]


def off(va):
    return next(o + va - v for v, o, s in SEC if v <= va < v + s)


def u(a):
    return struct.unpack_from("<I", E, off(a))[0]


def st(a):
    return E[off(a) : off(a) + 80].split(b"\0")[0].decode("latin1")


def vpc(p):
    b = open(p, "rb").read()
    (n,) = struct.unpack_from("<I", b)

    def z(o):
        return b[o : o + 64].split(b"\0")[0].decode("latin1")

    return {z(4 + 128 * i): z(68 + 128 * i) for i in range(n)}


def secs(p):
    b = open(p, "rb").read()
    o = 12
    rate = fact = bps = None
    blk = 0
    while o + 8 <= len(b):
        t, n = b[o : o + 4], struct.unpack_from("<I", b, o + 4)[0]
        if t == b"fmt ":
            tag, ch, rate, bps, blk, bits = struct.unpack_from("<HHIIHH", b, o + 8)
        if t == b"fact":
            (fact,) = struct.unpack_from("<I", b, o + 8)
        if t == b"data":
            dn = n
        o += 8 + n + (n & 1)
    return (fact / rate if fact else dn / bps), (tag, ch, rate, bits, blk)


if __name__ == "__main__":
    en, de = (
        vpc(G + "SND/SPEECH/ENGLISH/english.vpc"),
        vpc(G + "SND/SPEECH/GERMAN/german.vpc"),
    )
    d = G + "SND/SPEECH/ENGLISH/"
    have = {f.lower(): f for f in os.listdir(d)}
    fm = set()
    used = set()
    for i in range(0x388 // 4):
        s = st(u(0x590EF8 + 4 * i))
        w = en.get(s)
        used.add(s)
        t = ""
        if w and w.lower() + ".wav" in have:
            t, f = secs(d + have[w.lower() + ".wav"])
            fm.add(f)
            t = f"{t:.2f}"
        elif w:
            t = "MISSING"
        print(f"{i:02x}\t{s}\t{w}\t{t}\t{de.get(s) if de.get(s) != w else ''}")
    print("# formats (tag, channels, rate, bits, block):", fm)
    print(
        "# vpc entries never named by the exe:",
        {k: v for k, v in en.items() if k not in used},
    )
    print(
        "# wav files no entry uses:",
        sorted(set(have) - {v.lower() + ".wav" for v in en.values()}),
    )
