#!/usr/bin/env python3
"""Second part of the test data of rust/crates/fr3-sim/tests/sim-modes.rs: the session's own functions with cameras (begin of the race, skipped intro, pause, continue,
end, restart, end of the demo), which HUD callbacks run (0x52bcd0), and laps with settings that sim-modes_vectors.py does not have.
  PY=~/.local/share/fr3-tools/venv/bin/python;  $PY sim-modes_session.py SNAPSHOT OUT [SPLIT_SNAPSHOT]         writes OUT.bin, OUT.json (OUT_split.*)
  $PY sim-modes_session.py fuzz SNAPSHOT OUT SEED ROUNDS                      random races as in sim-modes_vectors.py, for a look without committing the data"""

import importlib
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, HERE + "/..")
trace = importlib.import_module("trace")
V = importlib.import_module("sim-modes_vectors")
FLOW = V.FLOW
SESSION = V.SESSION


def rig(t):
    """A race whose announcer can be made to speak."""
    make = trace.make_emu

    def without_speech(*a):
        e = make(*a)
        hook = e.hook
        e.hook = lambda at, fn, pop=0: None if at in (0x475D40, 0x475D60) else hook(at, fn, pop)
        e.real_hook = hook
        return e

    trace.make_emu = without_speech
    s = t.fresh()
    trace.make_emu = make
    s.e.hook = s.e.real_hook
    e = s.e
    if s._u(s.session + 0x4C) == 2:
        # two players keep the cars that they have in the snapshot, which the cameras follow
        s.race = lambda mode, humans=2, laps=3: e.wu32(s.flow + 0x30, mode) or e.wu32(s.flow + 0x10, laps)
    # stage and module of the user interface: only the stage is the race's
    e.hook(0x49C190, lambda e: e.wu32(s.flow + 0xBA0, e.reg("eax")))
    for a in (0x475930, 0x475950, 0x4722C0, 0x4722E0, 0x472A90, 0x42F180, 0x477C80, 0x477AB0, 0x477A90, 0x477B80):
        e.hook(a, lambda e: None)
    s.speaking = 0
    e.hook(0x475D60, lambda e: s.speaking)

    def silence(e):
        s.speaking = 0
        s.sounds.append("speech stop")
        return 0

    e.hook(0x475D40, silence)
    e.hook(0x51D5D0, lambda e: s.sounds.append(f"introduce {e.reg('eax'):x}"))
    # the end of the demo unloads the race and opens the start screen (0x49a37e)
    e.hook(0x49A2C0, lambda e: e.wu32(s.flow + 0xBA0, 0x18))
    s.director_session = s._u(SESSION)
    e.wu32(s.flow + 0xBA0, 0xF)
    e.wf32(0x8E3544, 1.0)
    return s


def call(s, function, **registers):
    return lambda: s.call(function, **registers)


def before_race(s, mode, humans, watch=0):
    e = s.e
    s.race(mode, humans)
    e.wu32(s.flow + 0xC10, 2)
    e.wu32(s._u(0x595260) + 8, watch)
    e.wu32(s._u(0x595260) + 12, 1)
    e.wu32(s.session + 0x60, 3)
    e.wf32(s.session + 0x78, 2.25)


def begin(t, make, humans=1):
    """The first ticks of a race and what may cut them short."""
    for mode in range(1, 12):
        s = make(t)
        before_race(s, mode, humans)
        t.step("enter", call(s, 0x49EDD0))
    for mode, humans_now, watch in ((1, humans, 1), (6, humans, 1), (6, humans, 2), (3, 0, 0)):
        s = make(t)
        before_race(s, mode, humans, watch)
        s.e.wu32(s.flow + 0x20, humans_now)
        t.step("enter", call(s, 0x49EDD0))
    for speaking, ticks in ((0, 1), (1, 60), (0, 170)):
        s = make(t)
        before_race(s, 1, humans)
        s.call(0x4EFEE0, eax=1)
        s.call(0x49EDD0)
        s.tick(ticks)
        s.speaking = speaking
        s.e.wf32(s.session + 0x78, 1.0)
        t.step("timer", call(s, 0x4EC900, eax=s.director_session), speaking=speaking)
        t.step("skip", call(s, 0x49EE70), speaking=speaking)
        t.step("timer", call(s, 0x4EC900, eax=s.director_session), speaking=s.speaking)
        s.speaking = 1
        t.step("timer", call(s, 0x4EC900, eax=s.director_session), speaking=1)
        s.speaking = 0
        t.step("timer", call(s, 0x4EC900, eax=s.director_session), speaking=0)


