# Rezepte für Inline-Charts

Fertige, **geprüfte** Vorlagen zum Kopieren. `npm run selfcheck` liest diese Datei, extrahiert jeden
Codeblock und validiert ihn mit genau den Parsern, die auch die Tools benutzen (Mermaid-Parser,
`vega-lite`-Compiler + `vega`-Parser). Was hier steht, ist also nachweislich gültig für
mermaid 12.3.0, vega 6.4.0 und vega-lite 6.5.0.

Verwendung: Blockinhalt als `code` an `inline_mermaid` bzw. als Objekt an `spec`/`specObject` von
`inline_vega` geben (prüfen lassen) und den Block danach **einmal in die Antwort** schreiben — nicht
ins Reasoning, nicht ins Tool-Ergebnis (siehe `README.md`, „Ein Chart, ein Render“).

---

## Mermaid

### 1. Prozess mit Entscheidung

```mermaid
flowchart LR
    A[Anfrage] --> B{Zuletzt gesehen?}
    B -->|ja| C[Aus dem Cache]
    B -->|nein| D[Aus der Datenbank]
    C --> E[Ausliefern]
    D --> E
```

### 2. Hierarchie / Aufbau (von oben nach unten)

```mermaid
flowchart TD
    Core[Core] --> Api[API]
    Core --> Store[(Speicher)]
    Api --> Web[Web-Client]
    Api --> Cli[CLI]
```

### 3. Sequenzdiagramm

```mermaid
sequenceDiagram
    participant U as Nutzer
    participant A as API
    participant D as Datenbank
    U->>A: POST /bestellung
    A->>D: INSERT bestellung
    D-->>A: id
    A-->>U: 201 Created
```

### 4. Zustandsautomat

```mermaid
stateDiagram-v2
    [*] --> Neu
    Neu --> Bezahlt: Zahlung
    Bezahlt --> Versandt: Kommissionierung
    Versandt --> [*]
    Neu --> Storniert: Storno
```

### 5. Datenmodell

```mermaid
erDiagram
    KUNDE ||--o{ BESTELLUNG : "gibt auf"
    BESTELLUNG ||--|{ POSITION : enthaelt
    ARTIKEL ||--o{ POSITION : "wird bestellt"
    KUNDE {
        string name
        string email
    }
```

### 6. Zeitplan

```mermaid
gantt
    title Rollout
    dateFormat YYYY-MM-DD
    section Vorbereitung
    Konzept          :done,    a1, 2026-01-05, 10d
    Testumgebung     :active,  a2, after a1, 7d
    section Go-Live
    Migration        :         b1, after a2, 3d
    Freigabe         :milestone, m1, after b1, 0d
```

### 7. Mindmap

```mermaid
mindmap
  root((Projekt))
    Architektur
      Server
      Desktop
    Qualitaet
      Tests
      Doku
```

### 8. Klassendiagramm

```mermaid
classDiagram
    class Repository {
        +find(id) Entity
        +save(entity) void
    }
    class Entity {
        +id string
    }
    Repository ..> Entity : liefert
```

### 9. Zeitachse

```mermaid
timeline
    title Projektverlauf
    2025 : Erste Idee
    2026 : Prototyp : Pilotkunden
    2027 : Serienreife
```

---

## Vega-Lite

Alle Blöcke sind vollständige Spezifikationen für `inline_vega` (Feld `spec` als JSON-Text oder
`specObject` als Objekt). `$schema` mit **v6**; Daten immer inline in `data.values`.

### 1. Ranking (sortierter Balken)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Wartezeit je Endpunkt",
  "data": {
    "values": [
      { "endpunkt": "/suche", "ms": 210 },
      { "endpunkt": "/liste", "ms": 95 },
      { "endpunkt": "/detail", "ms": 140 }
    ]
  },
  "mark": { "type": "bar", "cornerRadiusEnd": 3, "color": "#4c78a8" },
  "encoding": {
    "y": { "field": "endpunkt", "type": "nominal", "sort": "-x", "title": null },
    "x": { "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" }
  }
}
```

### 2. Verlauf über die Zeit

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Antwortzeiten pro Tag",
  "data": {
    "values": [
      { "datum": "2026-11-01", "ms": 320 },
      { "datum": "2026-11-08", "ms": 280 },
      { "datum": "2026-11-15", "ms": 190 }
    ]
  },
  "mark": { "type": "line", "point": true, "color": "#4c78a8" },
  "encoding": {
    "x": { "field": "datum", "type": "temporal", "title": "Datum" },
    "y": { "field": "ms", "type": "quantitative", "title": "Antwortzeit (ms)" }
  }
}
```

