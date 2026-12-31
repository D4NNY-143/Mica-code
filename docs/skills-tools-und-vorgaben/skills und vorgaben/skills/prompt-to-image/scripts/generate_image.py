#!/usr/bin/env python3
"""Lokaler Fallback-Dispatcher für Prompt-to-Image ohne weitere APIs."""
import argparse
import random
from pathlib import Path
import subprocess
import sys


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prompt", required=True, help="Bildbeschreibung in Deutsch oder Englisch")
    parser.add_argument("--output", type=Path, default=Path("outputs/prompt-to-image.png"))
    parser.add_argument("--width", type=int, default=1280)
    parser.add_argument("--height", type=int, default=720)
    parser.add_argument("--seed", type=int, help="ohne Angabe zufällig")
    parser.add_argument("--scene-file", type=Path, required=True, help="neu geschriebene JSON-Szene")
    args = parser.parse_args()
    if not 320 <= args.width <= 2400 or not 240 <= args.height <= 1800:
        parser.error("width muss 320..2400 und height 240..1800 Pixel sein")
    if args.seed is None:
        args.seed = random.randrange(100000)
    if args.seed < 0:
        parser.error("seed muss eine nicht negative Ganzzahl sein")
    if args.output.suffix.lower() != ".png":
        parser.error("output muss auf .png enden")
    return args


def main():
    args = parse_args()
    output = args.output.expanduser().resolve()
    if output.exists():
        print(f"Fehler: {output} existiert bereits. Für jede Anfrage einen neuen Dateinamen wählen.", file=sys.stderr)
        return 1
    script = Path(__file__).resolve().with_name("render_scene.py")
    result = subprocess.run([sys.executable, str(script), str(args.scene_file), "--output", str(output),
                             "--width", str(args.width), "--height", str(args.height),
                             "--seed", str(args.seed)], check=False)
    if result.returncode != 0:
        return result.returncode
    print(f"Neu erzeugt: {output} | Seed: {args.seed}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
