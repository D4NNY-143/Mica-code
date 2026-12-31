# Szenen-Format für render_scene.py

Für jede Bildanfrage eine neue JSON-Datei schreiben, rendern, ansehen, nachbessern.
Koordinaten und Größen sind relativ (0..1), Ebenen werden von hinten nach vorn gezeichnet.

| type | Felder |
|---|---|
| gradient | top, bottom, box |
| rect, ellipse | box [x0, y0, x1, y1], color |
| polygon | points, color |
| line, curve (Bézier) | points, width, color |
| glow | center, radius, color |
| ridge (Berge, Hügel) | y, amplitude, roughness, color |
| scatter | count, box, size [min, max], shape dot oder triangle, color |
| reflect (Wasser) | y, alpha |

Jede Ebene außer reflect kennt zusätzlich blur; alle außer gradient und reflect kennen alpha.

```json
{"layers": [
  {"type": "gradient", "top": "#243b6b", "bottom": "#f6a96c", "box": [0, 0, 1, 0.65]},
  {"type": "glow", "center": [0.3, 0.6], "radius": 0.18, "color": "#ffe2a8"},
  {"type": "gradient", "top": "#8a6a70", "bottom": "#1d2a44", "box": [0, 0.65, 1, 1]},
  {"type": "reflect", "y": 0.65, "alpha": 0.35},
  {"type": "polygon", "points": [[0.55, 1], [0.62, 0.74], [0.74, 0.68], [0.9, 0.72], [1, 0.8], [1, 1]], "color": "#211c24"},
  {"type": "polygon", "points": [[0.71, 0.69], [0.725, 0.34], [0.765, 0.34], [0.78, 0.69]], "color": "#e8e0d4"},
  {"type": "polygon", "points": [[0.719, 0.49], [0.771, 0.49], [0.774, 0.57], [0.716, 0.57]], "color": "#b8332b"},
  {"type": "rect", "box": [0.722, 0.29, 0.768, 0.34], "color": "#ffd36b"},
  {"type": "polygon", "points": [[0.715, 0.29], [0.745, 0.23], [0.775, 0.29]], "color": "#7a211c"},
  {"type": "glow", "center": [0.745, 0.315], "radius": 0.07, "color": "#fff0b0"}
]}
```
