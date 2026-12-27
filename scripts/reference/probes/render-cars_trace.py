#!/usr/bin/env python3
"""Trace every Direct3D 9 call the ORIGINAL makes for one race frame, offline, on a race snapshot (run with the tools venv python).
  render-cars_trace.py dump [FROM TO]     run the whole view (0x51a750), print the decoded call list
  render-cars_trace.py vectors            the test vectors of docs/original/render-cars.md
  render-cars_trace.py tree               node tree of the loaded cars
Importable: Tracer (device stubs), externals (COM/IAT stubs), mark (log when a game function is entered)."""

import sys
import struct
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_BLOCK, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_EIP, UC_X86_REG_ESP

H = os.path.dirname(os.path.abspath(__file__))
SNAP = os.path.join(H, "../../../artifacts/reference/snap_race0")

# IDirect3DDevice9 vtable: (name, number of dword args excluding this)
DEV = """QueryInterface 2;AddRef 0;Release 0;TestCooperativeLevel 0;GetAvailableTextureMem 0;EvictManagedResources 0;GetDirect3D 1;GetDeviceCaps 1;GetDisplayMode 2;GetCreationParameters 1;SetCursorProperties 3;SetCursorPosition 3;ShowCursor 1;CreateAdditionalSwapChain 2;GetSwapChain 2;GetNumberOfSwapChains 0;Reset 1;Present 4;GetBackBuffer 4;GetRasterStatus 2;SetDialogBoxMode 1;SetGammaRamp 3;GetGammaRamp 2;CreateTexture 8;CreateVolumeTexture 9;CreateCubeTexture 7;CreateVertexBuffer 6;CreateIndexBuffer 6;CreateRenderTarget 8;CreateDepthStencilSurface 8;UpdateSurface 4;UpdateTexture 2;GetRenderTargetData 2;GetFrontBufferData 2;StretchRect 5;ColorFill 3;CreateOffscreenPlainSurface 6;SetRenderTarget 2;GetRenderTarget 2;SetDepthStencilSurface 1;GetDepthStencilSurface 1;BeginScene 0;EndScene 0;Clear 6;SetTransform 2;GetTransform 2;MultiplyTransform 2;SetViewport 1;GetViewport 1;SetMaterial 1;GetMaterial 1;SetLight 2;GetLight 2;LightEnable 2;GetLightEnable 2;SetClipPlane 2;GetClipPlane 2;SetRenderState 2;GetRenderState 2;CreateStateBlock 2;BeginStateBlock 0;EndStateBlock 1;SetClipStatus 1;GetClipStatus 1;GetTexture 2;SetTexture 2;GetTextureStageState 3;SetTextureStageState 3;GetSamplerState 3;SetSamplerState 3;ValidateDevice 1;SetPaletteEntries 2;GetPaletteEntries 2;SetCurrentTexturePalette 1;GetCurrentTexturePalette 1;SetScissorRect 1;GetScissorRect 1;SetSoftwareVertexProcessing 1;GetSoftwareVertexProcessing 0;SetNPatchMode 1;GetNPatchMode 0;DrawPrimitive 3;DrawIndexedPrimitive 6;DrawPrimitiveUP 4;DrawIndexedPrimitiveUP 8;ProcessVertices 6;CreateVertexDeclaration 2;SetVertexDeclaration 1;GetVertexDeclaration 1;SetFVF 1;GetFVF 1;CreateVertexShader 2;SetVertexShader 1;GetVertexShader 1;SetVertexShaderConstantF 3;GetVertexShaderConstantF 3;SetVertexShaderConstantI 3;GetVertexShaderConstantI 3;SetVertexShaderConstantB 3;GetVertexShaderConstantB 3;SetStreamSource 4;GetStreamSource 4;SetStreamSourceFreq 2;GetStreamSourceFreq 2;SetIndices 1;GetIndices 1;CreatePixelShader 2;SetPixelShader 1;GetPixelShader 1;SetPixelShaderConstantF 3;GetPixelShaderConstantF 3;SetPixelShaderConstantI 3;GetPixelShaderConstantI 3;SetPixelShaderConstantB 3;GetPixelShaderConstantB 3;DrawRectPatch 3;DrawTriPatch 3;DeletePatch 1;CreateQuery 2""".split(
    ";"
)
DEV = [(x.split()[0], int(x.split()[1])) for x in DEV]
ORD = ["BeginScene", "EndScene", "Clear"]


