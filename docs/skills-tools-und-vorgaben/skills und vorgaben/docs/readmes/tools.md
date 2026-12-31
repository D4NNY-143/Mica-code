# Tools im Backup

## `inline-charts/`

Vollständige Kopie des lokalen Plugins mit `mcp.json`, `plugin.json`, `server.mjs` und den View-Ressourcen. Es stellt die Tools `chart_vega`, `chart_mermaid` und `chart_bars` bereit, wenn der Host das Plugin lädt und registriert.

Die Tools öffnen MCP-App-Karten inline. Sie liefern nicht automatisch fertige PNG-, SVG- oder andere Artifact-Dateien. Für Datei-Exporte gelten die Anleitungen in `skills/serve-artifact/`.

## Bildgenerierung

FLUX ist nicht als lokale Tool-Datei enthalten. `prompt-to-image` verwendet es vorrangig über den dokumentierten Hugging-Face-MCP, sofern verfügbar und autorisiert. Als Fallback liegen die lokalen Renderer `generate_image.py`, `generate_dragon.py` und `generate_bergsee.py` unter `skills/prompt-to-image/prompt-to-image/scripts/`; sie benötigen Python 3, NumPy und Pillow.

Externe Connectoren, API-Zugangsdaten und Tokens sind nicht Bestandteil dieses Backups.
