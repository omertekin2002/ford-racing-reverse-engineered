#!/usr/bin/env python3
"""Music and announcer of the original against `rust/crates/fr3-audio`: its functions run in the emulator with DirectShow and DirectMusic replaced by stubs that write down each call.
  ~/.local/share/fr3-tools/venv/bin/python audio-music_vectors.py [OUT.json [SEED]]
Written: `calls` (random sequences of 0x51d370, 0x51d330, 0x51d3b0, 0x51d410, 0x475910, 0x475930, 0x475950, end of a track, 0x51d5d0, 0x51d600, 0x475d40, 0x51dbb0, 0x4a0e80, 0x51cfe0,
0x51cf40, 0x51cf90, 0x51d140), `fades` (0x474330 with its volumes), `lines` (file and segment length of every line in every language, 0x51d470, 0x4767f0).
With a SEED there are 25 other sequences of 400 calls and 150 other fades and no lines; the tests of the crate read such a file too: AUDIO_MUSIC_CALLS=OUT.json."""

import json
import os
import random
import struct
import sys

from unicorn.x86_const import UC_X86_REG_EBP, UC_X86_REG_ESP, UC_X86_REG_FPCW

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from emu import Emu  # noqa: E402

GAME = os.path.join(HERE, "../../../game")
SNAP = os.path.join(HERE, "../../../artifacts/reference/work/numeric-oracle/snapA")
OUT = os.path.join(HERE, "../../../rust/crates/fr3-audio/tests/data/audio-music_calls.json")

FILES = {}
for folder, _, names in os.walk(os.path.join(GAME, "SND")):
    for name in names:
        path = os.path.join(folder, name)
        FILES[os.path.relpath(path, GAME).upper()] = path


