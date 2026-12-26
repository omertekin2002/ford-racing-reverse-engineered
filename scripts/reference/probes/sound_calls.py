#!/usr/bin/env python3
"""Every call that has to do with sound, in the running original and in the port, pass by pass of the main loop: rust/crates/fr3-play/examples/sound_calls.rs plays a script
of keys in both (as lockstep.rs, whose clock and keys the original gets) and compares what they call.

  ~/.local/share/fr3-tools/venv/bin/python sound_calls.py N OUT SCRIPT[:SAVE] ... [-- arguments of sound_calls.rs]

Compared are the buffers of the effects (play, stop, rewind, volume, pan, frequency, reverb, of which channel), one-shots and their places, interface sounds, the
announcer's lines, music, volumes, balances, pauses, and in which order all of it is called. OUT/SCRIPT.txt has the calls of the original, OUT/SCRIPT.port.txt those of the port.
Lines `# race TRACK CAR MODE LAPS CAR,CAR,..` in a script (up to six) are the races that QUICK RACE starts one after the other, in both.
`# hz 144`: the refresh rate instead of 60. `# language 3`: the language, by the game's number.
Needs the sound device of audio-effects_live.py (run its `setup` once). Wine cannot play WMA files or DirectMusic: tracks are not opened, and the announcer is the
model of DirectMusic in sound_calls.c (`music-speech-movies.md` 3.5)."""

import importlib
import os
import shutil
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import capstone
from fr3ref import Ref
from lockstep import B, Original, R, make_copy
from menu_walk import settings

L = importlib.import_module("audio-effects_live")
HERE = os.path.dirname(os.path.abspath(__file__))

BASE, SIZE = 0x60000000, 0x1000000
# numbers of the calls: as in sound_calls.c and sound_calls.rs
IDS = "- mix create say sayInRace place boostAt destroy ui uiInRace loopOn loopOff balance pauseAll resumeAll resumeInterface music musicStop musicPause".split()
IDS += "musicResume musicVolume speechVolume effectsVolume speechStop speechPlay boostStop".split()
HOOKS = {
    0x472A90: "mix", 0x4732BB: "create", 0x51D5D0: "say", 0x51D600: "sayInRace", 0x493F80: "place", 0x4940B0: "boostAt", 0x494130: "boostStop",
    0x51CE00: "ui", 0x51CE20: "uiInRace", 0x51CE50: "loopOn", 0x51CE70: "loopOff", 0x51D140: "balance", 0x4722C0: "pauseAll", 0x4722E0: "resumeAll",
    0x51CE90: "resumeInterface", 0x4759A0: "musicVolume", 0x475DE0: "speechVolume", 0x4742E0: "effectsVolume", 0x4721E0: "destroy",
}  # fmt: skip
# functions that are replaced whole: name of the call, C function or None for `return 1`
REPLACED = {
    0x4758F0: ("music", None), 0x475910: ("musicStop", None), 0x475930: ("musicPause", None), 0x475950: ("musicResume", None), 0x475990: (None, None),
    0x475C80: ("speechPlay", "speech_play_c"), 0x475D40: ("speechStop", "speech_stop_c"), 0x475D60: (None, "speech_is_playing_c"),
    0x475DA0: (None, "speech_update_c"),
}  # fmt: skip
# methods of IDirectSoundBuffer8: play stop rewind frequency volume pan effects
BUFFER = {0x30: 40, 0x48: 41, 0x34: 42, 0x44: 43, 0x3C: 44, 0x40: 45, 0x54: 46}


def rel(op, at, to):
    return op + struct.pack("<i", to - at - len(op) - 4)


