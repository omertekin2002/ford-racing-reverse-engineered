#!/usr/bin/env python3
"""Loads every track of TRACKS.DAT in the live original with six cars and keeps its track line and grid.
sim-track_tracks.py INSTANCE OUTDIR [TRACK...]     OUTDIR/<TRACK>.pkl; tracks that are there already are left out. About 10 s a track.
sim-track_tracks.py INSTANCE OUTDIR modes          OUTDIR/../modes.txt: start progress and lateral of every car in every mode and with two humans
sim-track_tracks.py INSTANCE OUTDIR ghost          OUTDIR/../ghost: a snapshot of a TIMEATTACK race at GO (700 MB)
sim-track_tracks.py INSTANCE OUTDIR grid           OUTDIR/../grid.pkl: 0x4dea40 for the six places of every dumped track, on the real processor (the emulator's cosine of
                                                   an angle below 1e-8 is 1, the processor's is a little less and its store truncates)
DTOWN3F and DTOWN3R crash the original (content-inventory.md 9): their line files are loaded while DTOWN2F is on, so with the heights of its ground."""

import os
import pickle
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import GF, Game, names

VECTORS = (0x00, 0x04, 0x08)
NUMBERS = (0x24, 0x28, 0x2C, 0x30, 0x34)


def line(g):
    """The struct behind [0x8f9e30] and its rows by offset."""
    t = g._u(0x8F9E30)
    n = g._u(t + 0x94)
    rows = {o: g.rd(g._u(t + o), 16 * n) for o in VECTORS}
    rows |= {o: g.rd(g._u(t + o), 4 * n) for o in NUMBERS}
    return dict(struct=g.rd(t, 0xAC), n=n, rows=rows)


def participants(g):
    p = g._u(g._u(GF) + 0x44)
    out = []
    while p:
        b = g.rd(p, 0x6C)
        out.append(
            dict(
                car=b[:64].split(b"\0")[0].decode(),
                index=struct.unpack_from("<i", b, 0x58)[0],
                start=struct.unpack_from("<I", b, 0x5C)[0],
                lateral=struct.unpack_from("<f", b, 0x60)[0],
            )
        )
        p = struct.unpack_from("<I", b, 0x68)[0]
    return out


CRASH = {"DTOWN3F": "DTOWN2F", "DTOWN3R": "DTOWN2F"}
MODES = "RACING RACING_BOOST ELIMINATION OVERTAKE DUEL DRAFTING RACELINE RELAY DRIVING_SKILLS SECONDS_OUT TIMEATTACK"


def save(out, d):
    with open(f"{out}/{d['track']}.tmp", "wb") as f:
        pickle.dump(d, f)
    os.rename(f"{out}/{d['track']}.tmp", f"{out}/{d['track']}.pkl")


def modes(n, out):
    with Game(n) as g, open(f"{out}/../modes.txt", "w") as f:
        g.unlock_all()
        races = [(t, m, None, None) for t in ("JAPBF", "FLORB") for m in MODES.split()]
        races += [("JAPCF", "TIMEATTACK", None, 0)]
        races += [
            (t, "RACING", "SHELBY_GT500", ai)
            for t in ("JAPBF", "FLORB")
            for ai in (0, 1, 2, 4)
        ]
        races += [
            ("JAPBF", "DUEL", "SHELBY_GT500", 0),
            ("JAPBF", "RACING", None, 0),
            ("JAPBF", "RACING", None, 1),
            ("JAPBF", "RACING", None, 3),
        ]
        for track, mode, second, ai in races:
            if ai is None:
                ai = {
                    "RELAY": 3,
                    "DRIVING_SKILLS": 0,
                    "SECONDS_OUT": 0,
                    "TIMEATTACK": 0,
                }.get(mode, 5)
            g.race(
                track, car="COBRA", mode=mode, ai=ai, p2=second, flow=3 if second else 1
            )
            row = " ".join(
                f"{p['start']:x},{p['lateral']:g}"
                for p in sorted(participants(g), key=lambda p: p["index"])
            )
            print(track, mode, 2 if second else 1, row, file=f, flush=True)


