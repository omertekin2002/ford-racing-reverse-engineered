#!/usr/bin/env python3
"""Whole races of the ORIGINAL with their pictures, for the effects of fr3-sim (tests/sim-effects_whole.rs): the complete frame 0x49a6a0 with draw = 1 in the
emulator, on a Direct3D device that render-world_trace.py answers for.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-effects_whole.py live N [NAME ...]           snapshots of RACES before their first tick into artifacts/reference/work/sim-effects/NAME (700 MB each: delete them)
  $PY sim-effects_whole.py images OUTDIR [NAME[:TICKS] ...]    OUTDIR/NAME.bin: state "loaded", and states "N": after N ticks and the first half of the next picture,
                                                       the one place where the original has done to the state what the port has done at the end of a tick
  $PY sim-effects_whole.py thin FROM.bin TO.bin STATE ...     the same file with fewer states (the first one stays)
TICKS: every tick that is written, like 1,2,100-700/100."""

import importlib.util
import os
import struct
import sys
import zlib

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
WORK = R + "/artifacts/reference/work/sim-effects/"

# into the walls, off the road, back, sideways with the handbrake, backwards
WILD = "0:t=1,440:s=0.5,500:s=-0.6,560:s=0,620:s=1,720:s=-1;h=1,760:h=0,840:s=0.3,900:t=0;b=1;s=0,1080:b=0;t=1;s=-0.4,1200:s=0"
RACES = {
    "leaves": (
        dict(track="ENGAR", car="EXPLORER", mode="RACING", laps=2, ai=5, difficulty=3),
        WILD,
    ),
    "falls": (dict(track="JUNGC", car="BRONCO_66", mode="RACING", laps=2, ai=5), WILD),
    "flakes": (
        dict(track="ALASBR", car="RS200", mode="ELIMINATION", laps=2, ai=5),
        WILD,
    ),
    "chimneys": (
        dict(track="ALASCF", car="FOCUS_WRC", mode="DUEL", laps=2, ai=1),
        WILD,
    ),
    "mist": (
        dict(
            track="PACAR", car="GT90", p2="COBRA", mode="RACING", laps=2, ai=4, flow=3
        ),
        WILD,
    ),
    "smoke": (
        dict(track="JAPCR", car="SHELBY_GT500", mode="RACING_BOOST", laps=2, ai=5),
        WILD + ",1300:n=1",
    ),
    "streaks": (dict(track="OVAL1F", car="COBRA", mode="DRAFTING", laps=3, ai=5), WILD),
    "partners": (dict(challenge="OLD_2"), WILD),
    "town": (dict(track="NTOWN1F", car="66_GT40", mode="OVERTAKE", laps=2, ai=5), WILD),
    "alone": (dict(track="PACBR", car="F150", mode="TIMEATTACK", laps=2, ai=0), WILD),
    "slow": (
        dict(track="PACCF", car="EXPEDITION_98", mode="RACING", laps=2, ai=5),
        WILD,
    ),
    "fast": (dict(track="ENGCR", car="FORD_GT", mode="RACING", laps=2, ai=5), WILD),
}
RACES["out"] = (
    dict(track="OVAL1F", car="COBRA", mode="ELIMINATION", laps=2, ai=5),
    WILD,
)
RACES["burn"] = (
    dict(track="FLORC", car="MACH3", mode="RACING_BOOST", laps=2, ai=5),
    "0:t=1,700:n=1,760:s=0.4,800:s=0,1000:n=0",
)
RACES["wall"] = (
    dict(track="OVAL1F", car="FORD_GT", mode="RACING", laps=2, ai=5),
    "0:t=1,900:s=0.5,960:s=0,1020:s=0.3,1060:s=0",
)
RACES["posts"] = (
    dict(track="PACAR", car="F350", mode="RACING", laps=2, ai=5),
    "0:t=1,520:s=0.12,560:s=0,700:s=-0.12,760:s=0.12,820:s=0",
)
# the AI drives the player's car, so that a ghost shows its first lap in the second one
RACES["shade"] = (
    dict(track="OVAL2F", car="FORD_GT", mode="TIMEATTACK", laps=3, ai=0),
    "",
)
TAKEN_OVER = dict(shade=380)
# the car on place 1 of the grid is taken out of the picture, as one that is eliminated
RACES["gone"] = (dict(track="JAPBR", car="RS500", mode="RACING", laps=2, ai=3), WILD)
HIDDEN = dict(gone=(450, 1))
RACES["film"] = (dict(demo=True), "")
# rows of the frame table: two substeps in a tick, 120 Hz
ROWS = dict(slow=23, fast=1)
TICKS = "1,2,3,100-1500/100"


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


