#!/usr/bin/env python3
"""The sweep over everything that can be raced: each of the 148 cars as the player's, each track that the original can load, all rounds of the 14 cups, all challenges,
the three levels, both gearboxes. Recording, pilots and files are those of sim-tick_races.py; here are only the lists and a queue: the running game loads the races and
leaves snapshots, native.py drives them meanwhile (EMULATOR=1: the emulator).

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY race-sweep_races.py record N [-j JOBS] NAME ...    numbers, whole worlds and sounds of the original in WORK (default artifacts/reference/work/parity-race-sweep)
  $PY race-sweep_races.py live N NAME ...                the same controls in the running game (sim-tick_races.py live)
  $PY race-sweep_races.py both N [-j JOBS] NAME ...      record, then live at once
  $PY race-sweep_races.py keep NAME ...                  copies NAME.json into the crate: tests/data/sim-tick_NAME.json
  $PY race-sweep_races.py list | table                   all names | what each one is, as rows for numeric-oracle.md 9
  FR3_RACES=WORK [FR3_RACE=NAME,..] cargo test --release -p fr3-sim --test sim-tick by_hand -- --nocapture

Names: car_K        car K of CARDATA.DAT, 1300 ticks after GO, driven in turn cleanly, wildly, against others, into props and backwards, thrown and put beside the road
       cupend_C_R   round R of cup C to its end;  chend_FILE_L  challenge FILE at level L to its end
       fileend_FILE the line-ups of quick races in GAMEPLAY/FILE to their end
       trackend_T   a whole lap of track T in RACING or RACING_BOOST
       wild_NAME    2500 ticks from the snapshot of one of these three (made with it), driven badly, with cars thrown and put beside the road
       solo_T       TIMEATTACK on track T, two or three laps; win_solo_T beats the record and drives against the ghost
       parts_T_K    track T: into the objects that consist of several parts, with a car chosen by K
       fin_NAME     the same race as NAME, but the player's car is put a fifth of a lap on from time to time, so that the race ends (for those whose pilot got stuck)
       win_NAME     the same race as NAME, with help from above, so that the player catches, overtakes, passes gates, takes tokens and wins
       mix_S        drawn by lot with seed S: what the others leave out. The intro runs on or is ended late; camera keys; revving on the
                    grid (super starts); options of the profile (view, controller, wheel,
                    catch-up); the whole world on each of the 25 ticks after GO, after every event and after the end; the cars drive on for 10 s after the end"""

import contextlib
import importlib
import multiprocessing
import os
import random
import re
import shutil
import struct
import subprocess
import sys
import traceback
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
base = importlib.import_module("sim-tick_races")
base.WORK = os.environ.get("WORK", base.R + "/artifacts/reference/work/parity-race-sweep").rstrip("/") + "/"
ASCII = base.R + "/game/DATA/ASCII/"
MODES = "RACING RACING_BOOST RACING ELIMINATION RACELINE RACING DUEL RACING_BOOST OVERTAKE RELAY RACING DRAFTING TIMEATTACK RACING_BOOST DRIVING_SKILLS RACING SECONDS_OUT".split()
OWN = dict(DRIVING_SKILLS="GATE/MAIN/", SECONDS_OUT="BONUS/")


def tracks():
    """DTOWN3 crashes the original; FR3TPF is no race track."""
    return [t for t in base_names("tracks") if not t.startswith("DTOWN3") and t != "FR3TPF"]


def base_names(kind):
    from navigate import names

    return names(kind)


