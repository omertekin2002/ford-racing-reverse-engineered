#!/usr/bin/env python3
"""The running original in step with the port, pass by pass of the main loop: rust/crates/fr3-play/examples/lockstep.rs plays a script of keys in the port and gives the
original, pass by pass, the same keys and the same time, and compares what both have after each pass. SCRIPT: a file, or a name in lockstep_scripts.txt.

  lockstep.py N SCRIPT OUT [--golden NAME] [--save FILE|none] [--hz 60] [--draw] [--keep] [--sound] [--args "..."] [-- arguments of lockstep.rs]

--golden: what the original did becomes test data of fr3-play/tests/lockstep.rs, if nothing differed.

--sound: with music and announcer, played by the stand-ins of sound_calls.py; needs its sound device and python
(~/.local/share/fr3-tools/venv/bin/python). So do scripts with `# race` lines (the races of QUICK RACE, see there).

The recordings began with artifacts/reference/fr3run/SAVEDATA/AUTOSAVE/autosave as --save.

The original gets a clock that stands still while it computes (as that of `fr3-play capture`): each picture takes a tenth of a millisecond and lasts
until the next beat of a display of --hz, Sleep takes exactly its time. All that is replaced is outside of the game: QueryPerformanceCounter, timeGetTime, GetTickCount and Sleep of the main thread, the wait for the display
of FR3AddOns (P:3a60), the state of the keyboard, and, without --draw, the triangles that Direct3D gets (nothing asks for them). --keep: it stands there at the end. The main loop stops at the start of each pass
(0x49a559) until it is let go on."""

