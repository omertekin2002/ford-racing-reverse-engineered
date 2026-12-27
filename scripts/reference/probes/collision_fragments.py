#!/usr/bin/env python3
"""Which parts of a multi-part prop (PACAF, PACAR) wake when one part is hit: 5060e0 against the rule `woken`.  venv python collision_fragments.py SNAPSHOT"""

import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from collision_dump import bodies
from emu import Emu


def woken(
    tree, awake, h
):  # tree: parent -> children in list order (the last one created first); changed in place like the original's
    def par(n):
        return next((p for p, c in tree.items() if n in c), None)

    awake.add(h)
    n = (tree.get(h) or [None])[0] or par(h)
    while n:
        if n not in awake:
            awake.add(n)
            if par(n):
                tree[par(n)].remove(n)  # an indirectly woken part leaves the object
        p = par(n)
        s = tree[p][tree[p].index(n) + 1 :][:1] if p else []
        n = s[0] if s else (tree.get(n) or [None])[0]
    return awake


if __name__ == "__main__":
    e = Emu(sys.argv[1], fpcw=0x1E7F)
    car = [b for _, b in bodies(e)][0]
    e.hook(0x40A860, lambda _: 0)
    e.wf32(0x5948C8, 1 / 60)
    e.wf32(0x5948D0, 60.0)
    E = []

    def nx(c, off, r):
        return e.call(e.ru32(e.ru32(c) * 0x68 + off), eax=c, edx=r).eax

    for i in range(10):
        n = e.ru32(0x8DB7A0 + 4 * i)
        c = nx(n, 0x8DCA20, 0x10) if n else 0
        while c:
            E.append(c)
            c = nx(c, 0x8DD990, 0x10)
    T = {}
    for c in E:
        k = nx(c, 0x8DCA10, 0xC)
        while k:
            T.setdefault(c, []).append(k)
            k = nx(k, 0x8DD980, 0xC)
    print("objects", [[E.index(p), *(E.index(k) for k in c)] for p, c in T.items()])
    A = e.alloc(256)
    wrong = 0

    def hit(h):
        e.wu32(A, 0, 0)
        q = e.rf32(e.ru32(h + 4) + 0x44, 3)
        e.wf32(A + 16, *q, 0)
        e.wf32(A + 32, 1.0, 0.0, 0.0, 0.0)
        e.wu32(A, e.ru32(e.ru32(h + 4) + 0x78))
        e.call(
            0x5060E0,
            eax=car,
            edx=A,
            ebx=A + 16,
            ecx=A + 32,
            stack=[A + 48, e.f(0.5), e.f(0.1), A + 4, h, e.f(1 / 60)],
        )

    for p, c in T.items():
        for h in [p] + c:
            for h2 in [p] + c:  # two hits in a row
                e.save()
                t = {p: list(c)}
                aw = set()
                for x in (h, h2):
                    if e.ru32(e.ru32(x + 4) + 0x78):
                        continue
                    hit(x)
                    woken(t, aw, x)
                    got = {x for x in E if e.ru32(e.ru32(x + 4) + 0x78)}
                    wrong += got != aw
                    if x == h == h2:
                        print("hit", E.index(h), "wakes", sorted(map(E.index, got)))
                e.restore()
    print("that differ", wrong)
