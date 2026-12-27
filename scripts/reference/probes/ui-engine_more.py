#!/usr/bin/env python3
"""Second set of test data of the Rust UI engine, made like the first one (ui-engine_port.py) but with random calls of everything on
every page: setters and getters of all looks and clocks, pictures, routines of ui_funcs.c, focus, Enter, ESC, message box, lists.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-engine_more.py [OUT [SEED [CALLS [FILTER]]]]
Without arguments it writes rust/crates/fr3-ui/tests/data/ui-engine_more.bin. A call that the original cannot survive on a page (it
needs objects that the page does not have) ends the sequence before it."""

import importlib.util
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("port", HERE + "/ui-engine_port.py")
port = importlib.util.module_from_spec(spec)
spec.loader.exec_module(port)

port.SETTERS |= {
    "high_font_colour_end": (0x8CA730, "c"),
    "high_font_colour_start": (0x8CA830, "c"),
    "press_colour": (0x8C9E10, "c"),
    "press_colour_end": (0x8C9ED0, "c"),
    "press_colour_start": (0x8C9E50, "c"),
    "press_font_colour": (0x8CA5B0, "c"),
    "press_font_colour_end": (0x8CA550, "c"),
    "press_font_colour_start": (0x8CA530, "c"),
    "autosize": (0x8C9CB0, "i"),
    "resize_w": (0x8C90D0, "f"),
    "resize_h": (0x8C90F0, "f"),
}
port.CALLS["centre_on"] = (0x4A3440, "oo")
# type, length, elapsed, offset, active of each clock
CLOCK = [
    (0x8C98F0, 0x8C98D0, 0x8C9710, 0x8C9870, 0x8C9290),
    (0x8C9810, 0x8C9750, 0x8C9830, 0x8C9610, 0x8C9230),
    (0x8C9330, 0x8C9370, 0x8C9490, 0x8C94B0, 0x8C91D0),
    (0x8C95F0, 0x8C9350, 0x8C9310, 0x8C9430, 0x8C9150),
]
GETTERS = [
    0x8CB7B0,
    0x8CB770,
    0x8CB7F0,
    0x8CB7D0,
    0x8CB530,
    0x8CB550,
    0x8CB730,
    0x8CB450,
    0x8C8FF0,
    0x8C8FD0,
    0x8C90B0,
    0x8C8EB0,
]
GETTERS += [0x8CB950, 0x8CB930, 0x8C9070, 0x8C9090]
EVENTS = {
    "up": 0x4A54C0,
    "down": 0x4A5580,
    "left": 0x4A5640,
    "right": 0x4A5700,
    "pov": 0x496A40,
    "back": 0x4A5450,
    "select": 0x4A53F0,
}
SIZES = [
    (640, 480),
    (800, 600),
    (1280, 720),
    (1366, 768),
    (1280, 1024),
    (2560, 1080),
    (640, 400),
]


