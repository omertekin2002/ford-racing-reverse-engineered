"""The original's background loader (0x408960 .. 0x408e60, 0x438900, 0x43b6a0, 0x423880) in the emulator, for the probes of the menus: the queue and its
passes are the original's, only the files themselves are not read."""

QUEUE = 0x5A8F20
TABLES = ((0x5A68A0, 0x2680), (QUEUE, 8), (0x751A50, 0xF0), (0x751B40, 0x1180))
ARCHIVES, PICTURES, GROUPS, LOADING = 0x58CFC0, 0x58CFBC, 0x639C20, 0x58CFB8
SET = 0x118
# f32::MIN, for a text that no scale moves: `UNSCALED` of fr3-api
UNSCALED = "ff7fffff"


def install(s):
    """s: a probe with `e`, `word` and `malloc`."""
    e = s.e
    for a, v in ((0x40B8D0, 16), (0x40BED0, 1), (0x40C100, 0), (0x40C000, 0), (0x40B7A0, 0), (0x438AD0, 0), (0x423B20, 0)):
        e.hook(a, lambda e, v=v: v)
    e.hook(0x401A70, lambda e: s.malloc(16), 4)
    e.hook(0x40BA30, lambda e: unpacked(s, e), 4)
    e.hook(0x43ACC0, lambda e: e.u.mem_write(0x751B40 + SET * (e.reg("edx") >> 8 & 15), bytes(SET)))
    # of what runs in each pass (0x401140) only the sets of models: a jump to 0x43b6a0
    e.u.mem_write(0x401140, b"\xe9" + (0x43B6A0 - 0x401145).to_bytes(4, "little"))
    reset(s)


def reset(s):
    """Nothing is loaded and nothing is wanted; pictures of all groups may be there, as in the menus."""
    for a, n in TABLES:
        s.e.u.mem_write(a, bytes(n))
    for a, v in ((ARCHIVES, 0), (PICTURES, 0), (GROUPS, 0xFFFFFFFF), (LOADING, 1)):
        s.word(a, v)


def unpacked(s, e):
    p, to = s.malloc(16), e.reg("ebx")
    if to:
        for i in range(3):
            s.word(to + 4 * i, p)
    return p


def passed(s):
    """The main loop at 0x49a565: it comes first in a pass, so here behind all else of the pass before."""
    s.e.call(0x408BD0, eax=1)
    s.e.call(0x423880)


def write_down_text(s):
    """Lets 0x41f140, which draws a text outside the menus, run until it knows the place (0x41f1ea), then writes the text down."""
    e = s.e
    stub = s.malloc(16)
    e.u.mem_write(stub, b"\xc3")

    def text(e):
        bp = e.reg("ebp")
        x, y = s.hexes(bp - 0x60, 1), s.hexes(bp - 0x64, 1)
        style, turned, scaled = s.u(bp + 0x10), s.u(bp + 0x14), s.u(bp + 0x24)
        assert not turned and not scaled  # 0x41f510, 0x41f961: not filtered at 640x480
        w, h = map(float, s.size)
        s.log.append(
            f"text {s.ws(e.reg('edi'))!r} {x} {y} font {s.u(0x58C7E4)} {style} {s.u(0x5B1490):08x} about {UNSCALED} {UNSCALED} scale 3f800000 "
            f"clip 00000000 00000000 {e.f(w):08x} {e.f(h):08x}"
        )

    e.hook(stub, text)
    call = b"\xe8" + ((stub - 0x41F1EF) & 0xFFFFFFFF).to_bytes(4, "little")
    # then 0.0 as the width, the registers, ret 0x2c
    e.u.mem_write(0x41F1EA, call + bytes.fromhex("d9ee8d65ec5f5e5a595b5dc22c00"))