class Tracer:
    def __init__(self, snap=SNAP):
        e = self.e = Emu(snap)
        self.log = []
        self.skip = set()
        self.bufs = {}
        dev = self.dev = e.ru32(0x5B36F4)
        vt = e.ru32(dev)
        assert e.ru32(vt + 4 * 117)
        # give the emulator a private vtable whose entries are unique stub addresses
        e.u.mem_map(0xD8000000, 0x10000)
        e.u.mem_write(0xD8000000, b"\xf4" * 0x10000)
        nv = e.alloc(4 * 119)
        for i, (n, c) in enumerate(DEV):
            a = 0xD8000000 + 16 * i
            e.wu32(nv + 4 * i, a)
            self.stub(a, n, c)
        e.wu32(dev, nv)
        self.other = {}

    def args(self, k):
        sp = self.e.reg("esp")
        return self.e.ru32(sp + 4, k + 1) if k else [self.e.ru32(sp + 4)]

    def stub(self, a, n, c):
        def h(e):
            v = self.args(c)[1:]
            self.on(n, v)
            return 0

        self.e.hook(a, h, pop=4 * (c + 1))

    def on(self, n, v):
        e = self.e
        if n.endswith("ShaderConstantF") and n[0] == "S":
            self.log.append((n, v[0], e.rf32(v[1], 4 * v[2])))
            return
        if n == "SetTransform":
            self.log.append((n, v[0], e.rf32(v[1], 16)))
            return
        if n == "SetViewport":
            self.log.append((n, e.ru32(v[0], 4) + e.rf32(v[0] + 16, 2)))
            return
        if n == "SetMaterial":
            self.log.append((n, e.rf32(v[0], 17)))
            return
        if n == "SetLight":
            self.log.append((n, v[0], e.r(v[1], 104).hex()))
            return
        if n == "DrawPrimitiveUP":
            self.log.append((n, v, e.r(v[2], min(v[1] * 3 + 6, 64) * v[3]).hex()))
            return
        self.log.append((n,) + tuple(v))
        if n == "GetRenderTarget" or n == "GetDepthStencilSurface":
            e.wu32(v[-1], 0xDEAD0000)


def mark(t, a, name, info=None):
    def h(u, addr, sz, _):
        if addr == a:
            t.log.append((">>", name) + (tuple(info(t.e)) if info else ()))

    t.e.u.hook_add(UC_HOOK_CODE, h, begin=a, end=a)


COM = {
    0x2C: ("Lock", 4),
    0x30: ("Unlock", 0),
    0x4C: ("LockRect", 4),
    0x50: ("UnlockRect", 1),
    0x48: ("GetSurfaceLevel", 2),
    0x44: ("GetLevelDesc", 2),
    0x18: ("Issue", 1),
    0x1C: ("GetData", 3),
    0x8: ("Release", 0),
    0x4: ("AddRef", 0),
    0x24: ("PreLoad", 0),
}


def externals(t):
    """service COM calls on buffers/textures/queries (anything that leaves the exe through call [reg+disp])"""
    e = t.e
    u = e.u
    t.dyn = []
    W = {
        0x542698: ("IsBadHugeWritePtr", 2),
        0x54269C: ("IsBadReadPtr", 2),
        0x5426B8: ("QueryPerformanceCounter", 1),
        0x5426BC: ("QueryPerformanceFrequency", 1),
        0x542600: ("EnterCriticalSection", 1),
        0x5426A0: ("LeaveCriticalSection", 1),
        0x5424C8: ("timeGetTime", 0),
        0x54264C: ("GetCurrentThreadId", 0),
        0x5426F4: ("Sleep", 1),
        0x54266C: ("GetLastError", 0),
    }
    t.iat = {e.ru32(k): v for k, v in W.items()}

    def h(u, a, sz, _):
        if 0x400000 <= a < 0x916000 or a >= 0xD8000000:
            return
        sp = e.reg("esp")
        ret = e.ru32(sp)
        if not 0x401000 <= ret < 0x541600:
            return
        code = e.r(ret - 6, 6)
        w = t.iat.get(a)
        if w:
            n, c = w
            if n == "QueryPerformanceCounter":
                e.wu32(e.ru32(sp + 4), 1000000, 0)
            if n == "QueryPerformanceFrequency":
                e.wu32(e.ru32(sp + 4), 1000000, 0)
            u.reg_write(UC_X86_REG_EAX, 0 if n != "timeGetTime" else 100000)
            u.reg_write(UC_X86_REG_ESP, sp + 4 * (c + 1))
            u.reg_write(UC_X86_REG_EIP, ret)
            return
        if a >> 16 in (0x7978, 0x7979, 0x797A):
            return
        disp = None
        if code[3] == 0xFF and 0x50 <= code[4] <= 0x57:
            disp = code[5]
        elif code[0] == 0xFF and 0x90 <= code[1] <= 0x97:
            disp = struct.unpack("<I", code[2:])[0]
        elif code[4] == 0xFF and 0x10 <= code[5] <= 0x17:
            disp = 0
        if disp not in COM:
            t.log.append(("EXT", hex(a), hex(ret), disp))
            return
        n, c = COM[disp]
        ar = e.ru32(sp + 4, c + 1)
        ar = ar if isinstance(ar, tuple) else (ar,)
        t.log.append((n, hex(ret)) + ar)
        if n == "Lock":
            k = ar[0]
            if k not in t.bufs:
                t.bufs[k] = e.alloc(0x100000)
            e.wu32(ar[3], t.bufs[k] + ar[1])
        if n == "LockRect":
            k = (ar[0], ar[1])
            if k not in t.bufs:
                t.bufs[k] = e.alloc(0x100000)
            e.wu32(ar[2], 1024, t.bufs[k])
        if n == "GetSurfaceLevel":
            e.wu32(ar[2], 0xDEAD1000)
        if n == "GetData" and ar[1]:
            e.wu32(ar[1], t.occl if hasattr(t, "occl") else 100)
        u.reg_write(UC_X86_REG_EAX, 0)
        u.reg_write(UC_X86_REG_ESP, sp + 4 * (c + 2))
        u.reg_write(UC_X86_REG_EIP, ret)

    u.hook_add(UC_HOOK_BLOCK, h)


