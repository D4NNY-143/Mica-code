#!/usr/bin/env python3
"""Beliebige Szene aus einer JSON-Beschreibung rendern (nur Pillow, kein Modell).

Koordinaten und Größen sind relativ (0..1). Format: references/szenen-format.md.
"""
import argparse, json, math, random
from pathlib import Path
from PIL import Image, ImageChops, ImageColor, ImageDraw, ImageFilter


def rgba(c, alpha=1.0):
    v = ImageColor.getrgb(c)
    return v[:3] + (round((v[3] if len(v) > 3 else 255) * alpha),)


def bezier(pts, steps=60):
    out = []
    for i in range(steps + 1):
        t, p = i / steps, pts
        while len(p) > 1:
            p = [(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t) for a, b in zip(p, p[1:])]
        out.append(p[0])
    return out


def draw_layer(layer, W, H, rng):
    kind, color = layer["type"], rgba(layer.get("color", "#000000"), layer.get("alpha", 1))
    # Transparenter Grund in Ebenenfarbe, sonst entstehen beim Weichzeichnen dunkle Ränder.
    img = Image.new("RGBA", (W, H), color[:3] + (0,))
    d = ImageDraw.Draw(img)
    xy = lambda p: (p[0] * W, p[1] * H)
    box = lambda b: [b[0] * W, b[1] * H, b[2] * W, b[3] * H]
    if kind == "gradient":
        x0, y0, x1, y1 = (round(v) for v in box(layer.get("box", [0, 0, 1, 1])))
        a, b = rgba(layer["top"]), rgba(layer["bottom"])
        for y in range(y0, y1):
            t = (y - y0) / max(1, y1 - y0 - 1)
            d.line([(x0, y), (x1, y)], fill=tuple(round(p + (q - p) * t) for p, q in zip(a, b)))
    elif kind == "rect":
        d.rectangle(box(layer["box"]), fill=color)
    elif kind == "ellipse":
        d.ellipse(box(layer["box"]), fill=color)
    elif kind == "polygon":
        d.polygon([xy(p) for p in layer["points"]], fill=color)
    elif kind in ("line", "curve"):
        pts = [xy(p) for p in layer["points"]]
        if kind == "curve":
            pts = bezier(pts)
        w = max(1, round(layer.get("width", 0.005) * H))
        d.line(pts, fill=color, width=w)
        for x, y in pts:  # runde Gelenke und Enden, sonst Kerben bei breiten Kurven
            d.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=color)
    elif kind == "glow":
        (cx, cy), r = xy(layer["center"]), layer["radius"] * H
        d.ellipse([cx - r / 2, cy - r / 2, cx + r / 2, cy + r / 2], fill=color)
        img = img.filter(ImageFilter.GaussianBlur(r / 2))
    elif kind == "ridge":
        base, amp = layer["y"], layer.get("amplitude", 0.1)
        scale = 1.0
        ys = [rng.uniform(-1, 1), rng.uniform(-1, 1)]
        for _ in range(7):  # Mittelpunktverschiebung
            scale *= layer.get("roughness", 0.55)
            nxt = [ys[0]]
            for a, b in zip(ys, ys[1:]):
                nxt += [(a + b) / 2 + rng.uniform(-scale, scale), b]
            ys = nxt
        pts = [(i / (len(ys) - 1) * W, (base + v * amp) * H) for i, v in enumerate(ys)]
        d.polygon(pts + [(W, H), (0, H)], fill=color)
    elif kind == "scatter":
        x0, y0, x1, y1 = layer.get("box", [0, 0, 1, 1])
        lo, hi = layer.get("size", [0.003, 0.006])
        for _ in range(layer.get("count", 50)):
            x, y, r = rng.uniform(x0, x1) * W, rng.uniform(y0, y1) * H, rng.uniform(lo, hi) * H
            if layer.get("shape", "dot") == "triangle":
                d.polygon([(x, y - 2 * r), (x - r, y), (x + r, y)], fill=color)
            else:
                d.ellipse([x - r, y - r, x + r, y + r], fill=color)
    else:
        raise SystemExit(f"Unbekannter Layer-Typ: {kind}")
    if layer.get("blur"):
        img = img.filter(ImageFilter.GaussianBlur(layer["blur"] * H))
    return img


def render(scene, width, height, seed):
    W, H, rng = width * 2, height * 2, random.Random(seed)  # 2x Supersampling
    canvas = Image.new("RGBA", (W, H), rgba(scene.get("background", "#ffffff")))
    for layer in scene["layers"]:
        if layer["type"] == "reflect":  # Spiegelung unterhalb von y
            y = round(layer["y"] * H)
            h = min(y, H - y)
            mirror = canvas.crop((0, y - h, W, y)).transpose(Image.Transpose.FLIP_TOP_BOTTOM)
            mirror.putalpha(round(255 * layer.get("alpha", 0.4)))
            canvas.alpha_composite(mirror, (0, y))
        else:
            canvas.alpha_composite(draw_layer(layer, W, H, rng))
    return canvas.convert("RGB").resize((width, height), Image.Resampling.LANCZOS)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("scene", type=Path)
    p.add_argument("--output", type=Path, default=Path("outputs/szene.png"))
    p.add_argument("--width", type=int, default=1280)
    p.add_argument("--height", type=int, default=720)
    p.add_argument("--seed", type=int, default=77)
    a = p.parse_args()
    a.output.parent.mkdir(parents=True, exist_ok=True)
    render(json.loads(a.scene.read_text(encoding="utf-8-sig")), a.width, a.height, a.seed).save(a.output)
    print(f"Gespeichert: {a.output} ({a.width}x{a.height})")


if __name__ == "__main__":
    main()
