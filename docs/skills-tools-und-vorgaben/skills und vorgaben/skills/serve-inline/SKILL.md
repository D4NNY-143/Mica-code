---
name: serve-inline
description: Use this skill when an existing image or a chart should be displayed directly in the chat response. Covers Markdown images, local paths and file URIs, text before and after inline output, and the conditionally available chart_vega, chart_mermaid, and chart_bars MCP-app tools for Vega-Lite, Mermaid, and ranked bar charts. Do not use for prompt-based image generation or file attachment; use prompt-to-image or serve-artifact for those tasks.
---

# Serve Inline

Zeige vorhandene Bilder und Charts direkt in der Chat-Antwort. Dieser Skill erzeugt keine Prompt-Bilder und hängt keine Dateien an; dafür sind `prompt-to-image` beziehungsweise `serve-artifact` zuständig.

Für Bilder und Charts gilt `references/design-vorgaben.md` (Charts: Abschnitt 4).

## Bilder inline ausgeben

1. **Quelle prüfen:** Lies die Bilddatei oder prüfe ihre dokumentierte URL. Kontrolliere Existenz, Format und gegebenenfalls Abmessungen und sieh lokale Bilder nach Möglichkeit selbst an.
2. **Pfad bestimmen:** Verwende einen relativen Projektpfad, wenn die Chat-Oberfläche ihn auflöst, sonst den absoluten `file:`-URI.
3. **Bild einbetten:** Bette das Bild genau einmal mit kurzem Alt-Text ein:

   ```markdown
   ![Kurze Beschreibung des Bildes](outputs/bild.png)
   ```

4. **Layout beachten:** Setze das Bild bei Wunsch als eigenen Absatz zwischen Text vor und nach dem Bild. Eine horizontale Zentrierung nur verwenden, wenn der Host sie dokumentiert unterstützt.
5. **Fallback nutzen:** Lies `references/chat-einbettung.md`. Ohne unterstützte Inline-Darstellung gib einen beschreibenden Dateilink aus und weise auf die fehlende Vorschau hin.

## Chart-Ausgaben mit `chart_vega`, `chart_mermaid` und `chart_bars`

Verwende diese Tools nur, wenn sie im aktuellen Harness tatsächlich registriert sind. Prüfe vor jedem Aufruf die Tool-Suche und das aktuelle Schema; die Verfügbarkeit kann je Session und Plugin-Stand variieren. Lies für die Argumentdetails `references/chart-tools.md`.

| Aufgabe | Tool | Wesentliche Eingabe |
|---|---|---|
| Vega-Lite-Datenchart | `chart_vega` | `spec` als Objekt, optional `title` |
| Mermaid-Diagramm | `chart_mermaid` | `code` als Mermaid-Quelltext, optional `title` |
| Ranking mit Detail-Panel | `chart_bars` | `bars`-Array, optional `title`, `subtitle`, `unit`, `total`, `tableCaption` |

- **`chart_vega`:** Daten inline als `data.values` übergeben; `data.url` ist in der Plugin-Sandbox nicht erlaubt. Nur echte oder ausdrücklich als Beispiel gekennzeichnete Daten verwenden. Hover-Tooltips werden automatisch aktiviert; Zoom/Pan nur über dokumentierte `spec.params` ergänzen.
- **`chart_mermaid`:** Den vollständigen Mermaid-Quelltext in `code` übergeben. Diagramm klein halten, Labels mit Satzzeichen quoten und keine `securityLevel`-Direktiven oder `click`-Links setzen.
- **`chart_bars`:** Für Rankings mit Zusatzinformationen verwenden, nicht für beliebige Vega-Lite-Specs. `label` und `value` sind pro Balken Pflicht; Werte müssen Zahlen größer oder gleich null sein. Balken in der gewünschten Anzeigenreihenfolge, bei Rankings absteigend, übergeben. `focus` und `detail` nur für echte Hervorhebungen beziehungsweise Zusatzinfos setzen.

Ein bestätigender Tool-Aufruf öffnet die jeweilige MCP-App-Karte inline. Das Tool-Ergebnis ist nur eine Bestätigung, nicht das Chart selbst und kein Dateiexport. Das Chart nicht zusätzlich als Quelltext oder zweites Chart in der Antwort duplizieren, außer der Nutzer möchte den Quelltext. Text vor und nach der App-Karte ist erlaubt und bei Wunsch umzusetzen.

Wenn dieselbe Chart-Eingabe zusätzlich als Datei benötigt wird, übergib dieselbe Spec, denselben Code oder dasselbe `bars`-Argument an `serve-artifact`. Die Chart-Tools nicht allein wegen eines Exports erneut aufrufen.

## Falls ein Chart-Tool nicht verfügbar ist

Ist der Skill `serve-artifact` mit `scripts/render_chart.py` vorhanden, das Chart als PNG rendern und als eigenen Absatz mit Text davor und danach einbetten. Das PNG ist bereits auf seiner Fläche zentriert.

Melde das fehlende Werkzeug oder verwende einen dokumentierten Host-Fallback, beispielsweise einen vom Host unterstützten Mermaid-Block oder ein SVG-Bild. Keine Tool-Namen, Fence-Tags oder Exportfunktionen erfinden und keine erfolgreiche Chart-Darstellung behaupten.

Keine Base64-Einbettung, kein Inline-HTML und keine externe Veröffentlichung ohne ausdrückliche Autorisierung.