def S(e, a):
    return e.r(a, 40).split(b"\0")[0].decode("latin1")


def tree(e, obj, verbose=True):
    sid = e.ru32(obj + 4)
    db = 0x751B40 + ((sid >> 8) & 15) * 0x118
    q = e.call(0x438810, eax=sid).eax
    shapes = e.ru32(db + 0x8C)
    subs = e.ru32(db + 0x90)
    print(
        "OBJ",
        hex(obj),
        "shape",
        S(e, e.ru32(shapes + 4 * (sid >> 16))),
        "livery",
        hex(e.ru32(obj + 8)),
        S(e, e.ru32(e.ru32(db + 0x94) + 4 * (e.ru32(obj + 8) >> 16))),
        "flags",
        hex(e.ru32(obj + 0x70)),
    )
    names = {}
    t = e.ru32(q + 0x34)
    for i in range(e.r(q + 0x15, 1)[0]):
        nm, c, p = e.ru32(t + 12 * i, 3)
        for k in range(c):
            names.setdefault(e.ru32(p + 4 * k), []).append(S(e, e.ru32(subs + 4 * nm)))
    vis = {}

    def rec(arr, n, inst, d):
        for i in range(n):
            a = arr + 0x2C * i
            w = e.ru32(a, 3)
            f = w[1]
            anim = f >> 16 & 1
            fl = e.ru32(inst + 8) if inst and anim else None
            pos = e.rf32(a + 0xC, 3)
            rot = e.rf32(a + 0x18, 3)
            if verbose:
                print(
                    "  " * d,
                    names.get(a),
                    "mesh",
                    hex(w[0]),
                    "flags",
                    hex(f),
                    "initvis",
                    f >> 14 & 1,
                    "inst",
                    None if fl is None else hex(fl & 0xFF),
                    "pos",
                    [round(x, 3) for x in pos],
                    "rot",
                    [round(x, 3) for x in rot],
                    ""
                    if not (inst and anim)
                    else [round(x, 3) for x in e.rf32(inst + 0x10, 8)],
                )
            for nme in names.get(a, []):
                vis.setdefault(nme, set()).add((f >> 14 & 1, (fl or 0) & 1))
            c = f & 255
            if c:
                rec(e.ru32(a + 0x28), c, e.ru32(inst + 4) if inst else 0, d + 1)
            if inst:
                inst += 0x30 if anim else 0x10

    rec(e.ru32(q + 0x58), e.r(q + 0x11, 1)[0], e.ru32(obj + 0x78), 1)
    return vis


