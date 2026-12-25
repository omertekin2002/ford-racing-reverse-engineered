#!/usr/bin/env python3
"""Every draw call of the track passes of one frame of the ORIGINAL, with the scene file that belongs to it: test data for fr3-render.

  venv/bin/python render-world_draws.py SNAPSHOT TRACK OUT.txt [--camera SCENE.txt]

Runs the drawing code of the snapshot in the emulator (render-world_trace.py) and writes the scene file (render-world_pictures.py) followed by lines
  draw PASS TARGET VS TEXTURE0 TEXTURE1 TEXTURE2 TRIANGLES STATE c3 c4 c5 c6
PASS 2 sky, 4 ground, 5 objects, 6 props of modes, 9 translucent; TARGET main | reflection; STATE like ZW-3-02/02-7f-f-7: Z test and write, cull mode, blend
factors or -, alpha reference or -, fog f or -, colour write mask. Cars are left out: draws whose textures belong to another set than the track's."""

import importlib.util
import os
import re
import sys

H = os.path.dirname(os.path.abspath(__file__))


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


PASS = {
    "51a7b6": 2,
    "51a7c0": 4,
    "51a7c5": 5,
    "51a7ca": 6,
    "51a7d9": 9,
}


def main():
    snap, track, out = sys.argv[1:4]
    trace, pictures = load("render-world_trace"), load("render-world_pictures")
    t = trace.Tracer(snap, None)
    e = t.e
    # the walk through the frame advances the animations: write down the state after it
    e.call(0x5257E0, eax=1, max_insn=600_000_000)
    size = tuple(e.ru32(0x5B34A4, 2))
    v = pictures.VIEW
    p = e.ru32(v + 0x298)
    text = pictures.scene_text(e.r, track, size)
    if p:
        text += "centre " + " ".join(repr(x) for x in e.rf32(p + 0x30, 3)) + "\n"
    st = dict(t.state)
    tex, cons, rt, vs, rows = {}, {}, "?", "0", []
    env = [n for p, n in t.names.items() if p == e.ru32(e.ru32(0x58FB18) + 0x20)]
    for l in t.log:
        w = l.split()
        if not w:
            continue
        if w[0] == "RS":
            st["RS " + w[1]] = w[2]
        elif w[0] == "TEX":
            tex[int(w[1])] = w[2]
        elif w[0] == "TSS":
            st[f"TSS {w[1]} {w[2]}"] = w[3]
        elif w[0] == "SetVertexShader":
            vs = w[1]
        elif w[0] == "SetRenderTarget":
            rt = w[2]
        elif w[0] == "VSC":
            a, n = int(w[1]), int(w[2][1:-1])
            f = w[3:]
            for i in range(n):
                cons[a + i] = f[4 * i : 4 * i + 4]
        elif w[0] == "DRAWI" and "\\" in vs:
            fr = l.split("<-")[1].split()
            k = next((PASS[x] for x in fr if x in PASS), None)
            if k is None:
                continue
            g = lambda n: int(st.get("RS " + n, "0"), 16)
            names = []
            for i in range(3):
                on = i == 0 or int(st.get(f"TSS {i} 1", "1"), 16) != 1
                n = tex.get(i, "0")
                m = re.match(r"(\d+):(.*)\[", n)
                names.append((m[2] if m[1] == "1" else n) if on and m else "-")
            state = "-".join(
                [
                    ("Z" if g("ZENABLE") else ".") + ("W" if g("ZWRITE") else "."),
                    str(g("CULL")),
                    f"{g('SRCBLEND')}/{g('DESTBLEND')}" if g("BLEND") else "o",
                    f"{g('ALPHAREF'):x}" if g("ALPHATEST") else "n",
                    "f" if g("FOG") else "n",
                    f"{g('COLORWRITE'):x}",
                ]
            )
            count = re.search(r"count(\d+)", l)[1]
            target = "main" if rt == "BACKBUFFER" else "reflection"
            c = " ".join(x for i in range(3, 7) for x in cons.get(i, ["0"] * 4))
            rows.append(
                f"draw {k} {target} {vs.split(chr(92))[-1]} {' '.join(names)} {count} {state} {c}"
            )
    open(out, "w").write(text + "\n".join(rows) + "\n")
    print(out, len(rows), "draws")


if __name__ == "__main__":
    main()
