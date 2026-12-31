#!/usr/bin/env python3
"""Bergsee im Morgennebel als prozedurales PNG mit NumPy und Pillow.

Seed 0 reproduziert die mitgelieferte Referenz. Andere Seeds verschieben die
mit Seed erzeugten Zufallsebenen gemeinsam. Die Ausgabe ist ausschließlich lokal.
"""
import argparse
from pathlib import Path

import numpy as np
from PIL import Image


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("outputs/bergsee.png"),
        help="Ziel-PNG, relativ zum aktuellen Arbeitsverzeichnis oder absolut",
    )
    parser.add_argument("--width", type=int, default=1600, help="Ausgabebreite in Pixeln")
    parser.add_argument("--height", type=int, default=1000, help="Ausgabehöhe in Pixeln")
    parser.add_argument(
        "--seed",
        type=int,
        default=0,
        help="nicht negativer Variations-Seed; 0 reproduziert die Referenz",
    )
    args = parser.parse_args()
    if not 320 <= args.width <= 2400 or not 240 <= args.height <= 1800:
        parser.error("width muss 320..2400 und height 240..1800 Pixel sein")
    if args.seed < 0:
        parser.error("seed muss eine nicht negative Ganzzahl sein")
    if args.output.suffix.lower() != ".png":
        parser.error("output muss auf .png enden")
    return args


args = parse_args()
# Feste Pixelwerte des Algorithmus beziehen sich auf dieses Referenzformat.
W, H = 1600, 1000
OUT_W, OUT_H = args.width, args.height
HORIZON = int(H * 0.60)
SUN_X, SUN_Y = int(W * 0.58), int(H * 0.575)
OUT = args.output
SEED = args.seed

rng = np.random.default_rng(SEED + 7)


# ---------- Helfer ----------
def noise_1d(n, seed, octaves=6):
    """Fraktale Wert-Noise-1D, normiert auf [0,1]."""
    r = np.random.default_rng(seed)
    out = np.zeros(n)
    amp, total = 1.0, 0.0
    for o in range(octaves):
        grid_n = 4 * (2 ** o) + 1
        grid = r.random(grid_n)
        x = np.linspace(0, grid_n - 1, n)
        i = np.floor(x).astype(int)
        frac = x - i
        t = frac * frac * (3 - 2 * frac)
        out += amp * (grid[i] * (1 - t) + grid[np.minimum(i + 1, grid_n - 1)] * t)
        total += amp
        amp *= 0.55
    return out / total


def gauss_blur_mask(img, sigma):
    """Gauß-Blur (FFT-basiert, pro Kanal) für float-Array (H,W,C)."""
    if sigma <= 0:
        return img
    H_, W_ = img.shape[:2]
    r = int(sigma * 3) + 1
    x = np.arange(-r, r + 1)
    k = np.exp(-x * x / (2 * sigma * sigma))
    k /= k.sum()
    K = np.outer(k, k)
    pad_h, pad_w = H_ + 2 * r, W_ + 2 * r
    out = np.empty_like(img)
    for c in range(img.shape[2]):
        f = np.fft.rfftn(img[:, :, c], s=(pad_h, pad_w), axes=(0, 1))
        fk = np.fft.rfftn(K, s=(pad_h, pad_w), axes=(0, 1))
        conv = np.fft.irfftn(f * fk, s=(pad_h, pad_w), axes=(0, 1))
        out[:, :, c] = conv[r:r + H_, r:r + W_]
    return out


