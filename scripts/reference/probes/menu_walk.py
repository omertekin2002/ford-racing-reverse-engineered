#!/usr/bin/env python3
"""The finished pictures of the running original beside those of the port, after every pass of the main loop, on a way through the menus:
rust/crates/fr3-play/examples/menu_walk.rs plays the script (its words are described there) in the port and hands the original the same keys and the same time.

  menu_walk.py N SCRIPT OUT [--save FILE|none|new|half|half7|last|many|all] [--size 640x480] [--hz 60] [--language 0] [--player NAME] [-- arguments of menu_walk.rs]

  menu_walk.py N serve FILE OUT        several ways one after the other: FILE has the arguments of one in each line, WAY [--save ..]; lines that are added while
                                       it runs count too. Ends when nothing has come for a minute.

SCRIPT: a file, or a name in menu_walk.txt. OUT gets a picture for each place that differs: original, port, difference times 8. new, half, half7, last, many, all: save files
that the port writes; they are the same start for both."""

import os
import re
import struct
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lockstep

R = lockstep.R
B = lockstep.B
# the unused end of the last page of the program's code
GRAB = 0x541800
SOURCE = """
.intel_syntax noprefix
.set B, 0x8fdc00
.set surface, B+0x70
.set locked, B+0x74
  push esi
  push edi
  sub esp, 36
  mov esi, [0x5b36f4]
  mov edi, [esi]
  cmp dword ptr [surface], 0
  je 1f
  mov eax, [surface]          # UnlockRect of the picture before
  mov ecx, [eax]
  push eax
  call [ecx+56]
1: lea eax, [esp+32]
  push eax                    # GetBackBuffer
  push 0
  push 0
  push 0
  push esi
  call [edi+72]
  cmp dword ptr [surface], 0
  jne 2f
  mov eax, [esp+32]           # GetDesc, CreateOffscreenPlainSurface in system memory
  mov ecx, [eax]
  mov edx, esp
  push edx
  push eax
  call [ecx+48]
  mov eax, [esp]
  mov ecx, [esp+24]
  mov edx, [esp+28]
  push 0
  push B+0x70
  push 2
  push eax
  push edx
  push ecx
  push esi
  call [edi+144]
2: push [surface]             # GetRenderTargetData
  push [esp+36]
  push esi
  call [edi+128]
  mov eax, [esp+32]           # Release
  mov ecx, [eax]
  push eax
  call [ecx+8]
  mov eax, [surface]          # LockRect
  mov ecx, [eax]
  push 16
  push 0
  push B+0x74
  push eax
  call [ecx+52]
  add esp, 36
  pop edi
  pop esi
  ret
"""


def grab(folder):
    with open(folder + "/grab.s", "w") as f:
        f.write(SOURCE)
    subprocess.run(["as", "--32", "-o", folder + "/grab.o", folder + "/grab.s"], check=True)
    subprocess.run(["objcopy", "-O", "binary", folder + "/grab.o", folder + "/grab.bin"], check=True)
    with open(folder + "/grab.bin", "rb") as f:
        return f.read()


def apart(command):
    """Runs the port where it has a network of its own, only with loopback: both open the ports 2300 and 4097, and the second one to come would end with a box."""
    import fcntl
    import socket

    os.unshare(os.CLONE_NEWNET)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        # SIOCSIFFLAGS: IFF_UP
        fcntl.ioctl(s, 0x8914, struct.pack("16sh14x", b"lo", 1))
    os.execv(command[0], command)


def settings(folder, language, player):
    """What the game reads from the registry at its start: both are only written into the copy of this instance."""
    values = []
    if language:
        # Windows' number of the language, and that of the game
        values.append(f'"Language"=dword:{ {2: 12, 3: 7, 4: 16, 5: 10}[language]:08x}')
    if player:
        values.append(f'"Player Name"="{player}"')
    path = folder + "/prefix/system.reg"
    with open(path, encoding="latin1") as f:
        text = f.read()
    text = re.sub(r"(?ms)^\[Software\\\\(Wow6432Node\\\\)?Empire Interactive\\\\Ford Racing 3\].*?(?=^\[|\Z)", "", text)
    for node in ("", "Wow6432Node\\\\") if values else ():
        text += f"\n[Software\\\\{node}Empire Interactive\\\\Ford Racing 3] 1700000000\n" + "\n".join(values) + "\n"
    os.remove(path)
    with open(path, "w", encoding="latin1") as f:
        f.write(text)


