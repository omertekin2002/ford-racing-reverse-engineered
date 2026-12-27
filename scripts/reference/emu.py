#!/usr/bin/env python3
"""Call ORIGINAL fr3.exe functions offline (Unicorn, x87 included) on a memory snapshot from `fr3ref.py snapshot`.
Run with ~/.local/share/fr3-tools/venv/bin/python (unicorn, capstone, numpy, pillow installed).

  from emu import Emu
  e = Emu('/path/snapshot')            # or Emu(None): just the exe image (static data, zero .bss)
  p = e.alloc(64); e.wf32(p, 1.0, 2.0, 3.0)
  r = e.call(0x4a0000, eax=p, edx=5, ebx=0, ecx=0, stack=[e.f(0.5), 7])   # Watcom ABI; stack args left-to-right as pushed LAST..FIRST => stack[0] is at [ESP+4]
  r.eax, r.edx, r.st0 ; e.rf32(p, 3) ; e.save()/e.restore() to rewind all memory
  e.hook(0x401234, lambda e: 0)        # replace a function: return value goes to EAX, args in e.reg('eax') ...
  e.trace = True                       # prints every call target
fpcw: the game runs at 0x1e7f (53-bit precision, truncation toward zero; read live), which is the default here.
"""

import json
import struct
import os
from collections import namedtuple
import unicorn.x86_const as x86_const
from unicorn import (
    UC_ARCH_X86,
    UC_HOOK_BLOCK,
    UC_HOOK_MEM_UNMAPPED,
    UC_HOOK_MEM_WRITE,
    UC_MODE_32,
    UC_PROT_ALL,
    Uc,
    UcError,
)
from unicorn.x86_const import (
    UC_X86_REG_EAX,
    UC_X86_REG_EBP,
    UC_X86_REG_EBX,
    UC_X86_REG_ECX,
    UC_X86_REG_EDX,
    UC_X86_REG_EIP,
    UC_X86_REG_ESP,
    UC_X86_REG_FP0,
    UC_X86_REG_FPCW,
    UC_X86_REG_FPSW,
    UC_X86_REG_FPTAG,
)


R = namedtuple("R", "eax edx ebx ecx st0")
EXE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../game/fr3.exe")