class More(port.Frames):
    def __init__(s, size):
        super().__init__(size)
        s.word(0x5918D8, 1)
        s.word(0x5918DC, 2)
        s.word(0x8D9F30, 0)
        s.e.u.mem_write(0x5918EC, bytes(0x20))  # key repeat of the four players
        s.e.u.mem_write(0x8CBA70, bytes(0x400))  # the buffer for a line of text
        s.e.save()

    def run(s, name, args):
        e = s.e
        if name in (
            "get",
            "clock",
            "picture",
            "clear_text",
            "set_value",
            "copy",
            "poke",
            "move_before",
        ):
            o = s.by_id(args[0])
            shown = [f"#{s.num[o]}"]

            def slot(a):
                return s.u(a + 4 * s.u(o))

        if name == "get":
            v = [
                struct.unpack("<I", struct.pack("<f", e.call(slot(a), eax=o).st0))[0]
                for a in GETTERS
            ]
            # emu.py gives -0 as 0
            s.log.append("= " + " ".join(f"{x:08x}" for x in v))
            return shown
        if name == "clock":
            _, c, field, v = args
            if field in (0, 4):
                e.call(slot(CLOCK[c][field]), eax=o, edx=v)
                return [*shown, str(c), str(field), str(v)]
            e.call(slot(CLOCK[c][field]), eax=o, stack=[e.f(v)])
            return [*shown, str(c), str(field), f"{e.f(v):08x}"]
        if name == "picture":
            _, look, index = args
            p = s.u(s.u(0x590854) + 4 * index) if index else 0
            e.call(slot((0x8CAE50, 0x8CADB0, 0x8CACD0)[look]), eax=o, edx=p)
            return [*shown, str(look), str(index)]
        if name == "clear_text":
            e.call(slot(0x8CAC30), eax=o, edx=0)
            return shown
        if name == "set_value":
            e.call(slot(0x8CAD50), eax=o, stack=[e.f(args[1])])
            e.call(slot(0x8CAC90), eax=o, stack=[e.f(args[2])])
            return [*shown, f"{e.f(args[1]):08x}", f"{e.f(args[2]):08x}"]
        if name == "poke":
            # position and size of the highlighted and the pressed look, which only code changes
            _, look, field, v = args
            s.e.u.mem_write(
                s.u(o + 4) + 0x30 * look + 0x10 + 4 * field, struct.pack("<f", v)
            )
            return [*shown, str(look), str(field), f"{e.f(v):08x}"]
        if name == "move_before":
            q = s.by_id(args[1])
            e.call(0x485C60, eax=o, edx=q)
            return [*shown, f"#{s.num[q]}"]
        if name == "copy":
            before = len(s.used())
            n = e.call(0x47D960, eax=o).eax
            e.call(s.u(0x8CA1D0 + 4 * s.u(n)), eax=n, edx=s.root)
            new = s.used()
            for x in new[: len(new) - before][::-1]:
                s.num[x] = len(s.objs)
                s.objs.append(x)
            return shown
        if name == "event":
            # what the poll hands to the handlers of context 5
            action, player, phase, value, dt = args
            a = e.alloc(0x20)
            e.u.mem_write(a, struct.pack("<II3If", player, phase, 0, 0, 0, value))
            s.e.u.mem_write(0x5879F4, struct.pack("<f", dt))
            e.call(EVENTS[action], eax=a)
            return [
                action,
                str(player),
                str(phase),
                f"{e.f(value):08x}",
                f"{e.f(dt):08x}",
            ]
        if name == "back":
            e.call(0x4A5450, eax=0)
            return []
        return super().run(name, args)

    def random_scenario(s, title, file, make, rng, calls):
        """Calls until one fails; `make` gives the next one."""
        e = s.e
        e.restore()
        heap = e.heap
        before = len(s.used())
        s.parse(file)
        new = s.used()
        s.objs = new[: len(new) - before][::-1]
        if len(s.objs) < 4 or s.u(s.objs[0]) != 6:
            e.heap = heap  # only textures, or a part of another page
            return 0
        s.root = s.objs[0]
        s.word(0x590944, 0)
        s.num = {o: i for i, o in enumerate(s.objs)}
        s.out.append(f"= {title} | {file} | {s.size[0]} {s.size[1]}")
        s.seen = {}
        s.changes(False)
        n = 0
        for op in make(s, rng, calls):
            s.log = []
            mark = len(s.out)
            try:
                args = s.run(op[0], op[1:])
                s.out.append(f"> {op[0]} {' '.join(args)}".rstrip())
                s.out += s.log
                s.changes(True)
            except (
                RuntimeError,
                StopIteration,
                ValueError,
                struct.error,
                UnicodeDecodeError,
            ) as x:
                del s.out[mark:]
                print(f"  {title}: {op} after {n}: {x!r}"[:200], file=sys.stderr)
                break
            n += 1
        e.heap = heap
        return n


def f32(v):
    return struct.unpack("<f", struct.pack("<f", v))[0]


