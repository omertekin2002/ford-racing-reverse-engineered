#!/usr/bin/env python3
"""Every draw call of the effect passes and of the 2D layer of one frame of the ORIGINAL with all its vertices, on the Direct3D device of render-world_trace.py.

Importable: g = Drawn(SNAPSHOT); g.sim (trace.Sim), g.frame() -> [Call]: draws one picture. As a program:
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY render-effects-2d_draws.py show SNAPSHOT [--script S --ticks N]      prints the calls of the effect passes after that many ticks
  $PY render-effects-2d_draws.py random SNAPSHOT OUT COUNT [--seed S] [--script S --ticks N] [--what WORDS]
      test data of fr3-render: OUT.bin has COUNT states of the race (world_dump.py) with random cameras and effects, OUT_draws.bin what the original drew of each:
      lines of a scene file (camera, centre) and "draw PLACE TARGET STATE TEXTURE:SAMPLER KIND N" with N corners behind it. WORDS: what is made up, by
      commas, of particles,sparks,snow,thrown,boxes,strips,blur,streaks (all). Everything else is as the race left it.
  $PY render-effects-2d_draws.py flat SNAPSHOT OUT.bin COUNT [--seed S]
      the 2D layer: random calls of the functions that draw pictures, text, fills and lines, one to twelve after each other, at window sizes of all shapes, in a
      menu, in the HUD and outside the 2D mode; a line for each primitive of fr3-api, then the triangles that Direct3D 9 got of all of them.
      With --kinds picture,tested,.. only of these. `tested` are the pictures with an alpha test (0x421600), which are in no other data.
  $PY render-effects-2d_draws.py tags SNAPSHOT OUT.bin COUNT [--seed S]
      the names over the cars of a network race, made of any race: COUNT cameras with the names and the triangles."""

import importlib.util
import math
import os
import random
import re
import struct
import sys
import zlib

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


# a function on the stack of a draw -> its name here
PLACES = {
    "46f400": "skid",
    "468b20": "line",
    "469820": "particles",
    "46b830": "snow",
    "46d6b0": "thrown",
    "46d600": "boxes",
    "46c2c0": "sparks",
    "51bb20": "tags",
    "51bfd0": "markers",
    "51b630": "streaks",
    "45d550": "blur",
    "45d9f0": "capture",
}
SPANS = [
    ("skid", 0x46F400, 0x46F510),
    ("line", 0x468B20, 0x468F00),
    ("particles", 0x469820, 0x469990),
    ("particles", 0x470180, 0x470940),
    ("snow", 0x46B830, 0x46B900),
    ("snow", 0x470980, 0x470FD0),
    ("thrown", 0x46D6B0, 0x46D700),
    ("boxes", 0x46D600, 0x46D6B0),
    ("sparks", 0x471850, 0x471F30),
    ("tags", 0x51BB20, 0x51BFD0),
    ("markers", 0x51BFD0, 0x51C3F0),
    ("streaks", 0x51B630, 0x51B740),
    ("blur", 0x45D550, 0x45D6E0),
    ("capture", 0x45D9F0, 0x45DA20),
    ("hud", 0x52BCD0, 0x52C480),
]
STAGES = 2


class Call:
    """One draw: place, target, state word, stages, vertices as (x, y, z, rhw or None, argb, u, v) of a triangle list."""

    def __init__(c, place, target, state, stages, world, corners, view):
        c.place, c.target, c.state, c.stages, c.world, c.corners, c.view = place, target, state, stages, world, corners, view

    def head(c):
        return f"{c.place} {c.target} {'world' if c.world else 'screen'} {c.state} {c.stages} {len(c.corners)}"