### 3. Anteile als gestapelte Balken

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Fehlerarten pro Woche",
  "data": {
    "values": [
      { "woche": "KW45", "art": "Zeitüberschreitung", "anzahl": 4 },
      { "woche": "KW45", "art": "Fehler 500", "anzahl": 9 },
      { "woche": "KW46", "art": "Zeitüberschreitung", "anzahl": 2 },
      { "woche": "KW46", "art": "Fehler 500", "anzahl": 5 }
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": { "field": "woche", "type": "ordinal", "title": null },
    "y": { "field": "anzahl", "type": "quantitative", "title": "Fehler" },
    "color": { "field": "art", "type": "nominal", "title": "Art" }
  }
}
```

### 4. Streuung

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Groesse gegen Antwortzeit",
  "data": {
    "values": [
      { "groesse": 12, "ms": 90 },
      { "groesse": 48, "ms": 140 },
      { "groesse": 130, "ms": 260 },
      { "groesse": 210, "ms": 300 }
    ]
  },
  "mark": { "type": "point", "filled": true, "size": 90 },
  "encoding": {
    "x": { "field": "groesse", "type": "quantitative", "title": "Antwortgroesse (kB)" },
    "y": { "field": "ms", "type": "quantitative", "title": "Antwortzeit (ms)" }
  }
}
```

### 5. Heatmap

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Last pro Wochentag und Stunde",
  "data": {
    "values": [
      { "tag": "Mo", "stunde": "09", "last": 40 },
      { "tag": "Mo", "stunde": "12", "last": 80 },
      { "tag": "Di", "stunde": "09", "last": 55 },
      { "tag": "Di", "stunde": "12", "last": 95 }
    ]
  },
  "mark": "rect",
  "encoding": {
    "x": { "field": "stunde", "type": "ordinal", "title": "Stunde" },
    "y": { "field": "tag", "type": "ordinal", "title": null },
    "color": { "field": "last", "type": "quantitative", "title": "Auslastung (%)", "scale": { "scheme": "blues" } }
  }
}
```

### 6. Verteilung (Histogramm)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Verteilung der Antwortzeiten",
  "data": {
    "values": [
      { "ms": 80 }, { "ms": 95 }, { "ms": 110 }, { "ms": 120 }, { "ms": 130 },
      { "ms": 140 }, { "ms": 150 }, { "ms": 165 }, { "ms": 210 }, { "ms": 260 }
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": { "field": "ms", "type": "quantitative", "bin": { "maxbins": 8 }, "title": "Antwortzeit (ms)" },
    "y": { "aggregate": "count", "type": "quantitative", "title": "Anzahl" }
  }
}
```

### 7. Aggregiert statt Rohdaten

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Mittlere Wartezeit je Dienst",
  "data": {
    "values": [
      { "dienst": "Auth", "ms": 40 }, { "dienst": "Auth", "ms": 60 },
      { "dienst": "Suche", "ms": 210 }, { "dienst": "Suche", "ms": 190 }
    ]
  },
  "mark": "bar",
  "encoding": {
    "x": { "field": "dienst", "type": "nominal", "title": null },
    "y": { "aggregate": "mean", "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" },
    "tooltip": [{ "aggregate": "mean", "field": "ms", "type": "quantitative", "format": ".0f", "title": "Mittel" }]
  }
}
```

### 8. Zwei Größen in einem Bild (zwei Achsen)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Anfragen und Fehlerquote",
  "data": {
    "values": [
      { "datum": "2026-11-01", "anfragen": 1200, "quote": 1.8 },
      { "datum": "2026-11-08", "anfragen": 1500, "quote": 1.1 },
      { "datum": "2026-11-15", "anfragen": 1380, "quote": 2.4 }
    ]
  },
  "layer": [
    {
      "mark": { "type": "bar", "color": "#4c78a8" },
      "encoding": {
        "x": { "field": "datum", "type": "temporal", "title": null },
        "y": { "field": "anfragen", "type": "quantitative", "title": "Anfragen" }
      }
    },
    {
      "mark": { "type": "line", "color": "#e45756", "point": true },
      "encoding": {
        "x": { "field": "datum", "type": "temporal" },
        "y": {
          "field": "quote",
          "type": "quantitative",
          "title": "Fehlerquote (%)",
          "axis": { "titleColor": "#e45756", "labelColor": "#e45756" }
        }
      }
    }
  ],
  "resolve": { "scale": { "y": "independent" } }
}
```

