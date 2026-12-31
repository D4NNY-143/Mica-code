# Vega-Lite: Muster und Feldangaben

Für `inline_vega` (und `serve_vega`). Schema **v6**, Versionen: vega-lite 6.5.0, vega 6.4.0.

Die Beispiele hier sind **Quelltext** (Fence `json`) und werden als Dokumentation angezeigt. Zum
Zeichnen im Chat `inline_vega` mit `spec`/`specObject` aufrufen oder den Fence `vega-chart` nennen —
nur `vega-chart`-Blöcke ersetzt der Desktop durch das Chart.

## 1. Gerüst

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Kurzer Titel",
  "description": "Was das Chart zeigt (wird als zugängliche Beschreibung verwendet).",
  "data": { "values": [{ "kategorie": "A", "wert": 3 }] },
  "mark": { "type": "bar", "color": "#257de0" },
  "encoding": {
    "x": { "field": "kategorie", "type": "nominal", "title": null },
    "y": { "field": "wert", "type": "quantitative", "title": "Wert (Einheit)" }
  }
}
```

Reihenfolge der Schlüssel: `$schema` → `title`/`description` → `data` → `transform` → `params` →
`mark`/`layer`/`facet` → `encoding` → `resolve` → `height`/`width`.

## 2. Kodierungskanäle

| Kanal | Typ | Zweck |
| --- | --- | --- |
| `x`, `y` | alle | Position |
| `x2`, `y2` | quantitativ | zweiter Endpunkt (Balken, Bereiche) |
| `color` | nominal/ordinal | Kategorienfarbe (stapelt Balken/Flächen automatisch) |
| `opacity` | quantitativ/nominal | Transparenz, oft mit `condition` für Hover |
| `size` | quantitativ | Punktgröße, Strichstärke |
| `shape` | nominal | Punktform |
| `text` | alle | Wert an der Marke (mit `mark: text`-Layer) |
| `tooltip` | alle | Werte im Tooltip (Array von Feldern möglich) |
| `order` | quantitativ | Reihenfolge innerhalb einer Linie/Stapelung |
| `row`, `column`, `facet` | nominal | kleine Vielfache |
| `angle`, `strokeDash` | nominal | sparsam verwenden |

Datentypen: `quantitative` (Zahl), `nominal` (Kategorie), `ordinal` (geordnete Kategorie),
`temporal` (Datum/Zeit, immer auch `"format"` für Anzeige setzen).

## 3. Aggregate, Transformationen, Formate

**Aggregate** (im Kanal: `"aggregate": "…"`): `count`, `valid`, `missing`, `distinct`, `sum`,
`mean`, `average`, `median`, `q1`, `q3`, `min`, `max`, `stdev`, `variance`.

**Transformationen** (`"transform": [ … ]`): `filter`, `calculate` (neues Feld), `bin`, `aggregate`,
`timeUnit`, `fold` (breit → lang), `window` (Ranking, gleitender Mittelwert), `joinaggregate`,
`stack`, `flatten`, `lookup`, `pivot`.

**Formate** (d3-format): `.0f` · `,.0f` · `.1f` · `~s` (1.2k) · `+.0%` · `%` · Zeit:
`%d.%m.%Y`, `%H:%M`, `%Y-%m`.

**Skalen** (`scale`): `type` (`linear`, `log`, `sqrt`, `time`, `band`, `point`), `scheme`
(Standard ist die Plugin-Palette; `blues` für Werteverläufe, `redblue` für Abweichungen), `domain`, `nice`, `zero`, `paddingInner`, `clamp`.

## 4. Geprüfte Muster

Alle Blöcke unten werden von `npm run selfcheck` mit den echten Parsern validiert.

### 4.1 Ranking (sortierter Balken)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Wartezeit je Endpunkt",
  "data": { "values": [{ "endpunkt": "/suche", "ms": 210 }, { "endpunkt": "/liste", "ms": 95 }] },
  "mark": { "type": "bar", "color": "#257de0", "cornerRadiusEnd": 3 },
  "encoding": {
    "y": { "field": "endpunkt", "type": "nominal", "sort": "-x", "title": null },
    "x": { "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" }
  }
}
```