def car_race(k):
    rng = random.Random(7000 + k)
    cars, roads = base_names("cars"), tracks()
    # 122 tracks for the first 122 cars, then again from the start with an offset
    track = roads[(k * 37 + k // len(roads) * 11) % len(roads)]
    mode = MODES[k % len(MODES)]
    if mode in OWN and not os.path.exists(f"{ASCII}{OWN[mode]}{track}.DAT"):
        mode = "RACING"
    alone = mode in ("DRIVING_SKILLS", "SECONDS_OUT", "TIMEATTACK")
    ai = 0 if alone else 1 if mode == "DUEL" else 5
    parts = ["clean:240", "wild:260", "ram:220", "props:200", "spin:120", "back:160"]
    if mode in ("RACING_BOOST", "RACELINE"):
        parts[:2] = ["boost:240", "boost_wild:260"]
    head, rest = parts[0], parts[1:]
    if alone:
        rest = [p for p in rest if p[:3] != "ram"]
    rng.shuffle(rest)
    style = ",".join([head, *rest, "clean"])
    out = base.race(track, cars[k], mode, k % 3 + 1, style, rng.randint(1, 3), [rng.choice(cars) for _ in range(ai)], 1300, manual=k // 3 % 2 == 1)
    events = []
    for t, what in ((rng.randrange(300, 500), "place"), (rng.randrange(600, 800), "throw"), (rng.randrange(900, 1100), "place")):
        if what == "place":
            side = rng.choice([-1, 1]) * rng.randrange(4, 40)
            events.append([t, "place", ai, rng.choice([0.0, 0.03125, 0.25, -0.0625]), side * 1.0, rng.randrange(0, 40) * 1.0])
        else:
            i = rng.randrange(ai + 1)
            events.append([t, "throw", i, *(rng.randrange(-14, 15) * 1.0 for _ in "x"), rng.randrange(0, 11) * 1.0, *(rng.randrange(-10, 11) * 1000.0 for _ in "xyzw")])
    return dict(out, events=events, every=50)


def cups():
    text = open(ASCII + "COMP.DAT", encoding="latin1").read()
    parts = re.split(r"(?m)^\s*:NAME\s+COMPETITION", text)[1:]
    return [len(re.findall(r"(?m)^\s*:TRACK\b", p)) for p in parts]


def challenges():
    text = open(ASCII + "CARS/CARDATA.DAT", encoding="latin1").read()
    found = re.findall(r'(?m)^\s*:CHALLENGE_FILENAME\s+"?([^"\s.]+)', text)
    return [f for f in dict.fromkeys(f.upper() for f in found) if f != "WORK_4"]  # its rival does not exist: the original crashes


def wild(name):
    """The same race driven otherwise, and with cars thrown about and put beside the road."""
    rng = random.Random(zlib.crc32(name.encode()))
    spec = lookup(name)
    parts = [f"{p}:{rng.randrange(100, 500)}" for p in rng.sample(["wild", "boost_wild", "ram", "props", "spin", "back", "block", "clean"], 7)]
    file = spec["race"].get("file")
    cars = open(f"{ASCII}GAMEPLAY/{file}.DAT").read().count(":PARTICIPANT") if file else 2 if "cup" in name else 6
    events, t = [], rng.randrange(60, 300)
    while t < 2400:
        i = rng.randrange(cars)
        if rng.random() < 0.5:
            side = rng.choice([-1, 1]) * rng.randrange(0, 45)
            events.append([t, "place", i, rng.choice([-0.5, 0.0, 0.015625, 0.125, 0.40625, 0.9375]), side * 1.0, rng.randrange(0, 60) * 1.0])
        else:
            events.append([t, "throw", i, *(rng.randrange(-20, 21) * 1.0 for _ in "x"), rng.randrange(0, 13) * 1.0, *(rng.randrange(-14, 15) * 1000.0 for _ in "xyzw")])
        t += rng.randrange(60, 500)
    return dict(spec, style=",".join([*parts, "boost"]), most=2500, every=150, events=events)


def mix(seed):
    rng = random.Random(f"mix {seed}")
    cars, roads = base_names("cars"), tracks()
    mode = rng.choice("RACING RACING RACING_BOOST RACELINE ELIMINATION DRAFTING OVERTAKE DUEL RELAY TIMEATTACK DRIVING_SKILLS SECONDS_OUT".split())
    if mode in OWN:
        roads = [t for t in roads if os.path.exists(f"{ASCII}{OWN[mode]}{t}.DAT")]
    alone = mode in ("DRIVING_SKILLS", "SECONDS_OUT", "TIMEATTACK")
    # OVERTAKE for two crashes while it loads, RELAY for two with four opponents at the first change
    two = mode not in ("OVERTAKE", "RELAY") and rng.random() < 0.3
    ai = 0 if alone else 1 if mode == "DUEL" and not two else 4 if two else 5
    if mode in ("RACING", "RACING_BOOST"):
        ai = rng.randint(1, ai)
    more = dict(p2=rng.choice(cars), flow=3) if two else {}
    names = "wild boost_wild ram props spin back block clean boost slow".split()
    style = ",".join([*(f"{p}:{rng.randrange(80, 400)}" for p in rng.sample(names, 6)), rng.choice(["clean", "boost"])])
    ticks = rng.choice([1300, 1300, 2600])
    row = rng.choice([13, 13, 13, 13, 1, 16, 21, 25, 30])
    out = base.race(rng.choice(roads), rng.choice(cars), mode, rng.randint(1, 3), style, rng.randint(1, 3), [rng.choice(cars) for _ in range(ai)], ticks, row, manual=rng.random() < 0.4, **more)
    events, t, humans = [], rng.randrange(0, 60), 1 + two
    while t < ticks:
        i, k = rng.randrange(humans + ai), rng.random()
        if k < 0.3:
            events.append([t, "view", rng.randrange(humans)])
        elif k < 0.55:
            p = rng.randrange(humans)
            events.append([t, "behind", p, 1])
            t += rng.choice([1, 2, 9, 60])
            events.append([t, "behind", p, 0])
        elif k < 0.6:
            events.append([t, "other"])
        elif k < 0.75:
            side = rng.choice([-1, 1]) * rng.randrange(0, 60)
            events.append([t, "place", i, rng.choice([-0.75, 0.0, 0.0625, 0.3125, 0.96875]), side * 1.0, rng.randrange(0, 70) * 1.0])
        elif k < 0.95:
            events.append([t, "throw", i, *(rng.randrange(-24, 25) * 1.0 for _ in "x"), rng.randrange(0, 16) * 1.0, *(rng.randrange(-16, 17) * 1000.0 for _ in "xyzw")])
        elif t > ticks // 2:
            events.append([t, "end"])
            if seed > 200:  # the camera keys of the results
                for _ in range(12):
                    t += rng.randrange(5, 60)
                    events.append([t, "other"] if rng.random() < 0.4 else [t, rng.choice(["view", "view", "behind"]), rng.randrange(humans), 1])
            ticks = 0  # only one
        t += rng.randrange(15, 260)
    options = dict(
        camera=[rng.randint(1, 3) for _ in "12"],
        controller=[rng.randint(1, 3) for _ in "12"],
        wheel_linearity=[rng.choice([0.0, 0.25, 0.5, 0.8, 1.0]) for _ in "12"],
        catch_up=int(rng.random() < 0.6),
    )
    return dict(out, events=events, every=100, dense=25, after=600, grid=f"grid {seed}", intro=rng.choice([-1, -1, 0, rng.randrange(1, 500)]), settings=options)


def lookup(name):
    kind, _, rest = name.partition("_")
    if kind == "wild":
        return wild(rest)
    if kind == "solo":
        k = tracks().index(rest)
        cars = base_names("cars")
        return base.race(rest, cars[(k * 31 + 5) % len(cars)], "TIMEATTACK", k % 3 + 1, "boost", 2 + k % 2, 0, manual=k % 4 == 2)
    if kind == "parts":
        track, k = rest.split("_")
        cars = base_names("cars")
        ai = [cars[(int(k) * 11 + 3 * j) % len(cars)] for j in range(2)]
        return dict(base.race(track, cars[(int(k) * 29 + 4) % len(cars)], "RACING", 2, "clean", 3, ai, 2000), help=name, every=100, dense=12)
    if kind == "win":
        return dict(lookup(rest), help=name, most=20000, every=300, after=200)
    if kind == "fin":
        spec = lookup(rest)
        return dict(spec, most=60000, events=[[t, "place", -1, 0.2, 0.0, 30.0] for t in range(1200, 60000, 700)])
    if kind == "mix":
        return mix(int(rest))
    if kind == "car":
        return car_race(int(rest))
    if kind == "cupend":
        c, r = map(int, rest.split("_"))
        out = dict(base.cup(c, r), style="boost" if (c + r) % 3 else "boost:600,boost_wild:300,boost", most=26000)
        return dict(out, race=dict(out["race"], manual=(c + r) % 4 == 1))
    if kind == "chend":
        file, _, level = rest.rpartition("_")
        car = challenge_car(file)
        out = base.race("JAPBF", car, most=26000, style="boost", file=file, flow=2, fr_type=2, level=int(level), manual=int(level) == 2)
        return out
    if kind == "fileend":
        car = re.search(r"(?m)^\s*:CAR\s+(\S+)", open(f"{ASCII}GAMEPLAY/{rest}.DAT", encoding="latin1").read())[1]
        return base.race("JAPBF", car, most=26000, style="boost", file=rest, level=int(rest[-1]) % 3 + 1)
    if kind == "trackend":
        k = tracks().index(rest)
        cars = base_names("cars")
        mine = [cars[(k * 7 + 3 * j) % len(cars)] for j in range(6)]
        return base.race(rest, mine[0], "RACING_BOOST" if k % 4 == 3 else "RACING", k % 3 + 1, "boost" if k % 4 == 3 else "clean", 1, mine[1:], 16000, manual=k % 5 == 2)
    return base.lookup(name)


def challenge_car(file):
    text = open(ASCII + "CARS/CARDATA.DAT", encoding="latin1").read()
    for part in re.split(r"(?m)^\s*:CAR_TYPE\s+", text)[1:]:
        found = re.search(r'(?m)^\s*:CHALLENGE_FILENAME\s+"?([^"\s.]+)', part)
        if found and found[1].upper() == file:
            return part.split()[0].strip('"')
    raise ValueError(file)


def every():
    out = [f"car_{k}" for k in range(len(base_names("cars")))]
    out += [f"cupend_{c + 1}_{r + 1}" for c, n in enumerate(cups()) for r in range(n)]
    out += [f"chend_{f}_{k % 3 + 1}" for k, f in enumerate(challenges())]
    out += [f"fileend_QRACE_{k}" for k in range(1, 7)]
    return out + [f"trackend_{t}" for t in tracks()]


def sim(snapshot, index=None):
    """trace.Sim on the processor of this machine, with the calls that sim-tick_races.py listens to."""
    from native import Native

    s = Native(snapshot, index)
    s.heard, call = [], s.call
    for i, a in enumerate(SOUNDS):
        s.watch(a, i, places=i == 2)

    # the force waits for a clock of Windows and goes to DirectInput: they are not there
    s.ret(0x40B1B0, 0)
    s.wr(0x4792E0, b"\x31\xc0\xc2\x04\x00")

    def listening(*a, **k):
        out = call(*a, **k)
        new = []
        for kind, eax, edx, _, arg, there, moving in s.seen():
            what = [edx, 0, zlib.crc32(there + moving + arg.to_bytes(4, "little")), arg][kind]
            new.append([s.n + 1, KINDS[kind], eax, what])
        # the port keeps the forces in a list of their own
        s.heard += sorted(new, key=lambda e: e[1] == "wheel")
        return out

    s.call = listening
    return s


SOUNDS = 0x51D600, 0x51CE20, 0x493F80, 0x479210
KINDS = "say", "play", "place", "wheel"


def quick_images():
    """world_dump.Dump for many states: compared with numpy, packed lightly, the loader as a finished program."""
    import numpy
    import world_dump

    program = base.WORK + "world_ranges"
    if os.path.exists(program):

        def ranges(snapshot, fresh=False):
            t = subprocess.run([program, snapshot], capture_output=True, text=True, check=True).stdout
            return [tuple(int(x, 16) for x in line.split()) for line in t.splitlines()]

        world_dump.ranges = ranges

    def save(d, path):
        parts = [b"FR3MEM1\0" + struct.pack("<I", len(d.states))]
        first = [numpy.frombuffer(x, "u1") for x in d.states[0][1]]
        for i, (name, data) in enumerate(d.states):
            seg = []
            for (a, n), x, y in zip(d.ranges, data, first, strict=True):
                if i == 0:
                    seg.append((a, x))
                    continue
                other = numpy.zeros((n + 63) // 64 * 64, bool)
                other[:n] = numpy.frombuffer(x, "u1") != y
                edge = numpy.diff(other.reshape(-1, 64).any(1).astype("i1"), prepend=0, append=0)
                for b, e in zip(numpy.flatnonzero(edge > 0) * 64, numpy.flatnonzero(edge < 0) * 64, strict=True):
                    seg.append((a + int(b), x[b : min(e, n)]))
            parts.append(struct.pack("<I", len(name)) + name.encode() + struct.pack("<I", len(seg)))
            parts += [struct.pack("<II", a, len(x)) + x for a, x in seg]
        out = b"".join(parts)
        with open(path, "wb") as f:
            f.write(struct.pack("<I", len(out)) + zlib.compress(out, 1))

    world_dump.Dump.save = save


def spec_of(name):
    spec = lookup(name)
    return dict(spec, every=spec.get("every", 600))


def job(name):
    if not os.environ.get("EMULATOR"):
        importlib.import_module("trace").Sim = sim
        importlib.import_module("sim-camera_data").hardware_sines = lambda e: None
        base.listen = lambda s: s.heard
    quick_images()
    if "end_" in name:  # a second drive from the same snapshot
        try:
            os.symlink(base.WORK + name, base.WORK + "wild_" + name)
            base.record("wild_" + name, spec_of("wild_" + name))
        except Exception:
            traceback.print_exc()
        finally:
            os.unlink(base.WORK + "wild_" + name)
    base.job(name, spec_of(name))


def record(n, jobs, names, again=False):
    from navigate import Game

    os.makedirs(base.WORK, exist_ok=True)
    names = [k for k in names if not any(os.path.exists(f"{base.WORK}{d}{k}.json") for d in ("", "good/", "bad/"))]
    ready = multiprocessing.get_context("spawn").Semaphore(jobs + 1)
    with multiprocessing.get_context("spawn").Pool(jobs, maxtasksperchild=1) as pool, Game(n, ttl=20000) as g:
        g.unlock_all()
        waiting = []
        for name in names:
            ready.acquire()
            if base.snapshot(g, name, lookup(name)):
                waiting.append(pool.apply_async(job, (name,), callback=lambda _: ready.release(), error_callback=lambda x: (print(x), ready.release())))
            else:
                ready.release()
        if not again:
            g.stop()
        for w in waiting:
            w.wait()
        if again:
            quick_images()
            g.leave_race()
            base.live(lambda *a, **k: contextlib.nullcontext(g), n, names)


def table():
    for name in every():
        s = lookup(name)
        r = s["race"]
        print("|", " | ".join(map(str, (name, r.get("file") or r.get("track") or "", r.get("car", ""), r.get("mode", ""), r["difficulty"], "manual" if r.get("manual") else "auto"))), "|")


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == "list":
        return print(*every())
    if a[0] == "table":
        return table()
    if a[0] == "keep":
        for name in a[1:]:
            shutil.copy(base.WORK + name + ".json", base.DATA + name + ".json")
        return None
    jobs = 2
    if "-j" in a:
        jobs = int(a.pop(a.index("-j") + 1))
        a.remove("-j")
    if a[0] == "live":
        from navigate import Game

        return base.live(Game, int(a[1]), a[2:])
    return record(int(a[1]), jobs, a[2:], a[0] == "both")


if __name__ == "__main__":
    main()