### 9. Kleine Vielfache (Facetten)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Verlauf je Umgebung",
  "data": {
    "values": [
      { "tag": "Mo", "umgebung": "Test", "ms": 120 },
      { "tag": "Di", "umgebung": "Test", "ms": 110 },
      { "tag": "Mo", "umgebung": "Prod", "ms": 95 },
      { "tag": "Di", "umgebung": "Prod", "ms": 130 }
    ]
  },
  "facet": { "field": "umgebung", "type": "nominal", "columns": 2, "title": null },
  "spec": {
    "mark": { "type": "line", "point": true, "color": "#4c78a8" },
    "encoding": {
      "x": { "field": "tag", "type": "ordinal", "title": null },
      "y": { "field": "ms", "type": "quantitative", "title": "ms" }
    }
  }
}
```

### 10. Viele Kategorien: eine Zeile pro Wert

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Zeilen pro Modul",
  "data": {
    "values": [
      { "modul": "server", "zeilen": 1141 },
      { "modul": "validate", "zeilen": 375 },
      { "modul": "gui", "zeilen": 1174 },
      { "modul": "scripts", "zeilen": 576 },
      { "modul": "config", "zeilen": 115 }
    ]
  },
  "height": { "step": 26 },
  "mark": { "type": "bar", "color": "#4c78a8" },
  "encoding": {
    "y": { "field": "modul", "type": "nominal", "sort": "-x", "title": null },
    "x": { "field": "zeilen", "type": "quantitative", "title": "Zeilen" }
  }
}
```

### 11. Hover hebt hervor (Auswahl)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Antwortzeit je Dienst",
  "data": {
    "values": [
      { "dienst": "Auth", "ms": 50 },
      { "dienst": "Suche", "ms": 200 },
      { "dienst": "Detail", "ms": 140 }
    ]
  },
  "params": [{ "name": "zeiger", "select": { "type": "point", "on": "pointerover", "clear": "pointerout" } }],
  "mark": "bar",
  "encoding": {
    "x": { "field": "dienst", "type": "nominal", "title": null },
    "y": { "field": "ms", "type": "quantitative", "title": "ms" },
    "opacity": { "condition": { "param": "zeiger", "value": 1 }, "value": 0.35 }
  }
}
```

### 12. Klick filtert (Auswahl)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Dienst anklicken",
  "data": {
    "values": [
      { "dienst": "Auth", "ms": 50 },
      { "dienst": "Suche", "ms": 200 },
      { "dienst": "Detail", "ms": 140 }
    ]
  },
  "params": [{ "name": "klick", "select": { "type": "point", "fields": ["dienst"] } }],
  "mark": "bar",
  "encoding": {
    "x": { "field": "dienst", "type": "nominal", "title": null },
    "y": { "field": "ms", "type": "quantitative", "title": "ms" },
    "color": { "field": "dienst", "type": "nominal", "legend": null },
    "opacity": { "condition": { "param": "klick", "value": 1 }, "value": 0.3 }
  }
}
```

