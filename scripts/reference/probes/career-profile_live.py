#!/usr/bin/env python3
"""Exchange of save files between the Rust port and the live original, both ways (save-profile.md 2).
usage: career-profile_live.py N OUTDIR       needs rust/target/release/examples/career_save (cargo build --release -p fr3-career --example career_save)

1. a file written by Rust, with other values than a new game in every field, is put into the original's folder; the original loads it; its memory is compared chunk
   by chunk with the file; SAVE GAME: its own file is compared with the Rust one.
2. a race with a lap time is left with END RACE; the autosave is compared with what Rust makes of the same lap.
3. a slot is overwritten with a new profile; the file is compared with what Rust makes from the same random seed.
4. every file of the original is read and written by Rust and compared; the last one is loaded by a new instance of the original and its memory compared."""

import os
import subprocess
import sys
import time
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")

sp = importlib.util.spec_from_file_location("b", H + "/save-profile_build.py")
B = importlib.util.module_from_spec(sp)
sp.loader.exec_module(B)
n, out = int(sys.argv[1]), os.path.realpath(sys.argv[2])
os.makedirs(out, exist_ok=True)
NAMES = B.chunks()
t0 = time.time()


def say(*a):
    print(f"{time.time() - t0:7.2f}", *a, flush=True)


def rust(*a):
    r = subprocess.run(
        [R + "/rust/target/release/examples/career_save", R + "/game", *map(str, a)],
        capture_output=True,
        text=True,
    )
    assert r.returncode == 0, r.stderr
    if r.stdout.strip():
        say("rust:", r.stdout.strip())


def differences(a, b, what):
    """a, b: contents of all chunks"""
    bad = [
        (
            k,
            NAMES[k][0],
            NAMES[k][2],
            x[:24].hex(),
            y[:24].hex(),
            sum(p != q for p, q in zip(x, y, strict=True)),
        )
        for k, (x, y) in enumerate(zip(a, b, strict=True))
        if x != y
    ]
    say(f"{what}: {len(a) - len(bad)} of {len(a)} chunks equal")
    for d in bad:
        print("        ", *d)
    return bad


def files(a, b, what):
    x, y = open(a, "rb").read(), open(b, "rb").read()
    d = [i for i in range(max(len(x), len(y))) if x[i : i + 1] != y[i : i + 1]]
    say(f"{what}: {len(x)} and {len(y)} bytes, different: {len(d)}", d[:12])
    if any(not 20 <= i < 24 for i in d):
        differences(B.values(x), B.values(y), "  chunks")


def start(data):
    g = Game(n)
    g.start(size="640x480", wait=0)
    g.stop()  # makes the private copy; then its save is replaced
    sv = g.game + "/SAVEDATA/AUTOSAVE/autosave"
    s0 = Game.start

    def go(*a, **k):
        open(sv, "wb").write(data)
        return s0(*a, **k)

    g.start = lambda **k: go(g, **k)
    g.boot()
    say("booted", g.where(), "profile", g.profile)
    return g, sv


def memory(g):
    assert g._u(0x592658) == len(NAMES)
    return [
        g.rd(g._u(0x8E1D40 + 12 * k), g._u(0x8E1D44 + 12 * k))
        for k in range(len(NAMES))
    ]


def fetch(sv, name, since):
    for _ in range(100):
        if (
            os.path.exists(sv)
            and os.path.getmtime(sv) > since
            and os.path.getsize(sv) == 336457
        ):
            break
        time.sleep(0.1)
    else:
        raise TimeoutError("no save")
    time.sleep(0.4)
    open(f"{out}/{name}", "wb").write(open(sv, "rb").read())
    rust("resave", f"{out}/{name}", f"{out}/{name}.rust")
    files(f"{out}/{name}", f"{out}/{name}.rust", f"{name}, read and written by Rust")


def until(g, m, t=25):
    g.wait(lambda: g.module == m and g.ui == 4, t, hex(m))
    time.sleep(1.2)


