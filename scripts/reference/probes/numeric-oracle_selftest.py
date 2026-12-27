#!/usr/bin/env python3
"""Proves the rig: races in the live original (lockstep, scripted controls) against the emulator started from a snapshot at GO; every field of every car
on every tick must be bit-identical.   ~/.local/share/fr3-tools/venv/bin/python numeric-oracle_selftest.py N WORKDIR [case ...]
Traces stay in WORKDIR as CASE.json (live), snapshots (700 MB each) are deleted after the check (--keep keeps them)."""

import sys
import os
import json
import time
import shutil

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import trace as T
from navigate import Game

WEAVE = "0:t=1,100:s=0.35,140:s=-0.35,180:s=0,260:t=0;b=1,300:b=0;t=1;s=0.6,330:s=0;h=1,350:h=0;s=-0.5,400:s=0"
CASES = {  # name: (race arguments, ticks, script, frame-table index, start: go | intro)
    "japbf_racing": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2),
        600,
        WEAVE,
        13,
        "go",
    ),
    "japbf_racing_i1": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2),
        600,
        WEAVE,
        1,
        "go",
    ),
    "japbf_intro": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2),
        420,
        "0:t=1",
        13,
        "intro",
    ),
    "japbf_i23": (dict(track="JAPBF", car="COBRA", ai=5, laps=2), 300, WEAVE, 23, "go"),
    "pacaf_offroad": (
        dict(track="PACAF", car="F150", ai=5, laps=2, difficulty=3),
        900,
        WEAVE,
        13,
        "go",
    ),
    "oval_elimination": (
        dict(track="OVAL2F", car="FORD_GT", ai=5, laps=2, mode="ELIMINATION"),
        900,
        "0:t=1",
        13,
        "go",
    ),
    "drafting": (
        dict(track="OVAL1F", car="FORD_GT", ai=5, laps=2, mode="DRAFTING"),
        600,
        "0:t=1",
        13,
        "go",
    ),
    "duel": (
        dict(track="FUKUOKA", car="BOSS_302", ai=["GRAN_TORINO"], laps=2, mode="DUEL"),
        600,
        WEAVE,
        13,
        "go",
    ),
    "overtake": (
        dict(track="JAPAR", car="COBRA", ai=5, laps=2, mode="OVERTAKE"),
        600,
        "0:t=1",
        13,
        "go",
    ),
    "raceline": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2, mode="RACELINE"),
        600,
        WEAVE,
        13,
        "go",
    ),
    "relay": (
        dict(track="JAPBF", car="COBRA", ai=3, laps=3, mode="RELAY"),
        600,
        "0:t=1",
        13,
        "go",
    ),
    "boost": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2, mode="RACING_BOOST"),
        600,
        "0:t=1,60:n=1,120:n=0,300:n=1",
        13,
        "go",
    ),
    "skills": (
        dict(track="JAPBF", car="COBRA", ai=0, laps=1, mode="DRIVING_SKILLS"),
        600,
        WEAVE,
        13,
        "go",
    ),
    "seconds_out": (
        dict(track="JAPBF", car="COBRA", ai=0, laps=1, mode="SECONDS_OUT"),
        600,
        WEAVE,
        13,
        "go",
    ),
    "timeattack": (
        dict(track="JAPBF", car="COBRA", ai=0, laps=2, mode="TIMEATTACK"),
        600,
        WEAVE,
        13,
        "go",
    ),
    "split": (
        dict(track="JAPBF", car="COBRA", p2="FORD_GT", ai=2, laps=2, flow=3),
        400,
        "0:t=1",
        13,
        "go",
    ),
    "manual": (
        dict(track="JAPBF", car="COBRA", ai=5, laps=2, manual=True),
        600,
        "0:t=1,150:u=1,151:u=0,300:u=1,301:u=0,420:t=0;b=1,450:d=1,500:b=0;t=1",
        13,
        "go",
    ),
    "finish": (
        dict(track="OVAL1F", car="FORD_GT", ai=5, laps=1, difficulty=3),
        4500,
        "",
        13,
        "go",
    ),  # one lap, all AI: over the line, results, 200 ticks of outro
    "ice": (dict(track="ICEAF", car="F150", ai=5, laps=2), 900, WEAVE, 13, "go"),
    "town": (dict(track="DTOWN1F", car="COBRA", ai=5, laps=2), 900, WEAVE, 13, "go"),
    "beach": (
        dict(track="BEACH1F", car="BOSS_302", ai=5, laps=2),
        900,
        WEAVE,
        13,
        "go",
    ),
    "bayou": (dict(track="WATAF", car="F150", ai=5, laps=2), 900, WEAVE, 13, "go"),
    "all_ai": (
        dict(track="ENGAF", car="FORD_GT", ai=5, laps=2, difficulty=3),
        1800,
        "",
        13,
        "go",
    ),
}


