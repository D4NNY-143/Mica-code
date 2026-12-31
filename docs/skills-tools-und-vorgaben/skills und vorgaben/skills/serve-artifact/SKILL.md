---
name: serve-artifact
description: Use this skill when the user wants an image or chart delivered as a file or artifact instead of only inline. Covers PNG, JPEG, WebP, SVG, Mermaid and Vega-Lite source files, plus exports related to chart_vega, chart_mermaid, and chart_bars outputs. Create and validate local files, attach them through a documented harness artifact mechanism when available, or return an honest local file link. Do not use for prompt-based generation or inline-only display; use prompt-to-image or serve-inline for those tasks.
---

# Serve Artifact

Gib Bilder und Charts als echte Dateien aus und hänge sie an, wenn der Host einen dokumentierten Artifact-Mechanismus anbietet. Dieser Skill erzeugt keine Prompt-Bilder und ist nicht für die reine Inline-Anzeige zuständig.

Für Bilder und Charts gilt `references/design-vorgaben.md` (Charts: Abschnitt 4).

## Zuständigkeiten

- `prompt-to-image` liefert den Pfad eines neu generierten Bildes.
- `serve-inline` zeigt Bilder und unterstützt die Chart-Apps `chart_vega`, `chart_mermaid` und `chart_bars` inline an.
- `serve-artifact` validiert, speichert, hängt an oder gibt die entsprechende Datei aus.

Bei gewünschten Inline- und Artifact-Ausgaben derselben Inhalte beide Wege mit denselben Eingaben beziehungsweise demselben Dateipfad verwenden und nichts unnötig erneut generieren.

## Workflow

1. **Artifacttyp und Ziel festlegen:** Bild, Mermaid-Quelle, Vega-Lite-Spec oder `chart_bars`-Daten; Dateiname, Format und Zielordner aus der Anfrage übernehmen. Standard ist ein projektlokaler Ordner wie `artifacts/`. Vorhandene Dateien vor dem Überschreiben lesen und Konflikte mergen.
2. **Datei erstellen oder Tool-Ausgabe übernehmen:** Bei Bildern die vorhandene Datei kopieren oder ihren Pfad übernehmen. Bei Charts die exakt gleiche Spec, denselben Mermaid-Code oder dasselbe `bars`-Argument wie für die Inline-Ausgabe verwenden. Enthält ein Tool-Resultat einen dokumentierten Dateipfad oder eine Download-URL, diese mit den verfügbaren Dateiwerkzeugen speichern und prüfen.
3. **Chart-Export korrekt einordnen:** Die aktuellen `chart_*`-Tools öffnen MCP-App-Karten und liefern normalerweise nur eine Textbestätigung, keine fertige Bilddatei. Aus einer App-Bestätigung allein kein PNG, SVG oder gerendertes Chart behaupten. Lies `references/chart-exports.md` für die zulässigen Quell-Exporte und optionalen Render-Exporte.
4. **Validieren:** Lies `references/formats.md` und führe die verfügbaren Prüfungen aus. Unterscheide zwischen Dateierstellung, Syntaxprüfung und tatsächlichem Rendering.
5. **Anfügen oder ausgeben:** Wenn der Host ein dokumentiertes Artifact-, Upload- oder Dateiausgabe-Werkzeug hat, lies seine Regeln und übergib den vollständigen Dateipfad. Erst nach einer bestätigenden Tool-Antwort von einem erfolgreichen Anhängen sprechen.
6. **Neutraler Fallback:** Ohne ein solches Werkzeug einen beschreibenden Markdown-Link auf die lokale Datei ausgeben und ausdrücklich sagen, dass die Datei erstellt, aber nicht als Artifact angehängt wurde. Niemals ein Artifact-Werkzeug erfinden.
7. **Optionale Inline-Ausgabe:** Für die zusätzliche Chat-Darstellung dieselben geprüften Inhalte an `serve-inline` übergeben.

## Charts als Bild und Pop-up-Datei

Den `chart_bars`-Envelope-Aufbau (`tool`, `arguments`) für alle drei Chart-Tools als JSON speichern und rendern. `<SKILL_DIR>` ist der Ordner dieser Datei:

```bash
python "<SKILL_DIR>/scripts/render_chart.py" artifacts/chart.json
```

Ergebnis: `chart.html` (interaktiv, offline, als Artifact oder im Browser zu öffnen) und `chart.png` (zentriert; braucht Chrome, Edge oder Chromium). Beide ansehen beziehungsweise anhängen. Die JSON-Datei bleibt als Quelle erhalten.

## Formatregeln

- **Bilder:** Format und Pixelmaße mit einem verfügbaren Bildwerkzeug prüfen; die Dateiendung allein reicht nicht.
- **`chart_vega` / Vega-Lite:** Die exakte Spec als `.vl.json` oder `.json` speichern und JSON sowie Struktur prüfen. Ein gerendertes SVG/PNG nur bei einem dokumentierten Export oder verfügbaren Renderer erzeugen.
- **`chart_mermaid` / Mermaid:** Den exakten Code als `.mmd` oder auf Wunsch `.md` speichern. Erste Zeile ist der Diagrammtyp; `securityLevel`-Direktiven und `click`-Links weglassen. Ohne Parser oder Renderer nur die Quellprüfung behaupten.
- **`chart_bars`:** Die vollständigen Tool-Argumente als JSON-Envelope speichern, beispielsweise mit `tool: "chart_bars"` und `arguments`. Das ist ein portabler Daten-/Quell-Export, kein natives Chart-Dateiformat. CSV nur auf ausdrücklichen Wunsch und bei passender Tabellenstruktur zusätzlich erzeugen.
- **SVG:** XML wohlgeformt halten und keine externen Scripts, Fonts oder Bilder voraussetzen.

## Grenzen

- Keine externe Veröffentlichung, Freigabe oder Löschung ohne ausdrückliche Autorisierung.
- Keine Geheimnisse, Tokens oder privaten Zugangsdaten in Artifacts schreiben.
- Keine nicht dokumentierten Upload-, Attach-, Render- oder Publish-Funktionen nachbauen.
- Nicht getestete Tool-, Render- oder Attach-Schritte ausdrücklich als offen benennen.