def number(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def volume_table(e):
    """0x8b1b40 as 0x472754 makes it. The snapshot has none: without a sound device 0x4726c0 stops before."""
    for register, value in ((UC_X86_REG_EBP, e.sp), (UC_X86_REG_ESP, e.sp - 0x100), (UC_X86_REG_FPCW, e.fpcw)):
        e.u.reg_write(register, value)
    e.u.emu_start(0x472754, 0x472861)
    return e.ru32(0x8B1B40, 256)


class Sound:
    """The emulated program: `log` gets the calls that reach DirectShow and DirectMusic."""

    def __init__(s):
        e = s.e = Emu(SNAP)
        s.log = []
        s.speaking = lambda: False
        s.open = {}
        s.segments = {}
        e.wu32(0x8B2CC0, 1)
        e.wu32(0x8B2CD0, 1)
        e.wu32(0x590738, 1)
        e.wu32(0x590728, 0)
        e.wu32(0x59073C, 1)
        # under Wine, where the snapshot was made, FR3AddOns.asi puts an announcer of its own in place of DirectMusic; on Windows it does not
        exe = Emu(None)
        for at in (0x475C80, 0x475D40, 0x475D60, 0x475DA0):
            e.w(at, exe.r(at, 8))
        e.wu32(0x8B1B40, *volume_table(exe))
        e.hook(0x401AE0, s.format)
        # files and memory
        e.hook(0x4014A0, lambda e: 1)
        e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx") + 16))
        e.hook(0x40B7A0, lambda e: 0)
        e.hook(0x40B8B0, lambda e: s.path(e.reg("eax")) in FILES)
        e.hook(0x40B8D0, lambda e: os.path.getsize(FILES[s.path(e.reg("eax"))]))
        e.hook(0x40BED0, lambda e: s.file(s.path(e.reg("eax"))))
        e.hook(0x40C000, lambda e: 0)
        e.hook(0x40C100, s.read)
        e.hook(0x40C180, s.seek)
        # DirectShow: media control, audio, the thread that builds the graph
        e.wu32(0x590740, s.com({0x1C: (1, "resume"), 0x20: (1, "pause"), 0x24: (1, "stop")}))
        e.wu32(0x59074C, s.com({0x1C: (2, "level")}))
        e.hook(0x477000, lambda e: s.log.append(["play", s.path(e.reg("eax")), e.ru32(0x590764) - (1 << 32) if e.ru32(0x590764) >> 31 else e.ru32(0x590764)]))
        # DirectMusic: performance, loader
        performance = s.com({0x10: (6, None), 0x14: (5, "quiet"), 0x38: (3, "asked"), 0x88: (4, "master")})
        engine = e.alloc(0x300)
        e.wu32(engine, performance)
        e.wu32(engine + 0x10, 1)  # there are segments
        e.wu32(0x590724, engine)
        e.hook(0x476180, lambda e: s.segment(s.path(e.reg("edx"))))
        # the menu around it
        e.hook(0x4B84C0, lambda e: 0)
        e.hook(0x4742E0, lambda e: s.log.append(["effects", e.ru32(e.reg("esp") + 4)]), pop=4)

    def format(s, e):
        """snprintf(buffer, size, format, ...), which knows only %s here."""
        to, _, form, *words = e.ru32(e.reg("esp") + 4, 8)
        text = e.r(form, 100).split(b"\0")[0]
        while b"%s" in text:
            text = text.replace(b"%s", e.r(words.pop(0), 128).split(b"\0")[0], 1)
        e.u.mem_write(to, text + b"\0")
        return len(text)

    def path(s, at):
        return s.e.r(at, 200).split(b"\0")[0].decode().upper().replace("\\", "/")

    def file(s, path):
        if path not in FILES:
            return 0
        with open(FILES[path], "rb") as f:
            s.open[len(s.open) + 1] = [f.read(), 0]
        return len(s.open)

    def read(s, e):
        data, at = s.open[e.reg("ecx")]
        size, count = e.reg("edx"), e.reg("ebx")
        part = data[at : at + size * count]
        s.open[e.reg("ecx")][1] += len(part)
        if part:
            e.u.mem_write(e.reg("eax"), part)
        return len(part) // size if size else 0

    def seek(s, e):
        f = s.open[e.reg("eax")]
        f[1] = e.reg("edx") + (f[1] if e.reg("ebx") == 1 else 0)
        return 0

    def com(s, methods):
        """An object with these methods: offset -> (arguments with `this`, name in the log)."""
        e = s.e
        table = e.alloc(0x100)
        thing = e.alloc(16)
        e.wu32(thing, table)
        for offset, (arguments, name) in methods.items():
            code = e.alloc(16)
            e.w(code, b"\xc3" * 16)
            e.wu32(table + offset, code)
            e.hook(code, lambda e, name=name: s.called(name), pop=4 * arguments)
        return thing

    def called(s, name):
        e = s.e
        argument = e.ru32(e.reg("esp") + 8)
        if name == "asked":
            return 0 if s.speaking() else 1
        if name == "master":
            s.log.append(["master", struct.unpack("<i", e.r(e.ru32(e.reg("esp") + 12), 4))[0]])
        elif name == "level":
            s.log.append(["level", argument - (1 << 32) if argument >> 31 else argument])
        elif name is None:
            s.log.append(["say", s.segments[argument]])
        elif name != "start":
            s.log.append([name])
        return 0

    def segment(s, path):
        e = s.e
        thing = s.com({0x54: (2, "start")})
        s.segments[thing] = path
        holder = e.alloc(16)
        e.wu32(holder, thing)
        return holder


def sequences(s, seed, count):
    e = s.e
    rng = random.Random(seed)
    say = [False]
    track = running = False
    s.speaking = lambda: say[0]
    flow = e.ru32(0x5917B4)
    replay = e.ru32(0x595260)
    steps = []
    e.wu32(0x8D9830, 0xFFFFFFFF)
    e.wf32(0x590720, 1.0)
    e.wf32(0x59072C, 1.0)
    e.wu32(0x8F91C0, 3)
    e.wu32(0x8B2FE0, 0)
    e.wu32(0x590764, 0)
    e.wu32(0x590728, 0)
    volumes = [0.7] * 4

    def line():
        """Any but 0x56: only 0x51dbb0 says that one, after it has turned the volume down, and the port ties the two together."""
        x = rng.randint(1, 0xE1)
        return x if x != 0x56 else 0x55

    def profile():
        for k, v in enumerate(volumes):
            e.wf32(0x8D9A64 + 4 * (k + 2), v)

    kinds = "menu race music_menu music_race stop pause resume end say say say_race say_race quiet welcome profile none apply bar_effects bar_menu mode".split()
    for i in range(count):
        kind = "menu" if i == 0 else rng.choice(kinds)
        if kind == "end" and not running:
            continue
        s.log = []
        step = [kind]
        if kind in ("menu", "race"):
            seed = rng.getrandbits(32)
            e.wu32(0x58F3D4, seed)
            e.wu32(0x8B2B50, 0)  # number of music banks; 0x472490 clears it when a race is unloaded
            e.call(0x51D370 if kind == "menu" else 0x51D330)
            n = e.ru32(0x8B0B24)
            handles = e.ru32(e.ru32(0x8B0B20), 2 * n)[1::2]
            step += [seed, [h >> 18 & 0x3FF for h in handles], e.ru32(0x58F3D4)]
        elif kind in ("music_menu", "music_race", "stop", "pause", "resume"):
            e.call(dict(music_menu=0x51D3B0, music_race=0x51D410, stop=0x475910, pause=0x475930, resume=0x475950)[kind])
        elif kind == "end":
            # what 0x4770f0 does with event 1 (EC_COMPLETE)
            callback = e.ru32(0x8B2FE0)
            e.call(0x476F10)
            if callback:
                e.call(callback)
        elif kind == "say":
            step += [line()]
            e.call(0x51D5D0, eax=step[1])
        elif kind == "say_race":
            step += [line(), rng.randint(0, 1), rng.randint(0, 1), rng.randint(0, 1)]
            e.wu32(flow + 0xB90, 3 if step[4] else 1)
            e.wu32(replay + 0xC, 3 if step[3] else 0)
            e.call(0x51D600, eax=step[1], edx=step[2])
        elif kind == "quiet":
            e.call(0x475D40)
        elif kind == "welcome":
            e.call(0x51DBB0)
        elif kind in ("profile", "apply"):
            volumes = [rng.randint(0, 10) / 10 for _ in range(4)] if rng.random() < 0.7 else [rng.random() for _ in range(4)]
            profile()
            step += [[number(v) for v in volumes]]
            if kind == "profile":
                e.call(0x4A0E80, eax=0)
            else:
                e.wu32(0x8D9830, 0)
                step += [rng.randint(0, 1)]
                e.hook(0x49C960, lambda e, racing=step[2]: racing)
                e.call(0x51CFE0)
        elif kind == "none":
            e.call(0x4A0E80, eax=0xFFFFFFFF)
        elif kind == "mode":
            step += [rng.randint(1, 3)]
            e.call(0x51D140, eax=step[1])
        else:
            step += [number(rng.randint(0, 10) / 10)]
            e.call(0x51CF40 if kind == "bar_effects" else 0x51CF90, stack=[step[1]])
        say[0] = kind != "quiet" and (say[0] or any(c[0] == "say" for c in s.log))
        for c in s.log:
            if c[0] in ("play", "stop"):
                track = c[0] == "play"
            running = track if c[0] in ("play", "stop", "resume") else running and c[0] != "pause"
        steps.append([step, s.log, e.ru32(0x8B0B2C), e.ru32(0x590720), e.ru32(0x59072C)])
    return steps


def fades(count, seed=5):
    s = Sound()
    e = s.e
    rng = random.Random(seed)
    out = []
    for _ in range(count):
        start = rng.choice([0.0, 0.225, 0.315, 0.45, 0.56, 1.0, rng.random()])
        times = [rng.choice([0.001, 0.0166, 0.0833, 0.3, 1.0]) * rng.uniform(0.5, 1.5) for _ in range(400)]
        rounds = rng.randint(0, 60)
        clock = [0]
        s.log = []
        e.wf32(0x590720, start)
        e.wf32(0x5879F4, times[0])

        def tick(e, clock=clock, times=times):
            clock[0] += 1
            e.wf32(0x5879F4, times[clock[0]])

        s.speaking = lambda clock=clock, rounds=rounds: clock[0] < rounds
        e.wu32(0x590728, e.alloc(16))
        e.wu32(e.ru32(0x590728), 1)
        volumes = []
        e.hook(0x40B0B0, tick)
        e.hook(0x408EB0, lambda e: None)
        e.hook(0x5414E8, lambda e: 0, pop=4)
        e.hook(0x472A90, lambda e, volumes=volumes: volumes.append(e.ru32(0x590720)))
        e.call(0x474330)
        out.append(dict(start=number(start), rounds=rounds, times=[number(t) for t in times[: clock[0] + 1]], volumes=volumes, after=e.ru32(0x590720), calls=[c[0] for c in s.log if c[0] != "level"]))
    return out


def lines():
    """Language -> folder; folder -> for each line its file; file -> segment length in ticks."""
    files = {}
    lengths = {}
    for language in range(7):
        s = Sound()
        e = s.e
        folder = s.path(e.call(0x51D570, eax=language).eax)
        if folder in files:
            files[language] = folder
            continue
        files[language] = folder
        e.hook(0x4F98E0, lambda e, language=language: language)
        e.call(0x51D470)
        s.speaking = lambda: False
        said = []
        for line in range(1, 0xE2):
            s.log = []
            e.call(0x51D5D0, eax=line)
            said.append(next((c[1] for c in s.log if c[0] == "say"), None))
        files[folder] = said
        for path in sorted(set(said) - set(lengths) - {None}):
            segment = e.alloc(16)
            table = e.alloc(0x40)
            code = e.alloc(16)
            e.wu32(segment, table)
            e.wu32(table + 0x10, code)
            e.w(code, b"\xc3" * 16)
            got = []
            e.hook(code, lambda e, got=got: got.append(e.ru32(e.reg("esp") + 8)) or 0, pop=8)
            name = e.alloc(200)
            e.w(name, path.replace("/", "\\").encode() + b"\0")
            e.call(0x4767F0, eax=name, edx=segment)
            lengths[path] = got[0]
    return dict(files=files, lengths=lengths)


if __name__ == "__main__":
    sound = Sound()
    sound.e.call(0x51D470)
    if len(sys.argv) > 2:
        first = int(sys.argv[2])
        out = dict(calls=[sequences(sound, first + i, 400) for i in range(25)], fades=fades(150, first), lines=dict(lengths={}))
    else:
        out = dict(calls=[sequences(sound, seed, 300) for seed in range(6)], fades=fades(40), lines=lines())
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(out, f, separators=(",", ":"))
    print(sum(len(c) for c in out["calls"]), "calls,", sum(len(f["volumes"]) for f in out["fades"]), "fade rounds,", len(out["lines"]["lengths"]), "lines")
