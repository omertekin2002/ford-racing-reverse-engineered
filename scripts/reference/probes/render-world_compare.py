#!/usr/bin/env python3
"""Compares pictures of fr3-render with those of the original: numbers for each pair, a sheet original | port | difference x 4.
  render-world_compare.py DIR [NAME ...]      renders DIR/NAME.txt with examples/render_scene and compares with DIR/NAME.png
                       [--sheet OUT.png] [--no-render] [--mask X0,Y0,X1,Y1]
Numbers: share of pixels whose largest channel difference is 0, <= 2, <= 8, > 32; mean absolute difference (0..255); PSNR."""

import glob
import os
import subprocess
import sys

import numpy as np
from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
EXE = ROOT + "/rust/target/release/examples/render_scene"


def compare(a, b):
    d = np.abs(a.astype(int) - b.astype(int))
    m = d.max(axis=2)
    mse = (d**2).mean()
    return dict(
        same=(m == 0).mean(),
        le2=(m <= 2).mean(),
        le8=(m <= 8).mean(),
        gt32=(m > 32).mean(),
        mean=d.mean(),
        psnr=99 if mse == 0 else 10 * np.log10(255**2 / mse),
    )


def main():
    a = sys.argv[1:]
    def opt(k):
        return a.pop(a.index(k) + 1) if k in a else None
    sheet, mask = opt("--sheet"), opt("--mask")
    render = "--no-render" not in a
    a = [x for x in a if not x.startswith("--")]
    d = a[0]
    names = a[1:] or sorted(
        os.path.basename(x)[:-4]
        for x in glob.glob(d + "/*.txt")
        if os.path.exists(x[:-4] + ".png")
    )
    if render:
        args = [x for n in names for x in (f"{d}/{n}.txt", f"{d}/{n}.port.png")]
        subprocess.run([EXE, ROOT + "/game", *args], check=True)
    rows = []
    for n in names:
        o = np.asarray(Image.open(f"{d}/{n}.png").convert("RGB"))
        p = np.asarray(Image.open(f"{d}/{n}.port.png").convert("RGB"))
        if mask:
            x0, y0, x1, y1 = map(int, mask.split(","))
            o, p = o[y0:y1, x0:x1], p[y0:y1, x0:x1]
        r = compare(o, p)
        print(
            f"{n:12} same {r['same']:.4f}  <=2 {r['le2']:.4f}  <=8 {r['le8']:.4f}  >32 {r['gt32']:.4f}  mean {r['mean']:.3f}  psnr {r['psnr']:.1f}"
        )
        diff = np.clip(np.abs(o.astype(int) - p.astype(int)) * 4, 0, 255).astype("u1")
        rows.append(np.hstack([o, p, diff]))
    if sheet:
        Image.fromarray(np.vstack(rows)).save(sheet)


if __name__ == "__main__":
    main()
