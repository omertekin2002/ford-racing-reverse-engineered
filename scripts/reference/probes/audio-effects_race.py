#!/usr/bin/env python3
"""A real race of the original with all its sounds, pass by pass: main loop 0x49a530 without input and gameflow. Test data of rust/crates/fr3-audio/tests/audio-effects_race.rs.
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_race.py SNAPSHOT OUT PASSES SCRIPT
SNAPSHOT: a race with a sound device (audio-effects_snapshots.py). SCRIPT: controls of the player as in trace.py.
OUT.bin: image of the world after the tick of each pass (world_dump.py), about 45 KB each. OUT.txt: head, then for each pass the sound events, the
places of the moving objects, what cars and listeners are
(`car_state` of audio-effects_passes.py, words of the listener) and the calls to the sound buffers. One-shots end after 30 passes here."""

import importlib
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from trace import Sim, script
from world_dump import Dump

P = importlib.import_module("audio-effects_passes")


def main():
    snapshot, out, passes, controls = sys.argv[1:5]
    s = Sim(snapshot)
    e = s.e
    snd = P.Sounds(e)
    humans = e.ru32(0x8D1410)
    snd.reset()
    # as after loading: rings at their newest voice
    order = {m: i for i, m in enumerate(snd.emitters)}
    for i in range(1, 18):
        node = first = e.ru32(0x8D0EB8 + 4 * i)
        ring = []
        while node and (node != first or not ring):
            ring.append((order[e.ru32(e.ru32(node))], node))
            node = e.ru32(node + 4)
        if ring:
            e.wu32(0x8D0EB8 + 4 * i, min(ring)[1])
    directors = [
        e.call(0x4EBBB0, eax=e.call(0x4EB320).eax, edx=i).eax for i in range(humans)
    ]
    for d in directors:
        e.wu32(e.ru32(e.ru32(d + 4) + 0x74) + 0x50, 0)
        flags = e.ru32(d + 4) + 0x78
        e.w(flags, bytes([e.r(flags, 1)[0] & 0xFE]))
    count = e.ru32(0x8D1418)
    voices = e.ru32(0x8D1478, count) if count > 1 else (e.ru32(0x8D1478),)
    cars = [e.ru32(e.ru32(v) + 4) for v in reversed(voices)]
    for c in cars:
        e.wu32(c + 0x27C, 0)  # boost loop held
    objects = [
        e.ru32(0x894D10) + 0x28 * i
        for i in range(e.call(0x45E660).eax if e.ru32(0x894D10) else 0)
    ]
    statics = []
    probe = e.watch(0x4DBF60, lambda e: statics.append(e.reg("edx")))
    e.call(0x4D20F0, eax=0xB)
    e.u.hook_del(probe)
    for x in statics:
        e.wu32(x, 0)
        for emitter in e.ru32(x + 0x1C, 2):
            if emitter:
                e.wu32(e.ru32(emitter + 0x30) + 0x54, 2)
    snd.reset()
    e.call(0x51D140, eax=2)
    e.wf32(0x5906F4, 0.7)

    text = []

    def words(a, n):
        return " ".join(f"{x:08x}" for x in e.ru32(a, n))

    text.append(
        f"race {e.r(e.call(0x49C580).eax, 16).split(bytes(1))[0].decode()} {humans} {e.call(0x49C5A0).eax}"
    )
    for c in cars:
        text.append(
            f"car {e.r(e.ru32(c + 0x208), 1)[0]} {int(e.ru32(c + 0x11C) in (5, 6))}"
        )
    text.append("objects " + " ".join(str(e.ru32(o)) for o in objects))
    text.append(f"channels {len(snd.channels)}")

    def place(e):
        volume = e.ru32(e.reg("esp") + 4)
        text.append(
            f"place {e.reg('eax')} {words(e.reg('edx'), 3)} {words(e.reg('ebx'), 3)} {volume:08x}"
        )

    def owner(voice):
        return next((i for i, c in enumerate(cars) if e.ru32(c + 0x27C) == voice), None)

    def boost(e):
        # the first update of a burn comes with the voice already noted (0x4f4146, 0x4f3c7c)
        i = owner(e.reg("eax"))
        text.append(f"boost {i} {words(e.reg('edx'), 3)} {words(e.reg('ebx'), 3)}")

    e.watch(0x493F80, place)
    e.watch(0x4940B0, boost)
    e.watch(0x494130, lambda e: text.append(f"boost {owner(e.reg('eax'))}"))
    e.watch(0x51CE20, lambda e: text.append(f"ui {e.reg('eax')}"))
    e.watch(0x51D140, lambda e: text.append(f"balance {e.reg('eax')}"))
    snd.log.clear()
    steer = script(controls)
    s._held = {}
    scratch = e.alloc(64)
    dump = Dump(snapshot)
    total = 0
    for n in range(int(passes)):
        text.append("pass")
        ended = [i for i, p in enumerate(snd.playing) if p and not snd.looped[i]]
        # one-shots last half a second here
        for i in ended:
            snd.age = getattr(snd, "age", {})
            key = (i, snd.starts[i])
            snd.age[key] = snd.age.get(key, 0) + 1
            if snd.age[key] == 30:
                snd.playing[i] = False
                text.append(f"ended {i} {snd.starts[i]}")
        e.call(0x472A90)
        human = [c for c in s.cars() if s._u(c[2] + 0x11C) == 5]
        if human:
            s.controls(human[0], **steer(n))
        s.tick()
        e.call(0x4D20F0, eax=0xB)
        e.call(0x4948D0)
        for c in cars:
            state = P.Out()
            P.car_state(e, state, c, scratch)
            text.append("state " + state.b.hex(" ", 4))
        for d in directors:
            listener = e.ru32(e.ru32(d + 4) + 0x74)
            rows = [words(listener + o, 3) for o in (0, 16, 32, 48, 0x40)]
            text.append("listener " + " ".join(rows))
        text.extend("object " + words(e.ru32(o + 4) + 0x40, 3) for o in objects)
        text.extend("call " + " ".join(str(x) for x in c) for c in snd.log)
        total += len(snd.log)
        snd.log.clear()
        dump.state(str(n), s.rd)
    dump.save(out + ".bin")
    with open(out + ".txt", "w") as f:
        f.write("\n".join(text) + "\n")
    print(len(snd.channels), "channels", total, "calls")


if __name__ == "__main__":
    main()
