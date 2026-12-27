#!/usr/bin/env python3
"""Rebuild the default track records of a new game and compare them with a save made by the original.
usage: save-profile_records.py AUTOSAVE [profile]   (track list, targets and car list are read from snap_race0)"""

import sys
import struct
import importlib.util
import os

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("d", H + "/save-profile_dump.py")
D = importlib.util.module_from_spec(sp)
sp.loader.exec_module(D)
s = D.Snap(D.S + "snap_race0")


def f32(a):
    return struct.unpack("<f", s.r(a, 4))[0]


def st(a, n=48):
    return s.r(a, n).split(b"\0")[0].decode("latin1")


def lst(head):
    a = s.u(head + 0x10)
    o = []
    while a:
        o.append(a)
        a = s.u(a + 0x10)
    return o


def recs(data):
    """800-byte tables -> rec[track][class][place] = (used, by_player, new, ms, car, name)"""
    out = []
    for t in range(len(data) // 800):
        T = {}
        for c in range(8):
            for p in range(5):
                b = data[t * 800 + c * 100 + p * 20 :][:20]
                T[c, p] = (
                    b[0],
                    b[1],
                    b[2],
                    *struct.unpack("<iI", b[4:12]),
                    b[12:20].decode("utf-16le").split("\0")[0],
                )
        out.append(T)
    return out


if __name__ == "__main__":
    th, ch = [int(x, 16) for x in os.environ.get("HEADS", "0,0").split(",")]
    _, c, _, _ = D.parse(sys.argv[1])
    prof = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    big = [x[2] for x in c if x[1] > 50000]
    R = recs(big[prof])
    print(len(R), "tracks")
    for t in (0, 1, 2, 60):
        for cl in range(8):
            print(t, cl, [R[t][cl, p] for p in range(5)])
    # model
    th, ch = s.u(0x59522C), s.u(0x594C90)
    tr, ca = lst(th), lst(ch)
    print(len(tr), "track nodes", len(ca), "car nodes")
    cars = {
        k: [(s.u(a + 0x64), st(a + 0x23)) for a in ca if s.u(a + 0x174) == k]
        for k in range(1, 8)
    }
    print({k: len(v) for k, v in cars.items()})
    print(cars[1][:6])
    K = struct.unpack("<f", struct.pack("<f", 0.01))[0]

    def nx(x):
        return (x * 0x41C64E6D + 0x3039) & 0xFFFFFFFF

    def want(pr):
        """the 5-place runs of a profile in fill order: (class, [car ids]) after checking times and names"""
        A = recs(big[pr])
        o = []
        bad = 0
        for t, a in enumerate(tr):
            loc = s.u(a + 0x6C)
            for cl in range(1, 8):
                w = [A[t][cl, p] for p in range(5)]
                if loc in (1, 6) and cl != 3:
                    bad += any(x[0] for x in w)
                    continue
                ms = int(
                    f32(a + 0x20 + 0x8C + {6: 4, 7: 3}.get(cl, cl) * 16 + 12) * 1000.0
                )
                step = int(ms * K)
                for p in range(5):
                    if (w[p][:4], w[p][5]) != ((1, 0, 0, ms + 2 * step * p), "FR3"):
                        bad += 1
                        print("time", pr, t, cl, p, w[p], ms)
                    o.append((cl, w[p][4]))
        return o, bad

    for pr in range(3):
        W, bad = want(pr)
        seed = 1
        k = 0
        print("profile", pr, "entries", len(W), "time/name differences", bad)
        while k < 400000:
            x = seed
            ok = True
            n = -1
            for cl, car in W:
                n += 1
                x = nx(x)
                if cars[cl][((x >> 16) & 0x7FFF) % len(cars[cl])][0] != car:
                    ok = False
                    break
            if n > 12:
                print(
                    "  start after",
                    k,
                    "draws (seed",
                    hex(seed) + ") matches",
                    n + ok,
                    "entries",
                )
            if ok:
                break
            seed = nx(seed)
            k += 1
        else:
            print("  no start found")
    if (
        "--tables" in sys.argv
    ):  # the lists the defaults are drawn from, in the original's order
        import json

        json.dump(
            dict(
                cars=[
                    dict(
                        index=s.u(a + 4),
                        id=st(a + 0x23),
                        cls=s.u(a + 0x174),
                        text=s.u(a + 0x64),
                    )
                    for a in ca
                ],
                tracks=[
                    dict(
                        index=s.u(a + 4),
                        id=st(a + 0x21),
                        location=s.u(a + 0x6C),
                        hard=[
                            round(f32(a + 0x20 + 0x8C + c * 16 + 12), 4)
                            for c in range(1, 6)
                        ],
                    )
                    for a in tr
                ],
            ),
            open(H + "/save-profile_tables.json", "w"),
            indent=0,
        )
