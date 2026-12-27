#!/usr/bin/env python3
"""Walls, ground mesh, surfaces and movable props of every track as the running original has loaded them (tests/sim-collision_tracks.rs).
venv python sim-collision_tracks.py INSTANCE OUT.txt [TRACK...]     appends; tracks that are there already are left out. About 15 s a track.
One line a track, in the order in which one run of the game loaded them (the lap segments of a track with at most ten props are those of the last one that had more):
  TRACK new|on nx nz size x0 z0 | cells, crc of (column, row, walls, crc of the walls, ground parts, triangles in the tree, crc of the mesh and the tree) of each
  | default surface, crc of the surface of every texture | wall kind:material ... | end of each segment | props of each segment in list order (numbers of the update list)
  | a prop: body record,material,flags,first child,parent,next sibling,crc of its numbers;...
"new": the first track of a process. crc = CRC-32 (zlib). Floats are bit patterns."""

import os
import struct
import sys
import time
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game, names

CRASH = ("DTOWN3F", "DTOWN3R")


class Memory:
    """The heap does not move while the game stands still: whole pages are kept"""

    def __init__(s, g):
        s.g, s.pages = g, {}

    def r(s, a, n):
        out = b""
        while n:
            p, o = a >> 12, a & 0xFFF
            if p not in s.pages:
                s.pages[p] = s.g.rd(p << 12, 0x1000)
            part = s.pages[p][o : o + n]
            out += part
            a += len(part)
            n -= len(part)
        return out

    def u(s, a, n=1):
        v = struct.unpack(f"<{n}I", s.r(a, 4 * n))
        return v[0] if n == 1 else v


def model(m, handle):
    """0x438810"""
    return m.u(0x751B40 + (handle >> 8 & 15) * 0x118 + 0x1C) + (handle >> 16) * 0x5C


def bounds(m, handle):
    """0x43e360, as PropShape::of_model"""
    at = model(m, handle)
    a, b, c = struct.unpack("<3h", m.r(at + 2, 6))
    mesh = c or b or (m.u(at) >> 16 if a else m.u(m.u(at + 0x58)) >> 16)
    return m.r(m.u(0x751B40 + (handle >> 8 & 15) * 0x118 + 0x20) + mesh * 0x58 + 0x10, 24) + m.r(at + 0x48, 4)


def cells(m):
    rows, nx, nz = m.u(0x894D00), m.u(0x894D20), m.u(0x894D24)
    out, kinds = [], {}
    for iz in range(nz):
        for ix in range(nx):
            c = m.u(m.u(rows + 4 * iz) + 4 * ix)
            if not c or not m.u(c + 4):
                continue
            shape = model(m, m.u(m.u(c + 4) + 4))
            n, wall = 0, b""
            if m.r(shape + 0x17, 1)[0] & 0x40:
                n, p = m.u(m.u(shape + 0x24), 2)
                wall = m.r(p, 28 * n)
                kinds.update(dict.fromkeys(struct.unpack_from("<I", wall, 28 * i)[0] for i in range(n)))
                # the lower half of the kind is a handle that changes from track to track
                wall = b"".join(bytes(2) + wall[28 * i + 2 : 28 * i + 28] for i in range(n))
            t, d, parts, triangles = m.u(c + 0x34), b"", 0, 0
            if t:
                parts, arr, tris, nodes = m.u(t + 4), m.u(t + 0x10), m.u(t + 0x14), m.u(t + 0x18)
                d = []
                for i in range(parts):
                    part, vp, _, sp = m.u(arr + 16 * i, 4)
                    nv, ns = struct.unpack("<2H", m.r(part + 4, 4))
                    d += [m.r(part + 2, 2), m.r(vp, 12 * nv)]
                    for _ in range(ns):
                        k = struct.unpack("<H", m.r(sp, 2))[0]
                        d.append(m.r(sp + 2, 2 * k))
                        sp += 2 + 2 * k
                todo = [t + 0x2C]
                while todo:
                    k, f, *ch = struct.unpack("<6H", m.r(todo.pop(), 12))
                    d.append(struct.pack("<H", k))
                    triangles += k
                    for i in range(k):
                        part, at, strip = struct.unpack("<BB2xI", m.r(tris + 8 * (f + i), 8))
                        d.append(bytes([part]) + m.r(strip + 2 * at, 6))
                    todo += [nodes + 12 * x for x in ch if x != 0xFFFF][::-1]
                d = b"".join(d)
            out.append(struct.pack("<7I", ix, iz, n, zlib.crc32(wall), parts, triangles, zlib.crc32(d)))
    return nx, nz, out, kinds