def ghost(n, out):
    with Game(n) as g:
        g.unlock_all()
        g.race("JAPBF", car="COBRA", mode="TIMEATTACK", laps=5, ai=0)
        g.wait_go()
        g.snapshot(f"{out}/../ghost")


def grid(n, out):
    """Every dumped line is written over that of the longest track, whose rows have room for it."""
    lines = {t: pickle.load(open(f"{out}/{t}.pkl", "rb")) for t in names("tracks")}
    longest = max(
        (d for d in lines.values() if d["entrants"]), key=lambda d: d["line"]["n"]
    )["track"]
    done = {}
    with Game(n) as g:
        g.unlock_all()
        g.race(longest, car="COBRA", mode="RACING", ai=5)
        at, car = g._u(0x8F9E30), g.cars()[0]
        rows = {o: g._u(at + o) for o in VECTORS + NUMBERS}
        for track, d in lines.items():
            for o, b in d["line"]["rows"].items():
                g.wr(rows[o], b)
            head = bytearray(d["line"]["struct"])
            for o, p in rows.items():
                head[o : o + 4] = struct.pack("<I", p)
            g.wr(at, bytes(head))
            fr2 = os.path.exists(f"{g.game}/3DDATA/TRACKS/{track}/FR2PORT.TXT")
            places = []
            for k in range(6):
                if d["entrants"]:
                    p = next(p for p in d["entrants"] if p["index"] == k)
                    start, lateral = p["start"], p["lateral"]
                else:
                    metres = -((5 - k) * 15 + 20) if fr2 else -((5 - k) * 20 + 10)
                    length = struct.unpack_from("<f", head, 0x48)[0]
                    x = metres / length
                    start = struct.unpack("<I", struct.pack("<f", x))[0]
                    if abs(struct.unpack("<f", struct.pack("<f", x))[0]) > abs(x):
                        start -= 1
                    lateral = 2.5 if k % 2 else -2.5
                g.call(
                    0x4DEA40,
                    g._u(car[1] + 0xC),
                    stack=[start, struct.unpack("<I", struct.pack("<f", lateral))[0]],
                )
                b = g.rd(car[2], 0x10C)
                u = struct.unpack_from("<67I", b)
                cells = [
                    u[(o + 4 * i) // 4]
                    for o in (0x14, 0x24, 0x34, 0x44)
                    for i in range(3)
                ]
                places.append(
                    [
                        start,
                        lateral,
                        *u[0x64 // 4 : 0x74 // 4],
                        u[4] >> 16,
                        u[0x100 // 4],
                        u[0x104 // 4],
                        *cells,
                    ]
                )
            done[track] = places
    with open(f"{out}/../grid.pkl", "wb") as f:
        pickle.dump(done, f)
    print(len(done), "tracks", longest)


def main():
    n, out, only = int(sys.argv[1]), sys.argv[2], sys.argv[3:]
    os.makedirs(out, exist_ok=True)
    if only and only[0] in ("modes", "ghost", "grid"):
        return globals()[only[0]](n, out)
    todo = [t for t in only or names("tracks") if not os.path.exists(f"{out}/{t}.pkl")]
    while todo:
        # a fresh process every 25 tracks, so that one crash costs little
        part, todo = todo[:25], todo[25:]
        with Game(n) as g:
            g.unlock_all()
            for track in part:
                t0 = time.time()
                d = dict(track=track, ground=CRASH.get(track, track))
                g.race(d["ground"], car="COBRA", mode="RACING", laps=2, ai=5)
                if track in CRASH:
                    g.call(0x5283C0, g.cstr(track))
                    d["cars"] = d["entrants"] = []
                else:
                    d["entrants"] = participants(g)
                    d["cars"] = [g.rd(c[2], 0x34C) for c in g.cars()]
                d["line"] = line(g)
                save(out, d)
                print(track, d["line"]["n"], f"{time.time() - t0:.1f} s", flush=True)


if __name__ == "__main__":
    main()