rust("rich", out + "/rich")
g, sv = start(open(out + "/rich", "rb").read())
try:
    # 1
    differences(
        memory(g),
        B.values(open(out + "/rich", "rb").read()),
        "original's memory after loading the Rust file",
    )
    g.shot(out + "/main.png")
    g.key("Return")
    until(g, 0x3D)
    g.key("Up")
    time.sleep(0.6)
    t = time.time() - 1
    g.key("Return")
    fetch(sv, "saved", t)
    files(out + "/rich", out + "/saved", "Rust file and SAVE GAME of the original")
    until(g, 0x3D)
    g.key("Up")
    time.sleep(0.6)
    g.key("Return")
    time.sleep(3)
    say("driver details", g.where())
    g.key("Return")
    time.sleep(3)
    g.shot(out + "/details.png")
    say(g.where())
    g.key("Escape", gap=2)
    g.key("Down", "Return", gap=2.5)
    g.shot(out + "/records.png")
    say(g.where())
    g.key("Escape", gap=2)
    g.key("Escape", gap=2)
    g.key("Escape", gap=2)
    say(g.where())
    # 2
    g.race("BAYAF", car="COBRA", mode="RACING", laps=2, ai=2)
    g.wait_go(freeze=False)
    c = g.cars()[0][2]
    time.sleep(1)
    g.wf(c + 0x1E8, 40.0009)
    for _ in range(8):
        g.key("Escape:.4")
        time.sleep(1)
        if g.module == 0x35:
            break
    until(g, 0x35)
    lap = g._f(c + 0x1E8)
    g.drawing(False)
    g.passes(60)
    g.key("Up")
    g.passes(60)
    for _ in range(5):
        g.key("Return")
        try:
            g.wait(lambda: g.call(0x4B8770)[0] != 0, 5)
            break
        except TimeoutError:
            pass
    g.passes(60)
    g.key("Left")
    g.passes(40)
    t = time.time() - 1
    g.key("Return", gap=0)
    g.drawing()
    g.wait(lambda: g.module == 0x3A and g.ui == 4, 30, "results")
    time.sleep(2)
    for _ in range(6):
        if g.module == 0x3A:
            g.key("Return")
            time.sleep(2)
    fetch(sv, "lap", t)
    rust("lap", out + "/saved", "BAYAF", "COBRA", lap, out + "/lap.predicted")
    files(
        out + "/lap", out + "/lap.predicted", "record after END RACE, original and Rust"
    )
    # 3
    g.leave_race()
    time.sleep(2)
    say("menu", g.where(), "profile", g.profile)
    for _ in range(8):  # CHANGE PROFILE
        g.key("Down")
        time.sleep(0.4)
        g.shot(out + "/menu.png") if _ == 7 else None
    g.wait(lambda: g.module == 0x13, 10, "main menu")
    g.key(*["Up"] * 8, gap=0.5)
    for _ in range(6):
        g.key("Down")
        time.sleep(0.4)
        g.key("Return")
        time.sleep(2)
        if g.module == 0xC:
            break
        g.key("Escape")
        time.sleep(2)
    say("driver select", g.where())
    slot = g.profile
    g.key("c")
    time.sleep(1.5)
    g.key("Right")
    time.sleep(0.5)
    seed = g._u(0x592620)
    g.key("Return")
    time.sleep(2.5)
    g.shot(out + "/overwrite.png")
    say("overwritten slot", slot, "seed", seed, g.where())
    until(g, 9)
    g.key("n", "e", "w")
    g.key("Return")
    until(g, 0xD)
    t = time.time() - 1
    g.key("Return")
    fetch(sv, "overwritten", t)
    rust("overwrite", out + "/lap", slot, seed, "new", out + "/overwritten.predicted")
    say("seed of the original", g._u(0x592620))
    files(
        out + "/overwritten",
        out + "/overwritten.predicted",
        "overwritten profile, original and Rust",
    )
finally:
    g.shot(out + "/last.png")
    say("last", g.where())
    g.stop()
# 4
g, sv = start(open(out + "/overwritten.rust", "rb").read())
try:
    differences(
        memory(g),
        B.values(open(out + "/overwritten", "rb").read()),
        "memory of a new original with the file that went through Rust",
    )
finally:
    g.stop()
