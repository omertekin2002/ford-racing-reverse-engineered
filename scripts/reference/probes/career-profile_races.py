#!/usr/bin/env python3
"""Races of the live original with two players, mixed classes, other tracks and levels, cups and challenges, each from a known random seed: participants,
liveries, grid, AI table value and the numbers of the mode, before the first tick and again after a restart (stage 0x14); and the lap records of both
drivers of a split-screen race (0x4ec810).   career-profile_races.py N [NAME..]
Output: rust/crates/fr3-career/tests/data/career-profile_races.txt (all races) or the screen (chosen ones)"""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import GF, MODES, SES, Game

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
MIXED = ["CAPRI_1600_GT", "DEFEND", "FORD_GT", "FOCUS_AIR_FORCE", "MODEL_T"]
# (car, livery number) of the players: PERFORMANCE cars with the times of PERFORMANCE and of MODERN, as two players may choose them
A, C2, H = ("VISOS", 10), ("TICKFORD_TS50", 4), ("COBRA", 7)
FREE, SPLIT = dict(flow=2, fr_type=3), dict(flow=3)
# name: track, mode, laps, level, players, opponents, kind of game
RACES = dict(
    two_time=("OVAL1F", "TIMEATTACK", 3, 2, [A, C2], [], SPLIT),
    two_time_swapped=("OVAL1F", "TIMEATTACK", 5, 1, [C2, A], [], SPLIT),
    two_line=("ENGAF", "RACELINE", 2, 3, [A, C2], 4, dict(SPLIT, field=1)),
    two_line_swapped=("ENGAF", "RACELINE", 2, 1, [C2, A], 4, dict(SPLIT, field=2)),
    two_seconds=("JAPAF", "SECONDS_OUT", 1, 2, [A, C2], [], SPLIT),
    two_skills=("JAPBR", "DRIVING_SKILLS", 1, 3, [A, C2], [], SPLIT),
    two_records=("BAYAF", "RACING", 3, 1, [A, C2], 2, dict(SPLIT, field=1)),
    two_relay=("OVAL3", "RELAY", 3, 2, [A, C2], 0, dict(SPLIT, field=1)),
    overtake_mixed=("ENGAF", "OVERTAKE", 1, 3, [H], MIXED, FREE),
    drafting_mixed=("OVAL2", "DRAFTING", 1, 1, [H], MIXED, FREE),
    racing_mixed=("FUKUOKA", "RACING", 4, 2, [H], MIXED[:3], FREE),
    duel_mixed=("PACAF", "DUEL", 3, 3, [("DEFEND", 0)], MIXED, FREE),
    mix=("TMONZA", "ELIMINATION", 5, 3, [H], 5, dict(FREE, field=1)),
    match=("DESAF", "RACING_BOOST", 2, 1, [("EX", 1)], 3, dict(FREE, field=2)),
    relay=("ENGBR", "RELAY", 3, 2, [("MODEL_A", 4)], 3, dict(FREE, field=1)),
    time_jap=("JAPCF", "TIMEATTACK", 7, 3, [("SRP_BRONCO_66", 1)], [], FREE),
    skills=("OVAL2F", "DRIVING_SKILLS", 1, 1, [("RS200", 1)], [], FREE),
    seconds=("ENGCF", "SECONDS_OUT", 1, 3, [("SVT_THUNDER", 1)], [], FREE),
)


class Seeded(Game):
    seed = None

    def call(g, fn, *a, **k):
        if (
            fn == 0x49C190 and g.seed is not None
        ):  # the last call before the race is loaded
            g.w32(0x592620, g.seed)
        return super().call(fn, *a, **k)

    def chosen(g, track, mode, laps, difficulty, humans, ai, flow, fr_type=0, field=0):
        """A race as the menus leave it (0x49cd70, 0x49d6b0), then stage 0xd. ai: car names, or a number for 0x526350 with its kind of field."""
        g.leave_race()
        g.run()
        g.wait(lambda: g.stage == 0x18 and g.ui == 4, 30, "menu")
        g.freeze()
        g.setting(0x88, difficulty)
        gp = g._u(GF)
        g.call(0x49FCE0, flow)
        g.w32(gp + 0xB98, fr_type)
        q = gp + 0x48
        g.call(0x525B20, q)
        g.wr(q, track.encode().ljust(16, b"\0"))
        g.w32(q + 0x10, laps)
        g.w32(q + 0x30, MODES.index(mode))
        for i, (car, livery) in enumerate(humans):
            record = g.call(0x51F620, g.cstr(car), 2)[0]
            g.call(0x49C780, record - 0x20, i)
            e = g.call(0x525CA0, q, g.cstr(car), 5, i, (i,))[0]
            g.w32(e + 0x4C, livery)
            g.w32(
                gp + 0xC08 + 4 * i, livery
            )  # the ghost of TIMEATTACK looks here (0x49c710)
        if field:
            g.w32(0x592620, g.seed)
            g.call(0x526350, q, ai, field)
            g.seed = g._u(0x592620)
        else:
            for car in ai:
                g.call(0x525CA0, q, g.cstr(car), 1, 0xFFFFFFFF, (0,))
        g.call(0x526F50, q)
        g.call(0x4A5FF0)
        g.call(0x49C190, 0xD, 0, 2)
        g.call(0x49A7F0)
        g._loaded(True)


