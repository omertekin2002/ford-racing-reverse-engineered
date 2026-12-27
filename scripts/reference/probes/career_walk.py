#!/usr/bin/env python3
"""Whole careers in the running original beside the port, pass by pass: rust/crates/fr3-play/examples/career_walk.rs plays a plan (what it can say is described in
rust/crates/fr3-play/tests/career/mod.rs) in the port and gives the original the same keys, the same time and the same changes of the races.

  career_walk.py N QUEUE OUT [-- arguments of career_walk.rs]

Each line of the file QUEUE is a walk: PLAN [SAVE] [golden]; PLAN is a file or a name in career_walk.txt. Lines that are added while it runs count too; it ends when nothing has come for a minute and a half.
The walk leaves OUT/PLAN.log and in OUT/PLAN the pictures that differ (original, port, difference times 8).

Compared: gameflow, clocks and generators after every pass, and with them all that the save file would hold; the race, bit by bit, when it is loaded and
every half second; the finished pictures of the pages; the save files at the end, which stay there as autosave.original and autosave.port.
SAVE: the save file that both start with; `none`; `last`: that of the original at the end of the walk before; damaged:KIND makes one out of
fr3-career/tests/data/exchange.sav, see `damaged`.
The original crashes when it loads challenge WORK_4, whose rival is not in CARDATA.DAT (deviations.md): the copy of the game of this instance gets the
car that the port takes, so that a career can be complete.
golden: what the original did becomes test data of fr3-play/tests/career.rs, if nothing differed."""

import contextlib
import os
import re
import struct
import subprocess
import sys
import time
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lockstep
import menu_walk

R, B = lockstep.R, lockstep.B
# free place behind the end of the program's code; career_walk.rs puts a call at 0x541700
GRAB = 0x541800
DATA = R + "/rust/crates/fr3-play/tests/data/career_"