def stops(t, make, humans=1):
    for mode in (1, 2, 3, 5, 11):
        s = make(t)
        s.race(mode, humans)
        s.call(0x4EFEE0, eax=mode)
        s.order([2, 0, 1, 4, 3, 5][: len(s.data)] if len(s.data) == 6 else list(range(len(s.data))), 2)
        t.step("pause", call(s, 0x49EF30, eax=0))
        t.step("pause", call(s, 0x49EF30, eax=0))
        t.step("resume", call(s, 0x49F000))
        t.step("resume", call(s, 0x49F000))
        s.call(0x49EF30, eax=0)

        def end(s=s):
            s.call(0x49F050)
            s.call(0x4F0530)

        t.step("end", end)
        t.step("update", s.update)
        t.step("update", s.update)
        s = make(t)
        s.race(mode, humans)
        s.call(0x4EFEE0, eax=mode)
        s.call(0x49EF30, eax=0)
        t.step("restart", call(s, 0x4F01A0))
    # before GO, and under a replay
    for state, timer, watch in ((6, 2.25, 0), (6, 2.0, 0), (6, 0.0, 0), (3, 0.0, 1)):
        s = make(t)
        before_race(s, 1, humans, watch)
        s.call(0x4EFEE0, eax=1)
        if state == 6:
            s.call(0x49EDD0)
        s.e.wu32(s.flow + 0xC10, state)
        s.e.wf32(s.session + 0x78, timer)
        s.queue(5)
        t.step("update", s.update)


def demos(t, make):
    for mode in (1, 2, 3):
        s = make(t)
        s.race(mode, 0, 1)
        s.e.wu32(0x8D9780, 1)
        s.e.wu32(s.flow + 0xC10, 2)
        s.call(0x4EFEE0, eax=mode)
        for c in s.data:
            s.e.wu32(c + 0x1F4, 0)
        s.order(list(range(len(s.data))), 1)
        for i in (0, len(s.data) - 3):
            s.queue(8, s.grid[i])
            t.step("update", s.update)


def views(t, make, humans=1):
    """The HUD of all views with the cameras that a player may have; the drawing itself is left out."""
    for group in (1, 2, 3, 0xB, 0xC, 0xD, 0xF, 7):
        for extra in (0, 1, 2) if group == 3 else (0,):
            s = make(t)
            e = s.e
            s.race(2, humans)
            s.call(0x4EFEE0, eax=2)
            for p in range(humans):
                e.wu32(0x8E12C4 + 4 * p, 1)
                e.wf32(0x8E12E0 + 4 * p, 0.3 + 0.69 * p)
            for a, pop in {0x52C400: 0, 0x52C380: 0, 0x52C0E0: 0, 0x52FAF0: 0, 0x52C420: 0, 0x52D990: 0, 0x52BF90: 0, 0x52C270: 0, 0x52E390: 16, 0x52E4A0: 0, 0x52E950: 24, 0x52C6E0: 0, 0x52C730: 0, 0x52D2A0: 0}.items():
                e.hook(a, lambda e: None, pop=pop)
            session = s.director_session
            director = s.call(s._u(s._u(session) * 0x68 + 0x8DC9F4), eax=session, edx=5).eax
            while director:
                active = s.call(s._u(s._u(director) * 0x68 + 0x8DCA00), eax=director, edx=8).eax
                e.wu32(s._u(active + 4) + 0xAC, group)
                director = s.call(s._u(s._u(director) * 0x68 + 0x8DD964), eax=director, edx=5).eax
            if extra == 1:
                e.wu32(s._u(0x595260) + 12, 3)
            if extra == 2:
                e.wu32(0x8FA764, 1)
                e.wu32(0x8D9780, 1)
            t.step("views", call(s, 0x52BCD0), dt=e.ru32(0x8E3550))


def snapshot(path):
    V.SNAP = path
    init = V.Rig.__init__

    def clean(s):
        init(s)
        importlib.import_module("sim-modes_whole").clear_old_blocks(s, s._u(s.flow + 0x30))

    V.Rig.__init__ = clean


def main():
    if sys.argv[1] == "fuzz":
        _, _, snap, out, seed, rounds = sys.argv
        snapshot(snap)
        rng = random.Random(int(seed))
        t = V.Steps()
        for _ in range(int(rounds)):
            s = t.fresh()
            mode = rng.choice([1, 2, 3, 3, 5, 5, 11])
            humans = rng.choice([1, 1, 2]) if len(s.data) > 1 else 1
            if mode == V.DUEL:
                for c in s.cars():
                    s.place(c, rng.uniform(-0.1, 2.99), rng.uniform(-5, 5), rng.uniform(0, 90))
            kw = dict(flow=2, single=3) if rng.random() < 0.4 else {}
            V.lap_race(s, t, rng, mode, humans, 3 if mode in (3, 5) else rng.randint(1, 10), **kw)
    else:
        _, snap, out, *split = sys.argv
        snapshot(snap)
        t = V.Steps()
        begin(t, rig)
        stops(t, rig)
        demos(t, rig)
        views(t, rig)
        if split:
            t.dump.save(out + ".bin")
            V.DATA = ""
            t.save(out)
            snapshot(split[0])
            t, out = V.Steps(), out + "_split"
            begin(t, rig, 2)
            stops(t, rig, 2)
            views(t, rig, 2)
    V.DATA = ""
    t.save(out)
    print(len(t.steps), "steps")


if __name__ == "__main__":
    main()
