#!/usr/bin/env python3
"""Markdown tables of docs/original/content-inventory.md from inv.json.full (content-inventory_dump.py, then content-inventory_assets.py)."""

import json
import sys

d = json.load(open(sys.argv[1]))
C, T = d["cars"], d["tracks"]
SF = "INVALID DIRT_ALASKA GRAVEL_ALASKA SNOW_ALASKA SNOW_DRIVEABLE_ALASKA STREAM_ALASKA TARMAC_ALASKA WOOD_ALASKA CONCRETE_ENGLAND DIRT_ENGLAND GRASS_ENGLAND GRASS_GRIPPY_ENGLAND GRAVEL_ENGLAND LEAVES_ENGLAND TARMAC_ENGLAND TARMAC_MOTORWAY_ENGLAND DIRT_JAPAN GRASS_JAPAN TARMAC_JAPAN CONCRETE_OVAL GRASS_OVAL KERB_OVAL SAND_OVAL TARMAC_OVAL DIRT_PACIFIC GRASS_LONG_PACIFIC GRASS_SHORT_PACIFIC SAND_PACIFIC SAND_WET_PACIFIC SEA_BED_PACIFIC SEA_SHORE_PACIFIC STREAM_FAST_PACIFIC STREAM_PACIFIC TARMAC_PACIFIC WOOD_PACIFIC CONCRETE GRASS GRAVEL PAVING STONE STREAM TARMAC WATERFALL WOOD UNKNOWN".split()
TR = ["INVALID", "OFFROAD", "OVAL", "ROAD"]


def esc(s):
    return str(s).replace("|", "\\|")


if sys.argv[2] == "tracks":
    k = {}
    print(
        "| # | track | loc p.s | shown name | icon | rev | terrain | default surface | head | files |\n|---|---|---|---|---|---|---|---|---|---|"
    )
    for t in T:
        i = k.get(t["loc"], 0)
        k[t["loc"]] = i + 1
        f = t["files"]
        x = " ".join(
            a
            for a, b in (
                ("FR2", f["fr2"]),
                ("cones", f["cones"]),
                ("sound", bool(t["sound"])),
                ("NO-CFG", not f["cfg"]),
            )
            if b
        )
        print(
            f"| {t['index']} | {t['name']} | {t['loc']} {i // 6 + 1}.{i % 6 + 1} | {esc(t['text'])} | {t['icon'] if t['icon'] != t['name'] else '='} | {t['reverse']} | {TR[t['terrain']]} | {SF[t['surface']]} | {t['headlights']} | {x} |"
        )
else:
    k = {}
    print(
        "| # | car | class p.s | shown name | short name | model folder | liveries in file order (letter:picture) | sp |\n|---|---|---|---|---|---|---|---|"
    )
    for c in C:
        i = k.get(c["cls"], 0)
        k[c["cls"]] = i + 1
        L = c["liveries"]
        if len({p for _, p in L}) == 1 and len(L) > 1:
            lv = " ".join(livery for livery, _ in L) + " :" + L[0][1]
        else:
            lv = " ".join(f"{livery}:{p}" for livery, p in L)
        lv = lv.replace("DEFAULT", "*")
        tc = "" if c["time_cls"] == c["cls"] else f" (time {c['time_cls']})"
        print(
            f"| {c['index']} | {c['name']} | {c['cls']} {i // 16 + 1}.{i % 16 + 1}{tc} | {esc(c['text'])} | {esc(c['short'])} | {c['folder']} | {lv} | {c['speech']} |"
        )
