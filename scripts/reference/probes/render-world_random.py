#!/usr/bin/env python3
"""Draw calls of the ORIGINAL's track passes for random cameras, zooms and prop states: test data for fr3-render.

  venv/bin/python render-world_random.py SNAPSHOT OUTPREFIX COUNT [--seed S] [--plain] [--fade]
OUTPREFIX_<i>.txt has the form of render-world_draws.py, and after each matrix two more parts:
  | SAMPLER0 SAMPLER1 SAMPLER2 | register values of the surface
Behind the samplers of surfaces that reflect: env:BLACK, env:PLAYER0, env:PLAYER1 or env:? (unknown).
SAMPLER like ww2210:-1 = address u and v (w wrap, c clamp), mag, mip filter and LOD bias; registers: c2, then for lit surfaces c11..c17 and
for moving texture coordinates c24, c25, for windows and glint c16.
--props: the movable objects of the track and those of the mode are thrown anywhere about the camera, as if cars had hit them. Lines `home X Y Z` give the places
where those of the mode stood before, in their order.
--exact: numbers with nine digits, which give every bit of an f32.
Picture 0 is the state of the snapshot. Works with one and with two players. --plain: only picture 0. --fade: every camera is set 90 to 150 m from a prop of the mode."""

import importlib.util
import math
import os
import random
import re
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


draws, trace, pictures = (
    load("render-world_draws"),
    load("render-world_trace"),
    load("render-world_pictures"),
)
VIEW, NEXT, REFLECTION = 0x8F3600, 0x840, 0x580
CONSTANTS = {
    "t1_tt.vso": (24, 25),
    "refl.vso": (16,),
    "spec1.vso": (16,),
    "luminous.vso": (14,),
    "tt_lum.vso": (14, 24, 25),
    "tt_base.vso": (11, 12, 14, 16, 24, 25),
    "basic.vso": (11, 12, 14, 16),
    "base.vso": (11, 12, 14, 16),
    "aspecenv.vso": (11, 12, 13, 14, 15, 16),
}


def exact():
    """Numbers with nine digits, which give every bit of an f32."""
    trace.Tracer.fl = lambda t, p, n: " ".join(f"{x:.9g}" for x in (t.e.rf32(p, n) if n > 1 else [t.e.rf32(p)]))


def cut(x):
    """The f32 next to a number on the side of zero."""
    (word,) = struct.unpack("<I", struct.pack("<f", x))
    return struct.unpack("<f", struct.pack("<I", word - (abs(struct.unpack("<f", struct.pack("<f", x))[0]) > abs(x))))[0]


def processor_angles(e):
    """Sine and cosine (0x42cf90) as a processor has them: the emulator's FCOS gives 1 for angles below 1e-8 or so, where the 64 bits of the x87 are a little less."""

    def both(e):
        (angle, sine, cosine) = struct.unpack("<f2I", e.r(e.reg("esp") + 4, 12))
        s, c = math.sin(angle), math.cos(angle)
        if 6e-10 < abs(angle) < 1e-4:
            c, s = min(c, math.nextafter(1, 0)), math.nextafter(s, 0) if abs(s) == abs(angle) else s
        e.wf32(sine, cut(s))
        e.wf32(cosine, cut(c))

    e.hook(0x42CF90, both, pop=12)


def camera(angles, position):
    yaw, pitch, roll = angles
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    forward = (sy * cp, sp, cy * cp)
    right = (cy, 0.0, -sy)
    up = (-sy * sp, cp, -cy * sp)
    s, c = math.sin(roll), math.cos(roll)
    r = [c * a + s * b for a, b in zip(right, up, strict=True)]
    u = [c * b - s * a for a, b in zip(right, up, strict=True)]
    return [*r, 0.0, *u, 0.0, *forward, 0.0, *position, 1.0]


