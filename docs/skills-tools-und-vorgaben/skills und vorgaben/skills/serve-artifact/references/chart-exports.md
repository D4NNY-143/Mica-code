# Exporte der `chart_*`-Ausgaben

Die aktuellen Tools `chart_vega`, `chart_mermaid` und `chart_bars` öffnen interaktive MCP-App-Karten. Ihr normales Tool-Ergebnis ist eine Textbestätigung. Es ist kein universeller Datei-Export und kein Beweis für ein gerendertes PNG oder SVG.

## Tatsächliche Tool-Ausgabe zuerst prüfen

1. Enthält das Resultat einen dokumentierten Dateipfad, eine Download-URL oder binäre Bilddaten, diese mit den verfügbaren Dateiwerkzeugen speichern.
2. Format und Inhalt der gespeicherten Datei prüfen und bei Bildern nach Möglichkeit visuell kontrollieren.
3. Enthält das Resultat nur „App geöffnet“ oder eine vergleichbare Bestätigung, keinen Dateiexport behaupten. Stattdessen den unten beschriebenen Quell-Export erstellen und die fehlende Render-Datei benennen.

## `chart_vega`

- **Nativer Quell-Export:** die exakt an das Tool übergebene Vega-Lite-Spec als `.vl.json` oder `.json` speichern.
- JSON mit einem verfügbaren Parser prüfen; `data.values` für Offline-Nutzung beibehalten und keine externe `data.url` ergänzen.
- **Render-Export:** SVG oder PNG nur erzeugen, wenn ein dokumentierter Export oder ein tatsächlicher Vega-/Vega-Lite-Renderer beziehungsweise Rasterizer verfügbar ist. Danach das Ergebnis visuell prüfen.

## `chart_mermaid`

- **Nativer Quell-Export:** den exakt übergebenen Mermaid-Quelltext als `.mmd` oder auf Wunsch `.md` speichern.
- Diagrammtyp, Labels und Syntax mit einem verfügbaren Parser oder Renderer prüfen; `securityLevel` und `click` nicht hinzufügen.
- **Render-Export:** SVG oder PNG nur mit einem nachweislich verfügbaren Mermaid-Renderer beziehungsweise Rasterizer erzeugen. Ohne diesen nur die Quelldatei als geprüft bezeichnen.

## `chart_bars`

- **Portabler Daten-Export:** die vollständigen Tool-Argumente als JSON speichern, beispielsweise:

  ```json
  {
    "tool": "chart_bars",
    "arguments": {
      "title": "Titel aus dem Tool-Aufruf",
      "bars": [
        { "label": "Kategorie", "value": 1, "focus": true }
      ]
    }
  }
  ```

  Die Werte in diesem Dokument sind nur ein Formatbeispiel, keine echten Chart-Daten.
- `label`, `value`, optionale `focus`-/`detail`-Angaben sowie `title`, `subtitle`, `unit`, `total` und `tableCaption` verlustfrei übernehmen.
- JSON validieren. Das Format ist ein quellnaher Export des Tool-Aufrufs, kein standardisiertes Chart-Dateiformat.
- **Tabellen-Export:** CSV nur auf ausdrücklichen Wunsch und wenn die `bars`-Daten eine eindeutige Tabellenstruktur haben. Zusatzmetadaten nicht stillschweigend verlieren.
- **Render-Export:** Ein Bild nur mit einem dokumentierten Renderer oder Rasterizer erzeugen; die App-Karte allein ist kein Bild-Export.

## Inline und Artifact kombinieren

Für eine Inline-Vorschau und eine Datei dieselbe Spec, denselben Code oder dasselbe `bars`-Argument verwenden. `serve-inline` übernimmt den Tool-Aufruf, `serve-artifact` die Datei. So wird das Chart nicht unnötig doppelt erzeugt und Quell- und Render-Export bleiben unterscheidbar.