def damaged(kind):
    """A save file with something wrong in it."""
    with open(R + "/rust/crates/fr3-career/tests/data/exchange.sav", "rb") as f:
        good = f.read()
    chunks, at = [], 28
    while at < len(good):
        size = struct.unpack_from("<I", good, at + 4)[0]
        chunks.append(at)
        at += 8 + size
    bad = bytearray(good)

    def put(slot, part, *values, form="i"):
        struct.pack_into(f"<{len(values)}{form}", bad, chunks[part if slot is None else 4 + 69 * slot + part] + 8, *values)

    if kind == "hash":
        bad[24] ^= 1
    elif kind == "empty":
        bad = bytearray()
    elif kind == "header":  # cut inside the header
        del bad[20:]
    elif kind == "cut":  # in the middle of the records of the second profile
        del bad[chunks[4 + 69 + 28] + 5000 :]
    elif kind == "hole":  # one chunk is missing, the last ones move
        del bad[chunks[4 + 69 + 14] : chunks[4 + 69 + 15]]
    elif kind == "none":  # no driver was chosen
        put(None, 0, -1)
    elif kind == "free":  # the chosen place is free
        put(None, 0, 2)
        put(2, 6, *[0] * 32, form="H")
    elif kind == "numbers":  # results, ratings and options that do not exist but do no harm
        put(1, 14, 0, 7, 9, 8, 10, 1, 2, 3, 4, 5, 6, 0, 11, 1, 1)
        put(1, 15, *[(k * 7) % 9 for k in range(148)])
        put(1, 0, 5, 0, -1, 0, 2)
        put(1, 10, 3)
        put(1, 11, -4.5, form="f")
        put(1, 12, 250.0, form="f")
        put(1, 18, 1234, 0)
        put(1, 22, 3)
        for k in range(6):
            put(1, 55 + k, 1.7 - 0.4 * k, form="f")
    elif kind == "flags":  # flags that are neither 0 nor 1, fewer challenges and cups that count, results before their tables
        for slot in range(3):
            bad[chunks[4 + 69 * slot + 1] + 8] = 3
            bad[chunks[4 + 69 * slot + 2] + 8] = 5 + slot
            put(slot, 4, 2 + slot)
            put(slot, 16, 100)
            put(slot, 17, 9)
            put(slot, 63, 4)
            at = chunks[4 + 69 * slot + 28] + 8
            for k in range(0, 100000, 20):
                if bad[at + k]:
                    bad[at + k : at + k + 4] = bytes((1 + k % 250, k // 20 % 3 * 9, k // 20 % 7 * 2, k % 256))
        put(1, 14, *[(k * 5) % 9 - 1 if k != 11 else 8 for k in range(15)])
        # not below 0 for the cars that a plan races: DRIVER RATING would never end
        put(1, 15, *[{2: -1, 16: -1, 69: 1}.get(k, (k * 7) % 13 - 6) for k in range(148)])
    elif kind == "cup":  # places that do not exist in the cup in progress, more rounds than there are
        put(1, 68, *[(k * 5) % 11 - 2 for k in range(36)])
        put(1, 64, 9)
    else:
        sys.exit(f"no damage {kind}")
    return bytes(bad)


def mend_challenge(game):
    path = game + "/DATA/ASCII/GAMEPLAY/WORK_4.DAT"
    with open(path, "rb") as f:
        text = f.read()
    os.remove(path)
    with open(path, "wb") as f:
        f.write(text.replace(b"POWERSTROKE_OFFROAD", b"POWERSTROKE"))


def main():
    a = sys.argv[1:]
    more = a[a.index("--") + 1 :] if "--" in a else []
    a = a[: a.index("--")] if "--" in a else a
    if len(a) < 3:
        sys.exit(__doc__)
    n, root = int(a[0]), os.path.realpath(a[2])
    place = menu_walk.Place(n)
    os.makedirs(root, exist_ok=True)
    lockstep.Kept = lambda _: place
    if not os.path.exists(place.game):
        os.makedirs(place.dir, exist_ok=True)
        place.start(size="640x480", wait=0)
        place.stop()
    mend_challenge(place.game)
    last, done, since = None, 0, time.time()
    try:
        while time.time() - since < 90:
            with open(a[1]) as f:
                lines = [line.split() for line in f if line.strip()]
            for words in lines[done : done + 1]:
                done += 1
                plan, save = words[0], words[1] if len(words) > 1 else "none"
                name = os.path.basename(plan).removesuffix(".txt") + ("_" + save[8:] if save.startswith("damaged:") else "")
                out = f"{root}/{name}"
                os.makedirs(out, exist_ok=True)
                print(words, flush=True)
                with open(out + ".log", "w") as log:
                    walk(place, plan, out, last if save == "last" else save, "golden" in words, more, log)
                last = out + "/autosave.original"
                since = time.time()
            if done:
                place.hold()
            time.sleep(1)
    finally:
        place.give_back()


def walk(place, plan, out, save, golden, more, log):
    if not os.path.exists(plan):
        with open(os.path.dirname(os.path.abspath(__file__)) + "/career_walk.txt") as f:
            parts = re.split(r"(?m)^== *(\S+).*\n", f.read())
        text = dict(zip(parts[1::2], parts[2::2], strict=True))[plan]
        plan = out + "/plan.txt"
        with open(plan, "w") as f:
            f.write(text)
    for old in os.listdir(out):
        if old.endswith(".png"):
            os.remove(f"{out}/{old}")
    if save.startswith("damaged:"):
        with open(out + "/damaged", "wb") as f:
            f.write(damaged(save[8:]))
        save = out + "/damaged"
    program = os.environ.get("CARGO_TARGET_DIR", R + "/rust/target") + "/release/examples/career_walk"
    code = 1
    try:
        o = lockstep.Original(place.n, out, save, 60, True)
        o.wr(GRAB, menu_walk.grab(out))
        o.w32(B + 0x7C, GRAB)
        stub = lockstep.assemble(out)[1]
        methods = o.u32(o.u32(0x5B36F4))
        draws = []
        for slot, nothing in ((81, "nothing4"), (82, "nothing7"), (83, "nothing5"), (84, "nothing9")):
            at = methods + 4 * slot
            draws.append(f"{at:x}:{o.u32(at):x}:{stub[nothing]:x}")
            o.w32(at, stub[nothing])
        command = [program, "--pid", str(o.pid), "--plan", plan, "--out", out, "--draws", ",".join(draws), "--record", out + "/story.json"]
        command += ["--save", save] if save != "none" else []
        code = subprocess.run([*command, *more], cwd=R + "/rust", stdout=log, stderr=log).returncode
        if os.path.exists(o.file):
            with open(o.file, "rb") as f, open(out + "/autosave.original", "wb") as t:
                t.write(f.read())
            with contextlib.redirect_stdout(log):
                lockstep.compare_saves(out)
        if golden and code == 0 and os.path.exists(out + "/story.json"):
            os.replace(out + "/story.json", f"{DATA}{os.path.basename(out)}.json")
            if save != "none":
                with open(save, "rb") as f, open(f"{DATA}{os.path.basename(out)}_start.bin", "wb") as t:
                    data = f.read()
                    t.write(struct.pack("<I", len(data)) + zlib.compress(data, 9))
    except (RuntimeError, AssertionError, OSError) as error:
        print("failed:", repr(error), file=log, flush=True)
    finally:
        place.stop()
    print(f"exit {code}", file=log, flush=True)


if __name__ == "__main__":
    main()
