#!/usr/bin/env python3
"""Test data of the career screens of fr3-ui (rust/crates/fr3-ui/src/screens/career/tests.rs): the original's own code of these screens under
emu.py on artifacts/reference/snap_race0, with random careers, random keys and random frame times. Files, sound, speech and the loader of models
are replaced, and the drawing functions write down what they get; everything between them is the original.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-career_port.py [OUT [SEED [RUNS [FILTER]]]]
Without arguments it writes rust/crates/fr3-ui/tests/data/ui-career_screens.bin.

Lines: `= TITLE | WIDTH HEIGHT`, `> ` an operation, then what came out of it: sounds, values, primitives, and `~ PLACE ...`, the words that
changed of the object at that place of the tree, counted in drawing order."""

import decimal
import importlib.util
import os
import random
import re
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("port", HERE + "/ui-engine_port.py")
port = importlib.util.module_from_spec(spec)
spec.loader.exec_module(port)

# module: name, init function
SCREENS = {
    0x3D: ("ford", 0x4B3C00),
    0x08: ("drdet", 0x4B2610),
    0x0E: ("stats", 0x4C3C00),
    0x07: ("cmpsl", 0x4AF010),
    0x06: ("cmpds", 0x4ADEC0),
    0x43: ("cmpin", 0x4CBA10),
    0x42: ("rndin", 0x4CBDD0),
    0x02: ("chall", 0x4ABF40),
    0x17: ("instr", 0x4B5C30),
    0x34: ("rules", 0x4B5C30),
    0x35: ("pause", 0x4BC8A0),
    0x36: ("pause2", 0x4BC8A0),
    0x38: ("rcend", 0x4BD5F0),
    0x47: ("ernd", 0x4CC3B0),
    0x3A: ("rcres", 0x4BDAF0),
    0x44: ("cmpr", 0x4CB2F0),
    0x45: ("status", 0x4CB2F0),
    0x46: ("result", 0x4CB2F0),
    0x24: ("netpos", 0x4CB2F0),
    0x16: ("high", 0x4B5060),
    0x48: ("endc", 0x4CC790),
    0x0A: ("drrat", 0x4D0080),
    0x3B: ("rewrd", 0x4C04B0),
    0x4A: ("dhsc", 0x4CF1D0),
    0x40: ("troph", 0x4C5B80),
}
# ESC does nothing there (0x49b7dd)
INTROS = {
    0x42: 0x4CBEA0,
    0x43: 0x4CBAE0,
}  # with what draws over each picture of their film
NO_BACK = {0x3A, 0x3B, 0x16, 0x42, 0x43, 0x24, 0x44, 0x45, 0x46, 0x47, 0x48, 0x0A, 0x38}
RACING = 3
FRONT_END = 4
# callbacks that belong to the engine
ENGINE = {
    0x4A3B50,
    0x4A3A40,
    0x4A3BB0,
    0x4A3CE0,
    0x4A7980,
    0x4A6C20,
    0x48D0A0,
    0x4B87C0,
    0x4B89D0,
}
# window sizes; run k of seed n takes size n + k
SIZES = [(640, 480), (1280, 720), (1920, 1080), (800, 600), (854, 480), (1024, 768)]


def f32(v):
    return struct.unpack("<f", struct.pack("<f", v))[0]


def cut32(v):
    """A stack value stored as f32, rounded toward zero."""
    x = f32(v)
    if abs(x) > abs(v):
        n = struct.unpack("<I", struct.pack("<f", x))[0]
        x = struct.unpack("<f", struct.pack("<I", n - 1))[0]
    return x


def bits(*v):
    return " ".join(f"{struct.unpack('<I', struct.pack('<f', x))[0]:08x}" for x in v)


def c_format(value, places):
    """printf of a double. The original's library rounds halves up (508 values in the running game)."""
    exact = decimal.Decimal(value)
    return str(
        exact.quantize(decimal.Decimal(1).scaleb(-places), decimal.ROUND_HALF_UP)
    )


def mesh_box(folder):
    """The box of a model of the menus (0x43e360): minx maxx miny maxy minz maxz. These files have one mesh that counts, the largest."""
    d = port.R + "/game/" + folder
    name = next(x for x in os.listdir(d) if x.upper() == "3DOBJS.XBX")
    with open(d + "/" + name, "rb") as f:
        meshes = f.read()
    if meshes[4] == 0x78:
        meshes = zlib.decompress(meshes[4:])
    n = struct.unpack_from("<I", meshes)[0]
    boxes = [struct.unpack_from("<6f", meshes, 4 + 0x58 * i + 0x10) for i in range(n)]
    return max(
        boxes,
        key=lambda b: (b[1] - b[0]) * (b[3] - b[2]) + (b[5] - b[4]) * (b[3] - b[2]),
    )