def device(sim):
    """A Direct3D device for the pictures. Its log is thrown away."""
    trace = load("render-world_trace")
    trace.Emu = lambda _: sim.e
    e = sim.e
    e.save = getattr(e, "save", lambda: None)
    memory = {"top": 0x90000000}
    sizes = {}

    def widen(t, a):
        """MultiByteToWideChar for the plain letters of the game's own texts."""
        _page, _flags, source, n, out, _room = a[:6]
        text = e.r(source, n if n < 1 << 31 else 4096)
        if n >= 1 << 31:
            text = text[: text.index(0) + 1]
        if out:
            e.w(out, b"".join(bytes((c, 0)) for c in text))
        return len(text), 6

    class Quiet(trace.Tracer):
        nvert = 0
        K = dict(
            trace.Tracer.K,
            XInputSetState=lambda t, a: (0, 2),
            MultiByteToWideChar=widen,
        )

        def w(self, s, sp=None):
            self.log[:] = [s]

        def fl(self, p, n):
            return ""

        def res(self, t, nm, a, sp, this):
            if nm == "Lock":
                need = a[1] + max(a[2], 4096)
                if sizes.get(this, 0) < need:
                    n = (need + 0x3FFFF) & ~0xFFFF
                    e.u.mem_map(memory["top"], n)
                    self.bufs[this], sizes[this] = memory["top"], n
                    memory["top"] += n
            return super().res(t, nm, a, sp, this)

    return Quiet(sim.snapshot, None, stack=False)


class Drawn:
    """trace.Sim that draws. `half`(sim) runs in each picture where the cars have their parts and light, before the views look for cars."""

    def __init__(self, snapshot, index=None):
        from trace import Sim

        self.sim = Sim(snapshot, index=index)
        self.sim.snapshot = snapshot
        self.device = device(self.sim)
        self.half = None
        self.sim.e.watch(0x515C50, lambda e: self.half and self.half())

    def tick(self):
        s = self.sim
        s.e.wu32(0x592C10, s.index)
        try:
            s.e.call(0x49A6A0, eax=1, edx=1, max_insn=0)
        except (RuntimeError, AssertionError) as x:
            raise RuntimeError(f"tick {s.n}: {s.failed or x}; {s.stack()}") from None
        s.n += 1

    def human(self):
        s = self.sim
        return next((c for c in s.cars() if s._u(c[2] + 0x11C) == 5), None)


def ticks(text):
    out = []
    for part in text.split(","):
        span, _, step = part.partition("/")
        a, _, b = span.partition("-")
        out += range(int(a), int(b or a) + 1, int(step or 1))
    return out


def live(n, names):
    from navigate import Game

    races = load("sim-core_races")
    with Game(n) as g:
        g.unlock_all()
        for name in names:
            races.start(g, RACES[name][0])
            print(name, g.snapshot(WORK + name), flush=True)


def images(out, names):
    os.makedirs(out, exist_ok=True)
    for name in names:
        name, _, when = name.partition(":")
        image(out, name, ticks(when or TICKS))


def image(out, name, wanted):
    from trace import script
    from world_dump import Dump

    ctl = script(RACES[name][1])
    g = Drawn(WORK + name, ROWS.get(name))
    # the lights of the track, to which a car in an area points
    u = g.sim.e.ru32
    shape = g.sim.call(0x438810, eax=u(0x894DB4)).eax
    lights = (u(shape + 0x38), (g.sim.rd(shape + 0x17, 1)[0] & 0x3F) * 0x5C)
    d = Dump(WORK + name, extra=[lights])
    d.state("loaded", g.sim.rd)

    def half():
        if g.sim.n in wanted:
            d.state(str(g.sim.n), g.sim.rd)

    g.half = half
    for i in range(max(wanted) + 1):
        if i == TAKEN_OVER.get(name):
            g.sim.handover()
        if i == HIDDEN.get(name, (None,))[0]:
            u = g.sim.e.ru32
            for _, _, data, *_ in g.sim.cars():
                if g.sim.rd(u(data + 0x78), 1)[0] == HIDDEN[name][1]:
                    flags = u(data + 0xC4) + 0x70
                    g.sim.e.wu32(flags, u(flags) & ~1)
        human = g.human()
        if human:
            g.sim.controls(human, **ctl(i))
        g.tick()
    d.save(f"{out}/{name}.bin")


def thin(source, target, wanted):
    """The states of world_dump.Dump.save, each of which holds what differs from the first."""
    data = zlib.decompress(open(source, "rb").read()[4:])

    def word(at):
        return struct.unpack_from("<I", data, at)[0]

    at, kept = 12, []
    for i in range(word(8)):
        start = at
        name = data[at + 4 : at + 4 + word(at)].decode()
        at += 4 + word(at)
        segments, at = word(at), at + 4
        for _ in range(segments):
            at += 8 + word(at + 4)
        if i == 0 or name in wanted:
            kept.append(data[start:at])
    out = data[:8] + struct.pack("<I", len(kept)) + b"".join(kept)
    with open(target, "wb") as f:
        f.write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
    print(target, len(kept), "states", os.path.getsize(target), "bytes")


def main():
    if len(sys.argv) < 3 or sys.argv[1] not in ("live", "images", "thin"):
        sys.exit(__doc__ + "\n" + "  ".join(RACES))
    if sys.argv[1] == "thin":
        return thin(sys.argv[2], sys.argv[3], sys.argv[4:])
    names = sys.argv[3:] or list(RACES)
    if sys.argv[1] == "live":
        live(int(sys.argv[2]), names)
    else:
        images(sys.argv[2], names)


if __name__ == "__main__":
    main()