def look(g):
    """The race as it stands before its first tick."""
    r, u = g.rd, g._u

    def i(a):
        return struct.unpack("<i", r(a, 4))[0]

    f, s = u(GF), u(u(SES) + 4)
    people = []
    p = u(f + 0x44)
    while p:
        name = r(p, 64).split(b"\0")[0].decode()
        people.append(
            ":".join(
                [
                    name,
                    *(str(i(p + x)) for x in (0x44, 0x48, 0x4C, 0x50, 0x54, 0x58)),
                    f"{u(p + 0x5C):08x}",
                    f"{u(p + 0x60):08x}",
                ]
            )
        )
        p = u(p + 0x68)
    mode = u(f + 0x30)
    numbers = {
        4: (0x8E123C, 0x8E1244, 0x8E1248, 0x8E1228),
        6: (0x8E10A0,),
        7: (0x8E12A4,),
        9: (0x8E15B8, 0x8E15BC, 0x8E15C0, 0x8E15B0),
        10: (0x8E1398, 0x8E139C, 0x8E1394),
        11: (0x8E1620, 0x8E1614),
    }.get(mode, ())
    return [
        r(f, 16).split(b"\0")[0].decode(),
        *map(str, (mode, u(f + 0x10), u(s + 0x7C), u(f + 0x18), u(0x592620))),
        f"{u(s + 0x6C):08x}",
        f"{u(u(0x8F9E30) + 0x48):08x}",
        " ".join(people),
        " ".join(f"{u(a):08x}" for a in numbers),
    ]


def table(g, track):
    n = g._u(g._u(0x59522C) + 0x10)
    while g.rd(n + 0x21, 20).split(b"\0")[0].decode() != track:
        n = g._u(n + 0x10)
    return g.rd(g._u(n + 0x70), 800)


def main():
    out = []
    want = sys.argv[2:]
    with Seeded(int(sys.argv[1])) as g:

        def emit(name, seed, flow, extra=()):
            out.append("|".join([name, str(seed), flow, *look(g), *extra]))
            print(out[-1], flush=True)

        def restart():
            g.seed = 77
            g.call(0x49C190, 0x14, 0, 2)
            g.seed = None
            g.run()
            g.wait(lambda: g.race_state == 2, 30, "restart")
            g._loaded(True)

        for k, (name, (track, mode, laps, level, humans, ai, kind)) in enumerate(
            RACES.items()
        ):
            if want and name not in want:
                continue
            g.seed = seed = 1000003 * (k + 1)
            g.chosen(track, mode, laps, level, humans, ai, **kind)
            g.seed = None
            flow = "split" if kind["flow"] == 3 else "collection"
            chosen = " ".join(f"{c}:{x}" for c, x in humans)
            rivals = f"{kind['field']}:{ai}" if "field" in kind else " ".join(ai)
            emit(name, seed, flow, (chosen, rivals))
            if name == "two_records":
                before = table(g, track)
                s = g._u(SES)
                laps = (61.2345, 59.9999)
                for p, lap in enumerate(laps):
                    e = g._u(g._u(s + 4) + 0x1B4 + 4 * p)
                    g.wf(g._u(e + 4) + 0x1E8, lap)
                name16 = (
                    g.rd(0x8D9960 + g.profile * 0x1DC + 0x46, 64)
                    .decode("utf-16le")
                    .split("\0")[0]
                )
                g.call(0x4EC810, s)
                out.append(
                    "|".join(
                        [
                            "laps",
                            track,
                            name16,
                            *map(str, laps),
                            before.hex(),
                            table(g, track).hex(),
                        ]
                    )
                )
                print(out[-1][:80])
            restart()
            emit(name + " again", 77, flow, (chosen, rivals))
        if not want:
            g.unlock_all()
            for k, (cup, round) in enumerate(
                [(1, 1), (5, 2), (9, 3), (12, 4), (14, 5), (14, 6)]
            ):
                g.leave_race()
                g.seed = seed = 5000011 * (k + 1)
                g.cup_race(cup, round)
                g.seed = None
                emit(f"cup {cup} {round}", seed, "cup")
            for k, (file, level) in enumerate(
                [
                    ("OLD_1", 1),
                    ("EURO_3", 3),
                    ("HATCH_4", 2),
                    ("OPEN_3", 3),
                    ("BASE_2", 1),
                ]
            ):
                if not os.path.exists(f"{R}/game/DATA/ASCII/GAMEPLAY/{file}.DAT"):
                    print("no", file)
                    continue
                g.seed = seed = 7000003 * (k + 1)
                g.challenge(file, level)
                g.seed = None
                emit(f"file {file}", seed, "challenge")
    if not want:
        path = R + "/rust/crates/fr3-career/tests/data/career-profile_races.txt"
        open(path, "w").write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
