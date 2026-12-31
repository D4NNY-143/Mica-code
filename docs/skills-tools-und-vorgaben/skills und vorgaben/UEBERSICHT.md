# Übersicht

## Skills (je `skills/<name>/SKILL.md`)

| Gruppe | Skill | Zweck |
|---|---|---|
| Bild und Chart | prompt-to-image | Bild erzeugen: FLUX, sonst lokaler Code |
| Bild und Chart | inline-charts | Charts zeichnen (chart_bars, chart_vega, chart_mermaid) |
| Bild und Chart | serve-inline | Bild/Chart in der Chat-Antwort zeigen |
| Bild und Chart | serve-artifact | Bild/Chart als Datei ausgeben |
| Office | docx, pptx, xlsx, pdf, pdf-reading | Dokumente |
| Design | frontend-design, draft-design-system | UI und Design-Systeme |
| Code | rust-gpui-hybrid-decorations | Fensterdekoration mit Rust/GPUI |

## Weitere Ordner

- `plugins/inline-charts/`: MCP-Plugin (Ziel: `~/.vibe/plugins/inline-charts/`)
- `tools/`: LM-Studio-Werkzeuge
- `docs/`: bisherige READMEs der Pakete und Tokenverbrauch
- Wurzel: Vorgaben und Systemprompt

Skills für Vibe Desktop: Ordner aus `skills/` nach `~/.vibe/skills/` kopieren.
Die älteren Texte sprechen noch von "sieben Skills"; es sind jetzt zwölf.

## Geändert gegenüber dem Original
1. rust-gpui-hybrid-decorations: `description` in Anführungszeichen (YAML war ungültig), SHA256SUMS angepasst.
2. serve-artifact: neues `scripts/render_chart.py` erzeugt aus Chart-Argumenten HTML und PNG (braucht Node, für PNG Chrome/Edge/Chromium, für Zentrierung Pillow). serve-inline verweist darauf.
3. prompt-to-image: neues `scripts/render_scene.py` für beliebige Motive (`--scene-file`), Format in `references/szenen-format.md`.
4. prompt-to-image: `randomize_seed=false`, Prompt-Länge und `gradio=none` dokumentiert.
5. Plugin: Wert-Label am längsten Balken ragt nicht mehr in die Trennlinie (`view/style.css`).

Nicht getestet: Vibe Desktop selbst, FLUX-Aufruf, Edge unter Windows.