def calls_of(s, rng, count):
    ids = {}
    for o in s.objs:
        k = s.ws(s.u(s.u(o + 4) + 0xB8))
        ids.setdefault(k, s.num[o])
    n = len(s.objs)
    files = n
    kinds = [s.u(o) for o in s.objs]
    buttons = [i for i in range(n) if kinds[i] == 3]
    text = [i for i in range(n) if kinds[i] not in (2, 4)]
    fill = [i for i in range(n) if kinds[i] not in (2, 5)]
    lists = [i for i in range(n) if kinds[i] == 7]
    floats = [k for k, v in port.SETTERS.items() if v[1] == "f"]
    colours = [k for k, v in port.SETTERS.items() if v[1] == "c"]

    def has(*k):
        return all(x in ids for x in k)

    def colour():
        return tuple(rng.choice([0, 255, rng.randrange(256)]) for _ in range(4))

    focus = message = rows = False

    def dt():
        return rng.choice(
            [1 / 60, 1 / 60, 1 / 30, 0.0083, 0.0166, 0.1, 0.17, 0.5, 0.51, 0.0]
        )

    textures = s.u(0x59085C)
    yield ("show", 0)
    if buttons:
        yield ("focus", rng.choice(buttons))
        focus = True
        for b in buttons:
            yield ("callbacks", b, rng.choice([1, 2, 3, 3]))
    if (
        has("MENUBAR", "MENUBAR_ICON", "MENUBAR_PULSE")
        and has("TITLE", "BACK_ICON", "BACK_TEXT")
        and rng.random() < 0.5
    ):
        yield (
            "show_standard",
            0,
            rng.randrange(1, 0x300),
            rng.randrange(2),
            rng.randrange(2),
        )
    else:
        yield ("show_plain", 0, rng.randrange(2))
    for _ in range(count):
        o = rng.randrange(n)
        k = rng.random()
        if k < 0.2:
            v = rng.choice(
                [
                    rng.uniform(-0.3, 1.3),
                    rng.randrange(-3, 9) / 8,
                    0.0,
                    rng.uniform(-3, 3),
                ]
            )
            yield (rng.choice(floats), o, f32(v))
        elif k < 0.3:
            yield (rng.choice(colours), o, colour())
        elif k < 0.42:
            c, field = rng.randrange(4), rng.randrange(5)
            v = (
                rng.randrange(5),
                rng.choice([0.0, 0.025, 0.2, 1.0]),
                rng.uniform(0, 0.4),
                rng.uniform(0, 0.2),
                rng.randrange(2),
            )[field]
            yield ("clock", o, c, field, v)
        elif k < 0.47:
            yield ("get", o)
        elif k < 0.52:
            yield (
                "picture",
                rng.choice(fill),
                rng.randrange(3),
                rng.choice([0, rng.randrange(1, textures)]),
            )
        elif k < 0.55:
            yield (
                "flags",
                rng.choice(fill),
                rng.randrange(8),
                rng.uniform(-0.5, 0.5),
                rng.uniform(-0.5, 0.5),
            )
        elif k < 0.6 and text:
            o = rng.choice(text)
            t = rng.choice(
                [
                    "one two three four five six",
                    "A\tB\tC",
                    "A\t",
                    "\tB",
                    "",
                    "Ford|Racing 3",
                    "a  b\nc",
                    "averyveryverylongwordwithoutaspace x",
                    "\u00c4\u00e9~x",
                ]
            )
            yield rng.choice(
                [
                    ("set_text", o, t),
                    ("wrap", o, rng.randrange(2)),
                    ("clear_text", o),
                    ("text_size", o),
                    ("text_box", o),
                    ("justify", o, rng.randrange(9)),
                    ("text_id", o, rng.randrange(0, 0x300)),
                ]
            )
        elif k < 0.66:
            name, v = rng.choice(
                [
                    ("font", rng.randrange(6)),
                    ("high_font", rng.randrange(6)),
                    ("texture_index", rng.randrange(textures)),
                    ("drawable", rng.choice([0, 1, 1, 1])),
                    ("clear", rng.randrange(2)),
                    ("highlighted", rng.randrange(2)),
                    ("state", rng.randrange(3)),
                    ("disabled", rng.randrange(2)),
                    ("autosize", rng.randrange(2)),
                    ("animation", rng.randrange(5)),
                ]
            )
            if (
                name != "clear" or kinds[o] != 2
            ):  # the colour of a BASIC is a byte of something else; all in the files have CLEAR
                yield (name, o, v)
        elif k < 0.68:
            # Enter on a row of a list stays the list's
            yield (
                "callbacks",
                o,
                rng.randrange(1, 128) & (127 if o < files or not rows else 126),
            )
        elif k < 0.695:
            yield (
                "poke",
                o,
                rng.randrange(1, 3),
                rng.randrange(8),
                f32(rng.uniform(-0.2, 1.1)),
            )
            if rng.random() < 0.5:
                yield ("state", o, rng.randrange(3))
        elif k < 0.71:
            yield (
                rng.choice(
                    [
                        "restart_object",
                        "restart",
                        "restart_value",
                        "restart_colour",
                        "restart_position",
                        "restart_size",
                        "release",
                        "button_colours",
                    ]
                ),
                o,
            )
        elif k < 0.72:
            yield (
                (rng.choice(["set_value"]), o, rng.uniform(-9, 9), rng.uniform(-9, 9))
                if kinds[o] in (1, 3, 6, 7)
                else ("get", o)
            )
        elif k < 0.74 and n < 60 and not message:
            before = len(s.objs)
            yield ("copy", rng.randrange(1, n))
            kinds += [s.u(x) for x in s.objs[before:]]
            n = len(s.objs)
        elif k < 0.76:
            a, b = rng.randrange(1, n), rng.randrange(1, n)
            pa, pb = (s.u(s.u(s.objs[i] + 4) + 0x94) for i in (a, b))
            if a != b and pa == pb:
                yield ("move_before", a, b)
            else:
                yield ("to_front", a)
        elif k < 0.80 and focus and buttons:
            if rng.random() < 0.5:
                yield rng.choice(
                    [
                        ("select",),
                        ("focus", rng.choice(buttons)),
                        ("up",),
                        ("down",),
                        ("left",),
                        ("right",),
                        ("back",),
                    ]
                )
            else:
                action = rng.choice(
                    ["up", "down", "left", "right", "pov", "pov", "back", "select"]
                )
                value = (
                    rng.choice([0.0, -0.0, 9000.0, 18000.0, 27000.0, 4500.0, 1.0])
                    if action == "pov"
                    else 1.0
                )
                player, t = rng.randrange(2), rng.choice([1 / 60, 0.05, 0.1])
                yield ("event", action, player, 1, value, t)
                if action not in ("back", "select"):
                    for _ in range(rng.randrange(14)):
                        yield ("event", action, player, 3, value, t)
        elif k < 0.82 and focus:
            if message:
                yield ("message_close",)
                message = False
            elif not rows:
                yield (
                    "message",
                    rng.choice(
                        [
                            "Not possible.",
                            "Do you want to quit the game and lose everything? Really?",
                        ]
                    ),
                    rng.randrange(2),
                )
                message = True
        elif k < 0.85:
            r = []
            if (
                has(
                    "MENUBAR",
                    "MENUBAR_ICON",
                    "MENUBAR_ICON2",
                    "MENUBAR_PULSE",
                    "MENUBAR_PULSE2",
                )
                and text
                and buttons
            ):
                r.append(
                    (
                        "value_row",
                        0,
                        rng.choice(text + fill),
                        rng.randrange(2),
                        rng.randrange(2),
                        rng.randrange(2),
                    )
                )
                r.append(("move_bar", ids["MENUBAR"], rng.choice(buttons)))
            if has("LEFTARROW", "RIGHTARROW") and text:
                r.append(
                    (
                        "arrows_at_slider",
                        rng.choice(fill),
                        ids["LEFTARROW"],
                        ids["RIGHTARROW"],
                        rng.randrange(9),
                    )
                )
                r.append(
                    (
                        "arrows_at_label",
                        rng.choice(text),
                        ids["LEFTARROW"],
                        ids["RIGHTARROW"],
                    )
                )
            if text:
                r.append(("copy_look", rng.choice(text), rng.choice(text)))
            r.append(("animate", 0, rng.randrange(2)))
            r.append(("centre_on", o, rng.randrange(n)))
            r.append(("text_colours", o))
            r.append(("disable", o, rng.randrange(2)))
            if n > 4:
                r.append(("stack", *rng.sample(range(1, n), 3)))
            yield rng.choice(r)
        elif k < 0.88 and lists and not message:
            rows = True
            before = len(s.objs)
            yield (
                "list_add",
                rng.choice(lists),
                rng.choice(
                    ["FORD GT", "A LONG NAME THAT DOES NOT FIT INTO THE LIST AT ALL"]
                ),
                rng.randrange(9),
                rng.randrange(6),
                colour(),
            )
            kinds += [s.u(x) for x in s.objs[before:]]
            n = len(s.objs)
        else:
            yield ("pass", dt())
    if has("TITLE") and focus and not message:
        yield (
            ("accept", 0) if rng.random() < 0.7 else ("quick_exit", 0, rng.randrange(2))
        )
        for _ in range(12):
            yield ("pass", rng.choice([1 / 60, 0.05, 0.1]))


def main(out="", seed=1, calls=45, flt=""):
    seed, calls = int(seed), int(calls)
    rng = random.Random(seed)
    files = sorted(
        f
        for f in os.listdir(port.R + "/game/UI")
        if f.upper().endswith(".UI") and re.search(flt, f)
    )
    files = [
        f
        for f in files
        if f.upper() not in ("XBSET.UI", "COMMON.UI", "GRAPHICS.UI", "NETBKG.UI")
    ]
    rng.shuffle(files)
    lines, n = [], 0
    for i, size in enumerate(SIZES):
        s = More(size)
        s.out = lines
        for f in files[i :: len(SIZES)]:
            n += s.random_scenario(f"more {seed}", "UI\\" + f, calls_of, rng, calls)
        print(size, n, len(lines), file=sys.stderr)
    if out:
        with open(out, "w") as g:
            g.write("\n".join(lines))
    else:
        port.write("ui-engine_more.bin", "\n".join(lines))


if __name__ == "__main__":
    main(*sys.argv[1:])
