#!/usr/bin/env python3
"""Racing-line file facts: closure of every loop, direction pairs, and chord-projection error against the spline (JAPBF, emulator)."""

import re
import glob
import os
import sys
import math

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
D = R + "/game/DATA/ASCII/"
db = re.sub(r"//[^\n]*", "", open(D + "TRACKS.DAT", "rb").read().decode("latin1"))
recs = re.split(r':TRACK\s+"', db)[1:]
names = [x.split('"')[0] for x in recs]
rev = {
    n: re.search(r":REVERSE\s+(\d)", x)[1] for n, x in zip(names, recs, strict=False)
}
P = {}
for f in glob.glob(D + "TRACKS/*.DAT"):
    t = open(f, "rb").read().decode("latin1")
    b = re.search(
        r"RACING_LINE_POINTS_START(.*?):TRACK_TOOL_RACING_LINE_POINTS_END", t, re.S
    )[1].split()
    v = list(map(float, b))
    P[os.path.basename(f)[:-4]] = (
        [v[i : i + 12] for i in range(0, len(v), 12)],
        float(re.search(r"LINE_LENGTH\s+(\S+)", t)[1]),
        int(re.search(r"RACING_LINE_POINTS\s+(\d+)", t)[1]),
    )
w = 0
for n, (p, L, c) in P.items():
    assert len(p) == c, n
    gap = math.dist(p[0][:3:2], p[-1][:3:2])
    s = L / c
    if not 0.7 < gap / s < 1.1:
        print("closure", n, gap, s)
    w = max(w, abs(gap / s - 1))
print(
    len(P),
    "files; TRACKS.DAT",
    len(names),
    "without a line file:",
    [n for n in names if n not in P],
    "; line files not listed:",
    sorted(set(P) - set(names)),
    "max closure error",
    round(w, 3),
)
print("REVERSE 1:", [n for n in names if rev[n] == "1"])
same = 0
for n in names:
    if n.endswith("F") and n[:-1] + "R" in P and n in P:
        a, b = P[n][0], P[n[:-1] + "R"][0]
        d = math.dist(a[0][:3:2], b[0][:3:2])
        dot = a[0][6] * b[0][6] + a[0][8] * b[0][8]
        if dot > -0.5 or d > 60:
            print("pair", n, "start points apart %.1f m, dot %.2f" % (d, dot))
wd = [q[9] for p, _, _ in P.values() for q in p]
of = max((abs(q[10]) - q[9] / 2, n) for n, (p, _, _) in P.items() for q in p)
print(
    "width range", min(wd), max(wd), "raceline offset beyond half width by at most", of
)

e = Emu(R + "/artifacts/reference/snap_race0")
f = e.f
S = e.call(0x4EB320).eax
c = e.call(e.ru32(0x8DCA2C + 0x68 * e.ru32(S)), eax=S, edx=0x13).eax
v = e.ru32(c + 4)
o = e.alloc(32)
L = 4407.404296875
mx = [0, 0]
for i in range(1500):
    u = (i + 0.5) / 1500
    s = e.call(0x5284D0, stack=[f(u), 0]).eax
    for k, off in ((0, 0.0), (1, 5.0)):
        e.call(0x529440, stack=[f(u), s, f(off), o])
        p = e.rf32(o, 3)
        e.wf32(v + 0x64, u, u, u, u)
        e.w(v + 0x12, s.to_bytes(2, "little"))
        e.wf32(v + 0x44, *p)
        e.call(0x4D2770, eax=c)
        mx[k] = max(mx[k], abs(e.rf32(v + 0x68) - u) * L)
print(
    "JAPBF chord projection vs spline parameter, max m: on the centre %.3f, 5 m to the side %.3f"
    % tuple(mx)
)
