#!/usr/bin/env python3
"""Run ORIGINAL drawing code on a race snapshot with a fake Direct3D device and log every D3D call.
  venv/bin/python render-world_trace.py SNAPSHOT_DIR [LOG [SUMMARY]] [--fn 0x5257e0 --eax 1] [--poke 0xADDR=u32 ...]
Every COM method (device, buffers, textures, surfaces) is answered here, so the log is the exact call stream the game
issues for one frame: states, constants, vertex layouts, draw counts, with the game functions on the call stack."""

import sys
import struct
import os
import json

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_CODE, UcError
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_EIP, UC_X86_REG_ESP


DEV = """QueryInterface:3 AddRef:1 Release:1 TestCooperativeLevel:1 GetAvailableTextureMem:1 EvictManagedResources:1 GetDirect3D:2 GetDeviceCaps:2
GetDisplayMode:3 GetCreationParameters:2 SetCursorProperties:4 SetCursorPosition:4 ShowCursor:2 CreateAdditionalSwapChain:3 GetSwapChain:3
GetNumberOfSwapChains:1 Reset:2 Present:5 GetBackBuffer:5 GetRasterStatus:3 SetDialogBoxMode:2 SetGammaRamp:4 GetGammaRamp:3 CreateTexture:9
CreateVolumeTexture:10 CreateCubeTexture:8 CreateVertexBuffer:7 CreateIndexBuffer:7 CreateRenderTarget:9 CreateDepthStencilSurface:9
UpdateSurface:5 UpdateTexture:3 GetRenderTargetData:3 GetFrontBufferData:3 StretchRect:6 ColorFill:4 CreateOffscreenPlainSurface:7
SetRenderTarget:3 GetRenderTarget:3 SetDepthStencilSurface:2 GetDepthStencilSurface:2 BeginScene:1 EndScene:1 Clear:7 SetTransform:3
GetTransform:3 MultiplyTransform:3 SetViewport:2 GetViewport:2 SetMaterial:2 GetMaterial:2 SetLight:3 GetLight:3 LightEnable:3 GetLightEnable:3
SetClipPlane:3 GetClipPlane:3 SetRenderState:3 GetRenderState:3 CreateStateBlock:3 BeginStateBlock:1 EndStateBlock:2 SetClipStatus:2
GetClipStatus:2 GetTexture:3 SetTexture:3 GetTextureStageState:4 SetTextureStageState:4 GetSamplerState:4 SetSamplerState:4 ValidateDevice:2
SetPaletteEntries:3 GetPaletteEntries:3 SetCurrentTexturePalette:2 GetCurrentTexturePalette:2 SetScissorRect:2 GetScissorRect:2
SetSoftwareVertexProcessing:2 GetSoftwareVertexProcessing:1 SetNPatchMode:2 GetNPatchMode:1 DrawPrimitive:4 DrawIndexedPrimitive:7
DrawPrimitiveUP:5 DrawIndexedPrimitiveUP:9 ProcessVertices:7 CreateVertexDeclaration:3 SetVertexDeclaration:2 GetVertexDeclaration:2 SetFVF:2
GetFVF:2 CreateVertexShader:3 SetVertexShader:2 GetVertexShader:2 SetVertexShaderConstantF:4 GetVertexShaderConstantF:4
SetVertexShaderConstantI:4 GetVertexShaderConstantI:4 SetVertexShaderConstantB:4 GetVertexShaderConstantB:4 SetStreamSource:5
GetStreamSource:5 SetStreamSourceFreq:3 GetStreamSourceFreq:3 SetIndices:2 GetIndices:2 CreatePixelShader:3 SetPixelShader:2 GetPixelShader:2
SetPixelShaderConstantF:4 GetPixelShaderConstantF:4 SetPixelShaderConstantI:4 GetPixelShaderConstantI:4 SetPixelShaderConstantB:4
GetPixelShaderConstantB:4""".split()
RES = "QueryInterface:3 AddRef:1 Release:1 GetDevice:2 SetPrivateData:5 GetPrivateData:4 FreePrivateData:2 SetPriority:2 GetPriority:1 PreLoad:1 GetType:1"
BUF = (RES + " Lock:5 Unlock:1 GetDesc:2").split()
TEX = (
    RES
    + " SetLOD:2 GetLOD:1 GetLevelCount:1 SetAutoGenFilterType:2 GetAutoGenFilterType:1 GenerateMipSubLevels:1 GetLevelDesc:3 GetSurfaceLevel:3 LockRect:5 UnlockRect:2 AddDirtyRect:2"
).split()
SUR = "QueryInterface:3 AddRef:1 Release:1 GetDevice:2 SetPrivateData:5 GetPrivateData:4 FreePrivateData:2 SetPriority:2 GetPriority:1 PreLoad:1 GetType:1 GetContainer:3 GetDesc:2 LockRect:4 UnlockRect:1 GetDC:2 ReleaseDC:2".split()
QRY = "QueryInterface:3 AddRef:1 Release:1 GetDevice:2 GetType:1 GetDataSize:1 Issue:2 GetData:4".split()
RS = {
    7: "ZENABLE",
    8: "FILLMODE",
    9: "SHADEMODE",
    14: "ZWRITE",
    15: "ALPHATEST",
    19: "SRCBLEND",
    20: "DESTBLEND",
    22: "CULL",
    23: "ZFUNC",
    24: "ALPHAREF",
    25: "ALPHAFUNC",
    26: "DITHER",
    27: "BLEND",
    28: "FOG",
    29: "SPECULAR",
    34: "FOGCOLOR",
    35: "FOGTABLE",
    36: "FOGSTART",
    37: "FOGEND",
    38: "FOGDENSITY",
    48: "RANGEFOG",
    52: "STENCIL",
    53: "STFAIL",
    54: "STZFAIL",
    55: "STPASS",
    56: "STFUNC",
    57: "STREF",
    58: "STMASK",
    59: "STWRITE",
    60: "TFACTOR",
    136: "CLIPPING",
    137: "LIGHTING",
    139: "AMBIENT",
    140: "FOGVERTEX",
    141: "COLORVERTEX",
    142: "LOCALVIEWER",
    143: "NORMALIZENORMALS",
    145: "DIFFSRC",
    146: "SPECSRC",
    147: "AMBSRC",
    148: "EMISRC",
    168: "COLORWRITE",
    171: "BLENDOP",
    174: "SCISSOR",
    195: "DEPTHBIAS",
    175: "SLOPEBIAS",
}