class Career(port.Frames):
    def __init__(s, size, rng, wanted):
        super().__init__(size)
        e = s.e
        s.rng = rng
        s.fakes = {}
        s.known = {}
        # the FILE page of the engine's data needs these
        for a in (0x47D810, 0x49C680):
            del e.hooks[a]
        s.gf = s.u(0x5917B4)
        s.slot = 1
        s.word(0x8D9830, s.slot)
        s.profile = 0x8D9960 + s.slot * 0x1DC
        s.cup = 0x8F9C20 + s.slot * 0xAC
        s.cars, s.cups, s.tracks, s.modes = (
            s.nodes(h) for h in (0x594C90, 0x594CB4, 0x59522C, 0x594CE4)
        )
        s.lists = {
            t: s.u(e.call(0x42F0E0, eax=s.u(0x59170C), edx=t).eax + 0x48)
            for t in range(1, 13)
        }
        s.sizes = {t: e.call(0x4989C0, eax=t).eax for t in range(1, 13)}
        s.input_off = False
        s.bound = False
        s.module_now = 0
        s.values = {}
        for a, name in (
            (0x4722C0, "sounds pause"),
            (0x4722E0, "sounds resume"),
            (0x475D40, "speech stop"),
        ):
            e.hook(a, lambda e, name=name: s.log.append(name))
        e.hook(0x475C80, lambda e: 0)
        e.hook(0x475D60, lambda e: 0)
        e.hook(0x51D5D0, lambda e: s.log.append(f"speech {e.reg('eax')}"))
        e.hook(0x51D600, lambda e: s.log.append(f"speech {e.reg('eax')} race"))
        e.hook(0x51CE50, lambda e: s.log.append(f"loop {e.reg('eax')} on"))
        e.hook(0x51CE70, lambda e: s.log.append(f"loop {e.reg('eax')} off"))
        e.hook(0x4A60D0, s.value, 16)
        e.hook(0x4A6040, s.module_state)
        e.hook(0x477A90, s.push_input)
        e.hook(0x477AB0, lambda e: 0)
        e.hook(0x477C80, lambda e: 0)
        e.hook(0x477B80, lambda e: 0)
        e.hook(0x49CA70, s.exit_over)
        e.hook(0x4AEE30, s.bind)
        e.hook(0x401B80, s.sprintf)
        e.hook(0x401AE0, s.narrow)
        e.hook(0x40A640, s.complain)
        e.hook(0x419700, s.line, 24)
        e.hook(0x421520, s.scaled, 24)
        e.hook(0x4929B0, lambda e: 0)
        for a in (0x408AF0, 0x525540):
            e.hook(a, lambda e: 1)
        e.hook(0x5255B0, lambda e: s.no_replay)
        for a in (0x408BD0, 0x51D440, 0x4751D0):
            e.hook(a, lambda e: 0)
        # archives of pictures: open at once
        e.hook(0x423A30, s.archive)
        e.hook(0x423DB0, s.from_archive)
        for a in (0x423D00, 0x423580):
            e.hook(a, lambda e: 0)
        # models: loaded at once, and drawn in the same pass
        e.hook(0x438900, lambda e: 1)
        e.hook(0x438AB0, lambda e: 1)
        e.hook(0x43AC00, lambda e: 0)
        e.hook(0x4F77D0, lambda e: s.malloc(0x100))
        e.hook(0x4F77E0, lambda e: 0)
        e.hook(0x43D660, s.shape)
        e.hook(0x43E360, s.box_of)
        e.hook(0x43E3C0, s.box_of)
        e.hook(0x4A6F10, s.paint)
        for a in (0x43E450, 0x4A6F90):
            e.hook(a, lambda e: 0, 0)
        # draw a model: write it down, then call what the page has for a drawn view (+150), like the end of 0x4a6830
        stub = s.malloc(16)
        e.w(stub, b"\xc3")
        e.hook(stub, s.model)
        code = bytes.fromhex(
            "53515250e8000000008b0c2483b9500100000074088bc1ff9150010000585a595bc3"
        )
        e.u.mem_write(
            0x4A6830,
            code[:5] + struct.pack("<I", (stub - 0x4A6839) & 0xFFFFFFFF) + code[9:],
        )
        assert e.r(0x4A6C19, 3) == b"\x5a\x59\xc3"
        e.u.mem_write(0x4A6C19, b"\xeb\xed")
        s.last_box = 0
        s.box_at = s.malloc(24)
        s.no_replay = 0
        # text drawn outside the menus (0x40e720): written down; the width that comes back is not used
        note = s.malloc(16)
        e.w(note, b"\xc3")
        e.hook(note, s.film_text)
        s.film_code = (
            b"\xe8"
            + struct.pack("<I", (note - 0x41F145) & 0xFFFFFFFF)
            + b"\xd9\xee\xc2\x2c\x00"
        )
        e.hook(0x534E40, s.find_text)
        e.hook(0x429030, lambda e: 1)
        e.hook(0x429110, lambda e: 0)
        e.hook(0x42FFB0, lambda e: 1)
        e.hook(0x4277A0, lambda e: 0, 4)
        e.hook(0x4301B0, lambda e: 0)
        # a fresh pool of objects (0x47d180): no screen is known, and the common objects are made again
        n = 6000
        base = s.malloc(32 * n)
        for i in range(n):
            e.u.mem_write(
                base + 32 * i + 8,
                struct.pack(
                    "<2I",
                    base + 32 * i + 32 if i + 1 < n else 0,
                    base + 32 * i - 32 if i else 0,
                ),
            )
        for a, v in ((0x59083C, base), (0x590840, base), (0x590844, 0)):
            s.word(a, v)
        s.fresh_templates()
        e.call(0x4A7220)
        e.call(0x4A72B0)
        for a in (
            0x591D54,
            0x591D5C,
            0x591D4C,
            0x591D44,
            0x591D58,
            0x591D50,
            0x591D48,
            0x591D40,
        ):
            s.word(a, 0)
        e.call(0x4B7700)
        s.word(0x591A84, 0)
        s.word(0x5918D8, 1)
        s.word(0x5918DC, 2)
        s.word(0x8D9F30, 0)
        s.word(0x5D9F60, 0)
        s.word(s.gf + 0xC9C, 0)
        s.word(0x5917D8, 0)
        s.out_object = s.malloc(0x800)
        done = set()
        for name, init in SCREENS.values():
            if init not in done and re.search(wanted, name):
                e.call(init)
                done.add(init)
        if re.search(wanted, "troph"):
            e.call(0x4CFEC0)
        for a, v in (
            (0x591BE0, 0),
            (0x591BE4, -1),
            (0x591C58, 0),
            (0x8DA2A0, 0),
            (0x591B88, -1),
            (0x8DA7D8, 1),
            (0x59200C, 0),
            (0x592008, 1),
            (0x591FEC, 0),
            (0x592148, 0),
            (0x592158, 0),
            (0x591F3C, 0),
        ):
            s.word(a, v)
        s.log = []
        s.base_heap = e.heap
        e.save()

    def ws(s, a):
        """A wide text; 128 bytes at a time."""
        if not a:
            return None
        b = b""
        while True:
            n = min(128, 0x1000 - (a + len(b)) % 0x1000)
            b += s.e.r(a + len(b), n)
            t = b[: len(b) & ~1].decode("utf-16le", "surrogatepass")
            if "\0" in t:
                return t[: t.index("\0")]

    # -------------------------------------------------------------- hooks
    def nodes(s, head):
        out = []
        n = s.u(s.u(head) + 0x10)
        while n:
            out.append(n)
            n = s.u(n + 0x10)
        return out

    def complain(s, e):
        raise RuntimeError("the original complains: " + s.astr(s.u(e.reg("esp") + 4)))

    def value(s, e):
        _, number, _, kind = struct.unpack("<4I", e.r(e.reg("esp") + 4, 16))
        k = e.reg("edx")
        if k == 5:
            # the car of a challenge is a node of the list
            number = s.cars.index(number)
        # the list keeps one value of a kind; the port hands it over at the end
        s.values[k] = number - (1 << 32) if number >> 31 else number

    def module_state(s, e):
        n = e.reg("eax")
        if s.module_now in INTROS:
            return  # the film has not even begun
        s.word(0x5918D4, n)
        if n in (1, 2):
            if n == 2:
                s.log += [f"value {k} {v}" for k, v in s.values.items()]
            s.values = {}
            s.log.append(f"module {n}")
            s.ended = True

    def film_text(s, e):
        sp = e.reg("esp") + 8
        x, y, style = s.hexes(sp, 1), s.hexes(sp + 4, 1), s.u(sp + 8)
        w, h = map(float, s.size)
        s.log.append(
            f"text {s.ws(e.reg('eax'))!r} {x} {y} font {s.u(0x58C7E4)} {style} {s.u(0x5B1490):08x} about {bits(0, 0)} scale {bits(1)} clip {bits(0, 0, w, h)}"
        )

    def find_text(s, e):
        """wcsstr."""
        at = s.ws(e.reg("eax")).find(s.ws(e.reg("edx")))
        return e.reg("eax") + 2 * at if at >= 0 else 0

    def push_input(s, e):
        if s.astr(e.reg("edx")).startswith("_Consume") or e.reg("eax") == 0x4A3940:
            s.input_off = True

    def exit_over(s, e):
        s.over = True

    def bind(s, e):
        s.bound = True

    def printf(s, e, wide):
        sp = e.reg("esp")
        to, size, form = struct.unpack("<3I", e.r(sp + 4, 12))
        form = s.ws(form) if wide else s.astr(form)
        at = [sp + 16]

        def one(m):
            kind = m[0][-1]
            if kind == "%":
                return "%"
            if kind == "f":
                v = struct.unpack("<d", e.r(at[0], 8))[0]
                at[0] += 8
                return c_format(v, int(m[0].split(".")[1][:-1]))
            v = s.u(at[0])
            at[0] += 4
            if kind == "s":
                return s.ws(v) if wide else s.astr(v)
            v = v - (1 << 32) if v >> 31 else v
            pad = m[0][1:-1]
            if pad.startswith("0"):
                return str(v).zfill(int(pad))
            return str(v).rjust(int(pad or 0))

        t = re.sub(r"%(?:%|[0-9.]*[sdif])", one, form)[: size - 1]
        e.u.mem_write(
            to, t.encode("utf-16le") + b"\0\0" if wide else t.encode("latin1") + b"\0"
        )
        return len(t)

    def sprintf(s, e):
        return s.printf(e, True)

    def narrow(s, e):
        return s.printf(e, False)

    def line(s, e):
        v = struct.unpack("<6I", e.r(e.reg("esp") + 4, 24))
        s.log.append(
            "line " + " ".join(f"{x:08x}" for x in v[:4]) + f" {v[4]:08x} {v[5]:08x}"
        )

    def scaled(s, e):
        x0, y0, x1, y1 = struct.unpack("<4f", e.r(e.reg("esp") + 4, 16))
        picture, colour = struct.unpack("<2I", e.r(e.reg("esp") + 20, 8))
        w, h = s.size
        edges = bits(cut32(x0 * w), cut32(y0 * h), cut32(x1 * w), cut32(y1 * h))
        s.log.append(
            f"picture {s.texture(picture)} {edges} {colour:08x} clip {s.hexes(0x73A470, 4)}"
        )

    def texture(s, p):
        if p in s.fakes:
            return s.fakes[p]
        return super().texture(p)

    def archive(s, e):
        a = s.malloc(0x20)
        s.word(a + 0xC, 4)
        s.fakes[a] = s.astr(e.reg("edx")).rsplit("\\", 1)[0]
        return a

    def from_archive(s, e):
        return s.picture_named(f"{s.fakes[e.reg('edx')]}\\{s.astr(e.reg('ebx'))}.PSD")

    def picture_named(s, name):
        e = s.e
        if not s.known:
            names = [s.ws(s.u(s.u(0x590858) + 4 * i)) for i in range(s.u(0x59085C))]
            s.known = {n: i for i, n in reversed(list(enumerate(names)))}
        if name in s.known:
            return s.u(s.u(0x590854) + 4 * s.known[name])
        for old, n in s.fakes.items():
            if n == name:
                return old
        p = s.malloc(0x80)
        e.u.mem_write(p, e.r(s.u(s.u(0x590854) + 4), 0x80))
        s.fakes[p] = name
        return p

    def shape(s, e):
        s.last_shape = s.astr(e.reg("edx"))
        return 0xFFFFFFFF if s.last_shape.endswith("_SHADOW") else 0x10002000

    def box_of(s, e):
        s.e.u.mem_write(
            s.box_at,
            struct.pack("<6f", *mesh_box("3DDATA/UI/" + s.last_shape.upper())),
        )
        return s.box_at

    def paint(s, e):
        car = e.r(e.reg("edx"), 1)[0]
        s.livery = s.u(s.u(s.profile + 0xF8 + 4 * e.reg("eax")) + 4 * car)

    def model(s, e):
        v = e.reg("eax")
        name = s.astr(v + 0x48)
        folder = (
            "3DDATA/MISC"
            if s.u(v + 0x15C)
            else (s.astr(v + 0xC8) + name).replace("\\", "/").upper()
        )

        def n(at, k):
            return s.hexes(v + at, k)

        alpha = s.u(v + 0x16C) if s.u(v + 0x168) else 255
        s.log.append(
            f"model {folder} {name} at {n(0x18, 3)} turned {n(0x24, 3)} camera {n(0x30, 3)} turned {n(0x3C, 3)} "
            f"colours {n(0x160, 2)} light {n(0x174, 2)} opacity {alpha} mirror {s.u(v + 0x170)} centred {s.u(v + 0x17C)}"
            + (f" livery {s.livery}" if s.u(v + 0x148) else "")
        )

    # -------------------------------------------------------------- objects
    def tree(s):
        """Objects of the open screen in drawing order."""
        out = []

        def walk(o):
            while o:
                out.append(o)
                walk(s.u(s.u(o + 4) + 0x98))
                o = s.u(s.u(o + 4) + 0x9C)

        root = s.u(0x8CB974)
        out.append(root)
        walk(s.u(s.u(root + 4) + 0x98))
        return out

    def changes(s, show=True):
        objs = s.tree()
        num = {o: i for i, o in enumerate(objs)}
        now = {}
        for o in objs:
            t, d = struct.unpack("<II", s.e.r(o, 8))
            w = {}
            for k in s.words(o, num):
                at, _, v = k.partition("=")
                if (
                    at in ("fc", "104", "100", "b0", "b4")
                    or at == "1b4"
                    and t == 3
                    or at == "1a4"
                    and t == 6
                ):
                    continue
                if (
                    v[0] not in "#@"
                    and at in ("108", "10c", "110", "114")
                    and int(v, 16) not in ENGINE
                ):
                    v = "1"
                w[at] = v
            tx = s.ws(s.u(d + port.TEXT[t])) if t in port.TEXT else None
            w["text"] = repr(tx)
            w["id"] = f"{s.ws(s.u(d + 0xB8))}:{t}"
            now[num[o]] = w
        for n, w in now.items():
            old = s.seen.get(n, {})
            if w != old:
                new = [f"{k}={v}" for k, v in w.items() if old.get(k) != v]
                gone = [k for k in old if k not in w]
                s.out.append(
                    f"~ {n} " + " ".join(sorted(new) + sorted("-" + k for k in gone))
                )
        for n in s.seen:
            if n not in now:
                s.out.append(f"~ {n} gone")
        s.seen = now

    # -------------------------------------------------------------- state
    def unlocked(s, t, i, on):
        a = s.lists[t] + i
        b = s.e.r(a, 1)[0]
        s.e.u.mem_write(a, bytes([b & ~(1 << s.slot) | on << s.slot]))

    def state(s, **k):
        """Writes a career and a race into the original and into the file."""
        rng, e = s.rng, s.e
        p = s.profile
        v = {}
        flow, kind = k.get("flow", rng.choice([(1, 0), (2, 1), (2, 2), (2, 3), (3, 0)]))
        v["flow"], v["kind"] = flow, kind
        v["back"] = k.get("back", rng.randrange(2))
        v["race"] = k.get("race", 0)
        v["mode"] = k.get("mode", rng.randrange(1, 12))
        v["replay"] = k.get("replay", rng.randrange(2))
        v["playing"] = k.get("playing", 0)
        track = k.get("track", rng.randrange(len(s.tracks)))
        car = k.get("car", rng.randrange(len(s.cars)))
        cup = k.get("cup", rng.randrange(1, 15))
        v["car"], v["cup"], v["track"] = car, cup, track
        v["level"] = rng.randrange(1, 4)
        v["help"] = ",".join(str(rng.randrange(2)) for _ in range(4))
        v["units"] = rng.randrange(1, 3)
        skills = [
            f32(rng.choice([0, rng.uniform(0, 90), rng.randrange(200) / 8, 0.05]))
            for _ in range(3)
        ]
        v["skills"] = ",".join(bits(x) for x in skills)
        s.word(p + 0x88, v["level"])
        for i, x in enumerate(v["help"].split(",")):
            s.word(p + 0x90 + 4 * i, int(x))
        s.word(p + 0xF4, v["units"])
        e.u.mem_write(p + 0xA0, struct.pack("<3f", *skills))
        name = rng.choice(["ADA", "LOU", "A VERY LONG DRIVER NAME", "me too"])
        v["name"] = name.replace(" ", "_")
        for at in (6, 0x46):
            e.u.mem_write(p + at, name.encode("utf-16le") + b"\0\0")
        results = [rng.choice([0, 0, 1, 2, 3, 4, 5, 6]) for _ in range(14)]
        challenges = {
            i: rng.randrange(0, 4) for i, n in enumerate(s.cars) if s.u(n + 0x17C)
        }
        if "results" in k:
            k["results"](results, challenges, v)
        v["cups"] = ",".join(map(str, results))
        v["challenges"] = ",".join(f"{i}:{x}" for i, x in challenges.items())
        e.u.mem_write(s.u(p + 0xAC), struct.pack("<15i", 0, *results))
        e.u.mem_write(s.u(p + 0xB0), bytes(4 * 148))
        for i, x in challenges.items():
            s.word(s.u(p + 0xB0) + 4 * i, x)
        e.call(0x4A22A0)
        # the cup in progress
        chosen = k.get("in_progress", rng.choice([cup, cup, rng.randrange(1, 15)]))
        rounds = s.u(s.cups[chosen - 1] + 0x9C)
        raced = k.get("raced", rng.randrange(0, rounds + 1))
        raced = raced(rounds) if callable(raced) else raced
        own = rng.randrange(148)
        active = int(k.get("active", rng.random() < 0.9))
        c = [
            active,
            own,
            chosen,
            raced,
            0,
            s.cars[own] + 0x20,
            s.cups[chosen - 1] + 0x20,
        ]
        places = [[0] * 6 for _ in range(6)]
        for n in range(min(rounds, raced + 1)):
            order = rng.sample(range(1, 7), 6)
            for i in range(6):
                places[i][n] = order[i]
        c += [x for row in places for x in row]
        e.w(s.cup, struct.pack("<43i", *c))
        # the standings that a round leaves behind
        e.call(0x527630)
        v["progress"] = ",".join(map(str, c[:5] + c[7:]))
        for t in range(1, 13):
            open_ = rng.random() if t in (4, 9, 10, 12) else rng.choice([1, 1, 0.7])
            b = [int(rng.random() < open_) for _ in range(s.sizes[t])]
            if t in k.get("open", ()):
                b = [1] * s.sizes[t]
            for i, x in enumerate(b):
                s.unlocked(t, i, x)
            v[f"open{t}"] = f"{sum(x << i for i, x in enumerate(b)):x}"
        s.choose_liveries(v)
        # the record table of one class on two tracks: that of the race, and the first
        for n in s.tracks:
            e.w(s.u(n + 0x20 + 0x50), bytes(800))
        rows = []
        for tr in {track, 0}:
            for cl in range(1, 8):
                a = s.u(s.tracks[tr] + 0x20 + 0x50) + cl * 100
                full = rng.randrange(6)
                for i in range(5):
                    used = int(i < full)
                    row = (
                        used,
                        rng.randrange(2),
                        rng.randrange(2),
                        rng.randrange(500000),
                        rng.randrange(148),
                        rng.choice(["ADA", "LOU", "FR3", "a v"]),
                    )
                    text = s.u(s.cars[row[4]] + 0x20 + 0x44)
                    e.u.mem_write(
                        a + 20 * i,
                        struct.pack("<BBBBii", *row[:3], 0, row[3], text)
                        + row[5].encode("utf-16le")
                        + b"\0\0",
                    )
                    rows.append(
                        f"{tr}:{cl}:{i}:{used}:{row[1]}:{row[2]}:{row[3]}:{row[4]}:{row[5].replace(' ', '_')}"
                    )
        v["records"] = ",".join(rows)
        # what a race left
        fin = rng.choice([[1, 1], [1, 1], [0, 1], [1, 0]])
        r = [
            k.get("won", rng.randrange(2)),
            *fin,
            rng.randrange(20),
            rng.randrange(20),
            2 if flow == 3 else 1,
            rng.randrange(20),
            rng.randrange(20),
            rng.randrange(20),
            rng.randrange(9),
        ]
        r += [rng.randrange(1, 7), rng.randrange(1, 7)]
        fl = [rng.choice([0.0, rng.uniform(0, 200)]) for _ in range(5)]
        winner = max(rng.randrange(-1, 2), 0 if r[0] else -1)
        raw = struct.pack("<12i5f2i", *r, *fl, 1, winner)
        e.u.mem_write(s.gf + 0xC44, raw[:0x4C])
        v["results"] = raw[:0x4C].hex()
        g = s.gf
        s.word(g + 0xB90, flow)
        s.word(g + 0xB98, kind)
        s.word(g + 0xBA4, v["back"])
        s.word(g + 0xC10, RACING if v["race"] else FRONT_END)
        s.word(g + 0xC24, s.cars[car])
        s.word(g + 0xC2C, s.modes[[s.u(m + 4) for m in s.modes].index(v["mode"])])
        s.word(g + 0xC30, s.tracks[track] + 0x20)
        s.word(g + 0xC34, cup)
        s.word(g + 0x30, v["mode"])
        e.u.mem_write(g, e.r(s.tracks[track] + 0x21, 20))
        a = v["reward"] = k.get("reward", "-")
        b = v["other"] = k.get("other", "-")
        for at, x in ((0xC90, a), (0xC94, b)):
            q = 0
            if x != "-":
                q = s.malloc(16)
                kind_, index = map(int, x.split(":"))
                s.word(q, kind_)
                s.word(q + 4, index)
            s.word(g + at, q)
        s.replay(v)
        if s.module_next != 2:
            # INSTRUCTIONS asks the page of the challenges for the car that was chosen there
            s.word(0x8DA2A8, 0)
            s.word(0x8DA214, s.cars[car] + 0x20)
        # the class of the player's car
        s.racing_car(car)
        # the drivers of a network race: name, place, seconds
        drivers = k.get("network", [])
        s.word(0x5924E8, len(drivers))
        for i, (who, place, seconds) in enumerate(drivers):
            text = who.encode("utf-16le").ljust(0x28, b"\0")
            e.w(0x8E1640 + 0x30 * i, text + struct.pack("<if", place, seconds))
        v["network"] = (
            "/".join(
                f"{who.replace(' ', '_')}:{place}:{bits(seconds)}"
                for who, place, seconds in drivers
            )
            or "-"
        )
        s.out.append("> state " + " ".join(f"{a}={b}" for a, b in v.items()))

    def choose_liveries(s, v):
        """The livery that each player chose last for each car, and the pictures of all of them."""
        rng, e, p = s.rng, s.e, s.profile
        letters = [[], []]
        table = s.thumbnail_table()
        for i, n in enumerate(s.cars):
            own = [s.u(n + 0x80 + 20 * j) for j in range(e.r(n + 0x22, 1)[0])]
            for row in letters:
                row.append(rng.choice(own) if own else 0)
            for j in range(len(own) if table else 0):
                name = "GRAPHICS\\GAME\\MATRIX\\" + s.astr(n + 0x70 + 20 * j) + ".PSD"
                s.word(table + 4 * (13 * i + j), s.picture_named(name))
        for i, row in enumerate(letters):
            e.u.mem_write(s.u(p + 0xF8 + 4 * i), struct.pack(f"<{len(row)}I", *row))
        v["liveries"] = "/".join(",".join(map(str, row)) for row in letters)

    def racing_car(s, car):
        s.word(s.u(s.u(s.u(s.u(0x592278) + 4) + 0x1B4) + 4) + 0x208, s.cars[car] + 0x20)

    def replay(s, v):
        s.no_replay = int(not v["replay"])
        s.e.hook(0x524680, lambda e, n=3 if v["playing"] else 1: n)
        s.e.hook(0x4DE9F0, lambda e: 0)

    def thumbnail_table(s):
        table = s.malloc(4 * 13 * len(s.cars))
        s.word(0x8D9F00, table)
        return table

    # -------------------------------------------------------------- operations
    def flush(s, op):
        s.out.append(f"> {op}")
        s.out += s.log
        # no pass of the menus comes while the film runs, so the objects stay as the first show made them
        if s.module_now not in INTROS or not s.seen:
            s.changes()
        s.log = []
        if s.over:
            s.over = False
            s.input_off = False

    def visit(s, module):
        s.log = []
        s.values = {}
        s.over = s.ended = s.input_off = s.bound = False
        s.word(s.gf + 0xBA8, module)
        if s.u(0x591A84):
            s.e.call(0x4A5FF0, eax=0)
        s.word(0x5918D8, int(module not in NO_BACK))
        s.word(0x5918E0, 1)
        s.word(s.out_object + 4, 0)
        s.module_now = module
        s.e.call(0x4A5F70, eax=module, edx=s.out_object)
        s.over = s.ended = s.input_off = False
        s.flush(f"open {module}")

    def go(s, dt):
        e = s.e
        dt = f32(dt)
        for a in (0x5879F4, 0x8E3550):
            e.u.mem_write(a, struct.pack("<f", dt))
        if s.module_now in INTROS:
            e.call(INTROS[s.module_now])
            s.flush(f"pass {bits(dt)}")
            return
        w, h = map(float, s.size)
        e.u.mem_write(0x73A470, struct.pack("<4f", 0, 0, w, h))
        e.call(0x48E690, stack=[e.f(0.0), e.f(0.0), e.f(w), e.f(h)])
        e.call(0x48B6F0)
        s.flush(f"pass {bits(dt)}")

    def key(s, name):
        e = s.e
        if name == "cheat":
            if s.bound:
                e.call(0x4AEE60)
        elif name == "select":
            a = s.malloc(16)
            s.word(a + 4, 1)
            e.call(0x4A53F0, eax=a)
        elif name == "back":
            e.call(0x4A5450, eax=0)
        else:
            e.call(
                {"up": 0x4A54E0, "left": 0x4A5660, "right": 0x4A5720, "down": 0x4A55A0}[
                    name
                ]
            )
        s.flush(f"key {name}")

    def scenario(s, title):
        s.e.restore()
        s.e.heap = s.base_heap
        s.fakes = {}
        s.seen = {}
        s.over = s.ended = s.input_off = s.bound = False
        s.out.append(f"= {title} | {s.size[0]} {s.size[1]}")

    def play(s, module, keys, steady=False):
        """Random keys and times until the module ends."""
        rng = s.rng
        s.visit(module)
        if module in INTROS:
            s.e.w(0x41F140, s.film_code)
            for _ in range(3 + 5 * keys):
                s.go(rng.choice([1 / 60, 1 / 30, 0.0166, 0.0083, 0.1, 0.17, 0.3]))
            s.log.append("module 2")
            s.flush("film")
            return
        weights = (
            ["select"] * 3
            + ["up", "down", "left", "right", "down", "right"]
            + ["back"] * (module not in NO_BACK)
            + ["cheat"] * (module == 6)
        )
        pressed = box = 0
        while not s.ended:
            if not s.input_off and pressed < keys and rng.random() < 0.25:
                pressed += 1
                s.key(rng.choice(weights))
            elif (
                pressed >= keys
                and rng.random() < 0.2
                and not (box := s.e.call(0x4B8770).eax & 0xFF)
            ):
                break
            elif pressed >= keys and box and not s.input_off and rng.random() < 0.3:
                s.key("select")
            else:
                s.go(
                    1 / 60
                    if steady
                    else rng.choice([1 / 60, 1 / 30, 0.0166, 0.0083, 0.1, 0.17, 0.3])
                )


