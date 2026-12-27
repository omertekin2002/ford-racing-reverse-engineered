#!/usr/bin/env python3
"""The announcer of the original on Windows while his lines end by themselves: rust/crates/fr3-audio/tests/data/audio-music_ends.json.
  ~/.local/share/fr3-tools/venv/bin/python audio-music_ends.py [OUT.json [SEED]]
The game's own code runs in the emulator (0x51d5d0, 0x475d40, 0x475d60, and 0x475da0 with 0x476270, which every step of the mixer calls). What it asks DirectMusic is answered as
music-speech-movies.md 3.5 says: `Stop` at T = max(now + 69 ms, E), then E = T + 60 ms; a segment starts at E. The messages lie in the queue of Microsoft's dmime.dll, whose own functions take
them out: 0x6732 CPerformance::GetNextPMsg every 10 ms, and 0x83b6 FlushMainEventQueues at each stop.
Written: sequences of [what, argument, calls, speaking]. What: `wait` (ms, then a step of the mixer), `say` (line), `quiet`. Calls: ["stop", ms until T] and ["play", ms until the start], both
only when something plays or is to play; "speaking" is 0x475d60 behind the call. With a SEED other sequences and more of them."""

import importlib
import json
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
V = importlib.import_module("audio-music_vectors")
W = importlib.import_module("audio-effects_windows")
OUT = os.path.join(HERE, "../../../rust/crates/fr3-audio/tests/data/audio-music_ends.json")
LINES = os.path.join(HERE, "../../../rust/crates/fr3-audio/tests/data/audio-music_calls.json")

W.FILES["dmime.dll"] = ("DE35843037000", "4e3eb9f71a32b17c32f455ab0e12ad3efda2ff59c224fb62385896b2daf11bf8")
MS = 10_000  # 100 ns
LATENCY, RESET, THREAD = 69 * MS, 60 * MS, 10 * MS
SEGEND, SEGABORT = 1, 4


class Queue:
    """The queues of a CPerformance. The first page of its memory is zero but for what is set here."""

    def __init__(s):
        d = s.d = W.Dll("dmime.dll")
        s.this = d.alloc(0x400)
        d.u.mem_write(s.this, bytes(0x400))
        table = d.alloc(0x200)
        d.u.mem_write(s.this, struct.pack("<I", table))
        # Time is music time here, so that nothing is rounded to 1/1536 s: MusicToReferenceTime, ReferenceToMusicTime, GetLatencyTime
        for slot, code in (
            (0x30, "8b4424088b4c240c8901c7410400000000c20c00"),
            (0x34, "8b4c24108b4424088901c21000"),
            (0x90, "c20800"),
        ):
            at = d.alloc(64)
            d.u.mem_write(at, bytes.fromhex(code))
            d.u.mem_write(table + slot, struct.pack("<I", at))
        nothing = d.alloc(64)
        d.u.mem_write(nothing, b"\xc3")
        d.u.mem_write(d.base + 0x31150, struct.pack("<I", nothing))  # check of indirect calls
        # stdcall imports: Enter- and LeaveCriticalSection
        for slot in (0x310B4, 0x310A0):
            at = d.alloc(64)
            d.u.mem_write(at, b"\xc2\x04\x00")
            d.u.mem_write(d.base + slot, struct.pack("<I", at))
        clock = d.alloc(64)
        s.now = d.alloc(64)
        # the master clock, IReferenceClock::GetTime
        d.u.mem_write(clock, bytes.fromhex("8b442408") + b"\x8b\x0d" + struct.pack("<I", s.now) + bytes.fromhex("8908c740040000000031c0c20800"))
        vtable, thing = d.alloc(64), d.alloc(64)
        d.u.mem_write(vtable + 0xC, struct.pack("<I", clock))
        d.u.mem_write(thing, struct.pack("<I", vtable))
        d.u.mem_write(s.this + 0x20, struct.pack("<I", thing))
        # SendBuffers, RecalcTempoMap, FreePMsg have nothing to do
        d.u.mem_write(d.base + 0x5B2E, b"\xc3")
        d.u.mem_write(d.base + 0xB1BA, b"\xc2\x0c\x00")
        d.u.mem_write(d.base + 0xBEB9, b"\xc2\x04\x00")

    def put(s, time, option):
        """A notification with the flags REFTIME and TOOL_ATTIME, as ProcessPMsg leaves it at first."""
        d = s.d
        m = d.alloc(0x80)
        d.u.mem_write(m, bytes(0x80))
        d.u.mem_write(m + 0x20, struct.pack("<Q", time))
        d.u.mem_write(m + 0x2C, struct.pack("<I", 0x11))
        d.u.mem_write(m + 0x40, struct.pack("<I", 3))
        d.u.mem_write(m + 0x60, struct.pack("<I", option))
        d.call(0x1B9C7, ecx=s.this + 0x124, args=(m,))

    def set_time(s, now):
        s.d.u.mem_write(s.now, struct.pack("<I", now))

    def next(s, now):
        """Option of the next message whose time has come."""
        s.set_time(now)
        m = s.d.call(0x6732, ecx=s.this)
        return s.d.words(m + 0x60)[0] if m else None

    def flush(s, time):
        s.d.call(0x83B6, ecx=s.this, args=(0, time, time, 0))


