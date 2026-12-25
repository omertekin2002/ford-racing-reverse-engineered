#!/usr/bin/env python3
"""Test vectors for rust/crates/fr3-base: the vector, matrix, random, C library and text-number functions of fr3.exe run in the emulator on random inputs.
  ~/.local/share/fr3-tools/venv/bin/python base_vectors.py [ROWS] [OUT]     default 40 rows into rust/crates/fr3-base/tests/data/vectors.bin
File (zlib with a u32 size in front, the game's own wrapper): u32 functions; each: name[16], u32 rows, inputs, outputs (32-bit words); rows * (inputs + outputs) words.
A result left on the FPU stack is written as an f64 (two words). Then the texts of `texts`."""

import os
import random
import struct
import sys
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

e = Emu(None, fpcw=0x1E7F)
q = random.Random(5)
A, B, C, D, OUT = (e.alloc(256) for _ in range(5))


def f2u(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def u2f(x):
    return struct.unpack("<f", struct.pack("<I", x))[0]


def num():
    k = q.random()
    if k < 0.1:
        return float(q.randint(-3, 3))
    return u2f(f2u(q.uniform(-1, 1) * 10 ** q.uniform(-3, 4)))


def small(a):
    return lambda: u2f(f2u(q.uniform(-a, a)))


def unit():
    v = [q.gauss(0, 1) for _ in range(3)]
    n = sum(x * x for x in v) ** 0.5
    return [u2f(f2u(x / n)) for x in v]


def quat():
    v = [q.gauss(0, 1) for _ in range(4)]
    n = sum(x * x for x in v) ** 0.5
    return [u2f(f2u(x / n)) for x in v]


def rot():
    a = quat()
    wr(A, a, 4)
    e.call(0x42A8B0, eax=OUT, edx=A)
    return rd(OUT, 3)


def wr(p, v, w=3):
    """rows of w numbers into 16-byte cells"""
    for i in range(0, len(v), w):
        e.wf32(p + i // w * 16, *v[i : i + w], *([0.0] * (4 - w)))


def rd(p, n):
    return [x for i in range(n) for x in e.rf32(p + 16 * i, 3)]


def st0(r):
    return list(struct.unpack("<2I", struct.pack("<d", r.st0)))


def V(n=3, g=num):
    return lambda: [g() for _ in range(n)]


def fw(v):
    return [f2u(x) for x in v]


T = {}


def case(name, gen, run):
    T[name] = (gen, run)


def v_out(addr, two, stack=0):
    """out EAX, a EDX, b EBX, then `stack` numbers"""

    def run(v):
        wr(A, v[:3])
        k = 3
        if two:
            wr(B, v[3:6])
            k = 6
        e.wf32(OUT, 0.0, 0.0, 0.0, 0.0)
        e.call(addr, eax=OUT, edx=A, ebx=B, stack=[f2u(x) for x in v[k:]])
        return fw(rd(OUT, 1))

    return run


def s_out(addr):
    def run(v):
        wr(A, v[:3])
        wr(B, v[3:6]) if len(v) > 3 else None
        return st0(e.call(addr, eax=A, edx=B))

    return run


case("cross", V(6), v_out(0x42B950, 1))
case("unit", V(3), v_out(0x42B6D0, 0))
case("unit_fast", V(3), v_out(0x42B690, 0))
case("over", V(4), v_out(0x42B740, 0))
case("unit_len", V(4), v_out(0x42B770, 0))
case("dot", V(6), s_out(0x42B8F0))
case("dot_xz", V(6), s_out(0x42B910))
case("length", V(3), s_out(0x42B830))
case("length2", V(3), s_out(0x42B8C0))
case("distance", V(6), s_out(0x42BA30))
case("distance2", V(6), s_out(0x42BAC0))
case("distance_xz", V(6), s_out(0x42B9F0))
case("distance_xz2", V(6), s_out(0x42BA80))
case("lerp", lambda: V(6)() + [small(1)()], v_out(0x42B990, 1, 1))


def rotv(addr):
    def run(v):
        wr(B, v[:9])
        wr(A, v[9:12])
        e.call(addr, eax=OUT, edx=B, ebx=A)
        return fw(rd(OUT, 1))

    return run


case("rotate", lambda: rot() + V(3)(), rotv(0x42C510))
case("unrotate", lambda: rot() + V(3)(), rotv(0x42C6D0))


def mm(addr, rows):
    def run(v):
        n = rows * 3
        for p, x in ((A, v[:n]), (B, v[n : 2 * n])):
            wr(p, x)
            if rows == 4:
                e.wf32(p + 60, 1.0)
        e.call(addr, eax=OUT, edx=A, ebx=B)
        return fw(rd(OUT, rows))

    return run


case("mul3", lambda: rot() + rot(), mm(0x42A6F0, 3))
case("mul3t", lambda: rot() + rot(), mm(0x42A720, 3))
case("mul4", lambda: rot() + V(3)() + rot() + V(3)(), mm(0x42C880, 4))


def m_m(addr):
    def run(v):
        wr(OUT, v)
        wr(A, v)
        e.call(addr, eax=OUT, edx=A)
        return fw(rd(OUT, 3))

    return run


case("ortho", V(9), m_m(0x42A770))
case("inverse3", V(9), m_m(0x42C920))


def angles(addr, n, k, extra=0):
    def run(v):
        e.wf32(OUT, *[0.0] * 16)
        e.call(addr, eax=OUT, stack=[f2u(x) for x in v])
        return fw(rd(OUT, k))

    return run


case("angles", V(3, small(7)), angles(0x42A0C0, 3, 3))
case("angles_pos", lambda: V(3, small(7))() + V(3)(), angles(0x42A410, 6, 4))
case("yaw_pitch", V(2, small(7)), angles(0x42A1B0, 2, 3))
case("yaw", V(1, small(7)), angles(0x42A260, 1, 3))
case("vec_yaw", V(1, small(7)), angles(0x42B030, 1, 1))
case("vec_yaw_pitch", V(2, small(7)), angles(0x42AFE0, 2, 1))


def dir_roll(v):
    wr(A, v[:3])
    e.call(0x42CB50, eax=OUT, edx=A, stack=[f2u(v[3])])
    return fw(rd(OUT, 3))


case("direction", lambda: unit() + [small(3)()], dir_roll)


def up_heading(v):
    wr(A, v[:3])
    e.call(0x42A800, eax=OUT, edx=A, stack=[f2u(v[3])])
    return fw(rd(OUT, 3))


case("up_heading", lambda: unit() + [small(3)()], up_heading)


def axis(v):
    wr(A, v[:3])
    e.call(0x42CC40, eax=OUT, edx=A, stack=[f2u(v[3])])
    return fw(rd(OUT, 3))


case("axis_angle", lambda: unit() + [small(3)()], axis)


def yp(v):
    wr(A, v)
    e.call(0x42AEC0, eax=A, edx=OUT, ebx=OUT + 4)
    return fw(e.rf32(OUT, 2))


case("to_yaw_pitch", unit, yp)


def fromq(v):
    wr(A, v, 4)
    e.call(0x42A8B0, eax=OUT, edx=A)
    return fw(rd(OUT, 3))


case("from_quat", quat, fromq)


def toq(v):
    wr(A, v)
    e.call(0x42AA00, eax=OUT, edx=A)
    return fw(e.rf32(OUT, 4))


case("to_quat", rot, toq)


def slerp(v):
    wr(A, v[:4], 4)
    wr(B, v[4:8], 4)
    e.call(0x42B540, eax=OUT, edx=A, ebx=B, stack=[f2u(v[8])])
    return fw(e.rf32(OUT, 4))


def two_quats():
    a = quat()
    b = (
        quat()
        if q.random() < 0.6
        else [u2f(f2u(x + q.uniform(-1, 1) * 0.004)) for x in a]
    )
    return a + b + [abs(small(1)())]


case("slerp", two_quats, slerp)
case(
    "skew",
    V(3),
    lambda v: (wr(A, v), e.call(0x42CBB0, eax=OUT, edx=A), fw(rd(OUT, 3)))[2],
)


def cat3(v):
    for p, k in ((A, 0), (B, 3), (C, 6), (D, 9)):
        wr(p, v[k : k + 3])
    # out EAX, p0 EDX, p1 EBX, p2 ECX, p3 and t on the stack
    e.call(0x42B320, eax=OUT, edx=A, ebx=B, ecx=C, stack=[D, f2u(v[12])])
    return fw(rd(OUT, 1))


case("catmull3", lambda: V(12)() + [abs(small(1)())], cat3)


def cat1(v):
    e.call(0x42B210, eax=OUT, stack=[f2u(x) for x in v])
    return fw([e.rf32(OUT)])


case("catmull", lambda: V(4)() + [abs(small(1)())], cat1)
case("wrap01", V(1, small(5)), lambda v: st0(e.call(0x42B070, stack=[f2u(v[0])])))
case("frac", V(1, small(500)), lambda v: st0(e.call(0x42ACD0, stack=[f2u(v[0])])))


def clib(addr):
    """8-byte arguments on the stack, result on the FPU stack"""

    def run(v):
        w = [k for x in v for k in struct.unpack("<2I", struct.pack("<d", x))]
        return st0(e.call(addr, stack=w))

    return run


case("floor", V(1), clib(0x53415D))
case("ceil", V(1), clib(0x5343C4))
case("exp", V(1, small(60)), clib(0x53900C))
case("asin", V(1, small(1)), clib(0x53443B))
case("acos", V(1, small(1)), clib(0x534485))
case("atan", V(1), clib(0x5343A8))
case("atan2", V(2), clib(0x5343B4))
case("pow", lambda: [abs(num()) + 1e-3, small(4)()], clib(0x5342F9))
case("pow_whole", lambda: [num() or 1.0, float(q.randint(-9, 9))], clib(0x5342F9))


_text = {}


def _read(e):
    """0x4019b0, the character reader of the text files"""
    o = e.reg("eax")
    c = _text["s"][_text["p"] : _text["p"] + 1]
    _text["p"] += 1
    e.w(o, (c or b"\xff") + b"\0")
    return o if c else 0


def texts(n):
    """0x42d430 on number texts: zero-terminated text, then the f32"""
    e.hook(0x4019B0, _read)
    e.hook(0x401940, lambda e: _text.__setitem__("p", _text["p"] - 1) or 0)
    f = e.alloc(16)
    e.wu32(f, 0, 1)
    out = b""
    texts = [
        ".5",
        "-.5",
        "5.",
        "1e3",
        "+3.5",
        "0",
        "-0",
        "0.3",
        "1.75",
        "9.81",
        "0.00001",
        "  12.5",
    ]
    while len(texts) < n:
        s = "-" * (q.random() < 0.3) + str(q.randint(0, 10 ** q.randint(0, 6)))
        texts.append(
            s
            + (
                "." + "".join(q.choice("0123456789") for _ in range(q.randint(0, 9)))
                if q.random() < 0.8
                else ""
            )
        )
    for s in texts:
        _text.update(s=s.encode() + b" ", p=0)
        out += s.encode() + b"\0" + struct.pack("<f", e.call(0x42D430, eax=f).st0)
    return struct.pack("<I", len(texts)) + out


if __name__ == "__main__":
    rows = int(sys.argv[1]) if len(sys.argv) > 1 else 40
    out = (
        sys.argv[2]
        if len(sys.argv) > 2
        else R + "/rust/crates/fr3-base/tests/data/vectors.bin"
    )
    b = struct.pack("<I", len(T))
    for name, (gen, run) in T.items():
        t = []
        for _ in range(rows):
            v = [u2f(f2u(x)) for x in gen()]
            w = run(v)
            t += fw(v) + w
        b += struct.pack("<16s3I", name.encode(), rows, len(v), len(w)) + struct.pack(
            f"<{len(t)}I", *t
        )
    b += texts(25 * rows)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    open(out, "wb").write(struct.pack("<I", len(b)) + zlib.compress(b, 9))
    print(out, len(T), "functions,", rows, "rows,", os.path.getsize(out), "bytes")
