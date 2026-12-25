# run the ORIGINAL 0x534858 with the ORIGINAL grid comparator 0x526290 on n fake participants (segment push/pop replaced by same-size stack moves)
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

e = Emu(None)
W = e.u.mem_write
W(0x53485A, b"\x50")
W(0x53485B, b"\x50\x90")
W(0x53485D, b"\x50\x90")
W(0x534E31, b"\x58\x90")
W(0x534E33, b"\x58\x90")
W(0x534E35, b"\x58")


def run(names):
    ps = {}
    a = e.alloc(64)
    for i, n in enumerate(names):
        p = e.alloc(0x6C)
        W(p + 0x48, struct.pack("<I", 5 if n[0] == "P" else 1))
        ps[p] = n
        W(a + 4 * i, struct.pack("<I", p))
    e.call(0x534858, eax=a, edx=len(names), ebx=4, ecx=0x526290)
    return [ps[x] for x in struct.unpack("<%dI" % len(names), e.r(a, 4 * len(names)))]


for h in (1, 2):
    for n in range(h + 0, 7):
        order = ["A%d" % i for i in range(n - h, 0, -1)] + (
            ["P"] if h == 1 else ["P2", "P1"]
        )
        print(h, "human(s)", n, "cars: grid index 0.. =", run(order))