class Tracer:
    def __init__(self, snap, out, stack=True):
        e = self.e = Emu(snap)
        self.out = out
        self.stackon = stack
        self.n = 0
        self.log = []
        self.bufs = {}
        self.locks = {}
        self.ref = {}
        e.save()
        self.dev = e.ru32(0x5B36F4)
        self.dvt = e.ru32(self.dev)
        self.devm = {e.ru32(self.dvt + 4 * i): i for i in range(len(DEV))}
        for v, i in list(
            self.devm.items()
        ):  # methods the plugin wraps: the real one is only known by its address
            if 0x79780000 <= v < 0x79850000:
                print("plugin wraps", DEV[i], hex(v))
                del self.devm[v]
        self.devm[0x79BBB360] = DEV.index("SetSamplerState:4")
        e.u.mem_map(0xD0000000, 0x1000)
        e.u.mem_write(0xD0000000, b"\xcc" * 4096)
        e.u.hook_add(UC_HOOK_CODE, self.ext, begin=0xD0000000, end=0xD0000FFF)
        self.exp = {}
        for b, _l, _p in json.load(
            open(snap + "/index.json")
        ):  # every loaded DLL except the game and the plugin is answered here
            if b < 0x20000000 or e.r(b, 2) != b"MZ":
                continue
            pe = b + e.ru32(b + 60)
            if e.r(pe, 4) != b"PE\0\0":
                continue
            sz, ex = e.ru32(pe + 80), e.ru32(pe + 120)
            if not ex:
                continue  # the plugin (and the ntdll thunks) have no export name table: run them for real
            nn, fa, na, oa = e.ru32(b + ex + 24, 4)
            if nn > 0x10000:
                continue  # not a table that is in memory
            try:
                if nn:
                    nd = struct.unpack(f"<{nn}H", e.r(b + oa, 2 * nn))
                    fs = e.ru32(b + fa, e.ru32(b + ex + 20))
                    for i, q in enumerate(
                        e.ru32(b + na, nn) if nn > 1 else [e.ru32(b + na)]
                    ):
                        self.exp[b + fs[nd[i]]] = (
                            e.r(b + q, 40).split(b"\0")[0].decode("latin1")
                        )
            except UcError:
                pass
            e.u.hook_add(UC_HOOK_CODE, self.ext, begin=b, end=b + sz)
        self.xlog = {}
        self.texinfo = {}
        for i in range(25):
            self.names[e.ru32(0x58D23C + i * 0x108)] = (
                e.r(0x58D138 + i * 0x108, 60)
                .split(b"\0")[0]
                .decode()
                .split("vshaders\\")[1]
            )
        for i in range(8):
            self.names[e.ru32(0x58EC6C + i * 0x108)] = (
                "ps:"
                + e.r(0x58EB68 + i * 0x108, 60)
                .split(b"\0")[0]
                .decode()
                .split("pshaders\\")[1]
            )
        for i in range(12):
            h, f = e.ru32(0x58EB04 + 8 * i, 2)
            self.names[h] = (
                f"decl{i}:"
                + "+".join(
                    n
                    for b, n in enumerate(
                        (
                            "POS",
                            "POS4",
                            "COL",
                            "NRM",
                            "UV0",
                            "UV1",
                            "UV2",
                            "W",
                            "IDX",
                            "TAN",
                            "BIN",
                        )
                    )
                    if f >> b & 1
                )
                + f"({f:x})"
            )
        self.names[0] = "0"
        self.names[e.ru32(0x5B3704)] = "BACKBUFFER"
        for i in range(4):
            self.names[e.ru32(0x872AB0 + 4 * i)] = f"BLOOM{i}"
            self.names[e.ru32(0x872AC0 + 4 * i)] = f"BLOOM{i}.surf"
        self.state = {}
        for a, b, _n in ((0x5B6F78, 210, "RS"),):
            for i, v in enumerate(e.ru32(a, b)):
                self.state[f"RS {RS.get(i, i)}"] = f"{v:#x}"
        for st in range(4):
            for i in range(1, 28):
                self.state[f"TSS {st} {i}"] = (
                    f"{e.ru32(0x5B6730 + st * 0x80 + 4 * i):#x}"
                )
            for i in range(1, 11):
                self.state[f"SS {st} {i}"] = (
                    f"{e.ru32(0x5B6B30 + st * 0x80 + 4 * i):#x}"
                )
        for d in range(
            15
        ):  # name every texture of every loaded 3d database: <database index>:<name>
            b = 0x751B40 + d * 0x118
            arr, nms = e.ru32(b + 0xF8), e.ru32(b + 0x108)
            try:
                for i in range(2048):
                    t, q = e.ru32(arr + 4 * i), e.ru32(nms + 4 * i)
                    n = e.r(q, 40).split(b"\0")[0]
                    if not n or not all(32 < c < 127 for c in n):
                        break
                    if t:
                        f = e.r(t + 11, 1)[0]
                        self.names[e.ru32(t + (0x28 if f & 0x80 else 0x1C))] = (
                            f"{d}:{n.decode()}[{f:02x}]"
                        )
            except UcError:
                pass

    def frames(self, sp):
        r = []
        e = self.e
        d = e.ru32(sp, 1500) if sp < e.sp - 6100 else e.ru32(sp, (e.sp - sp) // 4)

        for v in d:
            if 0x401000 < v < 0x541000:
                c = e.r(v - 7, 7)
                if (
                    c[2] == 0xE8
                    or c[1:3] in (b"\xff\x15",)
                    or c[1] == 0xFF
                    and c[2] & 0xC0 == 0x80
                    and 0
                ):
                    r.append(v)
        return " ".join(f"{x:x}" for x in r[:9])

    def ext(self, u, a, n, _):
        e = self.e
        if a >= e.base:
            return
        sp = u.reg_read(UC_X86_REG_ESP)
        args = e.ru32(sp + 4, 12)
        ret = 0
        this = args[0]
        name = None
        ra = e.ru32(sp)
        if a in self.devm and this == self.dev:
            name, cnt = DEV[self.devm[a]].split(":")
            ret = self.device(name, args, sp)
        elif this:
            try:
                vt = e.ru32(this)
                m = e.ru32(vt, 24)
                i = m.index(a)
            except Exception:
                i = None
            if i is not None:
                t = (
                    TEX
                    if i > 13 or this in self.ref and self.ref[this] == "tex"
                    else BUF
                )
                if this in self.ref and self.ref[this] == "sur":
                    t = SUR
                if 0x41E640 <= ra < 0x41E760 and i in (6, 7):
                    t = QRY
                name, cnt = t[i].split(":")
                ret = self.res(t, name, args, sp, this)
        if name is None:
            ret, cnt = self.kernel(a, args, ra)
        sp2 = sp + 4 + 4 * int(cnt)
        u.reg_write(UC_X86_REG_ESP, sp2)
        u.reg_write(UC_X86_REG_EAX, ret & 0xFFFFFFFF)
        u.reg_write(UC_X86_REG_EIP, ra)

    def kernel(self, a, args, ra):
        k = nm = self.exp.get(a, f"{a:x}")
        self.xlog[nm] = self.xlog.get(nm, 0) + 1
        if k in self.K:
            return self.K[k](self, args)
        self.w(f"?? external {nm} args {[hex(x) for x in args[:4]]} ret {ra:x}")
        raise SystemExit(self.log[-1])

    K = {}

    def w(self, s, sp=None):
        self.log.append(s + ("   <- " + self.frames(sp) if sp and self.stackon else ""))

    def tex(self, p):
        return self.names.get(p, f"{p:x}") if p else "0"

    names = {}

    def fl(self, p, n):
        return " ".join(
            f"{x:.6g}" for x in (self.e.rf32(p, n) if n > 1 else [self.e.rf32(p)])
        )

    def device(self, nm, a, sp):
        e = self.e

        def F(i):
            return struct.unpack("<f", struct.pack("<I", a[i]))[0]

        if nm == "SetRenderState":
            v = a[2]
            self.w(
                f"RS {RS.get(a[1], a[1])} {v:#x}"
                + (f" ({F(2):g})" if a[1] in (36, 37, 38, 195, 175) else "")
            )
        elif nm == "SetTextureStageState":
            self.w(f"TSS {a[1]} {a[2]} {a[3]:#x}")
        elif nm == "SetSamplerState":
            self.w(
                f"SS {a[1]} {a[2]} {a[3]:#x}" + (f" ({F(3):g})" if a[2] == 8 else "")
            )
        elif nm == "SetTexture":
            self.ref[a[2]] = "tex"
            self.w(f"TEX {a[1]} {self.tex(a[2])}")
        elif nm == "SetVertexShaderConstantF":
            self.w(
                f"VSC {a[1]} n{a[3]}: " + self.fl(a[2], 4 * a[3]),
            )
        elif nm == "SetPixelShaderConstantF":
            self.w(f"PSC {a[1]} n{a[3]}: " + self.fl(a[2], 4 * a[3]))
        elif nm == "SetTransform":
            self.w(f"XFORM {a[1]}: " + self.fl(a[2], 16))
        elif nm == "SetViewport":
            self.w(
                "VIEWPORT %d %d %d %d %g %g" % struct.unpack("<4I2f", e.r(a[1], 24)), sp
            )
        elif nm == "Clear":
            self.w(
                f"CLEAR rects{a[1]} flags{a[3]} colour {a[4]:#x} z {F(5):g} st {a[6]}",
                sp,
            )
        elif nm == "SetMaterial":
            self.w("MATERIAL " + self.fl(a[1], 17))
        elif nm == "SetLight":
            self.w(f"LIGHT {a[1]} type{e.ru32(a[2])} " + self.fl(a[2] + 4, 25))
        elif nm in ("DrawPrimitive",):
            self.w(f"DRAW prim{a[1]} start{a[2]} count{a[3]}", sp)
            self.drawvb(a)
        elif nm == "DrawIndexedPrimitive":
            self.w(
                f"DRAWI prim{a[1]} base{a[2]} min{a[3]} nv{a[4]} start{a[5]} count{a[6]}",
                sp,
            )
            vb, off, st = self.vb
            m = self.bufs.get(vb)
            if m and st:
                for i in range(min(a[4], self.nvert)):
                    self.w("     v " + self.vert(m + off + (a[2] + a[3] + i) * st, st))
        elif nm == "DrawPrimitiveUP":
            nv = {
                4: a[2] * 3,
                5: a[2] + 2,
                6: a[2] + 2,
                2: a[2] * 2,
                1: a[2],
                3: a[2] + 1,
            }[a[1]]
            self.w(f"DRAWUP prim{a[1]} count{a[2]} stride{a[4]}", sp)
            for i in range(min(nv, 4)):
                self.w("     v " + self.vert(a[3] + i * a[4], a[4]))
        elif nm == "SetStreamSource":
            self.vb = (a[2], a[3], a[4])
            self.w(f"STREAM {a[1]} vb{a[2]:x} off{a[3]} stride{a[4]}")
        elif nm == "SetIndices":
            self.w(f"INDICES {a[1]:x}")
        elif nm == "SetFVF":
            self.w(f"FVF {a[1]:#x}")
        elif nm in ("SetVertexShader", "SetPixelShader", "SetVertexDeclaration"):
            self.w(f"{nm} {self.names.get(a[1], hex(a[1]))}")
        elif nm in ("GetRenderTarget", "GetBackBuffer", "GetDepthStencilSurface"):
            p = {"GetRenderTarget": 2, "GetBackBuffer": 4, "GetDepthStencilSurface": 1}[
                nm
            ]
            e.wu32(a[p], self.fake(nm))
            self.w(nm)
        elif nm in ("SetRenderTarget", "SetDepthStencilSurface", "StretchRect"):
            self.w(
                f"{nm} "
                + " ".join(
                    self.names.get(x, hex(x))
                    for x in a[
                        1 : {
                            "SetRenderTarget": 3,
                            "SetDepthStencilSurface": 2,
                            "StretchRect": 6,
                        }[nm]
                    ]
                ),
                sp,
            )
            if nm == "StretchRect":
                self.w(
                    "    rects "
                    + str([e.ru32(x, 4) if x else None for x in (a[2], a[4])])
                )
        elif nm == "GetDeviceCaps":
            self.w(nm)
        else:
            self.w(nm + " " + " ".join(hex(x) for x in a[1:5]), sp)
        return 0

    def vert(self, p, st):
        return " ".join(
            f"{x:.5g}"
            if 1e-8 < abs(x) < 1e8 or x == 0
            else f"{struct.unpack('<I', struct.pack('<f', x))[0] if x == x else self.e.ru32(p + 4 * i):08x}"
            for i, x in enumerate(self.e.rf32(p, st // 4))
        )

    vb = (0, 0, 0)

    def drawvb(self, a):
        vb, off, st = self.vb
        m = self.bufs.get(vb)
        if m and st:
            nv = {
                4: a[3] * 3,
                5: a[3] + 2,
                6: a[3] + 2,
                2: a[3] * 2,
                1: a[3],
                3: a[3] + 1,
            }[a[1]]
            for i in range(min(nv, self.nvert)):
                self.w("     v " + self.vert(m + off + (a[2] + i) * st, st))

    nvert = 4
    pixels = 100000

    def fake(self, nm):
        if nm not in self.names.values():
            p = self.e.alloc(64)
            vt = self.e.alloc(4 * 24)
            for i in range(24):
                self.e.wu32(vt + 4 * i, 0xD0000000 + i * 16)
            self.e.wu32(p, vt)
            self.names[p] = nm
            self.ref[p] = "sur"
        return [p for p, v in self.names.items() if v == nm][0]

    def res(self, t, nm, a, sp, this):
        e = self.e
        if nm == "Lock":
            if this not in self.bufs:
                self.bufs[this] = e.alloc(0x60000)
            e.wu32(a[3], self.bufs[this] + a[1])
            self.w(f"  lock {this:x} off{a[1]} size{a[2]} flags{a[4]:#x}", sp)
        elif nm == "GetSurfaceLevel":
            k = f"{self.tex(this)}.L{a[1]}"
            e.wu32(a[2], self.fake(k))
            self.w(f"  GetSurfaceLevel {k}")
        elif nm == "GetData":
            e.wu32(a[1], self.pixels)
            self.w(f"  query GetData -> {self.pixels}", sp)
        elif nm in ("Unlock", "AddRef", "Release"):
            return 1
        else:
            self.w(f"  res {this:x} {nm} " + " ".join(hex(x) for x in a[1:5]), sp)
        return 0


ST = {
    1: "colorop",
    2: "carg1",
    3: "carg2",
    4: "alphaop",
    5: "aarg1",
    6: "aarg2",
    11: "uvindex",
    24: "ttf",
}
SN = {1: "addrU", 2: "addrV", 5: "mag", 6: "min", 7: "mip", 8: "lodbias", 10: "aniso"}
OPN = {
    1: "off",
    2: "arg1",
    3: "arg2",
    4: "mod",
    5: "mod2x",
    6: "mod4x",
    7: "add",
    8: "addsigned",
    10: "sub",
    11: "addsmooth",
    12: "blenddiffA",
    13: "blendtexA",
    14: "blendfactorA",
    16: "blendcurA",
    25: "multiplyadd?25",
}
ARG = {
    0: "diffuse",
    1: "current",
    2: "texture",
    3: "tfactor",
    4: "specular",
    0x10: "1-diffuse",
    0x12: "1-texture",
}


def summary(log, init):
    """group the log: one line block per distinct pipeline state, in order"""
    st = dict(init)
    out = []
    last = None
    n = tri = 0
    cons = {}
    snap = {}

    def eff():
        def g(k, d="0x0"):
            return int(st.get(k, d), 16)

        r = [
            "rt=" + st.get("rt", "?"),
            "vs=" + st.get("vs", "?"),
            "ps=" + st.get("ps", "?"),
            st.get("fvf", ""),
        ]
        r.append(
            "Z"
            + ("T" if g("RS ZENABLE") else "-")
            + ("W" if g("RS ZWRITE") else "-")
            + f" f{g('RS ZFUNC')} cull{g('RS CULL')}"
        )
        r.append(
            f"blend {g('RS SRCBLEND')}/{g('RS DESTBLEND')} op{g('RS BLENDOP')}"
            if g("RS BLEND")
            else "opaque"
        )
        if g("RS ALPHATEST"):
            r.append(f"atest f{g('RS ALPHAFUNC')} ref{g('RS ALPHAREF')}")
        r.append(
            f"fog v{g('RS FOGVERTEX')} t{g('RS FOGTABLE')} col{g('RS FOGCOLOR'):x}"
            if g("RS FOG")
            else "nofog"
        )
        if g("RS SPECULAR"):
            r.append("SPECADD")
        r.append(
            f"cw{g('RS COLORWRITE'):x} light{g('RS LIGHTING')} tf{g('RS TFACTOR'):x} bias{g('RS DEPTHBIAS'):x}"
        )
        for s in range(4):
            if g(f"TSS {s} 1") == 1:
                break
            r.append(
                f"\n   s{s} [{OPN.get(g(f'TSS {s} 1'), g(f'TSS {s} 1'))} {ARG.get(g(f'TSS {s} 2'), g(f'TSS {s} 2'))},{ARG.get(g(f'TSS {s} 3'), g(f'TSS {s} 3'))} | a {OPN.get(g(f'TSS {s} 4'), g(f'TSS {s} 4'))} {ARG.get(g(f'TSS {s} 5'), g(f'TSS {s} 5'))},{ARG.get(g(f'TSS {s} 6'), g(f'TSS {s} 6'))}] uv{g(f'TSS {s} 11')} ttf{g(f'TSS {s} 24'):x} addr{g(f'SS {s} 1')}{g(f'SS {s} 2')} mag{g(f'SS {s} 5')} min{g(f'SS {s} 6')} mip{g(f'SS {s} 7')} bias{st.get(f'SS {s} 8')}"
            )
        return " ".join(r)

    texs = {}
    use = {}
    fr = ""

    def flush():
        if last:
            out.append(
                f"#{n} draws {tri} tris: {last}\n   tex: {dict(list(use.items())[:12])}\n   calls: {fr}\n   consts: "
                + " | ".join(f"c{k}={v[:150]}" for k, v in sorted(snap.items()))
            )

    for entry in log:
        w = entry.split()
        if not w:
            continue
        if w[0] == "RS":
            st["RS " + w[1]] = w[2]
        elif w[0] in ("TSS", "SS"):
            st[f"{w[0]} {w[1]} {w[2]}"] = w[3]
        elif w[0] == "TEX":
            texs[int(w[1])] = w[2]
        elif w[0] == "SetVertexShader":
            st["vs"] = w[1]
            st["fvf"] = st.get("fvf", "") if w[1] == "0" else st.get("decl", "")
        elif w[0] == "SetPixelShader":
            st["ps"] = w[1]
        elif w[0] == "SetVertexDeclaration":
            st["decl"] = st["fvf"] = w[1]
        elif w[0] == "FVF":
            st["fvf"] = entry
        elif w[0] == "SetRenderTarget":
            st["rt"] = w[2]
        elif w[0] in ("VSC", "PSC"):
            cons[("p" if w[0][0] == "P" else "") + f"{int(w[1]):02d}"] = entry.split(
                ":", 1
            )[1]
        elif w[0] in ("CLEAR", "VIEWPORT"):
            flush()
            last = None
            n = tri = 0
            use = {}
            out.append("** " + entry)
        elif w[0] in ("DRAW", "DRAWI", "DRAWUP"):
            e = eff()
            c = int([x for x in w if x.startswith("count")][0][5:])
            f = entry.split("<-")[1].split()
            if e != last or f[:4] != fr.split()[:4]:
                flush()
                last = e
                n = tri = 0
                use = {}
                snap.clear()
                snap.update(cons)
                cons.clear()
            fr = " ".join(f)
            n += 1
            tri += c
            k = "+".join(texs.get(s, "0") for s in range(4))
            use[k] = use.get(k, 0) + 1
    flush()
    return "\n".join(out)


def qpc(t, a):
    t.e.wu32(a[0], 0, 0)
    return 1, 1


def cs(t, a):
    return 0, 1


Tracer.K.update(
    IsBadHugeWritePtr=lambda t, a: (0, 2),
    IsBadWritePtr=lambda t, a: (0, 2),
    IsBadReadPtr=lambda t, a: (0, 2),
    IsBadHugeReadPtr=lambda t, a: (0, 2),
    QueryPerformanceCounter=qpc,
    EnterCriticalSection=cs,
    LeaveCriticalSection=cs,
    RtlEnterCriticalSection=cs,
    RtlLeaveCriticalSection=cs,
    GetTickCount=lambda t, a: (0, 0),
    timeGetTime=lambda t, a: (0, 0),
    GetCurrentThreadId=lambda t, a: (1, 0),
    GetLastError=lambda t, a: (0, 0),
    SetLastError=cs,
)
if __name__ == "__main__":
    A = sys.argv[1:]
    pokes = []
    fn, eax, stackon = 0x5257E0, 1, True
    pos = []
    while A:
        x = A.pop(0)
        if x == "--fn":
            fn = int(A.pop(0), 0)
        elif x == "--eax":
            eax = int(A.pop(0), 0)
        elif x == "--poke":
            p, v = A.pop(0).split("=")
            pokes.append((int(p, 0), int(v, 0)))
        else:
            pos.append(x)
    t = Tracer(pos[0], None)
    e = t.e
    for p, v in pokes:
        e.wu32(p, v)
    try:
        r = e.call(fn, eax=eax, max_insn=400_000_000)
        t.w(f"returned {r}")
    except BaseException as x:
        t.w(f"stopped: {x!r} eip {e.reg('eip'):x} frames {t.frames(e.reg('esp'))}")
    s = "\n".join(t.log) + "\n" + str(t.xlog)
    open(pos[1], "w").write(s) if len(pos) > 1 else print(s)
    if len(pos) > 2:
        open(pos[2], "w").write(summary(t.log, t.state))
    print(len(t.log), t.log[-1][:600], t.xlog)