RS = {
    7: "ZENABLE",
    8: "FILLMODE",
    14: "ZWRITE",
    15: "ALPHATEST",
    19: "SRCBLEND",
    20: "DESTBLEND",
    22: "CULL",
    23: "ZFUNC",
    24: "ALPHAREF",
    25: "ALPHAFUNC",
    27: "ALPHABLEND",
    28: "FOGENABLE",
    29: "SPECULARENABLE",
    34: "FOGCOLOR",
    35: "FOGTABLEMODE",
    36: "FOGSTART",
    37: "FOGEND",
    38: "FOGDENSITY",
    48: "RANGEFOG",
    52: "STENCIL",
    60: "TFACTOR",
    136: "CLIPPING",
    137: "LIGHTING",
    139: "AMBIENT",
    140: "FOGVERTEXMODE",
    141: "COLORVERTEX",
    145: "DIFFSRC",
    146: "SPECSRC",
    147: "AMBSRC",
    148: "EMISSRC",
    168: "COLORWRITE",
    171: "BLENDOP",
    175: "SLOPEBIAS",
    195: "DEPTHBIAS",
    194: "SRGBWRITE",
}
TS = {
    1: "COLOROP",
    2: "CARG1",
    3: "CARG2",
    4: "ALPHAOP",
    5: "AARG1",
    6: "AARG2",
    11: "TCI",
    24: "TTF",
    26: "CARG0",
    27: "AARG0",
    28: "RESULT",
}
SS = {
    1: "ADDRU",
    2: "ADDRV",
    3: "ADDRW",
    4: "BORDER",
    5: "MAG",
    6: "MIN",
    7: "MIP",
    8: "LODBIAS",
    9: "MAXMIP",
    10: "ANISO",
    11: "SRGB",
}


def f(v):
    return " ".join("%.6g" % x for x in v)


def show(L, a=0, b=1 << 30):
    for i, x in enumerate(L):
        if not a <= i < b:
            continue
        n = x[0]
        if n == "SetRenderState":
            s = f"RS {RS.get(x[1], x[1])}={x[2]:#x}"
        elif n == "SetTextureStageState":
            s = f"TSS{x[1]} {TS.get(x[2], x[2])}={x[3]}"
        elif n == "SetSamplerState":
            s = f"SS{x[1]} {SS.get(x[2], x[2])}={x[3]}"
        elif n.endswith("ConstantF"):
            s = f"{'v' if 'Vertex' in n else 'p'}c{x[1]} " + f(x[2])
        elif n == "SetTransform":
            s = f"XF{x[1]} " + f(x[2])
        elif n == "DrawIndexedPrimitive":
            s = f"DIP {x[1:]}"
        elif n == ">>":
            s = "-- " + " ".join(map(str, x[1:]))
        else:
            s = " ".join(
                [n]
                + [hex(v) if isinstance(v, int) and v > 9 else str(v) for v in x[1:]]
            )
        print(i, s)


MARKS = "514ac0 464260 51a8c0 51ab30 51ac50 51af70 51b0b0 51c3f0 51b160 51b230 51b300 51b360 51b440 51b630 51b740 437300 43fc50 43fcf0 4491f0 449260 4492d0 45a8e0 45b790 45bca0 45c040 45c3e0 448270 447f00".split()


def frame():
    t = Tracer()
    e = t.e
    externals(t)
    e.wu32(0x81F608, 0)
    for a in MARKS:
        mark(t, int(a, 16), a, lambda e: (hex(e.reg("eax")), hex(e.reg("edx"))))
    try:
        e.call(0x51A750, max_insn=400_000_000)
    except Exception as x:
        print("stopped:", x)
    return t


def surface(
    e, flags, colour=None, spec=None, env=None, opacity=1.0, bright=1.0, sun=None
):
    """run the surface decoder and constant builders for one surface record; returns c14, c15, spec colour"""
    p = e.alloc(64)
    w = [flags | 0xFFFF0000 if colour is not None else flags | 0x00010000, 0, 0, 0]
    if colour is not None:
        w.append(colour)
    if spec is not None:
        w.append(spec)
    if env is not None:
        w.append(env)
    e.wu32(p, *w)
    e.wf32(0x7BA4D4, opacity)
    e.wf32(0x7BA4CC, bright)
    e.wf32(0x79D2FC, 1.0)
    if sun:
        e.wf32(0x7BA424, *sun[:3])
        e.wf32(0x7BA410, sun[3])
    e.wf32(0x7BA440, 1.0)
    e.call(0x441020, eax=p)
    e.call(0x4419D0)
    e.call(0x441A50)
    if flags & 8:
        e.call(0x441BE0)
    else:
        e.wf32(0x73A810, 0, 0, 0, 0)
    return [e.rf32(a, 4) for a in (0x73A7E0, 0x73A7F0, 0x73A810)]