def script(name, folder):
    if os.path.exists(name):
        return name
    with open(os.path.dirname(os.path.abspath(__file__)) + "/menu_walk.txt") as f:
        parts = re.split(r"(?m)^== *(\S+).*\n", f.read())
    path = f"{folder}/script.txt"
    with open(path, "w") as f:
        text = dict(zip(parts[1::2], parts[2::2], strict=True))[name]
        f.write(text.replace("EVERY_KEY", " ".join(f"Return:2+5 x{k:02x}:2+8" for k in range(1, 256))))
    return path


def main():
    a = sys.argv[1:]
    if a[:1] == ["apart"]:
        apart(a[1:])
    more = a[a.index("--") + 1 :] if "--" in a else []
    a = a[: a.index("--")] if "--" in a else a
    if len(a) < 3:
        sys.exit(__doc__)

    def opt(k, d=None):
        return a[a.index(k) + 1] if k in a else d

    n = int(a[0])
    if a[1] != "serve":
        sys.exit(walk(n, a[1], os.path.realpath(a[2]), opt, more, Place(n)))
    place, done, last = Place(n), 0, time.time()
    try:
        while time.time() - last < 60:
            with open(a[2]) as f:
                lines = [line.split() for line in f if line.strip()]
            if done < len(lines):
                words = lines[done]
                done += 1
                name = "_".join(w.strip("-") for w in words if w not in ("--save", "--size", "--language"))
                out = f"{os.path.realpath(a[3])}/{name}"
                os.makedirs(out, exist_ok=True)

                def of(k, d=None, words=words):
                    return words[words.index(k) + 1] if k in words else d

                print(words, flush=True)
                with open(out + "/log.txt", "w") as log:
                    walk(n, words[0], out, of, more, place, log)
                last = time.time()
                continue
            if done:
                place.hold()
            time.sleep(1)
    finally:
        place.give_back()


class Place(lockstep.Kept):
    """The place of this instance among those that may run, kept from one way to the next."""

    def start(self, *a, **kw):
        # a whole way takes long on a busy machine
        return super().start(*a, **(kw | {"ttl": 9000}))

    def stop(self):
        super().stop()
        if self.has_place:
            with open(self.dir + "/pids", "w") as f:
                f.write("0 0")
            self.hold()

    def hold(self):
        """A place without a program counts for a while (fr3ref.py): the next minute."""
        os.utime(self.dir + "/pids", (time.time() + 60,) * 2)

    def give_back(self):
        self.has_place = False
        lockstep.Ref.stop(self)


def walk(n, name, out, opt, more, place, log=None):
    os.makedirs(out, exist_ok=True)
    for old in os.listdir(out):
        if old.endswith(".png"):
            os.remove(f"{out}/{old}")
    program = os.environ.get("CARGO_TARGET_DIR", R + "/rust/target") + "/release/examples/menu_walk"
    save, size, hz, language = opt("--save", "none"), opt("--size", "640x480"), int(opt("--hz", 60)), int(opt("--language", 0))
    if re.fullmatch(r"new|half\d*|last|many|all", save):
        subprocess.run([program, "--make", save, "--out", out + "/save", "--language", str(language)], cwd=R + "/rust", check=True)
        save = out + "/save"
    code = 1
    try:
        lockstep.Kept = lambda _: place
        if not os.path.exists(place.dir + "/prefix"):
            place.start(size=size, wait=0)
            place.stop()
        settings(place.dir, language, opt("--player"))
        o = lockstep.Original(n, out, save, hz, True, size=size)
        blob = grab(out)
        assert not any(o.rd(GRAB, len(blob))), "the end of the code is used"
        o.wr(GRAB, blob)
        o.w32(B + 0x7C, GRAB)
        own = ["--save", save] if save != "none" else []
        command = [sys.executable, os.path.abspath(__file__), "apart", program, "--pid", o.pid, "--script", script(name, out), "--out", out, "--hz", hz, "--size", size]
        command += ["--language", language, "--display", place.disp, *own, *more]
        code = subprocess.run([str(x) for x in command], cwd=R + "/rust", stdout=log, stderr=log).returncode
        if os.path.exists(o.file):
            with open(o.file, "rb") as f, open(out + "/autosave.original", "wb") as t:
                t.write(f.read())
    except (RuntimeError, AssertionError, OSError) as error:
        print(name, "failed:", repr(error), file=log or sys.stdout, flush=True)
    finally:
        place.stop() if log else place.give_back()
    return code


if __name__ == "__main__":
    main()
