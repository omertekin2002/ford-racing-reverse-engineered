#!/usr/bin/env python3
"""The special modes for the picture test of whole races (pictures-standard_live.py, rust/crates/fr3-play/tests/race_pictures.rs): the port makes the race from the
files, drives it with the same controls and draws every step itself, messages and animations included.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY pictures-special_live.py N OUTDIR [--size 640x480] [NAME ...]      NAME of SCENES, all without one; as pictures-standard_live.py, also `list` and `keep`
A name with _half: cars and cameras stand between two ticks. The pilot of sim-modes-special_whole.py drives."""

import importlib.util
import os

H = os.path.dirname(os.path.abspath(__file__))


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


live, whole = load("pictures-standard_live"), load("sim-modes-special_whole")
races = live.races
SPLIT = dict(flow=3)


def scene(track, car, mode, style="special", half=False, **more):
    out = live.scene(track, car, mode, style, **more)
    return dict(out, part=0.5, early=list(range(6))) if half else out


def relay(file, shots, half=False, **more):
    """A challenge: the cars stand in its race file."""
    return dict(scene("JAPBF", "COBRA", "RELAY", half=half, shots=shots, file=file, flow=2, fr_type=2, **more))


def jumps(first, every, last, laps):
    """Player 1 comes past his rivals without touching them."""
    return [[t, "place", 0, laps, 9.0, 40.0] for t in range(first, last, every)]


def change(*cars):
    """A change of cars opens 30 s after the last, before the line; the pilot needs too long to come there and to stay behind his partner."""
    return [[1840, "to", i, 0.9] for i in cars] + [[4000, "to", i, 1.9] for i in cars]


def ends(t):
    """Over the last line."""
    return [[t, "to", 0, 0.984375]]


LATE = (*range(30, 1500, 400), 1790, *range(1850, 2700, 45), *range(3900, 4700, 80))
SCENES = dict(
    # praise and time for 4, 8, .. clean overtakes, and the race is won
    ot_win=scene("BEACH3F", "FORD_GT", "OVERTAKE", level=1, ticks=2600, units=1, events=jumps(61, 130, 2600, 0.0625), shots=range(20, 2601, 45)),
    ot=scene("NTOWN2F", "COBRA", "OVERTAKE", ticks=900),
    ot_half=scene("SANTA1F", "MUSTANG_2005", "OVERTAKE", half=True, camera=1, ticks=500),
    dr=scene("OVAL3", "INDIGO", "DRAFTING", "special_win", level=1, ticks=2400, shots=range(20, 2401, 85)),
    dr_half=scene("WATCF", "EQUATOR", "DRAFTING", half=True, units=1, ticks=500, camera=2),
    rl=scene("NTOWN1F", "MUSTANG_GTR", "RACELINE", level=1, ticks=700, whole=True),
    rl_half=scene("DESB", "BRONCO_66", "RACELINE", half=True, level=3, camera=1, ticks=500),
    re=relay("HATCH_2", LATE, ticks=4700, events=change(0)),
    re_half=relay("OLD_2", LATE, ticks=2700, half=True, units=1, events=change(0)),
    sk=scene("BAYAF", "F150", "DRIVING_SKILLS", ai=0, laps=1, ticks=900),
    sk_end=scene("WATBF", "GT90", "DRIVING_SKILLS", "special_win", ai=0, laps=1, ticks=700, events=ends(420)),
    se_end=scene("THOCKEN2", "GT70", "SECONDS_OUT", "special_win", ai=0, laps=1, ticks=700, events=ends(420)),
    sk_half=scene("ICECR", "FOCUS_WRC", "DRIVING_SKILLS", half=True, ai=0, laps=1, camera=1, ticks=500),
    se=scene("PACBF", "RANGER", "SECONDS_OUT", ai=0, laps=1, ticks=900, units=1),
    se_half=scene("HWOOD1F", "MUSTANG_2005", "SECONDS_OUT", half=True, ai=0, laps=1, ticks=500),
    ot_split=scene("TMONZA", "FORD_GT", "OVERTAKE", ticks=600, ai=4, p2="COBRA", **SPLIT),
    ot_split_near=scene("TMONZA", "FORD_GT", "OVERTAKE", ticks=125, ai=4, p2="COBRA", shots=range(56, 125), **SPLIT),
    dr_split=scene("OVAL3", "GT90", "DRAFTING", "special_win", level=1, ticks=900, ai=4, p2="INDIGO", **SPLIT),
    rl_split=scene("SUN1F", "FALCON_XR8", "RACELINE", level=1, ticks=500, ai=4, p2="LIGHTNING_SVT", whole=True, **SPLIT),
    re_split=scene("OVAL2F", "COBRA_1999", "RELAY", shots=LATE, ticks=2700, laps=3, ai=0, p2="RS200", events=change(0, 1), text=["COBRA_1999", "RS200"], **SPLIT),
    re_split_half=scene("BEACH1F", "GT70", "RELAY", half=True, shots=LATE, ticks=2700, laps=3, ai=0, p2="F150", events=change(0, 1), text=["GT70", "F150"], **SPLIT),
    sk_split=scene("DTOWN2F", "FOCUS_SVT", "DRIVING_SKILLS", ai=0, laps=1, ticks=700, p2="F150", **SPLIT),
    se_split=scene("RIVER1F", "FR100", "SECONDS_OUT", ai=0, laps=1, ticks=700, p2="RANGER", units=1, **SPLIT),
    race_split=scene("ALASCF", "PUMA_RALLY", "RACING", "wild", ticks=500, ai=4, p2="F250SD", camera=2, **SPLIT),
    boost_split_half=scene("TROCK", "SHELBY_GR1", "RACING_BOOST", "boost", half=True, ticks=500, ai=4, p2="GT90", **SPLIT),
    intro_half=scene("FLORA", "SUPERCHIEF", "SECONDS_OUT", half=True, ai=0, laps=1, ticks=40, intro=True),
)