def name(m, at):
    return m.r(at, 32).split(b"\0")[0].decode()


def props(m):
    order = []
    a = m.u(m.u(m.u(0x8DB740 + 36) + 4))
    while a:
        order.append(a)
        a = m.u(m.u(a + 4) + 4)
    number = {a: i for i, a in enumerate(order)}
    out = []
    for a in order:
        d = m.u(a + 4)
        numbers = b"".join(
            m.r(d + o, n)
            for o, n in [(0x14, 12), (0x24, 12), (0x34, 12), (0x44, 12), (0x64, 8), (0xB8, 20)]
            + [(0xDC, 12), (0xEC, 12), (0xFC, 12), (0xCC, 12)]
        )
        numbers += m.r(d + 0x12, 2) + bounds(m, m.u(d + 0x11C))
        family = [number.get(m.u(d + o), "-") for o in (0x7C, 0x84, 0x88)]
        out.append(",".join(map(str, [name(m, m.u(d + 0x124) + 1), name(m, m.u(d + 0x128)), m.r(d + 0xA8, 1)[0], *family, f"{zlib.crc32(numbers):x}"])))
    segments = []
    for i in range(10):
        s = m.u(m.u(0x8DB7A0 + 4 * i) + 4)
        chain, a = [], m.u(s)
        while a and a in number:
            chain.append(number[a])
            a = m.u(m.u(a + 4) + 0x94)
        segments.append(chain)
    return out, segments


def main():
    n, path, only = int(sys.argv[1]), sys.argv[2], sys.argv[3:]
    done = [line.split()[0] for line in open(path)] if os.path.exists(path) else []
    todo = [t for t in only or names("tracks") if t not in done and t not in CRASH]
    while todo:
        part, todo = todo[:25], todo[25:]
        with Game(n) as g:
            g.unlock_all()
            for i, track in enumerate(part):
                t0 = time.time()
                g.race(track, car="COBRA", mode="RACING", laps=2, ai=5)
                m = Memory(g)
                nx, nz, cell, kinds = cells(m)
                material = [f"{k >> 16}:{g.call(0x465300, eax=at)[0] & 0xFFFFFFFF}" for k, at in kind_places(m, kinds)]
                surfaces = m.u(0x8F2070, 256)
                every, segments = props(m)
                ends = [m.u(m.u(m.u(0x8DB7A0 + 4 * i) + 4) + 0x10) for i in range(10)]
                row = [
                    f"{track} {'on' if i else 'new'} {nx} {nz} " + " ".join(f"{x:x}" for x in m.u(0x894D38, 3)),
                    f"{len(cell)} {zlib.crc32(b''.join(cell)):x}",
                    f"{surfaces[255]} {zlib.crc32(bytes(surfaces)):x}",
                    " ".join(sorted(material)),
                    " ".join(f"{x:x}" for x in ends),
                    " ".join(",".join(map(str, s)) or "-" for s in segments),
                    ";".join(every),
                ]
                with open(path, "a") as f:
                    print("|".join(row), file=f)
                print(track, len(cell), "cells", len(every), "props", f"{time.time() - t0:.1f} s", flush=True)


def kind_places(m, kinds):
    """a wall record of each kind"""
    rows, nx, nz = m.u(0x894D00), m.u(0x894D20), m.u(0x894D24)
    left, out = set(kinds), []
    for iz in range(nz):
        for ix in range(nx):
            c = m.u(m.u(rows + 4 * iz) + 4 * ix)
            if not left:
                return out
            if not c or not m.u(c + 4):
                continue
            shape = model(m, m.u(m.u(c + 4) + 4))
            if m.r(shape + 0x17, 1)[0] & 0x40:
                n, p = m.u(m.u(shape + 0x24), 2)
                for i in range(n):
                    k = m.u(p + 28 * i)
                    if k in left:
                        left.discard(k)
                        out.append((k, p + 28 * i))
    return out


if __name__ == "__main__":
    main()