def rows(log, state):
    """The draws in the text form of the test data."""
    st = dict(state)
    tex, cons, pixel, rt, vs, ps, out = {}, {}, {}, "?", "0", "?", []
    for line in log:
        w = line.split()
        if not w:
            continue
        if w[0] == "RS":
            st["RS " + w[1]] = w[2]
        elif w[0] == "TEX":
            tex[int(w[1])] = w[2]
        elif w[0] in ("TSS", "SS"):
            st[f"{w[0]} {w[1]} {w[2]}"] = w[3]
        elif w[0] == "SetVertexShader":
            vs = w[1]
        elif w[0] == "SetPixelShader":
            ps = w[1]
        elif w[0] == "SetRenderTarget":
            rt = w[2]
        elif w[0] in ("VSC", "PSC"):
            a, n = int(w[1]), int(w[2][1:-1])
            for i in range(n):
                (cons if w[0] == "VSC" else pixel)[a + i] = w[3 + 4 * i : 7 + 4 * i]
        elif w[0] == "DRAWI" and "\\" in vs:
            fr = line.split("<-")[1].split()
            k = next((draws.PASS[x] for x in fr if x in draws.PASS), None)
            if k is None:
                continue

            def g(n):
                return int(st.get("RS " + n, "0"), 16)

            names, samplers, on = [], [], True
            for i in range(3):
                # a stage that is switched off ends the row
                on = on and (i == 0 or int(st.get(f"TSS {i} 1", "1"), 16) != 1)
                n = tex.get(i, "0")
                m = re.match(r"(\d+):(.*)\[", n)
                names.append(
                    (m[2] if m[1] == "1" else f"{m[1]}:{m[2]}") if on and m else "-"
                )

                def s(k, i=i):
                    return int(st.get(f"SS {i} {k}", "0"), 16)

                bias = struct.unpack("<f", struct.pack("<I", s(8)))[0]
                samplers.append(
                    f"{'?wmc'[s(1)]}{'?wmc'[s(2)]}{s(5)}{s(7)}:{bias:g}"
                    if names[-1] != "-"
                    else "-"
                )
            if ps.endswith("env.pso"):
                n = tex.get(2, "?")
                samplers.append(
                    f"env:{n if n in ('BLACK', 'PLAYER0', 'PLAYER1') else '?'}"
                )
            state_word = "-".join(
                [
                    ("Z" if g("ZENABLE") else ".") + ("W" if g("ZWRITE") else "."),
                    str(g("CULL")),
                    f"{g('SRCBLEND')}/{g('DESTBLEND')}" if g("BLEND") else "o",
                    f"{g('ALPHAREF'):x}" if g("ALPHATEST") else "n",
                    "f" if g("FOG") else "n",
                    f"{g('COLORWRITE'):x}",
                ]
            )
            count = re.search(r"count(\d+)", line)[1]
            shader = vs.split("\\")[-1]
            zero = [
                "nan"
            ] * 4  # set before the snapshot: the game leaves out what does not change
            target = "main" if rt == "BACKBUFFER" else "reflection"
            c = " ".join(x for i in range(3, 7) for x in cons.get(i, zero))
            more = [
                x for i in (2, *CONSTANTS.get(shader, ())) for x in cons.get(i, zero)
            ]
            if shader == "aspecenv.vso":
                more += pixel.get(2, zero)
            out.append(
                f"draw {k} {target} {shader} {' '.join(names)} {count} {state_word} {c} | {' '.join(samplers)} | {' '.join(more)}"
            )
    return out


