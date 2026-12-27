#!/usr/bin/env python3
"""Draw lists of the original HUD in chosen situations (test vectors of docs/original/hud.md).   venv python hud_scenes.py [NAME ...]
Coordinates are what the original passes to its quad routine 0x420d90, which subtracts 0.5 from every edge; text is truncated to whole pixels."""

import sys
import struct
import hud_draw as D


class S(D.Hud):
    rec = None  # set to {} to collect instead of print

    def __init__(s):
        super().__init__()
        e = s.e
        s.sess = e.call(0x4EB320).eax
        k = e.ru32(s.sess)
        s.dirs = e.call(e.ru32(0x8DC9F4 + k * 0x68), eax=s.sess, edx=5).eax
        k = e.ru32(s.dirs)
        s.drv = e.call(e.ru32(0x8DC9F8 + k * 0x68), eax=s.dirs, edx=6).eax
        s.cam = e.call(e.ru32(0x8DCA00 + k * 0x68), eax=s.dirs, edx=8).eax
        s.cd = e.ru32(s.drv + 4)
        s.model = e.ru32(s.cd + 0xC0)
        s.cg = e.ru32(s.cam + 4) + 0xAC
        e.save()

    def reset(s):
        s.e.restore()

    def show(s, name, keep=None):
        o = s.draw()
        if s.rec is not None:
            s.rec[name] = o
            return
        print(f"--- {name}")
        for p in o:
            if p[0] in ("line", "fill"):
                continue
            if keep and not keep(p):
                continue
            print("  " + " ".join(str(x) for x in p))


