#!/usr/bin/env python3
"""Checks every file and picture a car or track of the original needs. Input: the JSON of content-inventory_dump.py (argv 1)."""

import sys
import os
import json
import struct
import zlib

G = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../../game")
INDEX = {}
for d, _, fs in os.walk(G):
    for f in fs:
        INDEX[os.path.relpath(os.path.join(d, f), G).upper()] = os.path.join(d, f)


def rd(p):
    b = open(INDEX[p.upper()], "rb").read()
    if len(b) > 6 and b[4] == 0x78:
        try:
            u = zlib.decompress(b[4:])
            if len(u) == struct.unpack_from("<I", b)[0]:
                return u
        except zlib.error:
            pass
    return b


def pcg(p):
    b = rd(p)
    n = struct.unpack_from("<4I", b, 0)
    out = []
    cnt = next(c for c in n if 0 < c < 5000 and b[16 + 4] > 32)
    o = 16
    for _i in range(cnt):
        out.append(b[o + 4 : o + 16].split(b"\0")[0].decode("latin1").upper())
        o += 16
    return n, out


def bininfo(p):
    b = rd(p)
    o = 4
    t = []
    first = None
    for _i in range(11):
        if o >= len(b) or (first and o == first):
            break
        (n,) = struct.unpack_from("<I", b, o)
        of = struct.unpack_from(f"<{n}I", b, o + 4)
        o += 4 + 4 * n
        if n and first is None:
            first = of[0]
        t.append([b[x : b.index(b"\0", x)].decode("latin1") for x in of])
    return t


if __name__ == "__main__":
    D = json.load(open(sys.argv[1]))
    P = {
        k: pcg(f"GRAPHICS/GAME/{k}/GRAPHICS.PCG")
        for k in ("MATRIX", "TRACKS", "RIBBONS", "CMPICON", "CHALL")
    }
    for k, v in P.items():
        print(k, v[0], len(v[1]), len(set(v[1])))
    print("--- cars")
    used = set()
    folders = set()
    for c in D["cars"]:
        f = c["folder"]
        folders.add(f.upper())
        bad = [
            x
            for x in (
                "3DMODELS.TXT",
                "3DOBJDB.BIN",
                "3DOBJS.XBX",
                "3DOBJSP.XBX",
                "BININFO.BIN",
                "TEXTURES.DXT",
            )
            if f"3DDATA/CARS/{f}/{x}".upper() not in INDEX
        ]
        t = bininfo(f"3DDATA/CARS/{f}/BININFO.BIN")
        liv = max(
            (x for x in t if any(y.upper() in ("DEFAULT", "A") for y in x)),
            key=len,
            default=[],
        )
        c["model_liveries"] = liv
        miss = [
            livery
            for livery, _ in c["liveries"]
            if livery.upper() not in [x.upper() for x in liv]
        ]
        pic = [p for _, p in c["liveries"] if p.upper() not in P["MATRIX"][1]]
        used |= {p.upper() for _, p in c["liveries"]}
        extra = [
            x
            for x in liv
            if x.upper() not in [livery for livery, _ in c["liveries"]]
            and x.upper() in "A A1 A2 B B1 B2 C C1 C2 DEFAULT D1 D2".split()
        ]
        shapes = t[0]
        want = f.upper()
        has = want in [s.upper() for s in shapes]
        if bad or miss or pic or extra or not has:
            print(
                c["index"],
                c["name"],
                f,
                "files",
                bad,
                "| liveries without texture set",
                miss,
                "| in model, not offered",
                extra,
                "| no picture",
                pic,
                "| shape",
                has,
                shapes[:3] if not has else "",
            )
    print("thumbnails unused", sorted(set(P["MATRIX"][1]) - used))
    print(
        "car folders unused",
        sorted(
            {
                k.split("/")[2]
                for k in INDEX
                if k.startswith("3DDATA/CARS/") and k.count("/") == 3
            }
            - folders
        ),
    )
    print("--- tracks")
    names = set()
    icons = set()
    for t in D["tracks"]:
        n = t["name"].upper()
        names.add(n)
        ic = t["icon"].upper()
        icons.add(ic)
        g = t["loc"]
        bad = [
            x
            for x in (
                "3DOBJDB.BIN",
                "3DOBJS.XBX",
                "3DOBJSP.XBX",
                "BININFO.BIN",
                "TEXTURES.DXT",
            )
            if f"3DDATA/TRACKS/{n}/{x}" not in INDEX
        ]
        have = {
            k: k2 in INDEX
            for k, k2 in dict(
                cfg=f"3DDATA/TRACKS/CONFIGS/{n}.CFG",
                line=f"DATA/ASCII/TRACKS/{n}.DAT",
                gate=f"DATA/ASCII/GATE/MAIN/{n}.DAT",
                bonus=f"DATA/ASCII/BONUS/{n}.DAT",
                cones=f"DATA/ASCII/CONES/{n}.DAT",
                fr2=f"3DDATA/TRACKS/{n}/FR2PORT.TXT",
            ).items()
        }
        snd = sorted(
            k.split("/")[-1]
            for k in INDEX
            if k.startswith(f"DATA/ASCII/SOUND/{g}/{n}/")
        )
        t["files"] = have
        t["sound"] = snd
        sh = (
            [s for s in bininfo(f"3DDATA/TRACKS/{n}/BININFO.BIN")[0]][:3]
            if not bad
            else []
        )
        print(
            t["index"],
            n,
            g,
            "MISSING " + str(bad) if bad else "",
            "no:"
            + ",".join(k for k in ("cfg", "line", "gate", "bonus") if not have[k]),
            "cones" if have["cones"] else "",
            "FR2" if have["fr2"] else "",
            "NOPIC " + ic if ic not in P["TRACKS"][1] else "",
            "NORIB " + ic if ic not in P["RIBBONS"][1] else "",
            snd,
            sh,
        )
    print(
        "pictures unused",
        sorted(set(P["TRACKS"][1]) - icons),
        "ribbons unused",
        sorted(set(P["RIBBONS"][1]) - icons),
    )
    print(
        "folders not listed",
        sorted(
            {
                k.split("/")[2]
                for k in INDEX
                if k.startswith("3DDATA/TRACKS/") and k.count("/") == 3
            }
            - names
        ),
    )
    json.dump(D, open(sys.argv[1] + ".full", "w"))