def vectors():
    e = Emu(SNAP)

    def r(v):
        return "(" + ", ".join("%.7g" % x for x in v) + ")"

    print("surface: flags colour spec env opacity brightness -> c14 | c15 | spec")
    sun = (0.6980392, 0.6980392, 0.6980392, 0.5)
    for a in (
        (0x18, None, 0x64FFFFFF, 0x00FF0000, 1, 1),
        (8, None, 0x64FFFFFF, None, 1, 1),
        (0x1A, 0xFF80898D, 0x28FFFFFF, 0x01FF0000, 1, 1),
        (0x1A, 0xE5232535, 0x1EFFFFFF, 0x00FF0000, 1, 1),
        (0x1A, 0xE5232535, 0x1EFFFFFF, 0x00FF0000, 0.125, 1),
        (1, 0xFFFFFFFF, None, None, 1, 0.4),
        (0, None, None, None, 1, 1),
        (4, 0xFFCCCCCC, None, None, 1, 1),
    ):
        print(
            "  ",
            [
                None if x is None else hex(x) if isinstance(x, int) and i < 4 else x
                for i, x in enumerate(a)
            ],
            "->",
            " | ".join(r(v) for v in surface(e, *a, sun=sun)),
        )
    print("LOD index: (nLOD 5, distances 0 15 45 70) d -> lod")
    q = e.alloc(0x60)
    d = e.alloc(16)
    e.wf32(d, 0, 15, 45, 70)
    e.wu32(q + 0x10, 0x00050500)
    e.wu32(q + 0x50, d)
    print("   bytes", e.r(q + 0x11, 2).hex())
    e.wu32(0x58F6B0, 0)
    print(
        "  ",
        {
            x: e.call(0x436320, eax=q, stack=[e.f(x)]).eax
            for x in (0, 14.99, 15, 15.01, 45, 45.1, 70, 70.1, 300)
        },
    )
    print("wheel spin 4dc760 needs a car: see 4dc1e0")
    print("shadow fade 466730: height,opacity -> ")
    o = e.alloc(0x90)
    for h, fl in ((0, 0), (0.5, 0), (1, 0), (1.5, 0), (2, 0), (3, 0), (0, 0x00800010)):
        e.wf32(o + 0x8C, h)
        e.wu32(o + 0x70, fl)
        print("  ", h, hex(fl), "%.7g" % e.call(0x466730, eax=o).st0)
    print(
        "head-light flare quad 445c10: centre (320,240,.99,rhw .1), size 1.2, cam[1], dir.cam ->"
    )
    cam = e.ru32(0x751884)
    v = e.alloc(4096)
    c = e.alloc(0x30)
    e.wu32(0x58F6B0, c)
    e.wf32(c + 4, 300.0)
    fl = e.alloc(0x60)
    n = e.alloc(16)
    sc = e.alloc(16)
    z = e.rf32(cam + 0x20, 3)
    for typ, k in ((5, 1.0), (5, 0.9), (5, 0.7), (4, 1.0)):
        e.wu32(0x81F608, 1)
        e.wu32(0x81F5E8, v)
        e.wu32(0x81F5F0, 0)
        e.wu32(0x5B379C, 1)
        e.wf32(sc, 320, 240, 0.99, 0.1)
        # dir: angle whose cosine to -camera forward is k
        import math

        a = math.acos(k)
        up = e.rf32(cam + 0x10, 3)
        D = [-z[i] * math.cos(a) + up[i] * math.sin(a) for i in range(3)]
        e.wf32(fl + 0x20, *D, 0)
        e.wf32(fl + 0x30, 1.2)
        e.wf32(fl + 0x38, 1.0)
        e.w(fl + 0x48, bytes([typ]) + struct.pack("<I", 0xFFFFFFFF))
        e.call(0x445C10, eax=fl, edx=sc, ebx=n)
        print(
            "   flags",
            typ,
            "cos",
            k,
            "corners",
            [r(e.rf32(v + 0x1C * i, 2)) for i in range(6)],
            "colour",
            hex(e.ru32(v + 16)),
        )


if __name__ == "__main__":
    m = sys.argv[1] if len(sys.argv) > 1 else "dump"
    if m == "dump":
        show(frame().log, *map(int, sys.argv[2:4]))
    if m == "vectors":
        vectors()
    if m == "tree":
        e = Emu(SNAP)
        for i in range(e.ru32(0x8F6E5C)):
            tree(e, e.ru32(0x8F4680 + 0x13C * i))