### 13. Zoom und Verschieben

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Ziehen oder Mausrad: Zeitachse zoomen",
  "data": {
    "values": [
      { "datum": "2026-01-15", "wert": 10 },
      { "datum": "2026-04-15", "wert": 22 },
      { "datum": "2026-07-15", "wert": 18 },
      { "datum": "2026-10-15", "wert": 31 }
    ]
  },
  "params": [{ "name": "zeitraum", "select": { "type": "interval", "encodings": ["x"] }, "bind": "scales" }],
  "mark": { "type": "line", "point": true, "color": "#4c78a8" },
  "encoding": {
    "x": { "field": "datum", "type": "temporal", "title": "Datum" },
    "y": { "field": "wert", "type": "quantitative", "title": "Wert" }
  }
}
```

### 14. Zahlen formatiert, eigene Tooltips

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Umsatz je Quartal",
  "data": {
    "values": [
      { "quartal": "Q1", "umsatz": 125400 },
      { "quartal": "Q2", "umsatz": 158900 },
      { "quartal": "Q3", "umsatz": 143200 }
    ]
  },
  "mark": { "type": "bar", "color": "#4c78a8" },
  "encoding": {
    "x": { "field": "quartal", "type": "ordinal", "title": null },
    "y": {
      "field": "umsatz",
      "type": "quantitative",
      "title": "Umsatz (EUR)",
      "axis": { "format": "~s" }
    },
    "tooltip": [
      { "field": "quartal", "type": "ordinal", "title": "Quartal" },
      { "field": "umsatz", "type": "quantitative", "title": "Umsatz", "format": ",.0f" }
    ]
  }
}
```

### 15. Hover hebt hervor (geschichtet, mit direkter Beschriftung)

Wichtig: der `params`-Block steht **in der Balken-Schicht**, nicht auf oberster Ebene — sonst
scheitert das Parsen mit `Duplicate signal name: "…_tuple"`.

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Die Suche ist der Ausreißer",
  "description": "Balken mit Wert am Ende; der hervorgehobene Balken beim Überfahren voll sichtbar.",
  "data": {
    "values": [
      { "dienst": "Auth", "ms": 45 },
      { "dienst": "Suche", "ms": 210 },
      { "dienst": "Detail", "ms": 120 }
    ]
  },
  "transform": [{ "calculate": "format(datum.ms, ',.0f') + ' ms'", "as": "beschriftung" }],
  "layer": [
    {
      "params": [{ "name": "zeiger", "select": { "type": "point", "on": "pointerover", "clear": "pointerout" } }],
      "mark": { "type": "bar", "cornerRadiusEnd": 3 },
      "encoding": {
        "y": { "field": "dienst", "type": "nominal", "sort": { "field": "ms", "op": "max", "order": "descending" }, "title": null },
        "x": { "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" },
        "color": { "condition": { "test": "datum.dienst === 'Suche'", "value": "#4c78a8" }, "value": "#c8c8c8" },
        "opacity": { "condition": { "param": "zeiger", "value": 1 }, "value": 0.65 },
        "tooltip": [
          { "field": "dienst", "type": "nominal", "title": "Dienst" },
          { "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)", "format": ",.0f" }
        ]
      }
    },
    {
      "mark": { "type": "text", "align": "left", "dx": 6 },
      "encoding": {
        "y": { "field": "dienst", "type": "nominal", "sort": { "field": "ms", "op": "max", "order": "descending" } },
        "x": { "field": "ms", "type": "quantitative" },
        "text": { "field": "beschriftung", "type": "nominal" }
      }
    }
  ]
}
```

### 16. Werte an den Balken

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Verbrauch je Dienst",
  "data": {
    "values": [
      { "dienst": "Auth", "gb": 12 },
      { "dienst": "Suche", "gb": 84 },
      { "dienst": "Detail", "gb": 37 }
    ]
  },
  "layer": [
    {
      "mark": { "type": "bar", "color": "#4c78a8" },
      "encoding": {
        "y": { "field": "dienst", "type": "nominal", "sort": { "field": "gb", "op": "max", "order": "descending" }, "title": null },
        "x": { "field": "gb", "type": "quantitative", "title": "Speicher (GB)" }
      }
    },
    {
      "mark": { "type": "text", "align": "left", "dx": 4, "color": "#666666" },
      "encoding": {
        "y": { "field": "dienst", "type": "nominal", "sort": { "field": "gb", "op": "max", "order": "descending" } },
        "x": { "field": "gb", "type": "quantitative" },
        "text": { "field": "gb", "type": "quantitative", "format": ".0f" }
      }
    }
  ]
}
```