class Blob:
    """sound_calls.c at BASE, with the stubs behind it."""

    def __init__(b, work):
        flags = "-m32 -ffreestanding -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables -mgeneral-regs-only -O1 -std=gnu11 -w".split()
        subprocess.run(["gcc", *flags, "-c", HERE + "/sound_calls.c", "-o", work + "/s.o"], check=True)
        with open(work + "/s.ld", "w") as f:
            f.write(f"SECTIONS {{ . = {BASE}; .shared : {{ *(.shared) }} .text : {{ *(.text*) *(.rodata*) }} .data : {{ *(.data*) *(.bss*) *(COMMON) }}\n")
            f.write(f". = {BASE + 0x20000}; .records : {{ *(.records) }} /DISCARD/ : {{ *(.note*) *(.comment) }} }}\n")
        subprocess.run(["ld", "--no-warn-rwx-segments", "-m", "elf_i386", "-T", work + "/s.ld", work + "/s.o", "-o", work + "/s.elf"], check=True)
        out = subprocess.run(["nm", work + "/s.elf"], check=True, capture_output=True, text=True).stdout
        b.at = {n: int(a, 16) for a, _, n in map(str.split, out.splitlines())}
        subprocess.run(["objcopy", "-O", "binary", "-j", ".shared", "-j", ".text", work + "/s.elf", work + "/s.bin"], check=True)
        with open(work + "/s.bin", "rb") as f:
            b.code = f.read()
        b.free = BASE + 0x18000
        assert max(a for n, a in b.at.items() if n != "records") < b.free
        b.stubs = b""

    def add(b, make):
        """`make(address)` gives the bytes."""
        at = b.free + len(b.stubs)
        b.stubs += make(at)
        return at

    def logged(b, number, tail):
        """Notes a call, then goes on with `tail(address)`."""

        def make(at):
            code = b"\x60\x9c\x54\x68" + struct.pack("<I", number)
            code += rel(b"\xe8", at + len(code), b.at["on_call"]) + b"\x83\xc4\x08\x9d\x61"
            return code + tail(at + len(code))

        return b.add(make)


def moved(code, old, new):
    """The first instructions of a function, 5 bytes or more, at another place; and how long they were."""
    out, n = b"", 0
    for i in capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32).disasm(code, old):
        raw = bytes(i.bytes)
        if raw[0] in (0xE8, 0xE9):
            raw = rel(raw[:1], new + len(out), i.address + 5 + struct.unpack("<i", raw[1:])[0])
        elif i.mnemonic.startswith("j"):
            raise ValueError(f"jump at {i.address:#x}")
        out += raw
        n += len(i.bytes)
        if n >= 5:
            return out, n
    raise ValueError(hex(old))


def install(o, work, language=0):
    """Before the first pass of the main loop."""
    b = Blob(work)
    # memory; the function that starts a track is not needed any more
    spare = 0x477030
    words = b"".join(b"\x68" + struct.pack("<I", w) for w in (0x40, 0x3000, SIZE, BASE))
    o.wr(spare, words + bytes.fromhex("ff1510275400c3"))
    o.w32(B + 0xC, spare)
    o.w32(B + 8, 1)
    while o.u32(B + 8):
        pass
    assert o.u32(B + 0x24) == BASE, "no memory"
    for a, name in HOOKS.items():
        code = o.rd(a, 16)
        n = moved(code, a, a)[1]

        def on(at, a=a, code=code, n=n):
            first = moved(code, a, at)[0]
            return first + rel(b"\xe9", at + len(first), a + n)

        o.wr(a, rel(b"\xe9", a, b.logged(IDS.index(name), on)) + b"\x90" * (n - 5))
    for a, (name, function) in REPLACED.items():

        def instead(at, function=function):
            if not function:
                return b"\xb8\1\0\0\0\xc3"
            return b"\x52\x51" + rel(b"\xe8", at + 2, b.at[function]) + b"\x59\x5a\xc3"

        o.wr(a, rel(b"\xe9", a, b.logged(IDS.index(name), instead) if name else b.add(instead)))
    # the first channel of the list: its buffer has the methods of all
    table = o.u32(o.u32(o.u32(o.u32(o.u32(0x5906CC)) + 0x30)))
    caps, form = o.u32(table + 0xC), o.u32(table + 0x14)
    silent = b"\x31\xc0\xc2\x10\0"  # Play: the device stays silent
    for offset, number in BUFFER.items():
        to = o.u32(table + offset)
        o.w32(table + offset, b.logged(number, lambda at, to=to, number=number: silent if number == 40 else rel(b"\xe9", at, to)))
    o.w32(table + 0x24, b.at["get_status_c"])
    shared = struct.pack("<4I", 0, o.u32(B + 0x54), caps, form) + struct.pack("<256I", *lengths(o, language))
    o.wr(BASE, shared + b.code[len(shared) :])
    o.wr(b.free, b.stubs)
    for a in (0x8B2CC0, 0x8B2CD0, 0x594C74, 0x590728):  # music and announcer are on
        o.w32(a, 1)