### 4.2 Verlauf über die Zeit

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Antwortzeiten pro Tag",
  "data": { "values": [{ "datum": "2026-11-01", "ms": 320 }, { "datum": "2026-11-08", "ms": 280 }] },
  "mark": { "type": "line", "point": true, "color": "#257de0" },
  "encoding": {
    "x": { "field": "datum", "type": "temporal", "title": "Datum" },
    "y": { "field": "ms", "type": "quantitative", "title": "Antwortzeit (ms)" }
  }
}
```

### 4.3 Anteile (gestapelt)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Fehlerarten pro Woche",
  "data": {
    "values": [
      { "woche": "KW45", "art": "Timeout", "anzahl": 4 },
      { "woche": "KW45", "art": "Fehler 500", "anzahl": 9 }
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

### 4.4 Streuung

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Groesse gegen Antwortzeit",
  "data": { "values": [{ "groesse": 12, "ms": 90 }, { "groesse": 210, "ms": 300 }] },
  "mark": { "type": "point", "filled": true, "size": 90 },
  "encoding": {
    "x": { "field": "groesse", "type": "quantitative", "title": "Antwortgroesse (kB)" },
    "y": { "field": "ms", "type": "quantitative", "title": "Antwortzeit (ms)" }
  }
}
```

### 4.5 Heatmap

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Last pro Wochentag und Stunde",
  "data": { "values": [{ "tag": "Mo", "stunde": "09", "last": 40 }, { "tag": "Di", "stunde": "12", "last": 95 }] },
  "mark": "rect",
  "encoding": {
    "x": { "field": "stunde", "type": "ordinal", "title": "Stunde" },
    "y": { "field": "tag", "type": "ordinal", "title": null },
    "color": { "field": "last", "type": "quantitative", "title": "Auslastung (%)", "scale": { "scheme": "blues" } }
  }
}
```

### 4.6 Verteilung (Histogramm)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Verteilung der Antwortzeiten",
  "data": { "values": [{ "ms": 80 }, { "ms": 120 }, { "ms": 260 }] },
  "mark": "bar",
  "encoding": {
    "x": { "field": "ms", "type": "quantitative", "bin": { "maxbins": 8 }, "title": "Antwortzeit (ms)" },
    "y": { "aggregate": "count", "type": "quantitative", "title": "Anzahl" }
  }
}
```

### 4.7 Aggregiert statt Rohdaten

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Mittlere Wartezeit je Dienst",
  "data": { "values": [{ "dienst": "Auth", "ms": 40 }, { "dienst": "Suche", "ms": 200 }] },
  "mark": "bar",
  "encoding": {
    "x": { "field": "dienst", "type": "nominal", "title": null },
    "y": { "aggregate": "mean", "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" },
    "tooltip": [{ "aggregate": "mean", "field": "ms", "type": "quantitative", "format": ".0f", "title": "Mittel" }]
  }
}
```

### 4.8 Zwei Achsen (Verbund aus zwei Aussagen)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Anfragen und Fehlerquote",
  "data": { "values": [{ "datum": "2026-11-01", "anfragen": 1200, "quote": 1.8 }, { "datum": "2026-11-08", "quote": 1.1, "anfragen": 1500 }] },
  "layer": [
    {
      "mark": { "type": "bar", "color": "#257de0" },
      "encoding": {
        "x": { "field": "datum", "type": "temporal", "title": null },
        "y": { "field": "anfragen", "type": "quantitative", "title": "Anfragen" }
      }
    },
    {
      "mark": { "type": "line", "color": "#ec4647", "point": true },
      "encoding": {
        "x": { "field": "datum", "type": "temporal" },
        "y": {
          "field": "quote",
          "type": "quantitative",
          "title": "Fehlerquote (%)",
          "axis": { "titleColor": "#ec4647", "labelColor": "#ec4647" }
        }
      }
    }
  ],
  "resolve": { "scale": { "y": "independent" } }
}
```