def smoothstep(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


# ---------- Himmel ----------
yy = np.arange(H)[:, None].astype(float)
xx = np.arange(W)[None, :].astype(float)

sky_stops = [
    (0.00, (16, 20, 46)),
    (0.30, (48, 54, 92)),
    (0.50, (146, 106, 118)),
    (0.60, (238, 158, 96)),
]


def sky_color(y):
    t = np.clip(y / H, 0.0, 1.0)
    colors = np.zeros((len(t), 3))
    for c in range(3):
        vals = np.array([s[1][c] for s in sky_stops], dtype=float)
        stops = np.array([s[0] for s in sky_stops])
        colors[:, c] = np.interp(t, stops, vals)
    return colors


sky = sky_color(np.arange(H))
img = np.repeat(sky[:, None, :], W, axis=1)

star_rng = np.random.default_rng(SEED + 11)
for _ in range(150):
    sx = int(star_rng.uniform(0, W))
    sy = int(star_rng.uniform(0, int(H * 0.34)))
    bright = star_rng.uniform(0.25, 1.0)
    img[sy, sx] += np.array([230, 232, 255]) * bright
img = gauss_blur_mask(img, 0.7)


# ---------- Berge (drei Ketten, fern -> nah) ----------
def mountain_layer(seed, amp, base_y, shape=1.35, env_lo=0.55, env_hi=1.0):
    n = noise_1d(W, seed, 6)
    env = env_lo + (env_hi - env_lo) * noise_1d(W, seed + 1000, 2)
    h = np.clip(n ** shape, 0.0, 1.0) * env
    y_top = base_y - (h * amp).astype(int)
    return y_top, h


def fill_mountain(img, y_top, color, feather=1.6):
    rows = np.arange(H)[:, None]
    mask = (rows >= y_top[None, :]).astype(float)
    mask = gauss_blur_mask(mask[:, :, None], feather)[:, :, 0]
    col = np.array(color, dtype=float)
    depth = np.clip((rows - y_top[None, :]) / 220.0, 0.0, 1.0)
    col_scale = (1.0 - 0.28 * depth)[:, :, None]
    return img * (1 - mask[:, :, None]) + col[None, None, :] * col_scale * mask[:, :, None]


y_top_far, h_far = mountain_layer(
    seed=SEED + 101, amp=235, base_y=HORIZON + 6, shape=1.30, env_lo=0.45, env_hi=1.0
)
img = fill_mountain(img, y_top_far, (106, 98, 138))
snow = smoothstep((h_far - 0.62) / 0.08)
rows = np.arange(H)[:, None]
mask_far = (rows >= y_top_far[None, :]).astype(float)
depth_below = rows - y_top_far[None, :]
snow_region = mask_far * snow[None, :] * smoothstep(1.0 - depth_below / 75.0)
img = img * (1 - snow_region[:, :, None] * 0.9) + np.array([226, 229, 242])[None, None, :] * snow_region[:, :, None] * 0.9

y_top_mid, _ = mountain_layer(
    seed=SEED + 202, amp=330, base_y=HORIZON + 12, shape=1.45, env_lo=0.55, env_hi=1.0
)
img = fill_mountain(img, y_top_mid, (58, 54, 82))

y_top_near, _ = mountain_layer(
    seed=SEED + 303, amp=185, base_y=HORIZON + 42, shape=1.35, env_lo=0.60, env_hi=1.0
)
img = fill_mountain(img, y_top_near, (33, 31, 48))


# ---------- Sonne ----------
d_sun = np.sqrt((xx - SUN_X) ** 2 + (yy - SUN_Y) ** 2)
glow = np.exp(-d_sun / 180.0)
img += glow[:, :, None] * np.array([255, 190, 120], dtype=float)[None, None, :] * 0.75
disc = smoothstep(1.0 - (d_sun - 24.0) / 9.0)
img = img * (1 - disc[:, :, None]) + np.array([255, 238, 205])[None, None, :] * disc[:, :, None]
halo = smoothstep(1.0 - (d_sun - 24.0) / 55.0) * (1 - disc)
img += halo[:, :, None] * np.array([255, 200, 130], dtype=float)[None, None, :] * 0.45


# ---------- Nebelband am Horizont ----------
yy_row = np.arange(H)[:, None].astype(float)
mist_profile = np.exp(-((yy_row - (HORIZON + 6)) / 46.0) ** 2) * 0.55
mist_noise = 0.75 + 0.25 * noise_1d(W, seed=SEED + 77, octaves=3)[None, :]
mist = mist_profile * mist_noise
img = img * (1 - mist[:, :, None]) + np.array([228, 226, 238])[None, None, :] * mist[:, :, None]


# ---------- See ----------
lake_top = HORIZON + 4
yy2 = np.arange(H)[:, None].astype(float)
lake_base = np.zeros((H, 3))
for c in range(3):
    lake_base[:, c] = np.interp(
        (yy2 / H).ravel(),
        [0.60, 0.78, 1.00],
        [[238, 150, 92][c], [64, 74, 108][c], [18, 26, 46][c]],
    )
img_lake = np.repeat(lake_base[:, None, :], W, axis=1)

refl = np.zeros((H, W, 3))
for y in range(lake_top, H, 2):
    off = int(10 * np.sin(y * 0.13) + 5 * np.sin(y * 0.031 + 1.3))
    w = 26 + (y - lake_top) * 0.12
    a = 0.55 * np.exp(-(y - lake_top) / 230.0) * (0.65 + 0.35 * np.sin(y * 0.45 + y * 0.011))
    x0, x1 = max(0, SUN_X + off - int(w)), min(W, SUN_X + off + int(w))
    if x1 > x0:
        refl[y:y + 2, x0:x1] += np.array([255, 196, 128], dtype=float)[None, None, :] * a
img_lake += gauss_blur_mask(refl, 5.0)

rows_lake = np.arange(lake_top, H)
src_rows = np.clip(np.round(HORIZON - (rows_lake - HORIZON) * 0.85).astype(int), 0, H - 1)
for i, y in enumerate(rows_lake):
    src = src_rows[i]
    off = int(9 * np.sin(y * 0.11) + 5 * np.sin(y * 0.031 + 1.7))
    shifted = np.roll(img[src], off, axis=0)
    alpha = 0.22 * (1 - (y - lake_top) / (H - lake_top)) + 0.04
    img_lake[y] = img_lake[y] * (1 - alpha) + shifted * alpha

wave_phase = noise_1d(W, seed=SEED + 5, octaves=3)[None, :]
wave = np.sin(yy2 * 0.45 + wave_phase * 6.0) * 3.5
img_lake += wave[:, :, None]
noise = rng.normal(0, 3.2, (H, W, 1))
img_lake += noise

water_mask = (np.arange(H)[:, None] >= lake_top).astype(float)
img = img * (1 - water_mask[:, :, None]) + img_lake * water_mask[:, :, None]


# ---------- Ufer-Silhouetten ----------
def shore_height(x, bumps):
    h = np.zeros_like(x, dtype=float)
    for center, width, height in bumps:
        h += height * np.exp(-((x - center) / width) ** 2)
    return h


xs = np.arange(W)
left_bumps = [(220, 260, 150), (520, 130, 55)]
right_bumps = [(1330, 210, 95)]
hill_h = shore_height(xs, left_bumps) + shore_height(xs, right_bumps)
y_hill = H - hill_h
rows = np.arange(H)[:, None]
hill_mask = (rows >= y_hill[None, :]).astype(float)
hill_mask = gauss_blur_mask(hill_mask[:, :, None], 2.0)[:, :, 0]
hill_col = np.array([18, 16, 26], dtype=float)
img = img * (1 - hill_mask[:, :, None]) + hill_col[None, None, :] * hill_mask[:, :, None]


def draw_tree(img, tx, base_y, height):
    w = height * 0.42
    x0, x1 = max(0, int(tx - w)), min(W, int(tx + w) + 1)
    y0, y1 = max(0, int(base_y - height)), min(H, int(base_y + 2))
    for yy_ in range(y0, y1):
        for xx_ in range(x0, x1):
            dx = abs(xx_ - tx)
            t = (base_y - yy_) / height
            width_at = w * (1.0 - t) * 0.9 + 2.0
            in_tri = dx < width_at and t > 0.02
            in_trunk = dx < 2.2 and t < 0.10
            if in_tri or in_trunk:
                img[yy_, xx_] = np.array([13, 11, 20], dtype=float)


for tx, th in [(130, 95), (215, 120), (330, 78), (470, 62)]:
    base = int(H - shore_height(np.array([tx]), left_bumps)[0] + 4)
    draw_tree(img, tx, base, th)


# ---------- Vögel ----------
def draw_bird(img, cx, cy, s=1.0, alpha=0.85):
    x0, x1 = max(0, int(cx - 16 * s)), min(W, int(cx + 17 * s))
    y0, y1 = max(0, int(cy - 10 * s)), min(H, int(cy + 8 * s))
    for yy_ in range(y0, y1):
        for xx_ in range(x0, x1):
            d = np.inf
            for (ax, ay, bx, by) in [
                (cx - 9 * s, cy - 3 * s, cx, cy + 2 * s),
                (cx, cy + 2 * s, cx + 9 * s, cy - 3 * s),
            ]:
                ax_, ay_ = ax - xx_, ay - yy_
                bx_, by_ = bx - xx_, by - yy_
                seg_len2 = (bx_ - ax_) ** 2 + (by_ - ay_) ** 2
                t = np.clip(-(ax_ * (bx_ - ax_) + ay_ * (by_ - ay_)) / max(seg_len2, 1e-9), 0, 1)
                px, py = ax_ + t * (bx_ - ax_), ay_ + t * (by_ - ay_)
                d = min(d, np.sqrt(px ** 2 + py ** 2))
            if d < 1.7:
                a = alpha * smoothstep(1.0 - d / 1.7)
                img[yy_, xx_] = img[yy_, xx_] * (1 - a) + np.array([22, 20, 38]) * a


draw_bird(img, int(W * 0.72), int(H * 0.22), s=1.15)
draw_bird(img, int(W * 0.78), int(H * 0.30), s=0.85)
draw_bird(img, int(W * 0.66), int(H * 0.34), s=0.70)


# ---------- Filmkorn + Vignette ----------
grain = rng.normal(0, 4.2, (H, W, 1))
img += grain
cx, cy = W / 2, H / 2
r_norm = np.sqrt(((xx - cx) / (W * 0.62)) ** 2 + ((yy - cy) / (H * 0.62)) ** 2)
vignette = 1.0 - 0.30 * np.clip(r_norm, 0, 1.4) ** 2
img *= vignette[:, :, None]


# ---------- Speichern ----------
img = np.clip(img, 0, 255).astype(np.uint8)
im = Image.fromarray(img, "RGB")
if im.size != (OUT_W, OUT_H):
    resampling = getattr(Image, "Resampling", Image)
    im = im.resize((OUT_W, OUT_H), resampling.LANCZOS)
OUT.parent.mkdir(parents=True, exist_ok=True)
im.save(OUT, "PNG", optimize=True)
print(f"Gespeichert: {OUT.resolve()} ({im.size[0]}x{im.size[1]})")
