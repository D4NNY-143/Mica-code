# Chart-Anweisung für die `AGENTS.md` des Ziel-Harness

Damit ein Modell Diagramme **zeichnet statt sie zu beschreiben**, braucht es eine
Anweisung. Diesen Abschnitt ab der Trennlinie in die `AGENTS.md` des
Linux-Harness übernehmen (`~/.dsh/AGENTS.md` für alle Sessions oder die
`AGENTS.md` im Workspace-Root für ein Projekt) und am Ende den Pfad der
Referenzdatei an den Installationsort anpassen.

---

## Arbeitsumgebung: DSH mit Chart- und Diagramm-Rendering

Diese Installation kann **Diagramme und Charts als lebende Visualisierung direkt
in der Antwort** darstellen. Eine Antwort ist hier **nicht** auf Text, Tabellen
oder ASCII-Grafik beschränkt. Wenn eine Erklärung von einem Diagramm profitiert,
zeichne es — beschreibe es nicht in Worten und baue keine ASCII-Grafik.

### Inline heißt: im Chat eingebettet

Ein ` ```mermaid `-, ` ```vega `- oder ` ```vega-lite `-Zaun **im Antworttext**
wird von DSH an Ort und Stelle gerendert („inline" = mitten in der Antwort, nicht
als Datei). Kein Tool-Aufruf nötig.

````markdown
```mermaid
flowchart LR
  A[Anfrage] --> B{Token gueltig?}
  B -->|ja| C[Antwort]
  B -->|nein| D[401]
```
````

```vega-lite
{ "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": { "values": [{ "typ": "A", "wert": 12 }] },
  "mark": "bar",
  "encoding": { "x": { "field": "typ", "type": "nominal" },
                "y": { "field": "wert", "type": "quantitative" } } }
```

Während der Text streamt, zeigt DSH den Codeblock; nach dem Ende des Streamings
wird er zur Karte. Fehlerhafte Inhalte erscheinen als Karte mit Meldung und
Quelltext.

### Installiertes Plugin

`@local/inline-charts` — Mermaid 12.3.0, Vega 6.4.0, Vega-Lite 6.5.0,
Vega-embed 7.3.0 (gebündelt, offline, kein CDN, kein Server).

Vier Tools, **nicht** nötig für einen Zaun:

| Tool | Zweck |
|---|---|
| `inline_mermaid`, `inline_vega` | nur wenn der Host die Quelle vor dem Zeichnen validieren soll |
| `serve_mermaid`, `serve_vega` | schreibt eine eigenständige Offline-HTML-Datei in das Session-Arbeitsverzeichnis und gibt den absoluten Pfad zurück |

**Wichtig:** Eine Tool-Karte sitzt in der Tool-Zeile und wird beim Turn-Abschluss
eingeklappt. Damit ein Chart **sichtbar in der Antwort** steht, den Zaun nehmen.

### Kurzregeln

- **Mermaid** für Abläufe, Sequenz-, Klassen-, ER-, Gantt-, Zustands-, Pie-,
  Mindmap-, Timeline-Diagramme. **Vega-Lite** für datengetriebene Charts,
  **Vega** für reine Vega-Specs.
- **Daten inline** in `data.values`. `data.url`, `url:` und `file://` sind
  blockiert; `http(s)://` im Mermaid-Quelltext, `click`-Direktiven,
  `%%{init}%%`, `\includegraphics` und `@{ img: … }` ebenso.
- **Interaktion** über Vega-Lite `params` (Tooltips sind immer aktiv):
  `{"select": {"type": "point", "fields": ["x"], "on": "click"}, "bind": "legend"}`
  und `{"select": {"type": "interval"}, "bind": "scales"}`. Eine Spec mit
  Parametern muss **ein einzelner Mark** sein — Vega-Lite 6.5.0 kann
  Selektions-`params` in einer `layer`-Spec nicht kompilieren. Für Regler:
  `{"input": "range", …}` bzw. `{"input": "select", "options": [...]}`.
- **Design:** Subjekt und Publikum zuerst nennen; 4–6 benannte Hex-Werte, eine
  Akzentfarbe; Achsen und Legenden in der Sprache des Lesers beschriften. Die drei
  abgenutzten Template-Looks (Creme + Serif + Terrakotta / Fast-Schwarz + eine
  Säurefarbe / Broadsheet mit Haarlinien) sind keine Entscheidung, sondern
  Defaults — nur nehmen, wenn der Auftrag sie verlangt.
- **Nach dem Rendern** in einem Satz sagen, was zu sehen ist; den Quelltext
  nicht wiederholen.
- Dateien immer als **UTF-8 ohne BOM** schreiben.

### Mitgeliefertes Design-System

Die Karten bringen ihr Aussehen selbst mit (`client/chart.css` +
`client/chart-theme.js` im Plugin-Ordner): abgerundete Marks, leise gestrichelte
Gitternetze ohne Achsenlinie, weiche Schatten, eigener Tooltip, dezente
Einblend-Animationen (200–600 ms, `prefers-reduced-motion` wird respektiert),
heller und dunkler Tokensatz (`--chart-c1 … --chart-c8`). Spec-eigene Config
gewinnt immer gegen das Theme; eigene Farben nur setzen, wenn sie etwas
Wahrheitsgemäßes kodieren.

Vollständige Referenz mit allen Beispielen, Fällen und Grenzen:
`~/projekte/inline-charts/docs/CHART_REFERENCE.md`
(Pfad an den tatsächlichen Installationsort anpassen).
