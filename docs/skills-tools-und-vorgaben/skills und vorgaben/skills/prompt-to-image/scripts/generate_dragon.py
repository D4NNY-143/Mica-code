#!/usr/bin/env python3
"""Lokaler Drachen-Renderer mit NumPy und Pillow, ohne externe Modelle.

Die Szene wird in 1280x720 gerendert und auf die gewünschte Ausgabegröße
skaliert. Einfache Prompt-Schlagworte steuern Helligkeit und Drachenfarbe.
"""
import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prompt", default="", help="Optionale lokale Farb- und Helligkeitshinweise")
    parser.add_argument("--output", type=Path, default=Path("outputs/dragon.png"))
    parser.add_argument("--width", type=int, default=1280)
    parser.add_argument("--height", type=int, default=720)
    parser.add_argument("--seed", type=int, default=77)
    args = parser.parse_args()
    if not 320 <= args.width <= 2400 or not 240 <= args.height <= 1800:
        parser.error("width muss 320..2400 und height 240..1800 Pixel sein")
    if args.seed < 0:
        parser.error("seed muss eine nicht negative Ganzzahl sein")
    if args.output.suffix.lower() != ".png":
        parser.error("output muss auf .png enden")
    return args


args = parse_args()
PROMPT = args.prompt.casefold()
W, H = 1280, 720
OUT_W, OUT_H = args.width, args.height
S = 2  # Supersampling fuer ruhige Kanten
w, h = W * S, H * S
OUT = args.output
SEED = args.seed
rng = np.random.default_rng(SEED)
BRIGHT = any(term in PROMPT for term in ("hell", "bright", "licht", "daylight", "sonnig", "sunny"))
DARK_DRAGON = any(term in PROMPT for term in ("dunkel", "düster", "dark", "charcoal", "schwarz"))


def noise_1d(n, seed, octaves=6):
    """Fraktale Wert-Noise-1D, normiert auf [0, 1]."""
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