import json
import os
import shutil
import struct
import subprocess
import sys
import time
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
DATA = R + "/rust/crates/fr3-play/tests/data/lockstep_"
B = 0x8FDC00  # the unused end of .bss, 0x400 bytes, may be executed
LOOP = 0x49A559
# numbers at B, see `struct Cave` in lockstep.rs
SOURCE = """
.intel_syntax noprefix
.set B, 0x8fdc00
.set budget, B
.set arrivals, B+4
.set request, B+8
.set clock, B+0x30
.set beat, B+0x38
.set quotient, B+0x40
.set rest, B+0x44
.set left, B+0x48
.set hertz, B+0x4c
.set reads, B+0x50
.set thread, B+0x54
.set real_counter, B+0x58
.set real_time, B+0x5c
.set real_sleep, B+0x60
.set real_ticks, B+0x64
.set pictures, B+0x68
.set vsync, B+0x6c
.set own, B+0x2c
.set bits, B+0x80
base:
.org 0xa0
keys:                 # GetDeviceState: a bit for each key at `bits`, if [own] is set, else what lies in the buffer already
  cmp dword ptr [own], 0
  je 3f
  cmp dword ptr [0x5878ac], 0
  jne 1f
  mov eax, 0x8007001e # without the focus: DIERR_INPUTLOST
  jmp 4f
1: push ecx
  push edx
  mov edx, [esp+20]
  xor ecx, ecx
2: bt dword ptr [bits], ecx
  sbb eax, eax
  and eax, 0x80
  mov [edx+ecx], al
  inc ecx
  cmp ecx, 256
  jb 2b
  pop edx
  pop ecx
3: xor eax, eax
4: test eax, eax
  ret 12
.org 0x100
  .long B + gate - base
  .long B + counter - base
  .long B + milliseconds - base
  .long B + sleep - base
  .long B + display - base
  .long B + nothing4 - base
  .long B + nothing5 - base
  .long B + nothing7 - base
  .long B + nothing9 - base
  .long B + keys - base
gate:
  pushad
  pushfd
  mov eax, fs:[0x24]
  mov [thread], eax
  inc dword ptr [arrivals]
1: cmp dword ptr [budget], 0
  jne 3f
  cmp dword ptr [request], 0
  je 2f
  mov eax, [B+0x10]
  mov edx, [B+0x14]
  mov ebx, [B+0x18]
  mov ecx, [B+0x1c]
  call dword ptr [B+0xc]
  mov [B+0x24], eax
  mov dword ptr [request], 0
  jmp 1b
2: push 0
  call dword ptr [real_sleep]
  jmp 1b
3: dec dword ptr [budget]
  popfd
  popad
  jmp dword ptr [B+0x28]
counter:
  mov eax, fs:[0x24]
  cmp eax, [thread]
  je 1f
  jmp dword ptr [real_counter]
1: inc dword ptr [reads]
  cmp dword ptr [reads], 100000
  jb 2f
  call advance
2: mov edx, [esp+4]
  mov eax, [clock]
  mov [edx], eax
  mov eax, [clock+4]
  mov [edx+4], eax
  mov eax, 1
  ret 4
milliseconds:
  mov eax, fs:[0x24]
  cmp eax, [thread]
  je 1f
  jmp dword ptr [real_time]
1: push ecx
  mov eax, [clock]
  mov edx, [clock+4]
  mov ecx, 10000
  div ecx
  pop ecx
  ret
sleep:
  mov eax, fs:[0x24]
  cmp eax, [thread]
  je 1f
  jmp dword ptr [real_sleep]
1: mov dword ptr [reads], 0
  mov eax, [esp+4]
  test eax, eax
  jne 2f
  cmp dword ptr [esp], 0x4f91e8   # Sleep(0) where the game waits by it
  jne 3f
  call advance
3: cmp dword ptr [esp], 0x412fea  # and before a picture: to make one takes a tenth of a millisecond
  jne 4f
  add dword ptr [clock], 1000
  adc dword ptr [clock+4], 0
4: ret 4
2: mov edx, 10000
  mul edx
  add [clock], eax
  adc [clock+4], edx
  ret 4
advance:
  push ecx            # to the next tenth of a millisecond since the start of the game's units, 0x5ad20c
  mov eax, [clock]
  mov edx, [clock+4]
  sub eax, [0x5ad20c]
  sbb edx, [0x5ad210]
  add eax, 999        # one count behind it: at the tenth itself the game still calculates the one before
  adc edx, 0
  mov ecx, 1000
  div ecx
  mul ecx
  add eax, 1
  adc edx, 0
  add eax, [0x5ad20c]
  adc edx, [0x5ad210]
  mov [clock], eax
  mov [clock+4], edx
  mov dword ptr [reads], 0
  pop ecx
  ret
display:
  pushad
1: mov eax, [beat]
  mov edx, [beat+4]
  cmp edx, [clock+4]
  jb 2f
  ja 4f
  cmp eax, [clock]
  ja 4f
2: add eax, [quotient]
  adc edx, 0
  mov ecx, [left]
  add ecx, [rest]
  cmp ecx, [hertz]
  jb 3f
  sub ecx, [hertz]
  add eax, 1
  adc edx, 0
3: mov [left], ecx
  mov [beat], eax
  mov [beat+4], edx
  jmp 1b
4: mov [clock], eax
  mov [clock+4], edx
  mov ebx, [vsync]
  mov [ebx], eax
  mov [ebx+4], edx
  mov dword ptr [reads], 0
  inc dword ptr [pictures]
  popad
  ret
nothing4: xor eax, eax
  ret 16
nothing5: xor eax, eax
  ret 20
nothing7: xor eax, eax
  ret 28
nothing9: xor eax, eax
  ret 36
"""


def assemble(folder):
    with open(folder + "/cave.s", "w") as f:
        f.write(SOURCE)
    subprocess.run(["as", "--32", "-o", folder + "/cave.o", folder + "/cave.s"], check=True)
    subprocess.run(["objcopy", "-O", "binary", folder + "/cave.o", folder + "/cave.bin"], check=True)
    with open(folder + "/cave.bin", "rb") as f:
        code = f.read()
    assert len(code) <= 0x400
    names = "gate counter milliseconds sleep display nothing4 nothing5 nothing7 nothing9 keys".split()
    return code[0xA0:], dict(zip(names, struct.unpack_from(f"<{len(names)}I", code, 0x100), strict=True))


class Kept(Ref):
    """An instance that takes the place of the one that --keep left, before somebody else does."""

    has_place = False

    def stop(self):
        kept = os.path.exists(self.dir + "/pids") and not self.has_place
        super().stop()
        if kept:
            with open(self.dir + "/pids", "w") as f:
                f.write("0 0")
            self.has_place = True

    def slot(self, limit=3):
        if not self.has_place:
            super().slot(limit)
        self.has_place = True