for s in SCENES.values():
    if "text" in s["race"]:
        with open(whole.relay_file(s["race"]["track"], *s["race"]["text"]) + ".DAT") as f:
            s["race"]["text"] = f.read()

standard, start = races.Pilot, races.start


class Pilot(whole.Pilot):
    def __init__(p, s, index, style, seed):
        s.grid = [s._u(c[1] + 0xC) for c in s.cars()]
        s.data = [s._u(c + 4) for c in s.grid]
        mode = s._u(s._u(whole.FLOW) + 0x30)
        s.tokens = whole.tokens(s) if mode == whole.SECONDS else []
        super().__init__(s, mode, seed, style.endswith("_win"))
        p.index = index

    def drive(p, t):
        return (*super().drive(p.index), 0)


def pilot(s, index, style, seed):
    if s._u(s._u(whole.FLOW) + 0x30) == whole.OVERTAKE:
        s.wr(0x531E70, b"\x55")  # only the banner before the HUD exists crashes the game
    return (Pilot if style.startswith("special") else standard)(s, index, style, seed)


def begin(g, spec):
    race = dict(spec["race"])
    text = race.pop("text", None)
    if text:
        from navigate import DATA

        path = whole.WORK + f"relay_{os.getpid()}"
        os.makedirs(whole.WORK, exist_ok=True)
        with open(path + ".DAT", "w", newline="\r\n") as f:
            f.write(text)
        race["file"] = os.path.relpath(path, DATA + "/GAMEPLAY")
    if race.get("p2") and race["mode"] == "OVERTAKE":
        g.patch(0x531E70, b"\xc3", g.rd(0x531E70, 1))
    start(g, dict(spec, race=race))
    if text:
        os.remove(path + ".DAT")


def happen(x, numbers, event):
    if event[1] == "to":  # by so many 64ths of a lap that player INDEX has gone this many laps
        i = races.humans(x)[event[2]][0]
        laps = round((event[3] - x._f(numbers.cars[i][3] + 0x64)) * 64) / 64
        event[1:] = ["place", i, laps, 0.0, 40.0]
    happened(x, numbers, event)


happened = races.happen
races.Pilot, races.start, races.happen = pilot, begin, happen
live.SCENES = SCENES

if __name__ == "__main__":
    live.main()
