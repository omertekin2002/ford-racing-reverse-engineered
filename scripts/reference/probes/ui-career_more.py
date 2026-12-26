#!/usr/bin/env python3
"""More states for the career screens than `ui-career_port.py` has, in its format: the other languages, windows of other shapes, choices of the gameflow
that differ from the race that runs, few results, times out of the usual, frames without time, ESC on every page, players who arrive while the results
of a network race are up. Same original code, same hooks.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-career_more.py [OUT [SEED [RUNS [FILTER [LANGUAGES]]]]]
Without arguments it writes rust/crates/fr3-ui/tests/data/ui-career_more.bin."""

import importlib.util
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("career", HERE + "/ui-career_port.py")
P = importlib.util.module_from_spec(spec)
spec.loader.exec_module(P)
# 0x49b7dd .. 0x49b862: this page is not among those without BACK, as ui-career_port.py has it
P.NO_BACK.discard(0x24)

LANGUAGES = ["EN", "US", "FR", "GR", "IT", "SP"]
WINDOWS = [
    (640, 480),
    (1600, 900),
    (1280, 1024),
    (1366, 768),
    (720, 576),
    (2560, 1080),
    (600, 800),
    (1024, 600),
]


def entries(text):
    """Names and texts of a language file (0x4f94a0): a name ends at a space, a text at the end of the line."""
    out, want_name, word, i, comment = [], True, "", 0, False
    while i < len(text):
        c = text[i]
        i += 1
        if c == " " and word and not want_name:
            word += c
            continue
        if c in "\r\n ":
            if comment and c != " ":
                comment, word = False, ""
            if text[i : i + 1] == "\n":
                i += 1
            if word and not comment:
                out.append(word)
                word, want_name = "", not want_name
            continue
        word += c
        comment |= word == "//"
    return dict(zip(out[::2], out[1::2], strict=False))