def main():
    a = sys.argv[1:]
    seed = 1
    if "--seed" in a:
        i = a.index("--seed")
        seed = int(a[i + 1])
        del a[i : i + 2]
    fade = "--fade" in a
    props = "--props" in a
    if "--exact" in a:
        exact()
    a = [x for x in a if x not in ("--plain", "--fade", "--exact", "--props")]
    snap, out, count = a[0], a[1], int(a[2])
    if "--plain" in sys.argv:
        count = 1
    rnd = random.Random(seed)
    t = trace.Tracer(snap, None)
    e = t.e
    if "--exact" in sys.argv:
        processor_angles(e)
    track = e.r(0x894BEC, 32).split(b"\0")[0].decode().upper()
    state = dict(t.state)
    for a, n in ((0x63A034, "BLACK"), (0x7BA4F0, "PLAYER0"), (0x7BA4F4, "PLAYER1")):
        o = e.ru32(a)
        if o:
            t.names[e.ru32(o + (0x28 if e.r(o + 11, 1)[0] & 0x80 else 0x1C))] = n
    size = tuple(e.ru32(0x5B34A4, 2))
    players = [p for p in range(2) if e.ru32(VIEW + p * NEXT)]
    grid = [*e.rf32(0x894D38, 3), e.ru32(0x894D20), e.ru32(0x894D24)]
    modes = [e.ru32(0x8F2600 + 4 * i) for i in range(e.ru32(0x8F6E60))]
    movable = modes + [e.ru32(e.ru32(0x894D0C) + 0x1C * i) for i in range(e.ru32(0x894D30))] if props else []
    if props:
        # which makes the poses of the objects from those of the bodies in every picture
        e.hook(0x4D98D0, lambda e: 0)
    for number in range(count):
        e.restore()
        t.log.clear()
        homes = [e.rf32(o + 0x40, 3) for o in modes]
        if number:
            for p in players:
                v = VIEW + p * NEXT
                at = e.rf32(v + 0x288, 3)
                kind = rnd.random()
                if fade and e.ru32(0x8F6E60):
                    o = e.ru32(0x8F2600 + 4 * rnd.randrange(e.ru32(0x8F6E60)))
                    prop = e.rf32(o + 0x40, 3)
                    angle, far = rnd.uniform(-math.pi, math.pi), rnd.uniform(60, 155)
                    pos = [
                        prop[0] - far * math.sin(angle),
                        prop[1] + 3,
                        prop[2] - far * math.cos(angle),
                    ]
                    angles = [angle + rnd.uniform(-0.3, 0.3), 0.0, 0.0]
                    centre = 0
                elif kind < 0.5:
                    pos = [
                        at[0] + rnd.uniform(-60, 60),
                        at[1] + rnd.uniform(0, 25),
                        at[2] + rnd.uniform(-60, 60),
                    ]
                    angles = [
                        rnd.uniform(-math.pi, math.pi),
                        rnd.uniform(-0.6, 0.4),
                        rnd.choice([0, 0, rnd.uniform(-0.5, 0.5)]),
                    ]
                    centre = None
                else:
                    pos = [
                        grid[1] + rnd.random() * grid[0] * grid[3],
                        at[1] + rnd.uniform(0, 60),
                        grid[2] + rnd.random() * grid[0] * grid[4],
                    ]
                    angles = [
                        rnd.uniform(-math.pi, math.pi),
                        rnd.uniform(-0.6, 0.4),
                        rnd.uniform(-3, 3),
                    ]
                    centre = 0
                fov = pictures.radians(
                    rnd.choice([70, 70, rnd.uniform(15, 70), rnd.uniform(70, 120)])
                )
                m = camera(angles, pos)
                for x in (v, v + REFLECTION):
                    e.wf32(x + 0x258, *m)
                    if centre == 0:
                        e.wu32(x + 0x298, 0)
                e.wf32(v + 0x2B4, fov)
                for o in movable:
                    # up to 70 m before the camera of one of the players
                    if rnd.random() < 1 / len(players):
                        side, up, ahead = rnd.uniform(-20, 20), rnd.uniform(-3, 1), rnd.uniform(4, 70)
                        place = [m[12 + k] + side * m[k] + up * m[4 + k] + ahead * m[8 + k] for k in range(3)]
                        pose = camera([rnd.uniform(-math.pi, math.pi), rnd.uniform(-1, 1), 0.0], place)
                        e.wf32(o + 0x10, *pose)
            e.call(0x516900)
            t.log.clear()
        e.call(0x5257E0, eax=1, max_insn=900_000_000)
        lines = pictures.scene_text(e.r, track, size, players=len(players)).splitlines()
        for p in players:
            v = VIEW + p * NEXT
            q = e.ru32(v + 0x298)
            lines.append(
                "centre "
                + " ".join(repr(x) for x in e.rf32(q + 0x30 if q else v + 0x288, 3))
            )
        if props and number:
            lines += ["home " + " ".join(map(repr, h)) for h in homes]
        drawn = rows(t.log, state)
        open(f"{out}_{number}.txt", "w").write("\n".join(lines + drawn) + "\n")
        print(f"{out}_{number}", len(drawn), "draws", flush=True)
        if len(sys.argv) and os.environ.get("KEEP_LOG"):
            open(f"{out}_{number}.log", "w").write("\n".join(t.log))


if __name__ == "__main__":
    main()