if __name__ == "__main__":
    s = S()
    e = s.e
    if sys.argv[1:2] == ["--json"]:
        s.rec = {}
        sys.argv[1:] = []

    def pic(n):
        return lambda p: p[0] != "pic" or p[1] not in n

    e.wf32(0x8E3550, 1 / 60)
    want = sys.argv[1:]

    def go(n):
        return not want or any(w in n for w in want)

    def base():
        return (s.reset(), e.wu32(s.cg, 3))

    noG = pic(
        ("revc", "revb", "needle", "spd", "panpos", "panlap")
        + tuple(f"revcn{i}" for i in (4, 6, 7, 8, 9, 10))
    )

    def tail(n):
        return lambda p, c=[0]: True

    CD = s.cd

    def lap(cur, last, best):
        e.wf32(CD + 0x1EC, cur)
        e.wf32(CD + 0x1F0, last)
        e.wf32(CD + 0x1E8, best)

    if go("racing"):
        base()
        e.wu32(0x8FA760, 0x4F4260)
        lap(83.456, 95.129, 94.002)
        s.show("racing, chase (group 3), lap / last / best")
    if go("bonnet"):
        base()
        e.wu32(s.cg, 1)
        s.show("racing, bonnet (group 1), mph")
        e.w(0x8FA790, struct.pack("<I", 1))
        e.wu32(0x8FA78C, 0x52DEF0)
        s.show("bonnet, km/h (mph dial texture list still loaded)")
    for g in (7, 10, 11, 12, 13):
        if go("groups"):
            base()
            e.wu32(s.cg, g)
            s.rec is None and print("group", g, len(s.draw()), "primitives")
    if go("boost"):
        base()
        e.wu32(0x8FA760, 0x4F4260)
        e.wu32(0x8E12C0, 1)
        for v, n in ((0, 2), (7, 1), (3.4, 1), (0.35, 0), (0, 0), (5, 2)):
            e.wf32(CD + 0x1E4, v)
            e.w(CD + 0x1D9, bytes([n]))
            s.show(
                f"racing boost: burn left {v}, boosts {n}",
                lambda p: (
                    p[0] == "pic"
                    and p[1] in ("panbst", "boostbit")
                    or p[0] == "text"
                    and p[1].startswith("B")
                ),
            )
        e.wu32(0x8E12C4, 1)
        e.wf32(0x8E12E0, 0.45)
        s.show(
            "racing boost: refill 0.45",
            lambda p: p[0] == "pic" and p[1] in ("panbst", "boostbit"),
        )
    if go("elimination"):
        for pos, left in ((3, 6), (4, 6), (5, 6), (1, 2), (2, 2)):
            base()
            e.wu32(0x8FA760, 0x4F2C10)
            e.wu32(0x8E11F8, 6)
            e.wu32(0x8E11FC, 6 - left)
            e.wu32(0x8E11F0, 0)
            e.w(CD + 0x1D8, bytes([pos]))
            s.show(f"elimination position {pos} of {left}", noG)
    if go("duel"):
        base()
        e.wu32(0x8FA760, 0x4F2620)
        e.wu32(0x8E1118, 2)
        e.wu32(0x8E1114, 0)
        e.w(CD + 0x1D8, b"\2")
        s.show("duel stage 2, position 2", noG)
    if go("overtake"):
        base()
        e.wu32(0x8FA760, 0x4F35F0)
        e.wu32(0x8E1224, 7)
        e.wu32(0x8E1228, 20)
        e.wu32(0x8E1230, 3)
        e.wf32(0x8E123C, 73.456)
        s.show("overtake", noG)
        e.wf32(0x8E123C, 9.99)
        s.show(
            "overtake, clock under 10 s",
            lambda p: p[0] == "pic" and p[2] > 460 and p[3] < 90,
        )
    if go("drafting"):
        base()
        e.wu32(0x8FA760, 0x4F21B0)
        e.wu32(0x8E108C, 5)
        e.wu32(0x8E1090, 2)
        e.wu32(0x8E1100, s.drv)
        e.wu32(0x8E1104, s.drv)
        e.wf32(0x8E10A4, 0)
        e.wf32(0x8E10A8, 5000.0)
        e.wf32(0x8E10B0, 2.5)
        e.wf32(0x8E10A0, 71.3)
        s.show("drafting", noG)
    if go("raceline"):
        base()
        e.wu32(0x8FA760, 0x4F3D10)
        e.wu32(0x8E1294, 6)
        e.wu32(0x8E128C, 3)
        for c, st in ((2.6, 1), (2.6, 2), (0.0, 3), (2.6, 4), (4.9, 4)):
            e.wf32(0x8E12A0, c)
            e.wu32(0x8E12B0, st)
            s.show(
                f"raceline charge {c} state {st}",
                lambda p: (
                    p[0] == "pic"
                    and p[1] in ("panbst2", "boostbit")
                    or p[0] == "text"
                    and p[1].startswith("B")
                ),
            )
    if go("relay"):
        base()
        e.wu32(0x8FA760, 0x4F51D0)
        e.wu32(0x8E1318, 3)
        e.wu32(0x8E131C, 1)
        e.wu32(0x8E1308, 1)
        e.wf32(0x8E1338, 3.0)
        e.wf32(0x8E1340, 8.25)
        e.hook(0x4F5010, lambda e: 0)
        s.show("relay, change-over open", noG)
        e.hooks.pop(0x4F5010)
    if go("skills"):
        base()
        e.wu32(0x8FA760, 0x4F61F0)
        e.wu32(0x8E15A4, 11)
        e.wu32(0x8E159C, 2)
        e.wu32(0x8E15A0, 1)
        e.wf32(0x8E15AC, 65.432)
        s.show("driving skills", noG)
    if go("seconds"):
        base()
        e.wu32(0x8FA760, 0x4F57E0)
        e.wu32(0x8E1378, 48)
        e.wf32(0x8E1390, 131.75)
        s.show("seconds out", noG)
        e.wu32(0x8E1378, 0)
        s.show("seconds out, none left", noG)
    if go("timeattack"):
        base()
        e.wu32(0x8FA760, 0x4F68A0)
        e.wu32(0x8E1618, 5)
        e.wf32(0x8E1628, 97.25)
        lap(12.34, 97.25, 0)
        s.show("time attack", noG)
    if go("split"):
        tex = s.tex

        def revm():  # split screen loads list REVM into the places of needle, revc, revcn..; the snapshot holds REV, so set names and sizes
            s.tex = dict(tex)
            P = {v: k for k, v in D.pics().items()}
            for old, new, w, h in [
                ("needle", "needlem", 6, 164),
                ("revc", "spdm", 256, 128),
            ] + [(f"revcn{i}", f"spdmn{i}", 256, 128) for i in (4, 6, 7, 8, 9, 10)]:
                a = P[old]
                s.tex[e.ru32(a)] = new
                e.wf32(a + 4, w, h, w / 2, h / 2, w, h)

        for p in (0, 1):
            base()
            e.wu32(0x8FA76C, 1)
            e.wu32(CD + 0x1DC, 0)
            e.wu32(0x8FA760, 0x4F4260)
            lap(83.456, 95.129, 94.002)
            e.wu32(e.ru32(s.dirs + 4) + 0x104, p)
            revm()
            s.show(f"split screen, player {p + 1}")
            s.tex = tex
    if go("stunts"):
        base()
        m = s.model
        e.wu32(m + 0xFC, 0)
        base()
        e.wf32(m + 0x114, 63.0)
        e.wf32(m + 0x110, 63.0)
        e.wf32(m + 0x118, 1.5)
        e.wf32(m + 0x134, 22.0, 30.0) if 0 else None
        e.wf32(m + 0x134, 22.0)
        e.wf32(m + 0x130, 30.0)
        e.wf32(m + 0x138, 2.5)
        e.wf32(m + 0x124, 1.5)
        e.wf32(m + 0x120, 2.5)
        e.wf32(m + 0x128, 2.5)
        s.show("drift / jump / wheel spin results", noG)
    if go("wide"):
        base()
        e.wu32(0x8FA768, 1)
        s.show("exe wide setting (never on with the plugin)")
    if go("wrong way"):
        base()
        e.wf32(CD + 0x34, *[-x for x in e.rf32(CD + 0x34, 3)])
        s.show("wrong way", lambda p: p[0] == "pic" and p[1] == "turnrnd")
    if s.rec is not None:
        import json
        import os
        import hud_anim

        tl = {
            k: [
                [round(t, 5), ev, o] for t, ev, o in hud_anim.run(k, 1 / 60, quiet=True)
            ][:: 1 if k == "countdown" else 5]
            for k in (
                "countdown",
                "banner",
                "banner2",
                "bonus",
                "elim",
                "elim2",
                "beaten",
                "new",
            )
        }
        p = os.path.join(D.R, "hud_vectors.json")
        with open(p, "w") as f:
            f.write(
                '{"note": "original draw lists, 640x480; see docs/original/hud.md section 13",\n"scenes": {\n'
                + ",\n".join(
                    f"{json.dumps(k)}: [\n "
                    + ",\n ".join(json.dumps(x) for x in v)
                    + "]"
                    for k, v in s.rec.items()
                )
                + '},\n"timelines": {\n'
                + ",\n".join(
                    f"{json.dumps(k)}: [\n "
                    + ",\n ".join(json.dumps(x) for x in v)
                    + "]"
                    for k, v in tl.items()
                )
                + "}}\n"
            )
