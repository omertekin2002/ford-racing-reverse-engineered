#!/usr/bin/env python3
"""List every car's shapes, sub-object names, liveries, light lists and textures from bininfo.BIN.  render-cars_names.py [-v]"""

import struct
import glob
import os
import sys
import collections

G = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "../../../game/3DDATA/CARS/*"
)
T = "shapes subObjects cameras liveries skeletal links lights boundary texTransforms unknown textures".split()


def info(p):
    b = open(p, "rb").read()
    (n,) = struct.unpack_from("<I", b)
    first = None
    o = 4
    out = []
    # 11 tables: count, then that many absolute offsets
    for _t in T:
        if first and o >= first:
            break
        (c,) = struct.unpack_from("<I", b, o)
        o += 4
        v = struct.unpack_from(f"<{c}I", b, o)
        o += 4 * c
        if v and first is None:
            first = min(v)
        out.append([b[x : b.index(0, x)].decode("latin1") for x in v])
    return dict(zip(T, out, strict=False))


if __name__ == "__main__":
    sub = collections.Counter()
    liv = collections.Counter()
    lights = collections.Counter()
    sh = collections.Counter()
    n = 0
    for d in sorted(glob.glob(G)):
        i = info(d + "/bininfo.BIN")
        n += 1
        if "-v" in sys.argv:
            print(os.path.basename(d), i)
        for k, c in (("subObjects", sub), ("liveries", liv), ("lights", lights)):
            c.update(set(i.get(k, [])))
        sh.update([str(len(i["shapes"]))])
    print(n, "cars")
    print("sub-objects", sorted(sub.items(), key=lambda x: -x[1]))
    print("liveries", liv)
    print("lights", lights)
    print("shape counts", sh)
