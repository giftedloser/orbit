"""Orbit's app icon: the ringed planet of its backdrop, lit from the upper left.

Writes, in apps/orbit/assets/icon/: icon-1024.png, orbit.ico and Orbit.icns; and apps/orbit/site/icon.png.

    python apps/orbit/scripts/make-icon.py

The tile, the dot print and the sizes are the kit's (kit/scripts/app_icon.py).
Needs Pillow and NumPy.
"""

import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "kit" / "scripts"))
from app_icon import bell, fbm, mix, smooth, stars, turn, write  # noqa: E402

OUT = Path(__file__).resolve().parents[1] / "assets" / "icon"

EMBER, SAND = (236, 108, 40), (255, 206, 158)
TILT, STARS = -21, stars(9, 5, lambda x, y: np.hypot(x, y * 1.5) < 0.72)


def art(x, y, small):
    r, flat = (0.485, 0.35) if small else (0.475, 0.31)
    cx, cy = 0.0, 0.02
    dx, dy = (x - cx) / r, (y - cy) / r
    d = np.hypot(dx, dy)
    z = np.sqrt(np.clip(1 - d * d, 0, 1))
    # The planet: cloud bands along the rings' tilt.
    u, v = turn(dx, dy, -TILT)
    lat = v * 0.95 - z * 0.30
    wave = 0.05 * (fbm(u * 2.2 + 4, lat * 5, 3) - 0.5)
    band = 0.5 + 0.5 * np.sin((lat + wave) * (9 if small else 15) + 0.8)
    sun = np.clip(-0.52 * dx - 0.50 * dy + 0.69 * z, 0, 1)
    face = (0.10 + 1.05 * sun**0.9) * (0.80 + 0.28 * band)
    edge = 0.02 if small else 0.008
    body = smooth(1 + edge, 1 - edge, d)
    # The rings: two broad bands and a dark gap, behind above, in front below.
    e = np.hypot(u, v / flat)
    inner, outer = (1.24, 1.98) if small else (1.26, 1.96)
    band_ = smooth(inner - 0.03, inner + 0.03, e) * smooth(outer + 0.03, outer - 0.03, e)
    gap = 1 - 0.92 * bell(e - 1.68, 0.045 if small else 0.030)
    grain = 1 if small else 0.72 + 0.42 * fbm(e * 26, e * 0 + 2.0, 8, 2)
    ring = band_ * gap * grain * (0.98 - 0.20 * smooth(1.68, 1.72, e))
    front = v > 0
    # The planet's shadow falls across the rings behind it.
    dark = smooth(0.95, 0.75, np.hypot(dx - 0.55, dy - 0.42)) * ~front
    ring = ring * (1 - 0.9 * dark)
    # A dark line keeps the rings and the planet apart.
    cut = np.where(front, smooth(inner - 0.16, inner - 0.02, e), 0) * smooth(outer + 0.12, outer, e)
    planet = body * face * (1 - np.where(front, cut, 0))
    light = np.where(front | (d > 1 + edge), np.maximum(planet, ring), planet)
    hue = mix(EMBER, SAND, np.clip(light * 1.05 - 0.28, 0, 1))
    glow = 0.26 * np.exp(-np.clip(d - 1, 0, 9) * 5) * (d > 1) * np.clip(0.5 - 0.5 * dx - 0.4 * dy, 0, 1)
    light = np.maximum(light, glow)
    if not small:
        for sx, sy, p in STARS:
            light = np.maximum(light, p * (np.hypot(x - sx, y - sy) < 0.010))
    shade = 1 - 0.75 * np.maximum(body, cut)
    return light, hue, shade, np.zeros_like(x)


if __name__ == "__main__":
    big = write(art, OUT, "orbit", png="icon-1024.png")
    sizes = [big.resize((s, s), 1) for s in (16, 32, 64, 128, 256, 512)]
    big.save(OUT / "Orbit.icns", append_images=sizes)
    big.resize((128, 128), 1).save(ROOT / "apps" / "orbit" / "site" / "icon.png")