def main():
    a = [x for x in sys.argv[1:] if x != "--keep"]
    n, w = int(a[0]), a[1]
    names = a[2:] or list(CASES)
    os.makedirs(w, exist_ok=True)
    bad = 0
    with Game(n) as g:
        g.unlock_all()
        for c in names:
            r, ticks, sc, ix, start = CASES[c]
            t0 = time.time()
            snap = f"{w}/snap_{c}"
            try:
                r = dict(r)
                g.scripted(False)
                g.w32(0x8FDC34, ix)
                g.race(r.pop("track"), **r)
                if start == "go":
                    g.wait_go()
                else:
                    g.skip_intro()
                g.snapshot(snap)
                hand = c in ("all_ai", "finish")
                tail = 200 if c == "finish" else None
                if hand:
                    g.handover()
                g.scripted()
                rows = T.rnd(T.run(g, ticks, T.script(sc), 1, None, g.step, tail=tail))
                meta = dict(
                    source="live",
                    case=c,
                    race={k: v for k, v in CASES[c][0].items()},
                    script=sc,
                    ticks=len(rows) - 1,
                    every=1,
                    cars=None,
                    index=ix,
                    handover=hand,
                    start=start,
                    fpcw=g.fpcw,
                )
                json.dump(dict(meta=meta, ticks=rows), open(f"{w}/{c}.json", "w"))
                t1 = time.time()
                s = T.Sim(snap, ix)
                if hand:
                    s.handover()
                e = []
                try:
                    T.run(s, len(rows) - 1, T.script(sc), 1, None, s.tick, e)
                except RuntimeError as x:
                    print("EMULATOR STOPPED", x)
                    bad += 1
                e = T.rnd(json.loads(json.dumps(e)))
                for r in (
                    rows + e
                ):  # after the end of the race the gameflow (not in the emulator) moves the stage on and its skipped pass leaves 1/30 in tick_dt until the next tick
                    if r["world"]["race_state"] == 1:
                        r["world"].pop("stage")
                        r["world"].pop("tick_dt")
                print(
                    f"== {c}: live {t1 - t0:.0f} s, emulator {time.time() - t1:.0f} s, end speed {[round(q['speed'], 1) for q in rows[-1]['cars']]} places {[q['place'] for q in rows[-1]['cars']]}",
                    flush=True,
                )
                bad += not T.diff(dict(ticks=rows), dict(ticks=e), show=6)
                del s
            except Exception as x:
                bad += 1
                print(f"== {c}: FAILED {x!r}", flush=True)
                if "crash" in str(x) or "assertion" in str(x):
                    shutil.copy(
                        g.dir + "/assert.png", f"{w}/{c}_assert.png"
                    ) if os.path.exists(g.dir + "/assert.png") else None
                    g.stop()
                    g.boot()
                    g.unlock_all()
            finally:
                if "--keep" not in sys.argv:
                    shutil.rmtree(snap, ignore_errors=True)
            sys.stdout.flush()
    print("FAILED" if bad else "ALL IDENTICAL", bad)
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
