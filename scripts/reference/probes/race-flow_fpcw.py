#!/usr/bin/env python3
"""Sample the x87 control word of the live original's threads:  race-flow_fpcw.py N [SAMPLES]"""

import sys
import os
import ctypes
import struct
import time
import collections

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

libc = ctypes.CDLL(None, use_errno=True)
libc.ptrace.argtypes = [ctypes.c_long, ctypes.c_long, ctypes.c_void_p, ctypes.c_void_p]
libc.ptrace.restype = ctypes.c_long


def cw(tid):
    if libc.ptrace(0x4206, tid, None, None) < 0:
        return None  # SEIZE
    libc.ptrace(0x4207, tid, None, None)  # INTERRUPT
    os.waitpid(tid, 0x40000000)
    b = ctypes.create_string_buffer(512)
    r = ctypes.create_string_buffer(27 * 8)
    libc.ptrace(14, tid, None, b)
    libc.ptrace(12, tid, None, r)  # GETFPREGS, GETREGS
    libc.ptrace(17, tid, None, None)  # DETACH
    return (
        struct.unpack_from("<H", b.raw, 0)[0],
        struct.unpack_from("<Q", r.raw, 16 * 8)[0],
        struct.unpack_from("<Q", r.raw, 17 * 8)[0],
    )


r = Ref(sys.argv[1])
p = r.pid()
c = collections.Counter()
main = p
for _k in range(int(sys.argv[2]) if len(sys.argv) > 2 else 200):
    v = cw(main)
    if v:
        c[
            (
                hex(v[0]),
                hex(v[2]),
                "fr3.exe" if 0x401000 <= v[1] < 0x916000 else "other",
            )
        ] += 1
    time.sleep(0.003)
print("control word, code segment, where:", c.most_common())