def bezier(p0, p1, p2, p3, steps=48):
    """Punkte auf einer kubischen Bezier-Kurve in Basiskoordinaten."""
    t = np.linspace(0.0, 1.0, steps)[:, None]
    p0, p1, p2, p3 = [np.array(p, dtype=float) for p in (p0, p1, p2, p3)]
    return (1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1 + 3 * (1 - t) * t ** 2 * p2 + t ** 3 * p3


def points_scaled(points):
    return [(int(round(x * S)), int(round(y * S))) for x, y in points]


def polygon(draw, points, fill, outline=None, width=1):
    pts = points_scaled(points)
    draw.polygon(pts, fill=fill)
    if outline is not None:
        draw.line(pts + [pts[0]], fill=outline, width=max(1, int(width * S)), joint="curve")


def line(draw, points, fill, width=1):
    draw.line(points_scaled(points), fill=fill, width=max(1, int(width * S)), joint="curve")


def ellipse(draw, box, fill, outline=None, width=1):
    x0, y0, x1, y1 = box
    draw.ellipse(
        [int(x0 * S), int(y0 * S), int(x1 * S), int(y1 * S)],
        fill=fill,
        outline=outline,
        width=max(1, int(width * S)),
    )


def tube(draw, points, widths, fill, outline=None):
    """Variabel dicke Kurve als Polygon, fuer Schwanz, Hals und Beine."""
    pts = np.asarray(points, dtype=float)
    delta = np.gradient(pts, axis=0)
    length = np.sqrt((delta ** 2).sum(axis=1))
    length[length == 0] = 1.0
    normals = np.stack([-delta[:, 1], delta[:, 0]], axis=1) / length[:, None]
    widths = np.asarray(widths, dtype=float)
    left = pts + normals * widths[:, None] / 2.0
    right = pts - normals * widths[:, None] / 2.0
    polygon(draw, np.vstack([left, right[::-1]]), fill, outline, 1)


# ---------- Heller Himmel und Sonnenlicht ----------
y = np.linspace(0.0, 1.0, h, dtype=np.float32)
stops = np.array([0.0, 0.38, 0.72, 1.0])
colors = np.array([
    [105, 174, 222],
    [174, 216, 240],
    [232, 244, 248],
    [255, 244, 214],
], dtype=float)
if BRIGHT:
    colors = np.clip(colors * 1.08 + 5, 0, 255)
sky = np.empty((h, w, 3), dtype=np.float32)
for channel in range(3):
    sky[:, :, channel] = np.interp(y, stops, colors[:, channel])[:, None]

yy, xx = np.ogrid[:h, :w]
sun_x, sun_y = w * 0.77, h * 0.19
distance = np.sqrt((xx - sun_x) ** 2 + (yy - sun_y) ** 2)
glow = np.exp(-distance / (w * 0.19))
sky += glow[:, :, None] * np.array([32, 26, 14], dtype=np.float32)
background = Image.fromarray(np.clip(sky, 0, 255).astype(np.uint8), "RGB").convert("RGBA")

sun_layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
sun_draw = ImageDraw.Draw(sun_layer)
for radius, alpha in [(100, 18), (64, 32), (34, 210)]:
    ellipse(sun_draw, (985 - radius, 137 - radius, 985 + radius, 137 + radius), (255, 250, 224, alpha))
sun_layer = sun_layer.filter(ImageFilter.GaussianBlur(10 * S))
background.alpha_composite(sun_layer)
sun_draw = ImageDraw.Draw(background)
ellipse(sun_draw, (960, 112, 1010, 162), (255, 252, 232, 255))


# ---------- Ferne, helle Bergsilhouetten ----------
mountains = Image.new("RGBA", (w, h), (0, 0, 0, 0))
mountain_draw = ImageDraw.Draw(mountains)
for seed, base_y, amplitude, color in [
    (31 + SEED, 0.77, 0.16, (140, 177, 197, 255)),
    (47 + SEED, 0.87, 0.11, (100, 140, 162, 255)),
]:
    ridge_noise = noise_1d(w, seed, 5)
    ridge = base_y * h - (ridge_noise ** 1.35) * amplitude * h
    ridge_points = [(0, h)]
    ridge_points += [(x, int(ridge[x])) for x in range(0, w, 8 * S)]
    ridge_points += [(w, h)]
    mountain_draw.polygon(ridge_points, fill=color)
background.alpha_composite(mountains)


# ---------- Weiche Wolken hinter dem Drachen ----------
clouds = Image.new("RGBA", (w, h), (0, 0, 0, 0))
cloud_draw = ImageDraw.Draw(clouds)


def cloud(cx, cy, size, alpha):
    parts = [
        (-0.55, 0.05, 0.38, 0.18),
        (-0.25, -0.10, 0.32, 0.25),
        (0.00, -0.18, 0.36, 0.30),
        (0.28, -0.06, 0.34, 0.22),
        (0.55, 0.06, 0.30, 0.16),
    ]
    for dx, dy, rx, ry in parts:
        ellipse(
            cloud_draw,
            (cx + (dx - rx) * size, cy + (dy - ry) * size,
             cx + (dx + rx) * size, cy + (dy + ry) * size),
            (255, 255, 255, alpha),
        )


cloud_rng = np.random.default_rng(SEED + 1000)
for cx, cy, size, alpha in [
    (160, 150, 150, 105), (430, 105, 120, 80), (1040, 305, 170, 95),
    (220, 575, 220, 120), (1100, 600, 240, 125), (650, 85, 100, 60),
]:
    cloud(
        cx + float(cloud_rng.uniform(-30, 30)),
        cy + float(cloud_rng.uniform(-15, 15)),
        size,
        alpha,
    )
clouds = clouds.filter(ImageFilter.GaussianBlur(9 * S))
background.alpha_composite(clouds)


# ---------- Dunkler Drache ----------
dragon = Image.new("RGBA", (w, h), (0, 0, 0, 0))
d = ImageDraw.Draw(dragon)
DARK = (12, 18, 26, 255) if DARK_DRAGON else (18, 25, 35, 255)
BODY = (22, 30, 40, 255) if DARK_DRAGON else (27, 37, 49, 255)
MEMBRANE = (20, 28, 39, 248) if DARK_DRAGON else (25, 34, 47, 248)
EDGE = (7, 12, 18, 255)
BONE = (8, 14, 22, 255)
RIM = (125, 153, 170, 150)
FOLD = (89, 111, 130, 95)

# Hintere und vordere Fluegel mit ausgebuechteten Membranen.
right_wing = [
    (675, 355), (745, 260), (875, 175), (1205, 115),
    (1140, 235), (1070, 300), (1015, 280), (970, 395),
    (895, 350), (835, 445), (760, 400),
]
left_wing = [
    (590, 355), (510, 255), (390, 175), (75, 115),
    (140, 240), (210, 300), (270, 280), (305, 395),
    (380, 350), (435, 450), (505, 400),
]
polygon(d, right_wing, MEMBRANE, EDGE, 2)
polygon(d, left_wing, MEMBRANE, EDGE, 2)

# Membranfalten und Knochen.
for pts in [
    [(745, 260), (1015, 280)], [(745, 260), (970, 395)],
    [(745, 260), (835, 445)], [(675, 355), (1070, 300)],
    [(510, 255), (270, 280)], [(510, 255), (305, 395)],
    [(510, 255), (435, 450)], [(590, 355), (210, 300)],
]:
    line(d, pts, FOLD, 2)
for pts in [
    [(675, 355), (745, 260), (875, 175), (1205, 115)],
    [(745, 260), (1015, 280)], [(745, 260), (970, 395)],
    [(745, 260), (835, 445)], [(675, 355), (1070, 300)],
    [(590, 355), (510, 255), (390, 175), (75, 115)],
    [(510, 255), (270, 280)], [(510, 255), (305, 395)],
    [(510, 255), (435, 450)], [(590, 355), (210, 300)],
]:
    line(d, pts, BONE, 9)
    line(d, pts, RIM, 2)

# Schwanz und Schwanzspitze.
tail_points = bezier((575, 425), (470, 475), (365, 610), (155, 560), 70)
tube(d, tail_points, np.linspace(38, 5, len(tail_points)), DARK, EDGE)
polygon(d, [(165, 560), (115, 535), (132, 570), (100, 595), (160, 582), (185, 565)], DARK, EDGE, 1)

# Hinterbeine und Krallen.
for leg_points, foot in [
    (bezier((600, 430), (570, 480), (555, 535), (515, 565), 32),
     [(515, 560), (480, 575), (470, 590), (500, 585), (525, 578), (540, 565)]),
    (bezier((675, 435), (710, 480), (720, 535), (765, 560), 32),
     [(765, 555), (745, 580), (770, 575), (790, 590), (795, 565), (780, 550)]),
]:
    tube(d, leg_points, np.linspace(28, 15, len(leg_points)), DARK, EDGE)
    polygon(d, foot, DARK, EDGE, 1)
    for cx, cy, dx in [(485, 582, -18), (505, 580, -8), (775, 575, 12), (790, 570, 20)]:
        polygon(d, [(cx, cy), (cx + dx, cy + 14), (cx + 5, cy + 3)], EDGE)

# Körper und heller Bauchbereich.
body = [
    (550, 355), (575, 320), (630, 305), (685, 320), (730, 360),
    (725, 410), (685, 455), (625, 470), (570, 445), (540, 405),
]
polygon(d, body, BODY, EDGE, 2)
polygon(d, [(610, 365), (665, 350), (705, 375), (690, 425), (640, 445), (595, 425)], (48, 57, 67, 255))

# Hals, Hörner und Kopf.
neck_points = bezier((680, 355), (735, 330), (750, 270), (815, 285), 42)
tube(d, neck_points, np.linspace(52, 34, len(neck_points)), BODY, EDGE)
polygon(d, [(810, 255), (790, 175), (825, 240)], DARK, EDGE, 1)
polygon(d, [(845, 245), (870, 165), (865, 255)], DARK, EDGE, 1)
head = [
    (790, 255), (825, 235), (860, 242), (895, 260), (930, 285),
    (920, 305), (875, 308), (845, 325), (805, 310), (780, 285),
]
polygon(d, head, BODY, EDGE, 2)
polygon(d, [(835, 305), (920, 305), (895, 325), (845, 330)], DARK, EDGE, 1)
line(d, [(850, 255), (885, 260), (910, 278)], RIM, 2)
ellipse(d, (870, 264, 882, 276), (235, 174, 65, 255), EDGE, 1)
ellipse(d, (875, 267, 879, 273), (8, 12, 16, 255))
line(d, [(900, 292), (920, 292)], (130, 145, 150, 180), 2)

# Vorderlauf und Krallen.
front_leg = bezier((710, 380), (760, 400), (770, 455), (825, 470), 32)
tube(d, front_leg, np.linspace(22, 12, len(front_leg)), BODY, EDGE)
polygon(d, [(825, 465), (850, 475), (865, 490), (840, 485), (820, 480)], DARK, EDGE, 1)
for cx, cy, dx in [(840, 482, 12), (852, 483, 18), (830, 478, 4)]:
    polygon(d, [(cx, cy), (cx + dx, cy + 12), (cx + 3, cy + 2)], EDGE)

# Rueckenstacheln.
for x, y, dx, dy in [
    (555, 335, -18, -30), (580, 318, -10, -36), (610, 308, -4, -38),
    (640, 310, 4, -34), (670, 322, 10, -30), (700, 338, 14, -26),
    (725, 315, 10, -28), (748, 292, 8, -25), (770, 275, 5, -22),
]:
    polygon(d, [(x - 10, y + 6), (x + dx, y + dy), (x + 12, y + 6)], DARK, EDGE, 1)

# Fluegelkrallen.
polygon(d, [(75, 115), (48, 92), (62, 125), (42, 140), (82, 132)], DARK, EDGE, 1)
polygon(d, [(1205, 115), (1230, 90), (1218, 125), (1238, 140), (1198, 132)], DARK, EDGE, 1)

# Feine Schuppen auf dem Körper, auf die Körpermaske begrenzt.
scales = Image.new("RGBA", (w, h), (0, 0, 0, 0))
scale_draw = ImageDraw.Draw(scales)
for _ in range(95):
    x = float(rng.uniform(555, 710))
    y = float(rng.uniform(330, 445))
    radius = float(rng.uniform(3, 8))
    scale_draw.arc(
        [int((x - radius) * S), int((y - radius) * S), int((x + radius) * S), int((y + radius) * S)],
        0, 180, fill=(135, 153, 165, 48), width=max(1, S),
    )
body_mask = Image.new("L", (w, h), 0)
ImageDraw.Draw(body_mask).polygon(points_scaled(body), fill=255)
scales.putalpha(ImageChops.multiply(scales.getchannel("A"), body_mask))
dragon.alpha_composite(scales)

# Drache und ein paar vordere Wolkenstufen ueber dem Hintergrund.
background.alpha_composite(dragon)
foreground = Image.new("RGBA", (w, h), (0, 0, 0, 0))
foreground_draw = ImageDraw.Draw(foreground)
for cx, cy, size, alpha in [(80, 690, 260, 62), (1190, 680, 280, 58), (640, 735, 300, 35)]:
    cloud_draw = foreground_draw
    for dx, dy, rx, ry in [(-0.4, 0, 0.5, 0.16), (0, -0.08, 0.55, 0.22), (0.45, 0, 0.45, 0.15)]:
        ellipse(cloud_draw, (cx + (dx - rx) * size, cy + (dy - ry) * size,
                             cx + (dx + rx) * size, cy + (dy + ry) * size), (255, 255, 255, alpha))
foreground = foreground.filter(ImageFilter.GaussianBlur(12 * S))
background.alpha_composite(foreground)

# ---------- Ausgabe ----------
resampling = getattr(Image, "Resampling", Image)
result = background.convert("RGB").resize((OUT_W, OUT_H), resampling.LANCZOS)
array = np.asarray(result).astype(np.float32)
array += rng.normal(0, 1.1, (OUT_H, OUT_W, 1))
result = Image.fromarray(np.clip(array, 0, 255).astype(np.uint8), "RGB")
OUT.parent.mkdir(parents=True, exist_ok=True)
result.save(OUT, "PNG", optimize=True)
print("Gespeichert:", OUT, result.size, "Mittlere Helligkeit:", round(float(array.mean()), 1))