def states(s, module):
    rng = s.rng
    s.module_next = module
    k = {}
    if module in (0x35, 0x36, 0x34):
        k["race"] = 1
    if module in (0x17,):
        k["flow"] = rng.choice([(2, 2), (2, 2), (2, 3)])
    if module in (0x24, 0x44, 0x45, 0x46, 0x48, 0x47):
        k["flow"] = (2, 1)
        k["active"] = 1
    if module in (0x44, 0x47):
        k["raced"] = lambda n: rng.randrange(0, n)
    if module == 0x47 and rng.random() < 0.3:
        k["raced"] = lambda n: n
    if module in (0x48, 0x45, 0x46):
        k["raced"] = lambda n: n
    if module in (0x06, 0x48, 0x44, 0x45, 0x46, 0x42, 0x43):
        cup = rng.randrange(1, 15)
        k["cup"] = k["in_progress"] = cup
        k["active"] = 1
        k["flow"] = (2, 1)
    if module == 0x42:
        k["raced"] = lambda n: rng.randrange(0, n)
    if module == 0x16:
        k["race"] = 1
    if module in (0x17, 0x34) or module == 0x3A:
        k["car"] = rng.choice([i for i, n in enumerate(s.cars) if s.u(n + 0x17C)])
    if module == 0x3A and rng.random() < 0.25:
        k["flow"] = (6, 0)
        places = rng.sample(range(1, 7), rng.randrange(1, 7))
        k["network"] = [
            (f"DRIVER {p}", rng.choice([p, p, -1]), rng.choice([0.0, 61.5]))
            for p in places
        ]
    if module in (0x35, 0x36):
        k["playing"] = int(rng.random() < 0.15)
        k["flow"] = rng.choice([(1, 0), (2, 1), (2, 2), (2, 3), (3, 0), (6, 0)])
    if module == 0x3B:
        kind = rng.choice([1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 4, 9, 10, 12])
        items = {
            1: range(148),
            2: [i for i, n in enumerate(s.cars) if s.u(n + 0x17C)],
            3: range(1, 15),
            4: range(1, 15),
            5: range(1, 12),
            6: range(148),
            9: range(1, 8),
            10: [i for i, n in enumerate(s.cars) if s.u(n + 0x17C)],
            11: range(125),
            12: [1, 3, 4],
        }[kind]
        k["reward"] = f"{kind}:{rng.choice(items)}"
        if kind == 2:
            k["reward"], k["other"] = rng.choice(
                [
                    (k["reward"], "-"),
                    (k["reward"], f"2:{rng.choice(items)}"),
                    ("-", k["reward"]),
                ]
            )
    if module == 0x0A:
        k["won"] = 1
        if rng.random() < 0.5:
            k["flow"] = (2, 2)
            k["car"] = rng.choice([i for i, n in enumerate(s.cars) if s.u(n + 0x17C)])

            def better(cups, challenges, v):
                challenges[v["car"]] = rng.randrange(0, 3)
                v["level"] = rng.randrange(challenges[v["car"]] + 1, 4)
                s.word(s.profile + 0x88, v["level"])

            k["results"] = better
        else:
            k["flow"] = (2, 1)
            k["active"] = 1
            k["raced"] = lambda n: n
    return k


