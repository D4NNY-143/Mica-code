# Dateiformate und Mindestprüfung

| Artifacttyp | Übliche Dateiendung | Mindestprüfung vor der Ausgabe |
|---|---|---|
| PNG, JPEG, WebP | `.png`, `.jpg`, `.jpeg`, `.webp` | Datei öffnen, echtes Format und Pixelmaße prüfen; nach Möglichkeit visuell ansehen |
| SVG | `.svg` | XML parsen; Tags schließen, `&` als `&amp;`; keine externen Ressourcen oder Scripts voraussetzen |
| Mermaid | `.mmd`, optional `.md` | Diagrammtyp in der ersten Zeile, plausible Syntax und Labels; mit verfügbarem Parser oder Renderer prüfen |
| Vega-Lite | `.vl.json`, `.json` | JSON parsen; `data`, `mark` beziehungsweise `layer` und `encoding` je nach Spec prüfen; Schema-Version des Hosts beachten |

## Mermaid

- Die Datei enthält nur den Mermaid-Quelltext, nicht zwingend einen Chat-Fence.
- Knoten-IDs ohne problematische Sonderzeichen wählen und Labels mit Satzzeichen quoten.
- Klein halten: etwa höchstens 15 Knoten und kurze Labels.
- `securityLevel`-Direktiven und `click`-Links weglassen.
- Ohne Mermaid-Parser oder Renderer nicht behaupten, das Diagramm sei gerendert oder visuell geprüft.

## Vega-Lite

- Gültiges JSON schreiben und mit einem verfügbaren JSON-Parser prüfen, beispielsweise `python -m json.tool <datei>`.
- `$schema` nur mit der vom Ziel-Host unterstützten Vega-Lite-Version angeben; keine Version raten.
- `title` und `description` setzen, Einheiten an Achsen nennen und echte oder ausdrücklich als Beispiel gekennzeichnete Daten verwenden.
- Für Offline-Renderer inline `data.values` verwenden; externe `data.url`-Ressourcen nicht voraussetzen.
- Nach der JSON-Prüfung mit einem verfügbaren Vega-Lite-Compiler oder Renderer prüfen, wenn möglich. Sonst die fehlende Render-Prüfung benennen.

## Artifact-Übergabe

Ein Artifact-Werkzeug nur verwenden, wenn der Host es dokumentiert. Vor dem ersten Upload dessen Seiten- und Fähigkeitsregeln lesen und den Dateipfad statt Base64 inline übergeben. Ohne bestätigende Tool-Antwort ist die Datei lediglich lokal erstellt, nicht erfolgreich angehängt oder veröffentlicht.
