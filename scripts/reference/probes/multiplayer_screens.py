#!/usr/bin/env python3
"""Test data of the network pages of `fr3-ui` (rust/crates/fr3-ui/src/screens/network): the original's own page code runs under emu.py as in
`ui-front_port.py`, whose steps and format this uses. The network itself is not there: the steps `session` and `search` set what the pages ask it, and what
they want from it is written down (`net ...`).
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/multiplayer_screens.py [--out FILE] pages [TITLE] | random [SEED COUNT]
Writes rust/crates/fr3-ui/tests/data/multiplayer_pages.bin or multiplayer_random.bin (--out: as text, for longer runs)."""

import importlib.util
import os
import random
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("front", HERE + "/ui-front_port.py")
front = importlib.util.module_from_spec(spec)
spec.loader.exec_module(front)
port = front.port

MENU, CREATE, SETTINGS, LOBBY, FILTER, LIST, ADDRESS = (
    0x21,
    0x1E,
    0x1C,
    0x20,
    0x26,
    0x28,
    0x4B,
)
CONNECT, SEARCH, JOIN = 0x25, 0x27, 0x29
front.INIT.update(
    {
        MENU: 0x4BB3E0,
        CREATE: 0x4B8D50,
        SETTINGS: 0x4B8D50,
        LOBBY: 0x4BA730,
        FILTER: 0x4CDE60,
        LIST: 0x4CE540,
        ADDRESS: 0x4D12F0,
        CONNECT: 0x4CD1D0,
        SEARCH: 0x4CD1D0,
        JOIN: 0x4CD1D0,
    }
)
SESSION, FOUND, ROLE, STATE, NET, FORCED = (
    0x59133C,
    0x591344,
    0x591358,
    0x58F68C,
    0x74B7A0,
    0x5917D8,
)