class Career(P.Career):
    def __init__(s, size, rng, wanted, language):
        s.language = language
        super().__init__(size, rng, wanted)

    def fresh_templates(s):
        """The first own thing that the constructor does: before any text is asked for, the texts are exchanged."""
        if s.language and not hasattr(s, "texts"):
            s.exchange_texts()
        super().fresh_templates()

    def exchange_texts(s):
        e = s.e
        code = LANGUAGES[s.language]

        def file(name):
            with open(f"{P.port.R}/game/LANGUAGE/{name}.DAT", "rb") as f:
                return f.read().decode("utf-16")

        new, english = entries(file("TLATE_" + code)), entries(file("TLATE_EN"))
        addon = dict(
            re.findall(r"^[ \t]*(TXT\S+)[ \t]+(.*?)[ \t\r]*$", file("ADDON"), re.M)
        )

        def plugin(a):
            return a - 0x100014D0 + (0x4AB480 + 5 + s.u(0x4AB481)) % 2**32

        s.texts = {}
        for i in range(1, s.u(plugin(0x10046004))):
            name = s.ws(s.u(plugin(0x1008D408) + 4 * i))
            # the add-on has a text for what the language does not have, and a name without any shows itself (0x4f9630)
            if (name in new or name in english) and name != "TXT_TRACKS_THEME_ARENA":
                b = new.get(name, addon.get(name, name)).encode("utf-16le") + b"\0\0"
                s.texts[i] = a = s.malloc(len(b))
                e.w(a, b)
        table = plugin(0x10089404)
        for i, a in s.texts.items():
            s.word(table + 4 * i, a)

    def box_of(s, e):
        # 0x4c1d30 asks for the box of a car too and does not use it
        ui = P.port.R + "/game/3DDATA/UI/"
        return super().box_of(e) if s.last_shape.upper() in os.listdir(ui) else s.box_at

    def state(s, **k):
        rng, e = s.rng, s.e
        super().state(**k)
        line = s.out[-1]
        g = s.gf
        more = {}

        def change(key, value):
            nonlocal line
            line = re.sub(rf" {key}=\S+", lambda _: f" {key}={value}", line, count=1)

        # few results: the low ratings
        if "results" not in k and rng.random() < 0.6:
            share = rng.choice([0, 0.05, 0.15, 0.4])
            cups = [
                rng.randrange(1, 7) if rng.random() < share else 0 for _ in range(14)
            ]
            won = {
                i: rng.randrange(1, 4) if rng.random() < share else 0
                for i, n in enumerate(s.cars)
                if s.u(n + 0x17C)
            }
            e.u.mem_write(s.u(s.profile + 0xAC), struct.pack("<15i", 0, *cups))
            for i, x in won.items():
                s.word(s.u(s.profile + 0xB0) + 4 * i, x)
            e.call(0x4A22A0)
            change("cups", ",".join(map(str, cups)))
            change("challenges", ",".join(f"{i}:{x}" for i, x in won.items()))
        flow = s.u(g + 0xB90)
        # what kind of game for one player there was before
        if flow != 2:
            kind = rng.randrange(0, 6)
            s.word(g + 0xB98, kind)
            change("kind", kind)
        elif s.module_next in (0x3D,):
            kind = rng.randrange(1, 6)
            s.word(g + 0xB98, kind)
            change("kind", kind)
        back = rng.randrange(4)
        s.word(g + 0xBA4, back)
        change("back", int(back == 1))
        # the race is not what was chosen last
        mode, track, car = (
            rng.randrange(1, 12),
            rng.randrange(len(s.tracks)),
            rng.randrange(148),
        )
        more["racemode"] = mode
        s.word(g + 0x30, mode)
        chosen = s.u(g + 0xC30)
        if s.module_next != 0x16:
            more["racetrack"] = track
            e.u.mem_write(g, e.r(s.tracks[track] + 0x21, 20))
        else:
            # the records are those of the race
            s.word(g + 0xC30, s.tracks[track] + 0x20)
            more["racetrack"] = [n + 0x20 for n in s.tracks].index(chosen)
            change("track", track)
        s.racing_car(car)
        more["racecar"] = car
        if "race=1" in line:
            race_state = rng.choice([3, 6])
        else:
            race_state = rng.choice([1, 2, 4, 5])
        s.word(g + 0xC10, race_state)
        more["racestate"] = race_state
        # results out of the usual
        if rng.random() < 0.5:
            raw = bytearray(e.r(g + 0xC44, 0x4C))
            for at in (0x30, 0x34, 0x3C, 0x40):
                x = rng.choice(
                    [
                        0.0,
                        -0.004,
                        -3.25,
                        59.999,
                        60.0,
                        599.995,
                        3599.5,
                        7261.25,
                        rng.uniform(-90, 9000),
                    ]
                )
                struct.pack_into("<f", raw, at, x)
            for at in (0xC, 0x10, 0x18, 0x1C, 0x20, 0x24):
                struct.pack_into("<i", raw, at, rng.choice([0, -1, 6, 99, 123456]))
            for at in (0x28, 0x2C):
                struct.pack_into("<i", raw, at, rng.choice([0, 1, 2, 3, 4, 6, 7, 11]))
            struct.pack_into("<i", raw, 0x14, rng.randrange(3))
            e.u.mem_write(g + 0xC44, bytes(raw))
            change("results", raw.hex())
        s.out[-1] = line + "".join(f" {a}={b}" for a, b in more.items())

    def go(s, dt):
        """The frame time is measured, the step of the clock a row of a table."""
        tick = P.f32(s.rng.choice([dt, dt, 0.0166, 0.0083]))
        real = s.e.u.mem_write

        def write(a, b):
            real(a, struct.pack("<f", tick) if a == 0x8E3550 else b)

        s.e.u.mem_write = write
        try:
            super().go(dt)
        finally:
            s.e.u.mem_write = real
        at = next(
            i for i in range(len(s.out) - 1, -1, -1) if s.out[i].startswith("> pass")
        )
        s.out[at] += " " + P.bits(tick)

    def arrive(s):
        """Another driver of the network race has ended it (0x4f7030)."""
        rng = s.rng
        places = rng.sample(range(1, 7), rng.randrange(1, 7))
        drivers = [
            (f"LATE {p}", rng.choice([p, p, -1]), rng.choice([0.0, 61.5]))
            for p in places
        ]
        s.word(0x5924E8, len(drivers))
        for i, (who, place, seconds) in enumerate(drivers):
            s.e.w(
                0x8E1640 + 0x30 * i,
                who.encode("utf-16le").ljust(0x28, b"\0")
                + struct.pack("<if", place, seconds),
            )
        s.e.call(0x4BE080)
        # it shows in the next pass, before anything moves
        s.out.append(
            "> network "
            + "/".join(
                f"{who.replace(' ', '_')}:{place}:{P.bits(t)}"
                for who, place, t in drivers
            )
        )

    def visit(s, module):
        # the gameflow opens a page two passes after the end of the one before, and a file must not be asked for twice (0x4089af)
        for _ in range(2):
            P.ui_loader.passed(s)
            s.out.append("> load")
        super().visit(module)

    def play(s, module, keys, steady=False):
        if module in P.INTROS:
            return super().play(module, keys, steady)
        rng = s.rng
        s.visit(module)
        network = s.u(s.gf + 0xB90) == 6 and module == 0x3A
        weights = ["select"] * 3 + ["up", "down", "left", "right"] * 2 + ["back"] * 2
        weights += ["cheat"] * (2 * (module == 6))
        times = (
            [1 / 60]
            if steady
            else [1 / 60, 1 / 75, 1 / 144, 0.0083, 0.0, 0.05, 0.25, 0.6, 1.7]
        )
        for _ in range(keys * 6):
            if s.ended:
                return
            if network and rng.random() < 0.15:
                s.arrive()
                s.go(rng.choice(times))
            elif not s.input_off and rng.random() < 0.3:
                s.key(rng.choice(weights))
            else:
                s.go(rng.choice(times))
        # a page is never left while it changes or while its box is open
        while not s.ended and (s.input_off or s.e.call(0x4B8770).eax & 0xFF):
            if s.input_off:
                s.go(0.1)
            else:
                s.key("select")
                s.go(0.1)