class Emu:
    def __init__(self, snap=None, fpcw=0x1E7F):
        u = self.u = Uc(UC_ARCH_X86, UC_MODE_32)
        self.fpcw = fpcw
        self.trace = False
        self.hooks = {}
        self.pages = {}
        import mmap
        import ctypes

        self.maps = []
        if snap:  # copy-on-write maps of the snapshot files: cheap in RAM, never modifies them
            for a, n, _perm in json.load(open(snap + "/index.json")):
                with open(f"{snap}/{a:08x}", "rb") as f:
                    m = mmap.mmap(f.fileno(), n, access=mmap.ACCESS_COPY)
                self.maps.append(m)
                u.mem_map_ptr(
                    a, n, UC_PROT_ALL, ctypes.addressof(ctypes.c_char.from_buffer(m))
                )
        else:
            b = open(EXE, "rb").read()
            img = bytearray(0x516000)
            for v, o, s in [
                (0x401000, 0x400, 0x140600),
                (0x542000, 0x140A00, 0x1400),
                (0x544000, 0x141E00, 0x57800),
                (0x8FE000, 0x199600, 0x16800),
            ]:
                img[v - 0x400000 : v - 0x400000 + s] = b[o : o + s]
            u.mem_map(0x400000, 0x516000)
            u.mem_write(0x400000, bytes(img))
        self.base = 0xE0000000
        u.mem_map(self.base, 0x2000000)
        self.heap = self.base
        self.sp = self.base + 0x1FF0000
        self.stop = self.base + 0x1FFF000
        u.mem_write(self.stop, b"\xf4" * 16)
        self.dirty = None
        self.blocks = u.hook_add(UC_HOOK_BLOCK, self._block)
        u.hook_add(UC_HOOK_MEM_UNMAPPED, self._bad)
        self.writes = u.hook_add(UC_HOOK_MEM_WRITE, self._wr)

    def _wr(self, u, acc, a, n, v, _):
        if self.dirty is not None:
            for p in {a & ~4095, (a + n - 1) & ~4095}:
                if p not in self.dirty:
                    self.dirty[p] = bytes(u.mem_read(p, 4096))

    def _bad(self, u, acc, a, n, v, _):
        self.err = f"unmapped access {a:#x} at eip {u.reg_read(UC_X86_REG_EIP):#x}"
        return False

    def _block(self, u, a, n, _):
        if self.trace:
            print(f"{a:08x}")
        h = self.hooks.get(a)
        if h:
            v = h(self)
            sp = u.reg_read(UC_X86_REG_ESP)
            (ret,) = struct.unpack("<I", u.mem_read(sp, 4))
            if v is not None:
                u.reg_write(UC_X86_REG_EAX, v & 0xFFFFFFFF)
            u.reg_write(UC_X86_REG_ESP, sp + 4 + getattr(h, "pop", 0))
            u.reg_write(UC_X86_REG_EIP, ret)

    def hook(self, a, fn, pop=0):
        def h(e):
            return fn(e)

        h.pop = pop
        self.hooks[a] = h

    def reg(self, n):
        return self.u.reg_read(getattr(x86_const, "UC_X86_REG_" + n.upper()))

    def save(self):
        self.dirty = {}

    def restore(self):
        for p, d in self.dirty.items():
            self.u.mem_write(p, d)
        self.dirty = {}

    def alloc(self, n):
        a = self.heap
        self.heap += (n + 31) & ~15
        return a

    @staticmethod
    def f(x):
        return struct.unpack("<I", struct.pack("<f", x))[0]

    def r(self, a, n):
        return bytes(self.u.mem_read(a, n))

    def w(self, a, d):
        self._wr(self.u, 0, a, len(d), 0, 0) if len(d) <= 4096 else None
        self.u.mem_write(a, bytes(d))

    def rf32(self, a, n=1):
        v = struct.unpack(f"<{n}f", self.r(a, 4 * n))
        return v[0] if n == 1 else v

    def ru32(self, a, n=1):
        v = struct.unpack(f"<{n}I", self.r(a, 4 * n))
        return v[0] if n == 1 else v

    def wf32(self, a, *v):
        self.w(a, struct.pack(f"<{len(v)}f", *v))

    def wu32(self, a, *v):
        self.w(a, struct.pack(f"<{len(v)}I", *(x & 0xFFFFFFFF for x in v)))

    def call(self, a, eax=0, edx=0, ebx=0, ecx=0, stack=(), max_insn=50_000_000):
        u = self.u
        sp = self.sp - 4 * len(stack)
        self.wu32(sp, *stack) if stack else None
        self.wu32(sp - 4, self.stop)
        for r, v in (
            (UC_X86_REG_EAX, eax),
            (UC_X86_REG_EDX, edx),
            (UC_X86_REG_EBX, ebx),
            (UC_X86_REG_ECX, ecx),
            (UC_X86_REG_ESP, sp - 4),
            (UC_X86_REG_EBP, self.sp + 256),
            (UC_X86_REG_FPCW, self.fpcw),
            (UC_X86_REG_FPTAG, 0xFFFF),
            (UC_X86_REG_FPSW, 0),
        ):
            u.reg_write(r, v & 0xFFFFFFFF)
        self.err = None
        try:
            u.emu_start(a, self.stop, count=max_insn)
        except UcError as x:
            raise RuntimeError(
                f"{x}: {self.err or hex(u.reg_read(UC_X86_REG_EIP))}"
            ) from None
        assert u.reg_read(UC_X86_REG_EIP) == self.stop, "instruction limit"
        m, ex = u.reg_read(UC_X86_REG_FP0 + ((u.reg_read(UC_X86_REG_FPSW) >> 11) & 7))
        sgn = -1 if ex & 0x8000 else 1
        ex &= 0x7FFF
        st0 = (
            0.0
            if m == 0
            else sgn * m * 2.0 ** (ex - 16383 - 63)
            if ex < 0x7FFF and -1070 < ex - 16383 < 1023
            else float("nan")
        )
        return R(
            *(
                u.reg_read(x)
                for x in (
                    UC_X86_REG_EAX,
                    UC_X86_REG_EDX,
                    UC_X86_REG_EBX,
                    UC_X86_REG_ECX,
                )
            ),
            st0,
        )