class Screens(front.Pages):
    def __init__(s, size):
        super().__init__(size)
        e = s.e
        s.pictures = {}
        table = s.u(0x8D9F00)
        s.cars = s.nodes(0x51F690)
        s.tracks = s.nodes(0x523650)
        for i, c in enumerate(s.cars):
            for k in range(e.r(c + 0x22, 1)[0]):
                p = s.u(table + i * 52 + 4 * k)
                name = e.r(c + 0x20 + 0x50 + 0x14 * k, 16).split(b"\0")[0].decode()
                if p:
                    s.pictures[p] = "GRAPHICS\\GAME\\MATRIX\\" + name + ".PSD"
                    e.u.mem_write(p + 0x40, struct.pack("<I", 4))
        s.bars = [e.alloc(0x80), e.alloc(0x80)]
        for p, name in zip(s.bars, ("_LOADBAR", "_LOADBR2"), strict=False):
            s.pictures[p] = f"GRAPHICS\\LOADING\\{name}.PSD"
            e.u.mem_write(p, bytes(0x80))
            e.u.mem_write(p + 0x18, struct.pack("<2I", *picture_size(name)))
        s.typing = 0
        s.first_track = [e.alloc(0x300) for _ in range(20)]
        s.players = [e.alloc(0x80) for _ in range(8)]
        s.members = [e.alloc(0x80) for _ in range(8)]
        s.count = s.found = 0
        s.scratch_session = e.alloc(0x300)
        s.created = e.alloc(0x300)
        s.new_search = e.alloc(0x200)
        for a, fn in (
            (0x49CBB0, lambda e: None),
            (0x4B3430, lambda e: 0),
            (0x4F7750, lambda e: 0),
            (0x4F7770, lambda e: 0),
            (0x433F70, lambda e: None),
            (0x433F80, lambda e: None),
            (0x433EC0, lambda e: s.new_search),
            (0x431DE0, lambda e: s.created),
            (0x431F20, lambda e: None),
            (0x4146C0, lambda e: s.new_search + 0x30),
            (0x4929A0, lambda e: s.set("chosen", e.reg("eax"))),
            (
                0x4929C0,
                lambda e: s.log.append("net address " + s.astr(s.new_search + 0x30)),
            ),
            (0x491AF0, lambda e: None),
            (0x430930, lambda e: 1),
            (0x493150, lambda e: s.log.append("net create " + s.settings(s.created))),
            (
                0x493120,
                lambda e: (
                    s.log.append(f"net join {s.first_track.index(s.chosen)}")
                    if s.chosen
                    else None
                ),
            ),
            (0x430A20, lambda e: s.log.append(f"net leave {e.reg('eax')}")),
            (0x4930E0, lambda e: s.log.append("net forget")),
            (0x433FE0, lambda e: s.log.append("net search")),
            (0x431E90, s.attribute),
            (0x4340A0, lambda e: s.found),
            (0x4340F0, lambda e: s.first_track[0] if s.found else 0),
            (0x434100, lambda e: s.after(s.first_track, s.found, e.reg("edx"))),
            (0x4321A0, lambda e: s.count),
            (0x4321C0, lambda e: s.players[0] if s.count else 0),
            (0x432200, lambda e: s.after(s.players, s.count, e.reg("edx"))),
            (0x4933F0, lambda e: s.members[e.reg("eax") - 1]),
            (0x4CD5D0, lambda e: s.bar_pictures(True)),
            (0x4CD630, lambda e: s.bar_pictures(False)),
            (0x478440, lambda e: s.set("typing", e.reg("eax"))),
            (0x478480, lambda e: s.set("typing", 0)),
            (0x47BC10, lambda e: None),
            (
                0x401B20,
                lambda e: s.copy(
                    e.reg("eax"), s.astr(e.reg("ebx")).encode("latin1") + b"\0"
                ),
            ),
            (
                0x40CB40,
                lambda e: s.copy(
                    e.reg("eax"), s.ws(e.reg("edx")).encode("latin1", "replace") + b"\0"
                ),
            ),
            (
                0x40CAF0,
                lambda e: s.copy(
                    e.reg("eax"), s.astr(e.reg("edx")).encode("utf-16le") + b"\0\0"
                ),
            ),
        ):
            e.hook(a, fn)
        e.hook(0x419700, s.line, 24)
        e.hook(0x421520, s.scaled, 24)
        e.hook(0x421600, s.tested, 32)
        for a in (
            SESSION,
            FOUND,
            ROLE,
            STATE,
            NET,
            FORCED,
            0x592104,
            0x592108,
            0x592100,
            0x59210C,
            0x592168,
            0x592164,
            0x59216C,
            0x591DF4,
        ):
            s.word(a, 0)
        # as in the program file
        for a, v in (
            (0x591E00, 3),
            (0x591E04, 0),
            (0x591DBC, 1),
            (0x591DB0, 3),
            (0x591DDC, 3),
            (0x591DC4, 1),
            (0x591DA4, 0),
            (0x591DA8, 0),
            (0x591DAC, 0),
        ):
            s.word(a, v)
        for i, p in enumerate(s.players):
            s.word(p + 0x24, i + 1)
        e.save()
        s.start = e.heap

    def nodes(s, fn):
        out, p = [], s.u(s.e.call(fn).eax + 0x10)
        while p:
            out.append(p)
            p = s.u(p + 0x10)
        return out

    def copy(s, to, b):
        s.e.w(to, b)
        return len(b)

    def after(s, items, count, p):
        i = items.index(p) + 1
        return items[i] if i < count else 0

    def bar_pictures(s, there):
        s.word(0x592104, s.bars[0] if there else 0)
        s.word(0x592108, s.bars[1] if there else 0)

    def settings(s, a):
        v = struct.unpack("<10i", s.e.r(a + 0x24, 40))
        return f"{v[0]} {v[1]} {v[3]} {v[4]}"

    def attribute(s, e):
        a, n = e.reg("eax"), e.reg("edx")
        s.word(a + 0x24 + 4 * n, e.reg("ebx"))
        if s.module == SETTINGS and n == 4:
            s.log.append("net change " + s.settings(a))

    def words(s, o, num):
        r = []
        for w in super().words(o, num):
            at, _, v = w.partition("=")
            if at == "b0" and int(v, 16) in s.first_track:
                w = f"b0={s.first_track.index(int(v, 16)) + 1:x}"
            r.append(w)
        return r

    def texture(s, p):
        return (
            s.pictures[p].replace(" ", "_") if p in s.pictures else super().texture(p)
        )

    def values(s):
        forced = s.u(FORCED)
        s.word(FORCED, 0)
        return super().values() + (f" forced {forced}" if forced else "")

    # ---- drawing
    def line(s, e):
        v = struct.unpack("<6I", e.r(e.reg("esp") + 4, 24))
        s.log.append(
            "line "
            + " ".join(f"{x:08x}" for x in (*v[:4], v[5], v[4]))
            + f" clip {s.hexes(0x73A470, 4)}"
        )

    def edges(s, e):
        def cut(x):
            """Stores of the program truncate."""
            f = struct.unpack("<f", struct.pack("<f", x))[0]
            if abs(f) > abs(x):
                f = struct.unpack(
                    "<f",
                    struct.pack("<I", struct.unpack("<I", struct.pack("<f", f))[0] - 1),
                )[0]
            return f

        v = struct.unpack("<4f", e.r(e.reg("esp") + 4, 16))
        return " ".join(f"{e.f(cut(x * s.size[i % 2])):08x}" for i, x in enumerate(v))

    def scaled(s, e):
        t, c = s.u(e.reg("esp") + 20), s.u(e.reg("esp") + 24)
        s.log.append(
            f"picture {s.texture(t)} {s.edges(e)} {c:08x} clip {s.hexes(0x73A470, 4)}"
        )

    def tested(s, e):
        how, above, t, c = struct.unpack("<4I", e.r(e.reg("esp") + 20, 16))
        assert how == 5
        s.log.append(
            f"picture {s.texture(t)} {s.edges(e)} {c:08x} clip {s.hexes(0x73A470, 4)} above {above}"
        )

    # ---- steps
    def do_open(s, module):
        if s.top() and not s.ended:
            # the gameflow does it with every page that has ended
            s.e.call(0x4A6060, eax=s.top())
        super().do_open(module)

    def do_char(s, code):
        if s.typing and not s.ended:
            s.e.call(s.typing, eax=0, edx=0, ebx=code)

    def write_session(s, a, name, track, cls, collisions, laps, running, places):
        s.e.w(a, bytes(0x80))
        s.e.w(a + 4, name.encode("utf-16le") + b"\0\0")
        s.e.w(
            a + 0x24,
            struct.pack("<10i", track, cls, -1, collisions, laps, 0, 0, 0, 0, running),
        )
        s.e.w(a + 0x54, struct.pack("<4i", *places))

    def do_session(s, text):
        """`-`, or host,connected,track,class,collisions,laps,4 places;name,status,car,livery;..."""
        for a in (SESSION, NET, ROLE):
            s.word(a, 0)
        s.word(STATE, 1)
        s.count = 0
        if text == "-":
            return
        head, *drivers = text.split(";")
        v = [int(x) for x in head.split(",")]
        a = s.scratch_session
        s.write_session(a, "", *v[2:6], 0, v[6:])
        s.word(SESSION, a)
        s.word(NET, a)
        s.word(ROLE, 1 if v[0] else 2)
        s.word(STATE, 5 if v[1] else 2)
        s.count = len(drivers)
        for i, d in enumerate(drivers):
            name, status, car, livery = d.split(",")
            s.e.w(s.players[i] + 4, name.encode("utf-16le") + b"\0\0")
            s.word(s.members[i] + 0x10, int(status))
            s.word(s.members[i] + 0x18, int(car))
            s.word(s.members[i] + 0x1C, int(livery))

    def do_search(s, text):
        """`-`, or whether it is over;name,track,class,collisions,laps,running,4 places;..."""
        s.found = 0
        s.word(FOUND, 0)
        if text == "-":
            return
        done, *found = text.split(";")
        s.word(FOUND, s.new_search)
        s.word(s.new_search, 5 if done == "1" else 2)
        s.found = len(found)
        for a, f in zip(s.first_track, found, strict=False):
            name, *v = f.split(",")
            v = [int(x) for x in v]
            s.write_session(a, name, *v[:5], v[5:])

    def begin(s, title):
        super().begin(title)
        s.typing = s.count = s.found = 0