### 4.9 Hover hebt hervor

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Antwortzeit je Dienst",
  "data": { "values": [{ "dienst": "Auth", "ms": 50 }, { "dienst": "Suche", "ms": 200 }] },
  "params": [{ "name": "zeiger", "select": { "type": "point", "on": "pointerover", "clear": "pointerout" } }],
  "mark": "bar",
  "encoding": {
    "x": { "field": "dienst", "type": "nominal", "title": null },
    "y": { "field": "ms", "type": "quantitative", "title": "ms" },
    "opacity": { "condition": { "param": "zeiger", "value": 1 }, "value": 0.35 }
  }
}
```

### 4.10 Zoom und Verschieben

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Ziehen oder Mausrad: Zeitachse zoomen",
  "data": { "values": [{ "datum": "2026-01-15", "wert": 10 }, { "datum": "2026-10-15", "wert": 31 }] },
  "params": [{ "name": "zeitraum", "select": { "type": "interval", "encodings": ["x"] }, "bind": "scales" }],
  "mark": { "type": "line", "point": true, "color": "#257de0" },
  "encoding": {
    "x": { "field": "datum", "type": "temporal", "title": "Datum" },
    "y": { "field": "wert", "type": "quantitative", "title": "Wert" }
  }
}
```

### 4.11 Viele Kategorien: eine Zeile pro Wert

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Zeilen pro Modul",
  "data": { "values": [{ "modul": "server", "zeilen": 1141 }, { "modul": "gui", "zeilen": 1174 }] },
  "height": { "step": 26 },
  "mark": { "type": "bar", "color": "#257de0" },
  "encoding": {
    "y": { "field": "modul", "type": "nominal", "sort": "-x", "title": null },
    "x": { "field": "zeilen", "type": "quantitative", "title": "Zeilen" }
  }
}
```

### 4.12 Kleine Vielfache (Facetten)

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Verlauf je Umgebung",
  "data": {
    "values": [
      { "tag": "Mo", "umgebung": "Test", "ms": 120 },
      { "tag": "Mo", "umgebung": "Prod", "ms": 95 }
    ]
  },
  "facet": { "field": "umgebung", "type": "nominal", "columns": 2, "title": null },
  "spec": {
    "mark": { "type": "line", "point": true, "color": "#257de0" },
    "encoding": {
      "x": { "field": "tag", "type": "ordinal", "title": null },
      "y": { "field": "ms", "type": "quantitative", "title": "ms" }
    }
  }
}
```

## 5. Ein Element betonen, den Rest ruhig lassen

Das ist die Technik hinter dem einen Signaturelement (`haltung.md` § 5, `design.md` § 9).

### 5.1 Eine Serie betonen

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Die Suche ist der Ausreißer",
  "description": "Wartezeit je Dienst; die Suche ist hervorgehoben.",
  "data": {
    "values": [
      { "dienst": "Auth", "ms": 45 },
      { "dienst": "Suche", "ms": 210 },
      { "dienst": "Detail", "ms": 120 }
    ]
  },
  "mark": { "type": "bar", "cornerRadiusEnd": 3 },
  "encoding": {
    "y": { "field": "dienst", "type": "nominal", "sort": "-x", "title": null },
    "x": { "field": "ms", "type": "quantitative", "title": "Wartezeit (ms)" },
    "color": {
      "condition": { "test": "datum.dienst === 'Suche'", "value": "#257de0" },
      "value": "#c8c8c8"
    }
  }
}
```

### 5.2 Referenzlinie mit Bedeutung

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Fehlerquote mit Zielwert 2 %",
  "description": "Wöchentliche Fehlerquote; die gestrichelte Linie ist der Zielwert.",
  "data": {
    "values": [
      { "woche": "KW45", "quote": 1.8 },
      { "woche": "KW46", "quote": 1.1 },
      { "woche": "KW47", "quote": 2.4 }
    ]
  },
  "layer": [
    {
      "mark": { "type": "line", "point": true, "color": "#257de0" },
      "encoding": {
        "x": { "field": "woche", "type": "ordinal", "title": null },
        "y": { "field": "quote", "type": "quantitative", "title": "Fehlerquote (%)" }
      }
    },
    {
      "mark": { "type": "rule", "strokeDash": [4, 4], "color": "#ec4647" },
      "encoding": { "y": { "datum": 2, "type": "quantitative" } }
    }
  ]
}
```

