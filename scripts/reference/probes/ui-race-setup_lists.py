#!/usr/bin/env python3
"""Car grid / track row order, missing thumbnails and rating bar segments from the game's data files.
(bar segments = trunc((value + 0.05f) * 8) without rounding the sum, formula at 4ab3d4)"""

import re
import struct
import os
from collections import OrderedDict

G = os.path.dirname(os.path.abspath(__file__)) + "/../../../game/"


def pcg(p):
    b = open(G + p, "rb").read()
    n = struct.unpack_from("<4I", b, 0)
    out = []
    o = 16
    first = None
    while o + 16 <= len(b):
        off, nm = struct.unpack_from("<I12s", b, o)
        if first is None:
            first = off
        nm = nm.split(b"\0")[0].decode("latin1")
        if not nm or not re.fullmatch(r"[\w\-+ .&\']+", nm):
            break
        out.append(nm.upper())
        o += 16
    return n, out


def blocks(path, start):
    cur = None
    for line in open(G + path, encoding="latin1"):
        line = line.split("//")[0].strip()
        if not line.startswith(":"):
            continue
        k, _, v = line[1:].partition(" ")
        k = k.strip()
        v = v.strip().strip('"')
        if "\t" in k:
            k, _, v2 = k.partition("\t")
            v = (v2 + " " + v).strip().strip('"')
        if k == start:
            if cur:
                yield cur
            cur = [(k, v)]
        elif cur:
            cur.append((k, v))
    if cur:
        yield cur


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def cars():
    for i, b in enumerate(blocks("DATA/ASCII/CARS/CARDATA.DAT", "CAR_TYPE")):
        d = dict(b)
        p = {v.split()[0]: float(v.split()[1]) for k, v in b if k == "CAR_PERFORMANCE"}
        yield dict(
            i=i,
            name=d["CAR_TYPE"],
            cls=d["CAR_GROUP_TYPE"],
            ok=d.get("CAR_APPROVED", "0"),
            perf=p,
            liv=[v.split() for k, v in b if k == "VALID_LIVERY"],
            text=d.get("INGAME_TEXT_ENUM"),
        )


def seg(v):
    return int(
        (f32(v) + f32(0.05)) * 8
    )  # 53-bit sum, as the live control word 0x1e7f gives


if __name__ == "__main__":
    M = pcg("GRAPHICS/GAME/MATRIX/graphics.pcg")
    print("matrix pictures", M[0], len(M[1]))
    ms = set(M[1])
    C = list(cars())
    by = OrderedDict()
    for c in C:
        if c["ok"] != "0":
            by.setdefault(c["cls"], []).append(c)
    print("cars", len(C), "not approved", [c["name"] for c in C if c["ok"] == "0"])
    for k, items in by.items():
        print(f"{k} ({len(items)}): " + " ".join(f"{c['name']}" for c in items))
    print(
        "livery pictures not in the matrix archive:",
        [(c["name"], x) for c in C for x in c["liv"] if (x[1][:12].upper()) not in ms],
    )
    print("livery counts", {n: sum(len(c["liv"]) == n for c in C) for n in range(9)})
    print(
        "first livery not DEFAULT",
        [(c["name"], c["liv"]) for c in C if c["liv"] and c["liv"][0][0] != "DEFAULT"],
    )
    print("| car | speed | handling | acceleration | weight |")
    for c in C[:6] + C[40:43] + C[-3:]:
        print(
            "|",
            c["name"],
            *(
                f"| {c['perf'].get(k)} -> {seg(c['perf'].get(k, 0))}"
                for k in ("SPEED", "AGILITY", "ACCELERATION", "WEIGHT")
            ),
            "|",
        )
    print(
        "range",
        {
            k: sorted({c["perf"].get(k) for c in C}, key=lambda x: x or 0)
            for k in ("SPEED", "AGILITY", "ACCELERATION", "WEIGHT")
        },
    )
    T = pcg("GRAPHICS/GAME/TRACKS/graphics.pcg")
    R = pcg("GRAPHICS/GAME/RIBBONS/graphics.pcg")
    print(T[0], len(T[1]), R[0], len(R[1]))
    tb = OrderedDict()
    n = 0
    for b in blocks("DATA/ASCII/TRACKS.DAT", "TRACK"):
        d = dict(b)
        n += 1
        tb.setdefault(d["TRACK_GROUP_TYPE"], []).append(
            (d["TRACK"], d["ICON_FILENAME"], d["INGAME_TEXT_ENUM"], d.get("REVERSE"))
        )
    print("tracks", n)
    for k, items in tb.items():
        print(
            f"{k} ({len(items)}): "
            + " ".join(x[0] + ("" if x[0] == x[1] else f"[{x[1]}]") for x in items)
        )
        print(
            "   no picture:",
            [x[1] for x in items if x[1][:12].upper() not in T[1]],
            "no ribbon:",
            [x[1] for x in items if x[1][:12].upper() not in R[1]],
        )