def picture_size(name):
    d = zlib.decompress(
        open(port.R + "/game/GRAPHICS/LOADING/graphics.pcg", "rb").read()[4:]
    )
    n = struct.unpack_from("<I", d)[0]
    base = (16 + 16 * n + 127) // 128 * 128
    for i in range(n):
        at = 16 + 16 * i
        if d[at + 4 : at + 16].split(b"\0")[0].decode().upper() == name:
            return struct.unpack_from(
                "<2I", d, base + struct.unpack_from("<I", d, at)[0] + 0x10
            )
    raise KeyError(name)


def every_page(s):
    s.begin("menu")
    s.op("open", MENU)
    s.passes(14)
    s.press("up", "up", "down", "left", "right", "up", "up")
    s.press("down", "select", after=1)
    s.passes(2)
    s.op("open", MENU)
    s.passes(3)
    s.press("up", "select", after=1)
    s.op("open", MENU)
    s.passes(3)
    s.press("back", after=1)

    s.begin("create")
    s.op("open", CREATE)
    s.passes(14)
    s.press("down", *["right"] * 6, *["left"] * 6)
    s.press(
        "down", *["right"] * 7, *["left"] * 4, "up", "right", "right", "down", "right"
    )
    s.press("down", *["right"] * 8, *["left"] * 10, "right", "select")
    s.passes(12)
    s.press("select", after=0)
    s.passes(20)
    s.press("select", "back", "down", after=1)
    s.op("session", "1,1,27,4,1,4,5,1,0,0;Host_Player,5,-1,0")
    s.passes(3)
    s.op("open", LOBBY)
    s.passes(3)
    s.press("back", after=30)

    s.begin("a class that no track has")
    s.op("open", CREATE)
    s.press("back", after=1)
    s.op("session", "1,1,1,5,0,7,2,4,0,0;H,5,1,0")
    s.op("open", SETTINGS)
    s.passes(3)
    s.press("select", "select", after=1)

    s.begin("settings")
    s.op("session", "1,1,27,4,1,4,5,1,0,0;Host_Player,4,48,10")
    s.op("open", SETTINGS)
    s.passes(14)
    s.press(
        "left", "right", "down", "right", "down", "right", "down", "select", after=1
    )
    s.op("open", SETTINGS)
    s.passes(2)
    s.press("up", "select", after=1)
    s.op("session", "0,1,27,4,1,4,5,1,0,0;Host_Player,4,48,10")
    s.op("open", SETTINGS)
    s.passes(2)
    s.press("up", "down", "select", "back", after=1)

    s.begin("lobby of the host")
    s.op("session", "1,1,27,4,1,4,5,1,0,0;Host_Player,5,48,10")
    s.op("open", LOBBY)
    s.passes(14)
    s.press("up", "up", "up", "down", "left")
    s.op("session", "1,1,27,4,1,4,4,2,0,0;Host_Player,5,48,10;Guest,5,-1,0")
    s.passes(2)
    s.op("session", "1,1,3,2,0,9,3,3,0,0;Host_Player,1,48,10;Guest,3,41,3;Third,4,5,1")
    s.passes(2)
    s.op(
        "session",
        "1,1,3,2,0,9,0,6,0,0;Host_Player,2,48,10;Guest,3,41,3;Third,4,5,0;4,5,0,0;5,5,81,2;Six_with_a_name,2,30,1",
    )
    s.passes(2)
    s.op("session", "1,1,3,2,0,9,3,3,0,0;Host_Player,3,48,10;Guest,3,41,3")
    s.passes(2)
    s.press("back", after=16)
    s.press("left", "right", "select", after=2)
    s.press("back", after=2)
    s.press("left", "select", after=1)
    s.passes(70)
    s.op("session", "-")
    s.passes(2)

    s.begin("lobby of a guest")
    s.op("session", "0,1,27,4,1,4,4,2,0,0;Guest,5,-1,0;Host_Player,5,48,10")
    s.op("open", LOBBY)
    s.passes(14)
    s.press("up", "up", "select", after=1)
    s.op("open", LOBBY)
    s.passes(2)
    s.press("select", after=1)
    s.op("open", LOBBY)
    s.passes(2)
    s.press("back", after=2)
    s.press("left", "select", after=3)
    s.op("session", "-")
    s.passes(2)
    s.op("open", LOBBY)
    s.passes(1)
    s.op("session", "0,1,27,4,1,4,4,2,0,0;Guest,5,-1,0;Host_Player,5,48,10")
    s.op("open", LOBBY)
    s.passes(2)
    s.op("session", "-")
    s.passes(2)

    s.begin("search")
    s.op("search", "0")
    s.op("open", FILTER)
    s.passes(2)
    s.op("open", SEARCH)
    s.passes(30)
    s.press("back", "select", "down", after=1)
    s.passes(20)
    s.op("search", "1")
    s.passes(16)
    s.press("select", after=1)
    s.op("open", MENU)
    s.passes(2)
    s.op("search", "0")
    s.op("open", SEARCH)
    s.passes(3)
    s.op("search", "1;Host_Player,27,4,1,3,0,5,1,0,0")
    s.passes(2)
    s.op("open", LIST)
    s.passes(14)
    s.press("down", "up", "left", "right", "select", after=2)
    s.op("open", LIST)
    s.press("back", after=1)
    s.op("search", "-")
    s.op("open", LIST)
    s.passes(2)
    s.op("open", SEARCH)
    s.passes(2)

    s.begin("many sessions")
    ten = ";".join(
        f"Host_{i},{3 * i},{1 + i % 5},{i % 2},{1 + i % 9},{i % 3 // 2},{5 - i % 6},{1 + i % 6},0,0"
        for i in range(12)
    )
    s.op("search", "1;" + ten)
    s.op("open", LIST)
    s.passes(3)
    s.press(*["down"] * 11, *["up"] * 3, "select", after=1)

    s.begin("connecting")
    s.op("search", "0")
    s.op("open", CONNECT)
    s.passes(2)
    s.op("search", "1;,0,0,0,0,0,3,1,0,0")
    s.passes(2)
    s.op("session", "0,0,0,0,0,0,3,1,0,0;Me,5,-1,0")
    s.op("open", JOIN)
    s.passes(60)
    s.op("session", "0,1,27,4,1,4,4,2,0,0;Guest,5,-1,0;Host_Player,5,48,10")
    s.passes(2)
    s.op("session", "0,0,0,0,0,0,3,1,0,0;Me,5,-1,0")
    s.op("open", JOIN)
    s.passes(5)
    s.op("session", "-")
    s.passes(16)
    s.press("select", after=1)

    s.begin("address")
    s.op("open", ADDRESS)
    s.passes(14)
    s.op("char", ord("9"))
    s.press("down", "select", "up", "up", "left")
    s.press("down", "select", after=1)
    for c in "192.168.1.27x\u00e4":
        s.op("char", ord(c))
        s.passes(1)
    s.op("char", 8)
    s.op("char", 9)
    s.op("char", 27)
    s.passes(3, 0.3)
    s.press("back", "down", after=1)
    s.op("char", 13)
    s.press("select", after=2)
    s.op("char", ord("5"))
    s.press("down", after=2)
    s.press("select", after=1)
    s.op("open", ADDRESS)
    s.passes(2)
    s.press("up", "select", after=1)
    for _ in range(18):
        s.op("char", 8)
    for c in "a.very.long.name.of.a.computer.in.the.internet.example.org":
        s.op("char", ord(c))
    s.passes(2)
    s.press("select", "back", after=1)