def tracer(sim):
    """render-world_trace.py on the emulator of `sim`; `calls` gets the draws with all their vertices."""
    trace = load("render-world_trace")
    e = sim.e
    trace.Emu = lambda _: e
    e.save_was = e.save

    def widen(t, a):
        _page, _flags, source, n, out, _room = a[:6]
        text = e.r(source, n if n < 1 << 31 else 4096)
        if n >= 1 << 31:
            text = text[: text.index(0) + 1]
        if out:
            e.w(out, b"".join(bytes((c, 0)) for c in text))
        return len(text), 6

    class Full(trace.Tracer):
        nvert = 0
        K = dict(trace.Tracer.K, XInputSetState=lambda t, a: (0, 2), MultiByteToWideChar=widen)
        # every draw counts, wherever it comes from
        any = False

        def begin(self):
            self.calls = []
            self.log.clear()
            self.where = {"target": "BACKBUFFER", "fvf": 0, "vs": "0", "matrix": {}, "indices": 0}

        def fl(self, p, n):
            return ""

        def w(self, s, sp=None):
            """States are kept, nothing is logged."""
            w = s.split()
            if w[0] == "RS":
                self.state["RS " + w[1]] = w[2]
            elif w[0] in ("TSS", "SS"):
                self.state[f"{w[0]} {w[1]} {w[2]}"] = w[3]
            elif w[0] == "TEX":
                self.state["TEX " + w[1]] = w[2]
            elif w[0] == "SetVertexShader":
                self.where["vs"] = w[1]
            elif w[0] == "SetRenderTarget":
                self.where["target"] = w[2]
            elif s.startswith(("??", "stopped")):
                self.log.append(s)

        def drawvb(self, a):
            pass

        def device(self, nm, a, sp):
            e = self.e
            if nm == "SetTransform":
                self.where["matrix"][a[1]] = e.rf32(a[2], 16)
            elif nm == "SetFVF":
                self.where["fvf"] = a[1]
            elif nm == "SetIndices":
                self.where["indices"] = a[1]
            elif nm == "SetViewport":
                self.where["viewport"] = struct.unpack("<4I2f", e.r(a[1], 24))
            elif nm in ("DrawPrimitive", "DrawIndexedPrimitive", "DrawPrimitiveUP"):
                self.drawn(nm, a, sp)
            return super().device(nm, a, sp)

        def drawn(self, nm, a, sp):
            e = self.e
            # the snapshot was taken after the 2D layer of a frame, whose format is still set
            fvf = self.where["fvf"] or 0x1C4
            place = self.place(sp) or ("?" if self.any else None)
            if place is None or self.where["vs"] != "0":
                return
            prim, corners = a[1], []
            vb, off, st = self.vb
            if nm == "DrawPrimitive":
                base, start, count = self.bufs.get(vb), a[2], a[3]
            elif nm == "DrawPrimitiveUP":
                base, off, start, count, st = a[3], 0, 0, a[2], a[4]
            else:
                # a[3], the first vertex, is for the driver only
                base, start, count = self.bufs.get(vb), a[5], a[6]
            n = {4: count * 3, 5: count + 2, 6: count + 2}[prim]
            order = range(start, start + n)
            if nm == "DrawIndexedPrimitive":
                # Index buffers were filled before the snapshot: 0x4689f0 for the racing line, 0x44e520 for quads over the screen.
                each = (0, 2, 1, 2, 3, 1) if place == "line" else (0, 1, 2, 0, 2, 3)
                step = 2 if place == "line" else 4
                order = [a[2] + (start // 6 + q) * step + i for q in range(count // 2) for i in each]
                known = self.bufs.get(self.where["indices"])
                if known:
                    order = [a[2] + i for i in struct.unpack(f"<{n}H", e.r(known + 2 * start, 2 * n))]
            rhw = fvf & 0xE == 4
            if base is None:  # filled before the snapshot
                self.calls.append(Call(place, self.where["target"], self.word(), self.stages(), False, [], self.where.get("viewport")))
                return
            for i in order:
                v = base + off + i * st
                pos = e.rf32(v, 4 if rhw else 3)
                at = 16 if rhw else 12
                argb = e.ru32(v + at)
                at += 4
                if fvf & 0x80:
                    at += 4
                uv = e.rf32(v + at, 2) if fvf & 0xF00 else (0.0, 0.0)
                corners.append((*pos, *(() if rhw else (None,)), argb, *uv))
            if prim == 5:
                corners = [corners[j] for i in range(count) for j in ((i, i + 1, i + 2) if i % 2 == 0 else (i + 1, i, i + 2))]
            elif prim == 6:
                corners = [corners[j] for i in range(count) for j in (0, i + 1, i + 2)]
            if not rhw:
                m = self.where["matrix"][256]
                corners = [(c[0] + m[12], c[1] + m[13], c[2] + m[14], *c[3:]) for c in corners]
            names = {"BACKBUFFER": "main"}
            target = self.where["target"]
            self.calls.append(Call(place, names.get(target, target), self.word(), self.stages(), not rhw, corners, self.where.get("viewport")))

        def place(self, sp):
            e = self.e
            n = min(3000, (e.sp - sp) // 4)
            for v in e.ru32(sp, n):
                if 0x468000 < v < 0x52D000 or 0x45D000 < v < 0x45E000:
                    for name, a, b in SPANS:
                        if a <= v < b and e.r(v - 5, 1) == b"\xe8" or a <= v < b and e.r(v - 6, 1) == b"\xff":
                            return name
            return None

        def word(self):
            def g(n):
                return int(self.state.get("RS " + n, "0"), 16)

            return "-".join(
                [
                    ("Z" if g("ZENABLE") else ".") + ("W" if g("ZWRITE") else "."),
                    str(g("CULL")),
                    f"{g('SRCBLEND')}/{g('DESTBLEND')}" if g("BLEND") else "o",
                    f"{g('ALPHAREF'):x}:{g('ALPHAFUNC')}" if g("ALPHATEST") else "n",
                    "f" if g("FOG") else "n",
                    f"{g('COLORWRITE'):x}",
                ]
            )

        def stages(self):
            out = []
            for i in range(STAGES):
                def t(k, i=i):
                    return int(self.state.get(f"TSS {i} {k}", "0"), 16)

                def s(k, i=i):
                    return int(self.state.get(f"SS {i} {k}", "0"), 16)

                if t(1) == 1:
                    break
                name = self.state.get(f"TEX {i}", "0")
                m = re.match(r"(\d+):(.*)\[", name)
                name = f"{'' if m[1] == '1' else m[1] + ':'}{m[2]}" if m else name
                bias = struct.unpack("<f", struct.pack("<I", s(8)))[0]
                out.append(
                    f"{name}|{t(1)}:{t(2):x},{t(3):x}|{t(4)}:{t(5):x},{t(6):x}|{'?wmc'[s(1)]}{'?wmc'[s(2)]}{s(5)}{s(6)}{s(7)}:{bias:g}"
                )
            return " ".join(out)

        def res(self, t, nm, a, sp, this):
            if nm == "Lock":
                need = a[1] + max(a[2], 0x60000)
                if self.sizes.get(this, 0) < need:
                    n = (need + 0xFFFF) & ~0xFFFF
                    e.u.mem_map(self.top, n)
                    self.bufs[this], self.sizes[this] = self.top, n
                    self.top += n
            return super().res(t, nm, a, sp, this)

        top, sizes = 0x90000000, {}

    t = Full(sim.snapshot, None, stack=False)
    t.begin()
    return t


class Drawn:
    def __init__(g, snapshot, index=None):
        from trace import Sim

        g.sim = Sim(snapshot, index=index)
        g.sim.snapshot = snapshot
        g.t = tracer(g.sim)
        g.first = dict(g.t.state)
        # The first half of a picture (lights, bouncing markers) belongs to the tick before it in fr3-sim.
        g.half = None
        g.sim.e.watch(0x515C50, lambda e: g.half and g.half())

    def run(g, script, ticks):
        from trace import script as parse

        ctl = parse(script)
        for i in range(ticks):
            human = [c for c in g.sim.cars() if g.sim._u(c[2] + 0x11C) == 5]
            if human:
                g.sim.controls(human[0], **ctl(i))
            g.sim.tick()

    def frame(g, eax=1):
        g.t.begin()
        g.sim.e.call(0x5257E0, eax=eax, max_insn=0)
        assert not g.t.log, g.t.log
        return g.t.calls


def near(rnd, camera, far=60.0):
    """A place in front of a camera, on a coarse grid so that the file packs well."""
    z = rnd.choice([rnd.uniform(-2, 3), rnd.uniform(0.5, 15), rnd.uniform(1, far)])
    x, y = rnd.uniform(-0.9, 0.9) * z, rnd.uniform(-0.7, 0.7) * z
    return [round((camera[12 + i] + x * camera[i] + y * camera[4 + i] + z * camera[8 + i]) * 64) / 64 for i in range(3)]


def bits(rnd, low, high, step=256):
    return round(rnd.uniform(low, high) * step) / step


def invent(g, rnd, camera, what):
    """Writes made-up effects over those of the race."""
    e = g.sim.e
    u = e.ru32
    if u(0x8F3600 + 0x840) and "blur" in what and "streaks" in what:
        # 0x51b740 takes the strength of a second player who does not boost from an unset word of the stack, which streaks fill
        other = rnd.choice(["blur", "streaks"])
        what = [w for w in what if w != other]
        if "blur" in what:
            e.wu32(0x8F7070, 0, 0, 0, 0)
        else:
            for c in g.sim.cars():
                e.wf32(c[2] + 0x220, 0.0)
    if "particles" in what:
        pool, group, used = u(0x590688), u(0x590684), 0
        e.wu32(0x89C4A4, 0)
        many = rnd.random() < 0.15
        while group:
            emitters = [u(group) + 0xB0 * i for i in range(u(group + 0x20))]
            place = near(rnd, camera)
            e.wf32(group + 8, *place, 1.0)
            e.wf32(group + 0x18, bits(rnd, 0.5, 8))
            for emitter in emitters:
                e.wu32(emitter + 4, 2 * rnd.randrange(u(0x590648)) + 1)
            link = group + 4
            for _ in range(rnd.randrange(60 if many else 7) if emitters else 0):
                p = pool + 0x50 * used
                used += 1
                at = [x + bits(rnd, -3, 3, 64) for x in place]
                e.wu32(link, p)
                link = p + 0x4C
                e.wf32(p, *at, 1.0)
                e.wu32(p + 0x20, rnd.getrandbits(32), rnd.getrandbits(32), rnd.choice(emitters))
                e.w(p + 0x2C, bytes([rnd.randrange(1, 9), 0, rnd.choice([2, 3, 3])]))
                e.wf32(p + 0x30, bits(rnd, 0, 1), 1.0, 1.0, 0.0, rnd.choice([bits(rnd, 0.05, 1), bits(rnd, 1, 6)]))
                e.w(p + 0x48, bytes([rnd.randrange(11), rnd.randrange(11), rnd.randrange(11), 0]))
            e.wu32(link, 0)
            group = u(group + 0x2C)
    if "sparks" in what:
        ring = u(u(0x590668))
        for i in range(600):
            s = ring + 0x40 * i
            on = rnd.random() < 0.08
            e.wu32(s + 0x30, int(on))
            if on:
                e.wf32(s, *near(rnd, camera), 1.0)
                e.wf32(s + 0x20, *(bits(rnd, -2, 2, 64) for _ in range(3)), 0.0)
                e.wf32(s + 0x38, bits(rnd, 0, 2))
    if "snow" in what:
        for player in range(2):
            s = u(0x89B240 + 4 * player)
            n = rnd.randrange(100)
            e.wu32(s + 0x18, n)
            for i in range(n):
                f = u(s) + 0x2C * i
                e.wf32(f, *near(rnd, camera, 30), 1.0)
                e.wf32(f + 0x24, bits(rnd, 0, 1.5))
    if "thrown" in what:
        ring, live = u(0x89B2C0), 0
        for i in range(128):
            f = ring + 0x40 * i
            on = rnd.random() < 0.3
            live += on
            e.wu32(f + 0x30, int(on))
            e.wf32(f, *near(rnd, camera, 20), 1.0)
            e.wf32(f + 0x38, bits(rnd, 0, 1.5))
        e.wu32(0x89B2E0, live)
        e.wf32(0x89B2C4, bits(rnd, 0, 100))
    if "boxes" in what:
        for i in range(u(0x590680)):
            box = 0x89B2F0 + 0x80 * i
            angle, far = rnd.uniform(0, 7), rnd.choice([rnd.uniform(0, 90), rnd.uniform(90, 125)])
            centre = [camera[12] + far * math.sin(angle), camera[13], camera[14] + far * math.cos(angle)]
            e.wf32(box + 0x10, *(round(x * 64) / 64 for x in centre))
            # near a camera, and the number of its leaves
            e.wu32(box + 0x64, rnd.choice([0, 1, 1]), 128)
            e.wf32(box + 0x54, bits(rnd, 0, 100))
            for k in range(128):
                f = u(box + 0x50) + 0x40 * k
                on = rnd.random() < 0.15
                e.wu32(f + 0x30, int(on))
                if on:
                    e.wf32(f, *near(rnd, camera, 100), 1.0)
                    e.wf32(f + 0x38, bits(rnd, 0, 1.5))
    if "strips" in what:
        for i in range(800):
            if u(0x89F4C0 + 0x58 * i + 0x30) > 3 and rnd.random() < 0.3:
                e.wu32(0x89F4C0 + 0x58 * i + 0x34, 2)
    if "blur" in what:
        e.wu32(0x58FCB4, 1)
        e.wf32(0x594B70, bits(rnd, 0, 100))
        for c in g.sim.cars():
            e.wf32(c[2] + 0x220, rnd.choice([0.0, 1.0, bits(rnd, 0, 1)]))
    if "streaks" in what:
        for player in range(2):
            e.wu32(0x8F7070 + 12 * player, rnd.choice([0, 1, 1]), 0xFFFFFFFF)
            e.wf32(0x8F7078 + 12 * player, bits(rnd, 0.1, 1))
        for i in range(42):
            e.wf32(0x872E38 + 4 * i, bits(rnd, 0, 1))
            e.wf32(0x872EE0 + 4 * i, rnd.choice([0.0, bits(rnd, 0, 1)]))


def save_texts(path, texts):
    """The file format of world_dump.Dump, with one segment at address 0 for each state: u32 length, text."""
    out = b"FR3MEM1\0" + struct.pack("<I", len(texts))
    for name, text in texts:
        data = struct.pack("<I", len(text)) + text
        out += struct.pack("<I", len(name)) + name.encode() + struct.pack("<III", 1, 0, len(data)) + data
    with open(path, "wb") as f:
        f.write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
    print(path, len(texts), "states", os.path.getsize(path), "bytes")


# pictures of the HUD: name in hud_draw.pics(), list
FLAT = dict(turnrnd="GENERIC", start0="GENERIC", air="GENERIC", panpos="PANEL", panbst="PANEL", boostbit="PANEL", needle="REV", revc="REV") | {"5": "NUMBERS", "slash": "NUMBERS"}
# fr3_api::ui2d::UNSCALED: the fixed point of a text without a scale
UNSCALED = [struct.unpack("<f", b"\xff\xff\x7f\xff")[0]] * 2
WORDS = ["POSITION", "LAST 01:35.12", "To Wave AVA. ~|", "\u00c0 la carte \u4e00", "TAB\there", "", "x", "+12.5 km/h LTd."]
SIZES = [(640, 480), (640, 480), (1280, 720), (1920, 1080), (1024, 768), (2560, 1080), (1280, 1024), (800, 600)]


def flat_states(g, out, count, seed, kinds=None):
    hud = load("hud_draw")
    e, rnd = g.sim.e, random.Random(seed)
    u = e.ru32
    pictures = {}
    for address, name in hud.pics().items():
        if name in FLAT and u(address):
            pictures[name] = u(address)
    db = 0x751B40
    names, textures = u(db + 0x108), u(db + 0xF8)
    dot = next(u(textures + 4 * i) for i in range(u(db + 0xF0)) if e.r(u(names + 4 * i), 8) == b"MAP_DOT\0")
    track = next(u(textures + 4 * i) for i in range(u(db + 0xF0)) if e.r(u(names + 4 * i), 10) == b"MAP_TRACK\0")
    plugin = next(b for b in range(0x79780000, 0x797A0000, 0x1000) if e.r(b, 2) == b"MZ")
    race = plugin + 0xA7B50
    # the call of 0x41a300 in the HUD goes through the plugin
    code = e.r(0x52F8B0, 0x150)
    calls = [0x52F8B0 + i + 5 + struct.unpack_from("<i", code, i + 1)[0] for i in range(len(code) - 5) if code[i] == 0xE8]
    strip_call = next(c for c in calls if plugin <= c & 0xFFFFFFFF < plugin + 0x100000) & 0xFFFFFFFF
    corners = []
    e.watch(0x41A940, lambda e: corners.append(e.rf32(e.reg("esp") + 4, 2)))
    lines = []
    f = e.f

    def text(s):
        a = e.alloc(2 * len(s) + 4)
        e.w(a, s.encode("utf-16le") + b"\0\0")
        return a

    def number(x):
        return repr(struct.unpack("<f", struct.pack("<f", x))[0])

    # a film of each size in a texture whose sides are powers of two; only the size of the texture object is another one
    films = [(320, 240, 512, 256), (640, 480, 1024, 512), (512, 384, 512, 512)]
    whole = e.r(pictures["revc"], 0x40)

    def place(w, h, big=1.0):
        """Edges of a rectangle: anywhere, over a border, over the whole width or window."""
        kind = rnd.random()
        x0, y0 = rnd.uniform(-0.2, 1) * w, rnd.uniform(-0.1, 1) * h
        box = [x0, y0, x0 + rnd.uniform(0.01, 0.5) * w * big, y0 + rnd.uniform(0.01, 0.4) * h * big]
        if kind < 0.15:
            box[0], box[2] = 0, w
        if kind < 0.07:
            box[1], box[3] = 0, h
        if kind > 0.9:
            box = [round(x) for x in box]
        return [struct.unpack("<f", struct.pack("<f", x))[0] for x in box]

    def one(what, w, h, layer, n):
        """Calls one function and describes the call."""
        colour = rnd.getrandbits(24) | rnd.choice([255, 255, rnd.randrange(256)]) << 24
        if what == "clip":
            clip = [0.0, 0.0, float(w), float(h)]
            if rnd.random() < 0.6:
                x, y = sorted(round(rnd.uniform(0, w), 1) for _ in range(2)), sorted(round(rnd.uniform(0, h), 1) for _ in range(2))
                clip = [x[0], y[0], x[1], y[1]]
            e.call(0x4258E0, stack=[f(x) for x in clip])
            return "clip " + " ".join(number(x) for x in clip)
        if what == "picture":
            name = rnd.choice(list(pictures))
            box = place(w, h)
            if rnd.random() < 0.2:
                box[0], box[2] = box[2], box[0]
            turned = rnd.random() < 0.3
            pivot = [rnd.uniform(0, w), rnd.uniform(0, h), rnd.uniform(-7, 7), rnd.choice([1.0, w * 3 / (h * 4)])]
            corners.clear()
            e.call(0x420D90, stack=[*(f(x) for x in box), int(turned), *(f(x) for x in pivot), 8, 0, pictures[name], colour])
            points = " ".join(number(x) for c in corners[:4] for x in c)
            return f"picture GRAPHICS/HUD/{FLAT[name]} {name} {colour:08x} {points}"
        if what == "tested":
            name, above, box = rnd.choice(list(pictures)), rnd.randrange(256), place(w, h)
            corners.clear()
            parts = [x / size for x, size in zip(box, (w, h, w, h), strict=True)]
            e.call(0x421600, stack=[*(f(x) for x in parts), 5, above, pictures[name], colour])
            points = " ".join(number(x) for c in corners[:4] for x in c)
            return f"tested {above} GRAPHICS/HUD/{FLAT[name]} {name} {colour:08x} {points}"
        if what == "text":
            word, font, style = rnd.choice(WORDS), rnd.randrange(6), rnd.choice([0, 0, 0, 1, 2, 5])
            scaled = layer != "hud" or rnd.random() < 0.4
            x, y = place(w, h)[:2]
            about, scale = place(w, h)[:2], rnd.choice([1.0, rnd.uniform(0.2, 3)])
            if not scaled:
                x, y, scale, about = float(int(x)), float(int(y)), 1.0, UNSCALED
            e.call(0x40E0C0, eax=font)
            e.call(0x40E180, eax=colour)
            stack = [f(x), f(y), style, 0, 0, 0, 0, int(scaled), f(about[0]), f(about[1]), f(scale)]
            e.call(0x41F140, eax=text(word), stack=stack)
            numbers = " ".join(number(v) for v in (x, y, scale, *about))
            return f"text {font} {style} {colour:08x} {numbers} {word.encode('utf-16be').hex() or '-'}"
        if what == "movie":
            fw, fh, tw, th = films[n % len(films)]
            at = e.alloc(len(whole))
            e.w(at, whole[:4] + struct.pack("<HH", tw, th) + whole[8:])
            e.wu32(0x73A6D8, fw, fh)
            colour = colour | 0xFF000000
            e.call(0x4274A0, stack=[0, 0, f(float(w)), f(float(h)), colour, at])
            return f"movie {fw} {fh} {colour:08x} 0.0 0.0 {number(w)} 0.0 {number(w)} {number(h)} 0.0 {number(h)}"
        if what == "fill":
            box = [int(x) for x in place(w, h)]
            e.call(0x418470, eax=box[0] & 0xFFFFFFFF, edx=box[1] & 0xFFFFFFFF, ebx=box[2], ecx=box[3], stack=[colour])
            return f"fill {colour:08x} " + " ".join(number(x) for x in box)
        if what == "dot":
            x0, y0, x1, y1 = place(w, h, 0.1)
            colour = colour & 0xFFFFFF | 0xB4000000
            e.call(0x4185D0, stack=[*(f(x) for x in (x0, y0, x1, y1)), colour, dot])
            return f"dot {colour:08x} " + " ".join(number(x) for x in (x0, y0, x1, y0, x1, y1, x0, y1))
        if what == "strip":
            many = rnd.randrange(2, 48)
            points = [(rnd.uniform(0, w), rnd.uniform(0, h))]
            for _ in range(many - 1):
                points.append((points[-1][0] + rnd.uniform(-20, 20), points[-1][1] + rnd.uniform(-20, 20)))
            wide = rnd.uniform(1, 20)
            # each point has an opacity of its own, which takes the place of the colour's alpha
            solid = rnd.choice([1.0, 1.0, rnd.randrange(256) / 256])
            colour = colour & 0xFFFFFF | int(solid * 255) << 24
            # the HUD keeps its points in this array, and the plugin asks for their number
            at = 0x8FC320
            for i, (x, y) in enumerate(points):
                e.wf32(at + 16 * i, x, y, wide, solid)
            e.wu32(0x5952EC, many)
            points = [e.rf32(at + 16 * i, 3) for i in range(many)]
            e.call(strip_call, eax=many, edx=at, ebx=colour, ecx=track)
            return f"strip {colour:08x} {number(points[0][2])} " + " ".join(number(x) for q in points for x in q[:2])
        a, b = place(w, h)[:2], place(w, h)[:2]
        half = round(rnd.uniform(0.5, 4) * 4) / 4
        e.call(0x419700, stack=[*(f(x) for x in (*a, *b)), colour, f(half)])
        return f"line {colour:08x} {number(2 * half)} " + " ".join(number(x) for x in (*a, *b))

    # calls that follow each other gather in buffers, so what one of them sets can change what another one draws
    films = [] if kinds else films
    kinds = kinds or ["picture", "picture", "text", "text", "fill", "dot", "strip", "strip", "line", "clip"]
    # a picture sets all states: the first call of a frame is never a line of the map
    flat_group(g, one, race, [], ["clip", "picture"], rnd)
    done = 0
    while done < count:
        n = rnd.choice([1, 1, 2, 5, 12])
        groups = [rnd.choice(kinds) for _ in range(n)]
        if "strip" in kinds and rnd.random() < 0.3:
            groups[n // 2 :] = ["strip"] * (n - n // 2)
        done += n
        flat_group(g, one, race, lines, ["clip", *groups], rnd)
    for n in range(2 * len(films)):
        flat_group(g, one, race, lines, ["clip", "movie"], rnd, n)
    save_texts(out, [("calls", "\n".join(lines).encode())])


def flat_group(g, one, race, lines, kinds, rnd, n=0):
    """Calls after each other in one window, then what Direct3D got of all of them."""
    e = g.sim.e
    g.t.begin()
    e.wu32(0x58C994, 1)  # between BeginScene and EndScene
    w, h = rnd.choice(SIZES)
    layer = rnd.choice(["menu", "hud", "raw"])
    e.wu32(0x5B34A4, w, h)
    e.wu32(0x58F3C0, int(layer != "raw"))
    e.wu32(race, int(layer == "hud"))
    lines.append(f"size {w} {h} {layer}")
    def flush():
        for function in (0x415090, 0x4151C0, 0x4152F0):
            e.call(function)

    for kind in kinds:
        waiting = e.ru32(0x5B6660)
        if kind == "strip" and waiting and e.ru32(waiting + 0x14):
            # 0x41a300 sets blending, filters and stages without emptying the buffer, so what waits there is drawn with them. In the game that is
            # always a blended picture, to which it makes no difference.
            flush()
        lines.append(one(kind, w, h, layer, n))
    flush()
    assert not g.t.log, g.t.log
    for c in g.t.calls:
        # Stage 0 of a fill takes the colour alone.
        stage = c.stages.split(" ")[0]
        textured = "|4:2,0|4:2,0|" in stage
        assert not textured or stage.split("|")[-1][4] == "0", stage
        # addresses and magnification filter
        sampler = stage.split("|")[-1][:3] if textured else "-"
        lines.append(f"draw {c.state} {sampler} {len(c.corners)}")
        for v in c.corners:
            lines.append("v " + " ".join(f"{x:08x}" if isinstance(x, int) else f"{x:.8g}" for x in (v[0], v[1], v[4], v[5], v[6])))


WHAT = "particles,sparks,snow,thrown,boxes,strips,blur,streaks"


def random_states(g, out, count, seed, what):
    from world_dump import Dump

    cameras = load("render-world_random")
    e, rnd = g.sim.e, random.Random(seed)
    view, following = 0x8F3600, 0x840
    players = [p for p in range(2) if e.ru32(view + p * following)]
    track = e.r(0x894BEC, 32).split(b"\0")[0].decode().upper()
    size = tuple(e.ru32(0x5B34A4, 2))
    dump, texts = Dump(g.sim.snapshot), []
    type(e).save(e)
    for number in range(count):
        e.restore()
        g.t.state.update(g.first)
        for p in players:
            v = view + p * following
            at = e.rf32(v + 0x258, 16)
            fov = math.radians(rnd.choice([70, 70, rnd.uniform(15, 70), rnd.uniform(70, 110)]))
            if number % 4:
                place = [at[12 + i] + rnd.uniform(-r, r) for i, r in enumerate((15, 1.0, 15))]
                turn = [rnd.uniform(-math.pi, math.pi), rnd.uniform(-0.7, 0.3), rnd.choice([0, rnd.uniform(-0.5, 0.5)])]
                m = cameras.camera(turn, place)
                for x in (v, v + 0x580):
                    e.wf32(x + 0x258, *m)
                e.wf32(v + 0x2B4, fov)
        e.call(0x516900)
        invent(g, rnd, e.rf32(view + 0x258, 16), what)
        g.half = lambda number=number: dump.state(str(number), g.sim.rd)
        calls = g.frame()
        g.half = None
        lines = [f"track {track}", f"players {len(players)}", "size %d %d" % size]
        lines.append(f"phase {e.rf32(0x8F4680 + 0x130)!r}")
        for p in players:
            v = view + p * following
            q = e.ru32(v + 0x298)
            m = [x for r in range(4) for x in e.rf32(v + 0x258 + 16 * r, 3)]
            lines.append(f"view {math.degrees(e.rf32(v + 0x2B4))!r} 0 " + " ".join(map(repr, m)))
            lines.append("centre " + " ".join(repr(x) for x in e.rf32(q + 0x30 if q else v + 0x288, 3)))
        for c in calls:
            if c.place not in PLACES.values() or not c.corners or c.state.endswith("-8") or "|" not in c.stages:
                continue
            name, colour, alpha, sampler = c.stages.split(" ")[0].split("|")
            assert alpha == "4:2,0" and colour == ("5:2,0" if c.place == "blur" else "4:2,0"), c.stages
            target = "main" if c.target == "main" else "reflection"
            lines.append(f"draw {c.place} {target} {c.state} {name if c.place != 'blur' else 'COPY'} {sampler} {'world' if c.world else 'screen'} {len(c.corners)}")
            for v in c.corners:
                lines.append(" ".join(f"{x:08x}" if isinstance(x, int) else "1" if x is None else f"{x:.8g}" for x in v))
        texts.append((str(number), "\n".join(lines).encode()))
        kinds = {}
        for c in calls:
            kinds[c.place] = kinds.get(c.place, 0) + len(c.corners) // 3
        print(number, kinds, flush=True)
    dump.save(out + ".bin")
    save_texts(out + "_draws.bin", texts)


def tag_states(g, out, count, seed):
    """The names over the cars of a network race: every car but one's own gets a name, cameras look at one of them. In every third state the view follows the
    car of another computer, which has a name, too, and is or is not in the picture."""
    cameras = load("render-world_random")
    e, rnd = g.sim.e, random.Random(seed)
    view = 0x8F3600
    flow = e.ru32(0x5917B4) + 0xB90
    cars = g.sim.cars()
    e.wu32(flow, 6)
    for c in cars[1:]:
        e.wu32(c[2] + 0x11C, 3)
    width, height = e.ru32(0x5B34A4, 2)
    texts = []
    # the matrices with which the cars are drawn; a snapshot between ticks has other ones for their bodies
    drawn, asked = {}, []

    def ask(e):
        asked[:] = [i for i, c in enumerate(cars) if c[2] == e.ru32(e.reg("eax") + 4) and e.ru32(c[2] + 0x11C) == 3]

    def place(e):
        if asked:
            at = e.reg("edx")
            drawn[asked.pop()] = " ".join(repr(x) for r in range(4) for x in e.rf32(at + 16 * r, 3))

    e.watch(0x4DD780, ask)
    e.watch(0x42C5B0, place)
    type(e).save(e)
    for number in range(count):
        e.restore()
        g.t.state.update(g.first)
        target = e.rf32(e.ru32(rnd.choice(cars)[1] + 0x2C) + 0x580, 3)
        away = rnd.choice([rnd.uniform(2, 8), rnd.uniform(4, 30), rnd.uniform(4, 60)])
        turn = [rnd.uniform(-math.pi, math.pi), rnd.uniform(-0.4, 0.2), rnd.choice([0, rnd.uniform(-0.5, 0.5)])]
        f = cameras.camera(turn, (0, 0, 0))[8:11]
        m = cameras.camera(turn, [t - away * d + rnd.uniform(-0.2, 0.2) * away for t, d in zip(target, f, strict=True)])
        m = [struct.unpack("<f", struct.pack("<f", x))[0] for x in m]
        fov = math.radians(rnd.choice([70, rnd.uniform(30, 110)]))
        for x in (view, view + 0x580):
            e.wf32(x + 0x258, *m)
        e.wf32(view + 0x2B4, fov)
        named = cars if number % 3 == 0 else cars[1:]
        shown = rnd.randrange(2)
        e.wu32(cars[0][2] + 0x11C, 3 if named is cars else 5)
        e.wu32(e.ru32(e.ru32(view + 0x254) + 4) + 0xCC, shown)
        names = [rnd.choice(["Shuffle", "BOB", "A. Driver", "Ann-Marie 07", "x"]) for _ in named]
        for c, name in zip(named, names, strict=True):
            at = c[2] + 0x1B8
            e.w(at, name.encode("utf-16le") + bytes(2))
        e.call(0x516900)
        calls = [c for c in g.frame() if c.place == "tags"]
        lines = [f"size {width} {height}"]
        lines.append(f"view {math.degrees(e.rf32(view + 0x2B4))!r} 0 " + " ".join(repr(x) for r in range(4) for x in m[4 * r : 4 * r + 3]))
        lines.append(f"own {shown}")
        lines += [f"name {cars.index(c)} {name}" for c, name in zip(named, names, strict=True)]
        for c in calls:
            if not c.corners:
                continue
            assert len(c.corners[0]) == 7 and not c.world
            # state, filter, number of corners
            lines.append(f"draw {c.state} {c.stages.split(' ')[0].split('|')[-1][2]} {len(c.corners)}")
            for v in c.corners:
                lines.append("v " + " ".join(f"{x:08x}" if isinstance(x, int) else f"{x:.8g}" for x in (v[0], v[1], v[4], v[5], v[6])))
        print(number, (width, height), len(calls))
        texts.append((str(number), lines))
    assert len(drawn) == len(cars), drawn
    matrices = [f"car {i} {m}" for i, m in sorted(drawn.items())]
    save_texts(out, [(name, "\n".join([*matrices, *lines]).encode()) for name, lines in texts])


def main():
    a = sys.argv[2:]
    seed, what = 1, WHAT
    for option in ("--seed", "--what"):
        if option in a:
            i = a.index(option)
            seed, what = (int(a[i + 1]), what) if option == "--seed" else (seed, a[i + 1])
            del a[i : i + 2]
    script, ticks = "", 0
    if "--script" in a:
        i = a.index("--script")
        script, ticks = a[i + 1], int(a[a.index("--ticks") + 1])
        del a[i : i + 4]
    kinds = None
    if "--kinds" in a:
        i = a.index("--kinds")
        kinds = a[i + 1].split(",")
        del a[i : i + 2]
    g = Drawn(a[0])
    if sys.argv[1] == "flat":
        g.t.any = True
        return flat_states(g, a[1], int(a[2]), seed, kinds)
    g.run(script, ticks)
    if sys.argv[1] == "tags":
        g.t.any = True
        return tag_states(g, a[1], int(a[2]), seed)
    if sys.argv[1] == "random":
        return random_states(g, a[1], int(a[2]), seed, what.split(","))
    for c in g.frame():
        print(c.head(), c.view)
        for v in c.corners[:6]:
            print("    ", *(f"{x:08x}" if isinstance(x, int) else "-" if x is None else f"{x:.6g}" for x in v))


if __name__ == "__main__":
    main()