class Announcer(V.Sound):
    def __init__(s, lengths):
        super().__init__()
        s.lengths = lengths
        s.queue = Queue()
        s.now = 0
        s.thread = THREAD  # next pass of DirectMusic's thread
        s.earliest = 0
        s.line = None  # start and end
        s.box = []  # what GetNotificationPMsg will give
        e = s.e
        s.message = e.alloc(0x80)
        e.w(s.message + 0x38, e.r(0x596138, 16))
        e.wu32(s.message + 0x34, s.com({0: (3, "start")}))
        performance = e.ru32(e.ru32(0x590724))
        table = e.ru32(performance)
        for offset, arguments, method in (
            (0x10, 6, s.play),
            (0x14, 5, s.stop),
            (0x38, 3, lambda: 0 if s.speaks() else 1),
            (0x44, 2, lambda: 0),
            (0x54, 2, s.notification),
        ):
            code = e.alloc(16)
            e.w(code, b"\xc3" * 16)
            e.wu32(table + offset, code)
            e.hook(code, lambda e, method=method: method(), pop=4 * arguments)
        e.hook(0x541266, lambda e: 0, pop=8)

    def argument(s, i):
        return s.e.ru32(s.e.reg("esp") + 4 * i)

    def speaks(s):
        return s.line is not None and s.line[0] <= s.now < s.line[1]

    def stop(s):
        time = max(s.now + LATENCY, s.earliest)
        s.earliest = time + RESET
        s.queue.flush(time)
        if s.line and s.line[1] > s.now:
            s.log.append(["stop", None if time <= s.line[0] else (time - s.now) / MS])
        if s.line and s.line[1] > time:
            s.queue.put(time, SEGABORT)
        s.line = None
        return 0

    def play(s):
        length = s.lengths[s.segments[s.argument(2)]] * 10_000_000 // 1536
        s.line = (s.earliest, s.earliest + length)
        s.queue.put(s.line[0], 0)
        s.queue.put(s.line[1], SEGEND)
        s.log.append(["play", (s.line[0] - s.now) / MS])
        return 0

    def notification(s):
        if not s.box:
            return 1
        s.e.wu32(s.message + 0x48, s.box.pop(0))
        s.e.wu32(s.argument(2), s.message)
        return 0

    def wait(s, ms):
        s.now += round(ms * MS)
        while s.thread <= s.now:
            while (option := s.queue.next(s.thread)) is not None:
                s.box.append(option)
            s.thread += THREAD
        s.e.call(0x475DA0)


def sequence(lengths, seed, count):
    s = Announcer(lengths)
    e = s.e
    e.call(0x51D470)
    # the lines that are over soon
    paths = {}
    for line in range(1, 0xE2):
        s.log = []
        e.call(0x51D5D0, eax=line)
        paths[line] = s.segments[max(s.segments)]
    short = [x for x in paths if lengths[paths[x]] < 1536 * 1.2]
    s = Announcer(lengths)
    e = s.e
    e.call(0x51D470)
    e.wu32(e.ru32(0x590724) + 0x10, 0)  # until the first line nothing is stopped
    rng = random.Random(seed)
    out = []

    def do(what, argument=0):
        s.log = []
        if what == "wait":
            s.wait(argument)
        elif what == "say":
            e.wu32(e.ru32(0x590724) + 0x10, 1)
            if not out or all(x[0] != "say" for x in out):
                s.earliest = 0
            e.call(0x51D5D0, eax=argument)
        else:
            e.call(0x475D40)
        out.append([what, argument, s.log, e.call(0x475D60).eax])

    do("wait", 0.25)  # so that no time falls on a pass of the thread
    while len(out) < count:
        do("say", rng.choice(short))
        # to the end of the line, or near it, or into it
        aim = rng.choice(["end", "end", "end", "before", "middle"])
        end = s.line[1]
        if rng.random() < 0.8:
            do("wait", (end - s.now) // MS - rng.randint(80, 200))
        while s.line and s.now < end - (0 if aim == "end" else rng.uniform(0, 75) * MS if aim == "before" else (end - s.now) / 2 + 50 * MS):
            do("wait", rng.choice([8, 16, 17, 17, 17, 33, 50]))
        for _ in range(rng.choice([0, 0, 0, 0, 0, 1, 2, 8])):
            do("wait", rng.choice([8, 16, 17, 33]))
        if rng.random() < 0.1:
            do("quiet")
    return out


if __name__ == "__main__":
    with open(LINES) as f:
        lengths = json.load(f)["lines"]["lengths"]
    seeds = range(4) if len(sys.argv) < 3 else range(int(sys.argv[2]), int(sys.argv[2]) + 12)
    out = [sequence(lengths, seed, 900) for seed in seeds]
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(out, f, separators=(",", ":"))
    steps = [x for x in out for x in x]
    swallowed = sum(x[0] == "wait" and ["stop", None] in x[2] for x in steps)
    late = sum(x[0] == "say" and x[2][-1][1] > 129 for x in steps)
    print(len(steps), "calls,", sum(x[0] == "say" for x in steps), "lines,", swallowed, "swallowed,", late, "late")