def walk(s, rnd, steps):
    """Pages in any order with any keys and any state of the network."""
    s.begin(f"walk {rnd.random():.6f}")
    pages = (
        MENU,
        CREATE,
        SETTINGS,
        LOBBY,
        FILTER,
        LIST,
        ADDRESS,
        CONNECT,
        SEARCH,
        JOIN,
    )

    def places():
        taken = rnd.randint(1, 6)
        return f"{6 - taken},{taken},0,0", taken

    def settings():
        while True:
            t, c = rnd.randrange(len(s.tracks)), rnd.randint(1, 5)
            if s.e.call(0x490B50, eax=c, edx=s.u(s.tracks[t] + 0x6C)).eax:
                return f"{t},{c},{rnd.randint(0, 1)},{rnd.randint(1, 9)}"

    def session():
        p, taken = places()
        drivers = []
        for _i in range(taken):
            car = rnd.randrange(-1, len(s.cars))
            letters = (
                [0]
                if car < 0
                else [
                    s.u(s.cars[car] + 0x20 + 0x60 + 0x14 * k)
                    for k in range(s.e.r(s.cars[car] + 0x22, 1)[0])
                ]
            )
            drivers.append(
                f"{rnd.choice(('Host', 'Guest_7', 'Unnamed_Player', 'X'))},{rnd.randint(1, 5)},{car},{rnd.choice(letters)}"
            )
        return (
            f"{rnd.randint(0, 1)},{int(rnd.random() < 0.7)},{settings()},{p};"
            + ";".join(drivers)
        )

    def search():
        found = [
            f"H{i},{settings()},{rnd.randint(0, 1)},{places()[0]}"
            for i in range(rnd.choice((0, 1, 2, 5, 9, 12)))
        ]
        return ";".join([str(int(bool(found) or rnd.random() < 0.5)), *found])

    def one(kind, make):
        s.op(kind, "-" if rnd.random() < 0.15 else make())

    one("session", session)
    one("search", search)
    s.op("open", rnd.choice(pages))
    for _ in range(steps):
        k = rnd.random()
        if s.ended or k < 0.01:
            s.op("open", rnd.choice(pages))
        elif k < 0.05:
            one("session", session)
        elif (
            k < 0.08 and s.module != LIST
        ):  # the results do not change while the page is open
            one("search", search)
        elif k < 0.2:
            s.op("char", rnd.choice((8, 9, 13, 27, 46, 48, 57, 97)))
        elif k < 0.6:
            keys = ("up", "down", "left", "right", "select", "select", "back")
            s.op(
                "key",
                rnd.choice(keys),
                rnd.choice((1, 1, 1, 3)),
                f"{s.e.f(0.0166):08x}",
            )
        else:
            s.passes(1, rnd.choice((0.0166, 0.0166, 0.05, 0.4)))


def main(argv):
    out_file = None
    if argv[0] == "--out":
        out_file, argv = argv[1], argv[2:]
    out = []
    if argv[0] == "pages":
        for size in ((640, 480), (1280, 720)):
            s = Screens(size)
            s.out, s.only = out, (argv[1:] or [""])[0]
            every_page(s)
            print(size, len(out), file=sys.stderr)
        name = "multiplayer_pages.bin"
    else:
        seed, count = (int(x) for x in argv[1:3]) if len(argv) > 2 else (1, 8)
        made = {}
        for i in range(count):
            size = ((640, 480), (1280, 720), (1366, 768), (640, 400))[i % 4]
            if size not in made:
                made[size] = Screens(size)
            s = made[size]
            s.out, s.only = out, ""
            walk(s, random.Random(seed * 1000 + i), 250)
            print(size, i, len(out), file=sys.stderr)
        name = "multiplayer_random.bin"
    text = "\n".join(out)
    if out_file:
        with open(out_file, "w") as f:
            f.write(text)
    else:
        port.write(name, text)


if __name__ == "__main__":
    main(sys.argv[1:])
