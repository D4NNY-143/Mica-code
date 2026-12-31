# Chart-Tools für serve-inline

Diese Referenz beschreibt das aktuell mitgelieferte `inline-charts`-Plugin in Version 1.0.0. Vor jedem produktiven Aufruf die Tool-Suche und das aktuelle Schema erneut prüfen. Sind die Tools nicht registriert, nicht aufrufen und keine gleichnamigen Ersatzfunktionen erfinden.

## `chart_vega`

- **Pflicht:** `spec` als Objekt mit einer Vega-Lite-Spezifikation.
- **Optional:** `title` als String.
- Daten müssen inline unter `data.values` liegen. `data.url` wird von der Sandbox abgelehnt.
- Hover-Tooltips werden automatisch aktiviert. Zoom/Pan wird über ein passendes `params`-Element mit `select` vom Typ `interval` und `bind: "scales"` ergänzt.
- Ausgabe: interaktive MCP-App-Karte inline. Das normale Tool-Ergebnis ist eine Textbestätigung und keine Datei.

## `chart_mermaid`

- **Pflicht:** `code` als nicht leerer String mit Mermaid-Quelltext.
- **Optional:** `title` als String.
- Etwa höchstens 15 Knoten verwenden und Satzzeichen in Knoten-Texten quoten.
- Keine `securityLevel`-Direktiven und keine `click`-Links setzen.
- Ausgabe: interaktive MCP-App-Karte mit Zoom, Verschieben und Doppelklick-Reset. Das normale Tool-Ergebnis ist eine Textbestätigung und keine Datei.

## `chart_bars`

- **Pflicht:** `bars` als nicht leeres Array. Jeder Eintrag benötigt `label` (String) und `value` (endliche Zahl größer oder gleich null).
- **Pro Balken optional:** `focus` (Boolean) und `detail` mit optionalem `label` und `text` als Strings.
- **Global optional:** `title`, `subtitle`, `unit`, `tableCaption` als Strings sowie `total` als positive endliche Zahl.
- Für Rankings absteigend sortieren und sinnvoll etwa höchstens neun Balken verwenden. `focus` markiert das eine Signaturelement; `detail` enthält echte Zusatzinformationen.
- Ausgabe: horizontale Balken-App mit Hover-/Fokus-Vorschau, fixierbarer Auswahl und aufklappbarer Wertetabelle. Das normale Tool-Ergebnis ist eine Textbestätigung und keine Datei.

## Auswahl und Ausgabe

- Generische Vega-Lite-Charts: `chart_vega`.
- Abläufe, Zustände, Architekturen und andere Mermaid-Diagramme: `chart_mermaid`.
- Rankings mit Detail-Panel und Wertetabelle: `chart_bars`.
- Pro Chart genau einen passenden Aufruf verwenden. Bei zusätzlicher Dateiausgabe dieselben Eingaben an `serve-artifact` übergeben; aus der App-Bestätigung allein keine PNG-, SVG- oder andere Datei ableiten.
