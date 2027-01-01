"""What every app icon shares: the rounded tile, the square dot print the
backdrops use, and a frame drawn for each size Windows asks for.

An app's own scripts/make-icon.py says what is on the tile: a function
`art(x, y, small)` over the tile (0, 0 its middle, 1 its edge, y down) giving

  light   how lit each point is, 0 to 1; the dot print works from this
  hue     its colour, RGB 0 to 255
  shade   what the tile keeps there: 1 all of it, 0 none (something dark in
          front)
  top     light laid over the print undithered, for a glint

Frames of 48 px and under are lit solid, with `small` set so the art can be
bolder: dots that size only blur. Larger ones are printed in dots that land on
whole pixels. Needs Pillow and NumPy.
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

HALF = 412.0  # the tile's half width in the 1024 px master
SOLID = (16, 20, 24, 32, 40, 48)
PRINTED = {64: 2, 128: 3, 256: 4}  # px to a dot and its gap

_B2 = np.array([[0, 2], [3, 1]])
_B4 = np.block([[4 * _B2, 4 * _B2 + 2], [4 * _B2 + 3, 4 * _B2 + 1]])
BAYER = np.block([[4 * _B4, 4 * _B4 + 2], [4 * _B4 + 3, 4 * _B4 + 1]]) / 64.0


def smooth(a, b, v):
    t = np.clip((v - a) / (b - a), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def bell(d, w):
    return np.exp(-((d / w) ** 2))


def mix(a, b, t):
    return np.asarray(a, float) * (1 - t[..., None]) + np.asarray(b, float) * t[..., None]


def turn(x, y, deg):
    c, s = np.cos(np.radians(deg)), np.sin(np.radians(deg))
    return x * c - y * s, x * s + y * c


def _hash(ix, iy, seed):
    v = (ix * 374761393 + iy * 668265263 + seed * 1442695041) & 0xFFFFFFFF
    v = ((v ^ (v >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((v ^ (v >> 16)) & 0xFFFF) / 65535.0


def fbm(x, y, seed, octaves=4):
    """Smooth noise, 0 to 1."""
    out, amp, total = 0.0, 1.0, 0.0
    for o in range(octaves):
        ix, iy = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
        fx, fy = x - ix, y - iy
        fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
        a, b = _hash(ix, iy, seed + o), _hash(ix + 1, iy, seed + o)
        c, d = _hash(ix, iy + 1, seed + o), _hash(ix + 1, iy + 1, seed + o)
        out = out + amp * ((a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy)
        total += amp
        amp *= 0.5
        x, y = x * 2.03 + 17.1, y * 2.03 + 9.2
    return out / total


def glint(x, y, size, core=0.12):
    """A four-point star, `size` from its middle to a tip."""
    ax, ay = np.abs(x) / size, np.abs(y) / size
    points = np.clip(1 - np.sqrt(ax) - np.sqrt(ay), 0, 1)
    return np.clip(points * 5, 0, 1) * smooth(1.05, 0.2, np.hypot(ax, ay)) + bell(
        np.hypot(ax, ay), core
    )


def stars(count, seed, clear):
    """Fixed star places on the tile, none where `clear(x, y)` says so."""
    rng = np.random.default_rng(seed)
    out = []
    while len(out) < count:
        x, y = rng.uniform(-0.78, 0.78, 2)
        if not clear(x, y):
            out.append((x, y, rng.uniform(0.35, 0.8)))
    return out


def _frame(art, size, half, pitch, over, top, bottom):
    """One frame: `size` px square, the tile `half` px from its middle."""
    n = size * over
    c = (np.arange(n) + 0.5) / over
    px, py = np.meshgrid(c, c)
    x, y = (px - size / 2) / half, (py - size / 2) / half
    r = (x**4 + y**4) ** 0.25
    tile = np.clip((1 - r) * half * over + 0.5, 0, 1)

    t = (y + 1) / 2
    rgb = mix(top, bottom, np.clip(t, 0, 1))
    rgb += 7 * bell(y + 0.92, 0.30)[..., None]

    if pitch:
        gx, gy = np.floor(px / pitch), np.floor(py / pitch)
        # A dot and its gap: most of each cell is lit.
        lit = max(1.0, round(pitch * 0.75)) if pitch < 8 else pitch * 0.75
        inside = (px - gx * pitch < lit) & (py - gy * pitch < lit)
        cx, cy = (gx * pitch + lit / 2 - size / 2) / half, (gy * pitch + lit / 2 - size / 2) / half
        light, hue, _, _ = art(cx, cy, False)
        _, _, shade, over_ = art(x, y, False)
        th = BAYER[gy.astype(int) % 8, gx.astype(int) % 8]
        on = inside & (light > th * 0.90 + 0.05)
        ink = hue * (0.42 + 0.58 * np.clip(light, 0, 1))[..., None]
        # The gaps keep some of the light, so a bright face stays bright.
        rgb = rgb * shade[..., None]
        wash = (0.34 * np.clip(light, 0, 1))[..., None]
        rgb = rgb * (1 - wash) + hue * wash
        rgb = np.where(on[..., None], ink, rgb)
    else:
        light, hue, shade, over_ = art(x, y, True)
        light = np.clip(light, 0, 1)[..., None]
        rgb = rgb * shade[..., None] * (1 - light) + hue * light
    g = np.clip(over_, 0, 1)[..., None]
    rgb = rgb * (1 - g) + np.array([255, 252, 246.0]) * g

    # A hairline of light round the rim, stronger at the top.
    rim = bell((1 - r) * half * over - 0.9 * over, 0.9 * over) * (0.13 - 0.08 * t)
    rgb = np.clip(rgb + 255 * rim[..., None], 0, 255)
    # Averaged in premultiplied colour, so the edge doesn't go dark.
    pre = np.dstack([rgb * tile[..., None], tile * 255])
    pre = pre.reshape(size, over, size, over, 4).mean(axis=(1, 3))
    a = pre[..., 3:] / 255
    return np.dstack([np.where(a > 0, pre[..., :3] / np.maximum(a, 1e-6), 0), pre[..., 3:]])


def _image(a):
    return Image.fromarray(np.clip(a + 0.5, 0, 255).astype(np.uint8), "RGBA")


def master(art, top, bottom):
    """The 1024 px picture, with the tile's soft shadow round it."""
    a = _frame(art, 1024, HALF, 8, 2, top, bottom)
    alpha = Image.fromarray(a[..., 3].astype(np.uint8))
    shadow = np.asarray(alpha.filter(ImageFilter.GaussianBlur(18)), float) * 0.275
    keep = a[..., 3:] / 255
    out = np.maximum(a[..., 3], shadow)
    a[..., :3] *= np.where(out[..., None] > 0, a[..., 3:] / np.maximum(out[..., None], 1e-6), 0) * (
        keep > 0
    )
    a[..., 3] = out
    return _image(a)


def write(art, out, name, png=None, top=(30, 32, 37), bottom=(8, 9, 12)):
    """`<png>` and `<name>.ico`, every frame drawn for its own size. Returns
    the master."""
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    big = master(art, top, bottom)
    big.save(out / (png or f"{name}-1024.png"))
    # Windows shows .ico files edge to edge, so the tile nearly fills them.
    frames = []
    for s in SOLID:
        frames.append(_image(_frame(art, s, s / 2 - 0.25, 0, 16, top, bottom)))
    for s, pitch in PRINTED.items():
        frames.append(_image(_frame(art, s, s / 2 - s / 64, pitch, 8, top, bottom)))
    frames.reverse()
    frames[0].save(out / f"{name}.ico", sizes=[f.size for f in frames], append_images=frames[1:])
    print(f"wrote {out / name}.ico")
    return big
