#!/usr/bin/env python3
"""Bake KuroCat's seat sprite (MIT, (c) qianyiai) into device-ready assets for
cpzcat: premultiplied RGBA sprites + a puffy relief mesh for the 3D mode.

    python bake.py <kurocat art dir> <out dir> [scale]

Writes: body.rgba, tail.rgba, body.mesh, scene.txt
"""
import json
import os
import struct
import sys

import numpy as np
from PIL import Image, ImageFilter

ART = sys.argv[1] if len(sys.argv) > 1 else "."
OUT = sys.argv[2] if len(sys.argv) > 2 else "assets"
SCALE = float(sys.argv[3]) if len(sys.argv) > 3 else 0.26
os.makedirs(OUT, exist_ok=True)

seat = Image.open(os.path.join(ART, "seats", "black.webp")).convert("RGBA")
layout = json.load(open(os.path.join(ART, "seats", "layout.json")))
regions = layout["regions"]
bx, by, bw, bh, _, _ = regions[0]          # body
tx, ty, tw, th, _, _ = regions[1]          # tail strip


def premul(im):
    a = np.asarray(im).astype(np.float32) / 255.0
    a[..., :3] *= a[..., 3:4]
    return a


def to_bytes(arr):
    return (np.clip(arr, 0, 1) * 255.0 + 0.5).astype(np.uint8).tobytes()


def crop(im, box, size):
    c = im.crop((box[0], box[1], box[0] + box[2], box[1] + box[3]))
    return c.resize(size, Image.LANCZOS)


body_w = max(1, round(bw * SCALE))
body_h = max(1, round(bh * SCALE))
tail_w = max(1, round(tw * SCALE))
tail_h = max(1, round(th * SCALE))

body = crop(seat, (bx, by, bw, bh), (body_w, body_h))
tail = crop(seat, (tx, ty, tw, th), (tail_w, tail_h))

# --- premultiplied RGBA, resized in premultiplied space to avoid dark fringes
def premul_resize(im, size):
    a = premul(im)
    chans = [Image.fromarray(a[..., i], mode="F").resize(size, Image.LANCZOS) for i in range(4)]
    out = np.stack([np.asarray(c, dtype=np.float32) for c in chans], axis=-1)
    return out


body_pm = premul_resize(body, (body_w, body_h))
tail_pm = premul_resize(tail, (tail_w, tail_h))


def key_out_black(img, ramp=10.0):
    """The seat atlas is RGB on a pure-black background: rebuild alpha from luma
    so the sprite cuts out cleanly (edge pixels ramp instead of aliasing)."""
    a = np.array(img[..., :3], dtype=np.float32)      # already 0..1, premultiplied
    luma = a.max(axis=-1)
    alpha = np.clip(luma / (ramp / 255.0), 0.0, 1.0)
    a[..., :3] *= alpha[..., None]
    return np.concatenate([a, alpha[..., None]], axis=-1)


body_pm = key_out_black(body_pm)
tail_pm = key_out_black(tail_pm)
open(os.path.join(OUT, "body.rgba"), "wb").write(to_bytes(body_pm))
open(os.path.join(OUT, "tail.rgba"), "wb").write(to_bytes(tail_pm))

# --- relief: distance-ish field from the alpha, then normals
alpha = body_pm[..., 3]
ai = Image.fromarray((np.clip(alpha, 0, 1) * 255).astype(np.uint8), mode="L")
dome = ai.filter(ImageFilter.GaussianBlur(body_w * 0.10))
d = np.asarray(dome, dtype=np.float32) / 255.0
d = np.clip(d / (d.max() or 1.0), 0, 1) ** 0.75
zmax = body_h * 0.22 * SCALE / 0.26      # keep the plush look at any scale
z = d * zmax
# gradient -> normal (x right, y up, z out); image rows go down so dy flips
gy, gx = np.gradient(z)
nz = np.ones_like(z)
nx = -gx
ny = gy
ln = np.sqrt(nx * nx + ny * ny + nz * nz)
nx, ny, nz = nx / ln, ny / ln, nz / ln

GRID = 56
verts, idx = [], []
row_v = GRID + 1
for gy_ in range(row_v):
    for gx_ in range(row_v):
        px = (gx_ / GRID) * (body_w - 1)
        py = (gy_ / GRID) * (body_h - 1)
        ix = min(body_w - 1, int(round(px)))
        iy = min(body_h - 1, int(round(py)))
        # origin: feet centre, +y up
        vx = px - body_w * 0.5
        vy = (body_h - 1) - py
        vz = float(z[iy, ix])
        verts += [vx, vy, vz, float(nx[iy, ix]), float(ny[iy, ix]), float(nz[iy, ix]),
                  px / body_w, py / body_h]
for gy_ in range(GRID):
    for gx_ in range(GRID):
        a = gy_ * row_v + gx_
        b, c, dd = a + 1, a + row_v, a + row_v + 1
        x0 = int(gx_ / GRID * body_w)
        x1 = int((gx_ + 1) / GRID * body_w)
        y0 = int(gy_ / GRID * body_h)
        y1 = int((gy_ + 1) / GRID * body_h)
        if alpha[y0:y1, x0:x1].mean() < 0.02:
            continue
        idx += [a, c, b, b, c, dd]

with open(os.path.join(OUT, "body.mesh"), "wb") as f:
    f.write(struct.pack("<II", len(verts) // 8, len(idx)))
    f.write(np.array(verts, dtype="<f4").tobytes())
    f.write(np.array(idx, dtype="<u2").tobytes())

scene = f"""screen 320 170
body_size {body_w} {body_h}
tail_size {tail_w} {tail_h}
tail_offset {round((tx - bx) * SCALE, 2)} {round((ty - by) * SCALE, 2)}
feet_x 160
feet_y 164
scale {SCALE}
mesh_verts {len(verts) // 8}
mesh_indices {len(idx)}
zmax {round(zmax, 2)}
"""
open(os.path.join(OUT, "scene.txt"), "w").write(scene)
print(scene)
print("body", body_w, body_h, "tail", tail_w, tail_h, "tris", len(idx) // 3)