def states(s, module):
    k = P.states(s, module)
    if module == 0x34:
        k["active"] = 1  # over the race of a cup
    while k.get("reward", "").startswith("2:") or k.get("other", "-") != "-":
        # an archive has only the pictures of the challenge that comes next
        k = P.states(s, module)
    return k


def main(out="", seed=1, runs=1, flt="", languages="012345"):
    seed, runs = int(seed), int(runs)
    lines = []
    for language in map(int, languages):
        size = WINDOWS[(seed + language) % len(WINDOWS)]
        s = Career(size, random.Random(0), flt, language)
        for i, (m, (name, _)) in enumerate(P.SCREENS.items()):
            # the committed file has each page in two languages
            if not re.search(flt, name) or not out and i % 3 != language % 3:
                continue
            for run in range(runs):
                s.rng = rng = random.Random(f"more {seed} {name} {run} {language}")
                s.out = lines
                s.scenario(f"{name} {LANGUAGES[language]} {seed}.{run}")
                lines[-1] += f" {language}"
                for visit in range(3):
                    s.state(**states(s, m))
                    if m == 0x0A and s.u(s.gf + 0xB98) == 1 and not P.finish_cup(s):
                        s.out.pop()
                        break
                    s.play(m, rng.randrange(2, 12), steady=visit == 1)
        print(LANGUAGES[language], size, len(lines), file=sys.stderr)
    if out:
        with open(out, "w") as g:
            g.write("\n".join(lines))
    else:
        P.port.write("ui-career_more.bin", "\n".join(lines))


if __name__ == "__main__":
    main(*sys.argv[1:])