def finish_cup(s):
    """The player ends the cup in one of the first three places, and better than before."""
    rng = s.rng
    c = list(struct.unpack("<43i", s.e.r(s.cup, 0xAC)))
    want = rng.randrange(1, 4)
    for n in range(c[3]):
        order = [want] + rng.sample([x for x in range(1, 7) if x != want], 5)
        for i in range(6):
            c[7 + 6 * i + n] = order[i]
    s.e.u.mem_write(s.cup, struct.pack("<43i", *c))
    line = re.sub(
        r"progress=\S+", "progress=" + ",".join(map(str, c[:5] + c[7:])), s.out[-1]
    )
    s.e.call(0x527630)
    place = s.e.call(0x5276D0, eax=0).eax
    old = rng.choice([0, *range(place + 1, 7)])
    s.word(s.u(s.profile + 0xAC) + 4 * c[2], old)
    s.e.call(0x4A22A0)
    cups = struct.unpack("<15i", s.e.r(s.u(s.profile + 0xAC), 60))[1:]
    s.out[-1] = re.sub(r"cups=\S+", "cups=" + ",".join(map(str, cups)), line, count=1)
    return place <= 3


def main(out="", seed=1, runs=2, flt=""):
    seed, runs = int(seed), int(runs)
    lines, careers = [], {}
    for m, (name, _) in SCREENS.items():
        if not re.search(flt, name):
            continue
        for run in range(runs):
            size = SIZES[(seed - 1 + run) % len(SIZES)]
            rng = random.Random(f"{seed} {name} {run}")
            if size not in careers:
                careers[size] = Career(size, rng, flt)
            s = careers[size]
            s.rng = rng
            s.out = lines
            s.scenario(f"{name} {seed}.{run}")
            for visit in range(3):
                s.state(**states(s, m))
                if m == 0x0A and s.u(s.gf + 0xB98) == 1 and not finish_cup(s):
                    s.out.pop()
                    break
                s.play(m, rng.randrange(1, 14), steady=visit == 0)
            print(name, size, len(lines), file=sys.stderr)
    if out:
        with open(out, "w") as g:
            g.write("\n".join(lines))
    else:
        port.write("ui-career_screens.bin", "\n".join(lines))


if __name__ == "__main__":
    main(*sys.argv[1:])