def lengths(o, language=0):
    """How long each line of the announcer lasts, us, by its number (0x4767f0). He speaks German (3) or English."""
    name = "german.vpc" if language == 3 else "english.vpc"
    folder = next(d for d, _, f in os.walk(o.ref.game + "/SND") if any(x.lower() == name for x in f))
    files = {f.lower(): f"{folder}/{f}" for f in os.listdir(folder)}
    with open(files[name], "rb") as f:
        table = f.read()

    def text(b):
        return b.split(b"\0")[0].decode("latin1")

    stems = {}
    for i in range(struct.unpack("<I", table[:4])[0]):
        r = table[4 + 128 * i : 132 + 128 * i]
        stems.setdefault(text(r[:64]), text(r[64:]))
    out = [0] * 256
    for i in range(1, 0xE2):
        file = files.get(stems.get(text(o.rd(o.u32(0x590EF8 + 4 * i), 64)), "").lower() + ".wav")
        if file:
            with open(file, "rb") as f:
                wave = f.read()
            at = wave.index(b"fact")
            frames, rate = struct.unpack("<I", wave[at + 8 : at + 12])[0], struct.unpack("<I", wave[24:28])[0]
            out[i] = int(frames / rate / 60 * 120 * 768) * 1_000_000 // 1536
    return out


def quick_race(game, number, line):
    """The file of a quick race in the copy of the original becomes this race (tests/sounds/mod.rs does it for the port)."""
    track, car, mode, laps, others = line.split()
    text = [f":TRACK {track}", f":GAMEPLAY {mode}", f":NUMBER_OF_LAPS {laps}", ":PARTICIPANT", ":PLAYER_INDEX PLAYER_ONE", f":CAR {car}", ":CONTROL PLAYER_ACTIVE"]
    for c in others.split(",") if others != "-" else ():
        text += [":PARTICIPANT", f":CAR {c}", ":CONTROL AI_ACTIVE"]
    file = f"{game}/DATA/ASCII/GAMEPLAY/QRACE_{number}.DAT"
    if os.path.lexists(file):
        os.remove(file)
    with open(file, "w", newline="\r\n") as f:
        f.write("\n".join([*text, ":END", ""]))


def keep_place(ref):
    with open(ref.dir + "/pids", "w") as f:
        f.write(f"0 {os.getpid()}")


def main():
    a = sys.argv[1:]
    more = a[a.index("--") + 1 :] if "--" in a else []
    a = a[: a.index("--")] if "--" in a else a

    if len(a) < 3:
        sys.exit(__doc__)
    n, out = a[:2]
    os.makedirs(out, exist_ok=True)
    bad = 0
    with L.Pulse() as pulse:
        os.environ["PULSE_SERVER"] = "unix:" + pulse.sock
        for job in a[2:]:
            script, _, save = job.partition(":")
            name = os.path.splitext(os.path.basename(script))[0]
            o = None
            with open(script) as f:
                lines = f.readlines()

            def number(name, value, lines=lines):
                return next((int(line.split()[2]) for line in lines if line.startswith(f"# {name} ")), value)

            races = [line[7:] for line in lines if line.startswith("# race ")]
            hz, language = number("hz", 60), number("language", 0)
            if not os.path.exists(Ref(n).game):
                make_copy(Ref(n))
                Ref.slot = keep_place  # the place that this has waited for
                keep_place(Ref(n))
            settings(Ref(n).dir, language, None)
            own = Ref(n).game
            print(f"== {name}", flush=True)
            for i, line in enumerate(races):
                quick_race(own, i + 1, line)
            try:
                o = Original(int(n), out, save or "none", hz, args="nostream")
                install(o, out, language)
                program = os.environ.get("CARGO_TARGET_DIR", R + "/rust/target") + "/release/examples/sound_calls"
                args = ["--pid", str(o.pid), "--script", os.path.abspath(script), "--out", os.path.abspath(f"{out}/{name}"), "--hz", str(hz), "--language", str(language)]
                args += ["--save", os.path.abspath(save)] if save else []
                bad |= subprocess.run([program, *args, *more], cwd=R + "/rust").returncode
            except (RuntimeError, OSError, AssertionError) as error:
                print(f"{name}: {error}", flush=True)
                bad = 1
            finally:
                Ref(n).stop()
                # one instance for all scripts: its place stays taken until the last one is done
                Ref.slot = keep_place
                keep_place(Ref(n))
                if races:
                    for i in range(1, 7):
                        shutil.copy(f"{R}/game/DATA/ASCII/GAMEPLAY/QRACE_{i}.DAT", own + "/DATA/ASCII/GAMEPLAY/")
        os.remove(Ref(n).dir + "/pids")
    sys.exit(bad)


if __name__ == "__main__":
    main()
