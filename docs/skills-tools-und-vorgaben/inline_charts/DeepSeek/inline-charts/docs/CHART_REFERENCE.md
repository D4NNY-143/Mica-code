# Diagramme und Charts in DSH — Referenz für Modelle

Diese Datei beschreibt **was in dieser DSH-Installation möglich ist**, wenn eine
Antwort ein Diagramm oder ein Chart braucht. Sie ist absichtlich für Modelle
geschrieben: kurz, konkret, mit allen Namen und Versionen.

**Kernsatz:** Ein Chart muss nicht als Text, Tabelle oder ASCII-Grafik
beschrieben werden. Ein ```mermaid-, ```vega- oder ```vega-lite-Zaun **im
Antworttext** wird von DSH an Ort und Stelle in ein lebendes Diagramm gerendert.
„Inline" heißt hier genau das: **im Chat eingebettet, mitten in der Antwort** —
nicht als Datei, nicht als Anhang, nicht als Tool-Ausgabe.

---

## 1. Installierte Plugins

| Plugin | Version | Ort | Rolle |
|---|---|---|---|
| `@local/inline-charts` | 1.0.0 | `<Profil>\plugins\inline-charts` | rendert Mermaid-Diagramme und Vega-/Vega-Lite-Charts (Zaun im Antworttext **und** vier Tools) |

Gebündelte Engines (offline, kein CDN, kein Server):

| Bibliothek | Version | Veröffentlicht |
|---|---|---|
| mermaid | 12.3.0 | 2026-11-03 |
| vega | 6.4.0 | 2026-08-14 |
| vega-lite | 6.5.0 | 2026-10-08 |
| vega-embed | 7.3.0 | 2026-09-23 |

Unterstützte Mermaid-Typen: flowchart/graph, sequence, class, ER, Gantt, state,
pie, journey, mindmap, timeline, quadrantChart, xychart-beta, block-beta, gitGraph.

---

## 2. Diagramm schreiben — der schnelle Weg

**Zaun in die Antwort schreiben. Kein Tool aufrufen.** Während der Text
streamt, zeigt DSH den Codeblock; sobald die Antwort fertig ist, wird er zur
Karte.

````markdown
Der Ablauf in drei Schritten:

```mermaid
flowchart LR
  A[Anfrage] --> B{Token gueltig?}
  B -->|ja| C[Antwort streamen]
  B -->|nein| D[401]
```
````

Dasselbe Muster für Daten: ```vega-lite mit einer Vega-Lite-Spec als JSON, oder
```vega mit einer reinen Vega-Spec. Die Spec muss **inline-Daten** enthalten
(`data.values`); `data.url`, `url:` und `file://` werden abgelehnt.

```vega-lite
{
  "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
  "data": { "values": [{ "typ": "A", "wert": 12 }, { "typ": "B", "wert": 7 }] },
  "mark": "bar",
  "encoding": {
    "x": { "field": "typ", "type": "nominal", "title": "Typ" },
    "y": { "field": "wert", "type": "quantitative", "title": "Wert" }
  }
}
```

### Interaktion (Vega-Lite `params`)

```json
"params": [
  { "name": "auswahl", "select": { "type": "point", "fields": ["typ"], "on": "click", "toggle": "true", "clear": "dblclick" }, "bind": "legend" },
  { "name": "zoom", "select": { "type": "interval" }, "bind": "scales" }
]
```

- **Tooltips** sind in der Karte immer aktiv (`"tooltip": true` bzw. ein
  `tooltip`-Encoding setzen).
- **Eine Parameter-Spec muss ein einzelner Mark sein.** Vega-Lite 6.5.0 kann
  Selektions-`params` in einer `layer`-Spec **nicht** kompilieren
  (`Duplicate signal name`) — statische Teile dürfen in `layer`, die Interaktion
  gehört auf einen Mark.
- `bind: "legend"` auf einer diskreten Skala, `bind: "scales"` für Ziehen/Zoomen.

---

## 3. Tools — wann statt des Zauns

Vier Tools gehören zum Plugin. Sie sind **nicht** nötig, um einen Zaun zu
rendern; sie sind für Validierung und Dateien da.

| Tool | Name exakt | Wann |
|---|---|---|
| Inline-Mermaid | `inline_mermaid` | wenn der **Host die Quelle vorher validieren** soll (Fehler mit Zeile statt stiller Karte) |
| Inline-Vega | `inline_vega` | wie oben für Vega/Vega-Lite; prüft Compile + Parse |
| Mermaid als Datei | `serve_mermaid` | große/interaktive Diagramme, die der Nutzer **als Datei öffnen** soll |
| Vega als Datei | `serve_vega` | dasselbe für Charts, mit vega-embed-Actions |