def make_copy(ref):
    """The copy of the game that an instance runs, if there is none yet."""
    if not os.path.exists(ref.game):
        os.makedirs(ref.dir, exist_ok=True)
        ref.start(size="640x480", wait=0, args="nomusic nostream")
        ref.stop()


class Original:
    """The original, stopped at the first pass of its main loop, with a clock of its own."""

    def __init__(self, n, folder, save=None, hz=60, draw=False, args="nomusic nostream", size="640x480"):
        self.ref = Kept(n)
        os.makedirs(self.ref.dir, exist_ok=True)
        code, stub = assemble(folder)
        make_copy(self.ref)  # the save file must be there before the start
        self.file = f"{self.ref.game}/SAVEDATA/AUTOSAVE/autosave"
        if save == "none":
            if os.path.exists(self.file):
                os.remove(self.file)
        elif save:
            os.makedirs(os.path.dirname(self.file), exist_ok=True)
            with open(save, "rb") as f:
                data = f.read()
            with open(self.file, "wb") as f:
                f.write(data)
        if not self.ref.start(size=size, wait=0, ttl=3000, args=args):
            raise RuntimeError("no start")
        self.pid = self.ref.pid()
        end = time.time() + 60
        while not (plugin := self.plugin()):
            if time.time() > end:
                raise RuntimeError("no plugin")
            time.sleep(0.05)
        self.mem = open(f"/proc/{self.pid}/mem", "r+b", 0)
        while True:  # until the plugin has put a call of its own there, in the place of the game's
            old = self.rd(LOOP, 5)
            if old[0] == 0xE8 and 0 < LOOP + 5 + struct.unpack("<i", old[1:])[0] - plugin < 0x200000:
                break
            if time.time() > end:
                raise RuntimeError(f"the plugin does not change the main loop: {old.hex()}")
            time.sleep(0.02)
        time.sleep(0.5)
        self.wr(B, bytes(0x400))
        self.wr(B + 0xA0, code)
        self.w32(B + 0x60, self.u32(0x5426F4))
        self.w32(B + 0x28, LOOP + 5 + struct.unpack("<i", old[1:])[0] & 0xFFFFFFFF)
        self.wr(LOOP, b"\xe8" + struct.pack("<i", stub["gate"] - LOOP - 5))
        end = time.time() + 240
        while not self.u32(B + 4):
            if time.time() > end or not os.path.exists(f"/proc/{self.pid}"):
                raise RuntimeError("the main loop does not begin")
            time.sleep(0.02)
        # exe: counter, time, sleep; plugin: counter, sleep, ticks
        self.w32(B + 0x58, self.u32(0x5426B8), self.u32(0x5424C8))
        self.w32(B + 0x64, self.u32(plugin + 0x2E068))
        self.w32(B + 0x6C, plugin + 0xC7FB0)
        self.w32(B + 0x40, 10_000_000 // hz, 10_000_000 % hz, 0, hz)
        for at, name in (
            (0x5426B8, "counter"),
            (0x5424C8, "milliseconds"),
            (0x5426F4, "sleep"),
            (plugin + 0x2E054, "counter"),
            (plugin + 0x2E05C, "sleep"),
            (plugin + 0x2E068, "milliseconds"),
        ):
            self.w32(at, stub[name])
        self.wr(plugin + 0x3A60, b"\xe9" + struct.pack("<i", stub["display"] - (plugin + 0x3A60) - 5))
        # GetDeviceState of the keyboard
        assert self.rd(0x47820D, 3) == bytes.fromhex("ff5624"), "the keyboard is changed"
        self.wr(0x47820D, bytes.fromhex("e8") + struct.pack("<i", stub["keys"] - 0x478212))
        # the call is longer than what it replaces: the flags that the jump behind it reads come from `keys`
        self.w32(0x5B3488, hz)
        if not draw:
            methods = self.u32(self.u32(0x5B36F4))
            for slot, name in ((81, "nothing4"), (82, "nothing7"), (83, "nothing5"), (84, "nothing9")):
                self.w32(methods + 4 * slot, stub[name])

    def plugin(self):
        with open(f"/proc/{self.pid}/maps") as f:
            at = [int(line.split("-")[0], 16) for line in f if "FR3AddOns.asi" in line]
        return min(at, default=0)

    def rd(self, a, n):
        self.mem.seek(a)
        return self.mem.read(n)

    def wr(self, a, data):
        self.mem.seek(a)
        self.mem.write(data)

    def u32(self, a):
        return struct.unpack("<I", self.rd(a, 4))[0]

    def w32(self, a, *values):
        self.wr(a, struct.pack(f"<{len(values)}I", *values))


def compare_saves(out):
    """Bytes 4 to 23 hold the address of a buffer and rubbish in the original."""
    with open(out + "/autosave.original", "rb") as f, open(out + "/autosave.port", "rb") as g:
        a, b = f.read(), g.read()
    bad = [i for i, (x, y) in enumerate(zip(a, b, strict=False)) if x != y and not 4 <= i < 24]
    print(f"save files: {len(a)} and {len(b)} bytes, {len(bad)} differ {bad[:12]}")


def pack(out, name, save):
    """Joins the recording with the save file and writes both as the tests read them."""
    with open(out + "/report.json") as f:
        kinds = json.load(f)["kinds"]
    if kinds:
        print(f"no test data: {kinds} kinds of differences")
        return

    def write(path, data):
        with open(path, "wb") as f:
            f.write(struct.pack("<I", len(data)) + zlib.compress(data, 9))
        print(path, os.path.getsize(path), "bytes")

    with open(out + "/recording", "rb") as f, open(out + "/autosave.original", "rb") as g:
        recording, end = f.read(), g.read()
    write(f"{DATA}{name}.bin", recording + end[:4] + bytes(20) + end[24:])
    with open(save, "rb") as f:
        write(DATA + "start.bin", f.read())


def main():
    a = sys.argv[1:]
    more = a[a.index("--") + 1 :] if "--" in a else []
    a = a[: a.index("--")] if "--" in a else a
    if len(a) < 3:
        sys.exit(__doc__)

    def opt(k, d=None):
        return a[a.index(k) + 1] if k in a else d

    n, script, out = a[:3]
    os.makedirs(out, exist_ok=True)
    if not os.path.exists(script):
        with open(os.path.splitext(os.path.abspath(__file__))[0] + "_scripts.txt") as f:
            own = dict(part.split("\n", 1) for part in f.read().split("== ")[1:])
        with open(out + "/script.txt", "w") as f:
            f.write(own[script])
        script = out + "/script.txt"
    save, hz = opt("--save"), int(opt("--hz", 60))
    with open(script) as f:
        races = [line[7:] for line in f if line.startswith("# race ")]
    sound = "--sound" in a
    if races or sound:
        import sound_calls
    o, pulse = None, None
    if sound:
        pulse = sound_calls.L.Pulse().__enter__()
        os.environ["PULSE_SERVER"] = "unix:" + pulse.sock
        more.append("--sound")
    try:
        if races:
            make_copy(Ref(int(n)))
        for i, line in enumerate(races):
            sound_calls.quick_race(Ref(int(n)).game, i + 1, line)
        o = Original(int(n), out, save, hz, "--draw" in a, opt("--args", "nostream" if sound else "nomusic nostream"))
        if sound:
            sound_calls.install(o, out)
        own = ["--save", save] if save and save != "none" else []
        name = opt("--golden")
        if name:
            own += ["--record", out + "/recording"]
        program = os.environ.get("CARGO_TARGET_DIR", R + "/rust/target") + "/release/examples/lockstep"
        done = subprocess.run([program, "--pid", str(o.pid), "--script", script, "--out", out, "--hz", str(hz), *own, *more], cwd=R + "/rust")
        if os.path.exists(o.file):
            with open(o.file, "rb") as f, open(out + "/autosave.original", "wb") as t:
                t.write(f.read())
            compare_saves(out)
        if name and done.returncode == 0 and os.path.exists(out + "/recording"):
            pack(out, name, save)
    finally:
        if "--keep" not in a or not o:
            (o.ref if o else Ref(n)).stop()
        if races:  # the copy of the game gets its own files back
            for i in range(1, len(races) + 1):
                own = f"DATA/ASCII/GAMEPLAY/QRACE_{i}.DAT"
                if not os.path.islink(f"{Ref(n).game}/{own}"):
                    shutil.copy(f"{R}/game/{own}", f"{Ref(n).game}/{own}")
        if pulse:
            pulse.__exit__(None, None, None)
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