### 5.3 Direkte Beschriftung statt Legende

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Suche bleibt langsamer als Auth",
  "description": "Verlauf je Dienst, am Serienende direkt beschriftet statt mit Legende.",
  "data": {
    "values": [
      { "tag": "Mo", "dienst": "Auth", "ms": 40 },
      { "tag": "Di", "dienst": "Auth", "ms": 55 },
      { "tag": "Mo", "dienst": "Suche", "ms": 190 },
      { "tag": "Di", "dienst": "Suche", "ms": 215 }
    ]
  },
  "layer": [
    {
      "mark": { "type": "line", "point": true },
      "encoding": {
        "x": { "field": "tag", "type": "ordinal", "title": null },
        "y": { "field": "ms", "type": "quantitative", "title": "Antwortzeit (ms)" },
        "color": { "field": "dienst", "type": "nominal", "legend": null }
      }
    },
    {
      "transform": [
        { "window": [{ "op": "rank", "as": "rang" }], "sort": [{ "field": "tag", "order": "descending" }], "groupby": ["dienst"] },
        { "filter": "datum.rang === 1" }
      ],
      "mark": { "type": "text", "align": "left", "dx": 6, "fontWeight": "bold" },
      "encoding": {
        "x": { "field": "tag", "type": "ordinal" },
        "y": { "field": "ms", "type": "quantitative" },
        "text": { "field": "dienst", "type": "nominal" },
        "color": { "field": "dienst", "type": "nominal", "legend": null }
      }
    }
  ]
}
```

## 6. Auswahl-`params` im Detail

```json
"params": [
  { "name": "zeiger",   "select": { "type": "point",    "on": "pointerover", "clear": "pointerout" } },
  { "name": "klick",    "select": { "type": "point",    "fields": ["art"] } },
  { "name": "bereich",  "select": { "type": "interval", "encodings": ["x"] } },
  { "name": "zoom",     "select": { "type": "interval", "encodings": ["x"] }, "bind": "scales" },
  { "name": "legende",  "select": { "type": "point",    "fields": ["art"] },  "bind": "legend" },
  { "name": "schalter", "value": 50, "bind": { "input": "range", "min": 0, "max": 100, "step": 5 } }
]
```

- Anwenden mit `"condition"`: `"opacity": { "condition": { "param": "klick", "value": 1 }, "value": 0.3 }`.
- Filtern mit `"transform": [{ "filter": { "param": "klick" } }]`.
- `"bind": "scales"` = Ziehen und Mausrad, `"bind": "legend"` = Klick in der Legende,
  `"bind": { "input": "range" }` = Schieberegler unter dem Chart.

## 7. Regeln

1. **Offline**: `data.values` nutzen. `data.url` mit `http(s)://` lehnt der Renderer ab (Meldung:
   „needs data the offline renderer refuses to load“). `data:…`-URLs sind erlaubt.
2. **Schema v6** — `$schema` mit `vega-lite/v6.json`. Vega (ohne Lite): `vega/v6.json`.
3. **Keine feste Breite** (`width` weglassen), bei vielen Kategorien `"height": { "step": 22 }`.
4. **Sortierungen in Layern müssen übereinstimmen** — sonst warnt Vega-Lite
   („conflicting sort properties“). Beide Layer identisch sortieren, z. B.
   `"sort": { "field": "gb", "op": "max", "order": "descending" }`.
5. **Mark-Typen** werden erst beim Zeichnen geprüft: ein unbekannter `mark`-Typ (`"type": "quatsch"`)
   kommt erst als Chart-Fehler zurück, nicht beim Aufruf.
6. **Tooltips** zeigt der Desktop automatisch bei einfachen Charts; für eigene Inhalte `tooltip` im
   `encoding` setzen.
7. **`description`** setzen — sie wird zur zugänglichen Beschreibung des Charts.
8. Bei Fehlern nennt der Aufruf die genaue Meldung (z. B. `Invalid field type "undefined"`) —
   beheben und erneut aufrufen.
9. **`params` in geschichteten Spezifikationen gehören in die Schicht, die sie benutzt** — nicht an
   die Spitze. Ein top-level `params` mit `select` wird pro Unit kompiliert und lässt das Parsen mit
   `Duplicate signal name: "…_tuple"` scheitern. Vorlage: Rezept „Hover hebt hervor (geschichtet)“ in
   `docs/rezepte.md`.
