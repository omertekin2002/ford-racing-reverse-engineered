#!/usr/bin/env python3
"""Dump the live UI object tree of the original (screen stack at 0x8cb970, focus at 0x5918e4).
usage: ui-engine_tree.py INSTANCE        (running game started with fr3ref.py)
       ui-engine_tree.py --snap DIR      (snapshot)
Importable: tree(rd) yields dicts; rd(addr, n) returns bytes."""

import sys
import os
import struct
import json

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
TYPE = ["?", "AREA", "BASIC", "BUTTON", "GRAPHIC", "TEXT", "SCREEN", "LIST_BOX"]


def tree(rd, only_top=True):
    def u(a):
        return struct.unpack("<I", rd(a, 4))[0]

    def ws(a, n=80):
        if not a:
            return None
        s = rd(a, n * 2).decode("utf-16le", "replace")
        return s.split("\0")[0]

    focus = u(0x5918E4)

    def node(o, depth):
        t, d = struct.unpack("<II", rd(o, 8))
        b = rd(d, 0x1B8 if t in (3, 6, 7, 1) else 0x170)

        def U(x):
            return struct.unpack_from("<I", b, x)[0]

        def F(x):
            return struct.unpack_from("<f", b, x)[0]

        def C(x):
            return (b[x + 2], b[x + 1], b[x], b[x + 3])

        fl = U(0xA4)
        r = dict(
            obj=o,
            type=t,
            depth=depth,
            id=ws(U(0xB8)),
            x=F(0),
            y=F(4),
            w=F(8),
            h=F(12),
            end=(F(0x10), F(0x18)),
            start=(F(0x14), F(0x1C)),
            size=(F(0x20), F(0x24)),
            disabled=fl & 1,
            highlighted=fl >> 1 & 1,
            rel=fl >> 2 & 1,
            state=fl >> 3 & 3,
            visible=fl >> 5 & 1,
            clear=fl >> 6 & 1,
            drawev=fl >> 8 & 15,
            actmode=fl >> 12 & 15,
            active=tuple(b[0xA8:0xAC]),
            anim=tuple(b[0xAC:0xB0]),
            t=[F(0xBC + 4 * i) for i in range(4)],
            el=[F(0xCC + 4 * i) for i in range(4)],
            off=[F(0xDC + 4 * i) for i in range(4)],
            len=[F(0xEC + 4 * i) for i in range(4)],
            item=struct.unpack_from("<i", b, 0xB0)[0],
            cb=[hex(U(0xFC + 4 * i)) for i in range(7)],
            focus=o == focus,
        )
        if t in (1, 3, 6, 7):
            r.update(
                jo=(F(0x12C), F(0x130)),
                flags=U(0x13C),
                text=ws(U(0x15C)),
                textid=U(0x160),
                font=b[0x142],
                hfont=b[0x141],
                tex=U(0x164),
                texid=U(0x170),
                col=C(0x174),
                col0=C(0x178),
                hcol=C(0x17C),
                fcol=C(0x18C),
                fcol0=C(0x190),
                hfcol=C(0x194),
                hfcol0=C(0x198),
                just=U(0x13C) >> 11 & 15,
                wrap=U(0x13C) >> 15 & 1,
                scale=F(0x144),
            )
        elif t == 4:
            r.update(
                tex=U(0x128),
                texid=U(0x134),
                flags=U(0x124),
                col=C(0x138),
                col0=C(0x13C),
                hcol=C(0x140),
            )
        elif t == 5:
            r.update(
                jo=(F(0x11C), F(0x120)),
                text=ws(U(0x14C)),
                textid=U(0x150),
                flags=U(0x12C),
                font=b[0x12F + 3],
                fcol=C(0x154),
                fcol0=C(0x158),
                just=U(0x12C) >> 3 & 15,
                wrap=U(0x12C) >> 7 & 1,
                scale=F(0x134),
            )
        yield r
        c = U(0x98)
        while c:
            yield from node(c, depth + 1)
            c = u(u(c + 4) + 0x9C)

    top = u(0x8CB974)
    while top:
        yield from node(top, 0)
        top = u(top + 24)


def show(rd):
    for r in tree(rd):
        e = [
            f"{'  ' * r['depth']}{'*' if r['focus'] else ''}{TYPE[r['type']]} {r['id']} [{r['x']:.1f} {r['y']:.1f} {r['w']:.1f} {r['h']:.1f}]"
        ]
        if not r["visible"]:
            e.append("HIDDEN")
        if r["clear"]:
            e.append("clear")
        if r["disabled"]:
            e.append("disabled")
        if r["highlighted"]:
            e.append("hl")
        if r["state"]:
            e.append(f"state{r['state']}")
        for k in ("col", "col0", "fcol", "fcol0", "hfcol"):
            if k in r and r[k] != (255, 255, 255, 255):
                e.append(f"{k}={r[k]}")
        if r.get("tex") or r.get("texid"):
            e.append(f"tex={r['tex']:x}/{r['texid']}")
        if r.get("text"):
            e.append(
                f"{r['text']!r} font{r['font']} just{r['just']} scale{r['scale']:.2f}"
            )
        elif r.get("textid"):
            e.append(f"textid{r['textid']} font{r['font']} just{r['just']}")
        e.append(
            "anim=%s active=%s len=%s"
            % (r["anim"], r["active"], [round(x, 4) for x in r["len"]])
        )
        e.append(
            ",".join(
                f"{n}={c}"
                for n, c in zip(
                    ("act", "draw", "ev", "e0", "e1", "e2", "e3"), r["cb"], strict=False
                )
                if c != "0x0"
            )
        )
        print(" ".join(e))


if __name__ == "__main__":
    if sys.argv[1] == "--snap":
        idx = json.load(open(sys.argv[2] + "/index.json"))

        def rd(a, n):
            for b, s, _p in idx:
                if b <= a < b + s:
                    with open(f"{sys.argv[2]}/{b:08x}", "rb") as f:
                        f.seek(a - b)
                        return f.read(n)
            raise ValueError(hex(a))
    else:
        from fr3ref import Ref

        r = Ref(sys.argv[1])
        pid = r.pid()
        m = open(f"/proc/{pid}/mem", "rb", 0)

        def rd(a, n):
            m.seek(a)
            return m.read(n)

    show(rd)