`serve_*` schreibt **eine** eigenständige Offline-HTML-Datei und gibt den
absoluten Pfad zurück. Diese Datei erst mit `present` nennen, damit sie als
Deliverable erscheint.

**Wichtig:** Eine Tool-Karte sitzt in der Tool-Zeile und wird beim Abschluss des
Turns als Prozess eingeklappt. Wer will, dass das Chart **sichtbar in der
Antwort steht**, nimmt den Zaun.

Parameter:

```jsonc
// inline_mermaid / serve_mermaid
{ "code": "flowchart TD\n  A-->B", "theme": "default|dark|neutral|forest", "title": "…", "filename": "…" }
// inline_vega / serve_vega
{ "spec": { /* Objekt oder JSON-String */ }, "title": "…", "filename": "…" }
```

---

## 4. Design-Regeln

Die vollständige Vorgabe steht in `design-guidelines.md` (dieselbe Vorgabe
steckt in jeder Tool-Beschreibung). Kurzfassung:

1. **Subjekt zuerst.** Ohne konkretes Subjekt: eines festlegen, Publikum und die
   eine Aufgabe benennen, und die Wahl im Text sagen.
2. **4–6 benannte Hex-Werte**, jeder mit Bedeutung. Eine Akzentfarbe trägt den
   Punkt, der Rest bleibt ruhig. Farbe muss etwas Wahres kodieren.
3. **Drei Template-Looks sind keine Entscheidung:** Creme + Serif + Terrakotta;
   Fast-Schwarz + eine Säurefarbe; Broadsheet mit Haarlinien. Wenn der Auftrag
   eines davon verlangt, genau das tun — sonst nicht von selbst dort landen.
4. **Typografie bewusst:** Display-Behandlung mit Zurückhaltung, Textschrift,
   Utility-Schrift für Achsen/Legende/Tooltip. Achsentext muss bei der echten
   Breite lesbar bleiben.
5. **Struktur kodiert etwas.** Nummerierung nur bei echter Reihenfolge. Label,
   Legende, Trennlinie: nur wenn sie etwas Wahres über die Daten sagen. Bei
   wenigen Serien direkt beschriften statt Legende.
6. **Signatur:** ein Element, an das man sich erinnert. Kühnheit an **einer**
   Stelle, davor ein Accessoire entfernen.
7. **Interaktion dient dem Lesen**, nicht der Show: Tooltip, Auswahl, Zoom nur,
   wenn sie eine Frage des Lesers beantwortet.
8. **Beschriften aus Sicht des Lesers:** aktive Sprache, Groß-/Kleinschreibung
   wie im Fließtext, keine Floskeln. Achsentitel nennt Größe und Einheit.

---

## 5. Fallen

| Falle | Richtig |
|---|---|
| Chart als ASCII-Grafik oder Tabelle „gezeichnet" | ```mermaid / ```vega-lite-Zaun |
| Chart nur im Fließtext beschrieben | Zaun setzen — das Modell muss nicht auf Text ausweichen |
| Tool aufgerufen, obwohl der Zaun reicht | Zaun; Tool nur zur Validierung oder für eine Datei |
| Interaktion in einer `layer`-Spec | ein Mark, statische Teile in `layer` |
| `data.url` / `url:` / `file://` | Daten inline in `data.values` |
| `http://`/`https://`-URL im Mermaid-Quelltext | entfernen; externe Bilder/Links sind blockiert |
| Mermaid `click`-Direktiven, `%%{init}%%`, `\includegraphics`, `@{ img: … }` | nicht erlaubt — stattdessen normales Label |
| Nicht-ASCII-Zeichen „schmuggeln" über PowerShell-Bearbeitung | Dateien als UTF-8 ohne BOM schreiben (sonst wird aus `—` ein `â€"`) |
| Quelle nach dem Rendern wiederholen | kurz erklären, was zu sehen ist |

---

## 6. Grenzen

- Kein Netzwerk: externe Daten und Bilder in Diagrammen sind blockiert,
  absichtlich.
- Kein Server, kein Hintergrundprozess, kein Port — die Diagramme entstehen im
  Browser des Web-Clients, die `serve_*`-Dateien schreibt der Host synchron.
- Ein Mermaid-/Vega-Zaun ist erst nach Ende des Streamings gerendert.
- Fehlerhafte Zaun-Inhalte werden in der Karte angezeigt (mit Quelltext), nicht
  verschluckt.
