#!/usr/bin/env python3
"""Replay docs/original/collision-vectors.json through collision_port.py (no emulator needed): the acceptance test a rebuild must pass."""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_port as P

D = os.path.dirname(os.path.abspath(__file__))

V = json.load(open(D + "/../../../docs/original/collision-vectors.json"))
dt = V["dt"]


def body(j):
    b = P.Body()
    b.world_spheres = None
    b.wall_rest = 0.0
    b.m = j["rows"]
    b.w = j["w_latched"]
    b.inv_i = j["inv_inertia_world"]
    b.ang_vel = None
    b.accel = j.get("accel")
    for k in "type ctrl mass inv_mass radius pos vel ang_mom cg_world cg_local box_min box_max spheres force torque wheel_touch wall_hit".split():
        setattr(b, k, j[k])
    return b


def same(b, o, tag):
    for k in ("pos", "vel", "ang_mom", "force", "torque") + (
        ("ang_vel",) if b.ang_vel else ()
    ):
        assert list(getattr(b, k)) == o[k], (tag, k, getattr(b, k), o[k])


for i, c in enumerate(V["wall"]):
    b = body(c["body"])
    P.car_walls(b, c["segments"], dt)
    same(b, c["out"], ("wall", i))
    assert b.wall_hit == c["out"]["wall_hit"]
for i, c in enumerate(V["pair"]):
    a, b = body(c["a"]), body(c["b"])
    P.pair(a, b, dt)
    same(a, c["out_a"], ("pair a", i))
    same(b, c["out_b"], ("pair b", i))
for i, c in enumerate(V["points"]):
    b = body(c["body"])
    P.body_points(
        b, [(p["offset"], p["ground"], p["normal"], p["mu"]) for p in c["points"]], dt
    )
    same(b, c["out"], ("points", i))
print(
    "all",
    sum(len(V[k]) for k in ("wall", "pair", "points")),
    "vectors reproduced bit for bit",
)
