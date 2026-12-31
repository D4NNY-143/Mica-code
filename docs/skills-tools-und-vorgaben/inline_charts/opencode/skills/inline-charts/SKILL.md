---
name: Inline-Charts zeichnen
description: Diagramme und Charts inline im OpenCode-Chat zeichnen — Mermaid (Ablauf, Sequenz, Architektur, Zustand, ER, Gantt, Mindmap) und Vega-Lite/Vega (Balken, Linie, Streuung, Heatmap, Anteile). Enthält die Gestaltungshaltung (Subjekt, These im Titel, ein Signaturelement, Textregeln, Selbstkritik), Design-Vorgaben, geprüfte Rezepte, Interaktivität (Tooltips, Zoom, Auswahl) und Export als Datei. Laden, bevor ein Diagramm, Chart, eine Grafik, eine Visualisierung oder eine Zahlen-Übersicht entsteht.
---

# Inline-Charts zeichnen

Dieses OpenCode hat ein global geladenes Plugin (`opencode-inline-charts`), das Diagramme **inline im
Chat** zeichnet. Nutze es: **schreibe niemals ASCII-Art, Box-Zeichnungen oder „so in etwa:“-Skizzen**,
wenn ein Diagramm gemeint ist.

## 1. Die vier Tools (exakte Namen)

| Tool | Eingabe | Ergebnis |
| --- | --- | --- |
| `inline_mermaid` | `code` (Mermaid-Quelle), `title?`, `validate?` | prüft die Syntax und sagt, mit welchem Sprach-Tag du zeichnest → **den `mermaid-chart`-Block schreibst du in die Antwort** |
| `inline_vega` | `spec` (Objekt **oder** JSON-Text) / `specObject`, `grammar?`, `title?`, `validate?` | prüft mit `vega-lite`-Compiler + `vega`-Parser → **den `vega-chart`-Block schreibst du in die Antwort** |
| `serve_mermaid` | `code`, `filename?`, `exportDir?`, `format?`, `title?`, `download?`, `reveal?` | schreibt `.mmd` + `.meta.json` (auf Wunsch `.svg`/`.png`) in den Workspace, öffnet den nativen Speichern-Dialog |
| `serve_vega` | `spec`/`specObject`, `grammar?`, `filename?`, `exportDir?`, `format?`, `download?`, `reveal?` | schreibt `.vl.json`/`.vg.json` + `.meta.json`, analog |

**„Inline“ heißt: im Chat eingebettet.** Das Diagramm wird als gezeichnetes SVG direkt in die
Antwort/Timeline eingesetzt — nicht als Quelltext und nicht als ASCII. Die Aktionen **Als SVG
speichern**, **Als PNG speichern** und **Im Workspace ablegen** hängen an jedem gezeichneten Chart.

**Zweiter Weg ohne Tool:** Ein Codeblock mit der Sprache `mermaid-chart` bzw. `vega-chart` in der
eigenen Antwort wird vom Desktop auch gezeichnet — aber **ungeprüft**. Nur nutzen, wenn das Tool nicht
verfügbar ist. Für **Codeblöcke zum Lesen** weiterhin `mermaid`/`vega-lite`/`json` verwenden — nur
`mermaid-chart`/`vega-chart` werden gezeichnet.

**Drei Regeln, die Zeit sparen** (jede Verletzung kostet einen vollständigen Render, also Sekunden pro
Chart):

1. **Der Block steht in der Antwort.** Das Tool-Ergebnis ist im Desktop auf 240 px beschnitten
   (versteckte Scrollleiste) — ein Chart darin wäre abgeschnitten. Also: Tool prüft, Antwort zeichnet,
   genau ein Block, Text davor und danach.
2. **Nicht im Reasoning.** Reasoning ist ein gestreamter Denkzettel, der Desktop zeichnet dort
   bewusst nicht — im Denktext also weder `mermaid-chart`/`vega-chart` noch halbfertige Blöcke.
3. **Erst prüfen, dann zeichnen.** `inline_*` meldet Parse-Fehler mit Zeilennummer; die Quelle dort
   korrigieren und einmal neu aufrufen, statt den Block von Hand zu schreiben.

## 0. Haltung (aus der Frontend-Design-Skill)

Behandle jedes Chart als **Gestaltungsaufgabe**, nicht als Standardausgabe der Bibliothek. Die
Frontend-Design-Skill („design lead at a small studio“, „this client has already rejected proposals
that felt templated“) gilt hier weiter — ihre Haltung ist auf Datenvisualisierung übertragen in
`references/haltung.md`; die Regeln dieses Skills setzen sie um.

Fünf Entscheidungen, die vor dem Schreiben fallen:

1. **Subjekt und Aufgabe benennen**: Wer liest das, und was ist die eine Frage („zeigt, dass die
   Suche der Ausreißer ist“)? Ohne Subjekt gibt es keine Farbe, keine Struktur und kein
   Signaturelement, die etwas bedeuten.
2. **Eine These im Titel**, wenn das Chart einen Punkt hat („Die Suche ist der Ausreißer“), sonst
   sachlich („Antwortzeiten pro Tag“). Nie eine These, die die Daten nicht hergeben.
3. **Ein Signaturelement**: eine hervorgehobene Serie, ein beschrifteter Ausreißer, eine
   Referenzlinie. Eine Akzentfarbe für das Wichtige, der Rest ruhig/grau. Alles andere fällt weg
   („einen Accessoire entfernen“).
4. **Text ist Gestaltungsmaterial**: Nutzervokabular statt Systemsicht, ein Begriff pro Sache, keine
   Füllwörter, Satzschreibung, Einheiten sichtbar.
5. **Selbstkritik**: „Würde ich dieses Chart genau so für ein völlig anderes Projekt bauen?“ Wenn ja,
   ist es Standardausgabe — eine Entscheidung ändern und dem Nutzer **sagen, welche und warum**.

**Grenze der Freiheit:** Lesbarkeit und Datenkonventionen gewinnen immer. Ein auffälliges, falsch
sortiertes oder irreführend skaliertes Chart ist ein Fehler, kein Design. Ebenso tabu: eigener
Hintergrund, eigene Schriftarten, eigene Rahmen — das Chart ist **Gast in der Chat-Oberfläche** und
folgt deren Theme (hell/dunkel) und Typografie.

## 2. Versionen (danach die Syntax richten)

| Paket | Version | Bedeutung für dich |
| --- | --- | --- |
| mermaid | **12.3.0** | Diagrammtypen und Direktiven der 12er-Reihe |
| vega | **6.4.0** | Vega-Grammatik v6 (`$schema` `vega/v6.json`) |
| vega-lite | **6.5.0** | Vega-Lite-Schema **v6** (`https://vega.github.io/schema/vega-lite/v6.json`) |
| vega-embed | 7.3.0 | Einbettung im Desktop |
| @opencode/plugin | 2.3.0 | Plugin-SDK |

Geprüft am 16.11.2026. Alles läuft **offline** und lokal, ohne CDN.

## 3. Ablauf

1. **Ziel klären:** Geht es um Ablauf/Zustand/Architektur/Zeitplan (→ Mermaid) oder um **Zahlen**
   (→ Vega-Lite)?
2. **Daten sammeln:** echte Zahlen aus der Umgebung (Dateien, Befehle, Messungen) — nicht erfinden.
3. **Quelle schreiben:** minimal und lesbar, mit Titel und Einheiten (Abschnitt 4).
4. **Tool aufrufen** — einmal. Es prüft; bei Fehlern kommt eine Diagnose mit Zeilennummer → Quelle
   korrigieren und erneut aufrufen. Danach den Block in die Antwort schreiben.
5. **Datei gewünscht?** Zusätzlich `serve_mermaid`/`serve_vega` aufrufen (nicht nötig für die
   Anzeige im Chat).
6. **Kurz erläutern**, was das Chart zeigt — aber weder den Chartinhalt noch den Chartblock in Prosa
   wiederholen.

## 4. Design-Vorgaben (Kurzfassung)

Diese Regeln gelten für **beide** Systeme; die ausführliche Fassung liegt in `references/design.md`,
die Haltung dahinter in `references/haltung.md`.

1. **Titel immer**, kurz, ohne Schlusspunkt — und wenn das Chart einen Punkt hat, **trägt der Titel
   die Aussage** („Die Suche ist der Ausreißer“), nicht ein Etikett („Wartezeit je Endpunkt“).
2. **Einheiten an die Achse**, nicht in die Zahlen: `"title": "Antwortzeit (ms)"`.
3. **Sortieren**: Rankings absteigend (`"sort": "-x"`), Zeit chronologisch (`"type": "temporal"`),
   Kategorien nach Bedeutung — nicht alphabetisch, wenn es um Größe geht.
4. **Wenige Kategorien**: bis ~7 Kategorien in ein Chart, darüber aggregieren oder die Top-N zeigen.
5. **Zahlen rund**: `"format": ".0f"` / `"~s"`; keine 6 Nachkommastellen, keine Rohdaten-Müll.
6. **Eine Aussage pro Chart.** Nicht zwei Themen in ein Bild zwingen; für zwei Größen mit zwei
   Achsen (`references/vega-lite-muster.md` § 4.8) nur, wenn der Zusammenhang die Aussage ist.
7. **Eine Akzentfarbe** `#4c78a8`, Kontrast/Warnung `#e45756`, für Kategorien eine Vega-Skala
   (`"scheme": "tableau10"`), für Werte-Verläufe `"scheme": "blues"`. Keine Regenbögen, keine
   selbst gesetzten Hintergründe — das Theme (hell/dunkel) folgt dem Desktop automatisch.
8. **Ein Signaturelement** (§ 0): das Wichtige betonen, der Rest bleibt ruhig
   (`"color": { "condition": { "test": "…", "value": "#4c78a8" }, "value": "#c8c8c8" }`). Vor der
   Ausgabe ein Accessoire entfernen.
9. **Text aus Nutzersicht** (`references/design.md` § 3): `Wartezeit` statt `p95_latency_ms`, ein
   Begriff pro Sache, Satzschreibung, keine Füllwörter, konkrete Zahlen statt „sehr hoch“.
10. **Keine fixen Breiten** in Vega-Lite (`width` weglassen: das Chart füllt die Spalte). Viele
    Kategorien: `"height": { "step": 22 }`.
11. **Beschriftungen in der Sprache des Nutzers** (Deutsch, wenn er Deutsch schreibt); keine
    unerklärten Abkürzungen.
12. **Mermaid klein halten**: höchstens ~15 Knoten, Knotentexte ≤ 3 Wörter, `LR` für Prozesse,
    `TD` für Hierarchien, `subgraph` für Gruppen — und auch dort nur **ein** betontes Element.
13. **Nichts Externes**: keine URLs in `data.url` (der Renderer ist offline und lehnt es ab) — Daten
    als `data.values` einbetten.
14. **Keine erfundene Animation** (`references/design.md` § 11/§ 12): nutzergeführte Bewegung (Hover,
    Zoom) ja, Deko nein; reduzierte Bewegung respektieren.
15. **Nur Anzeigen, keine Codeblöcke**: Wenn das Chart gezeichnet werden soll, keinen zusätzlichen
    JSON-/Mermaid-Quellblock in derselben Antwort ausgeben (außer der Nutzer will den Quelltext).
16. **Kein KPI-Karten-Default**: große Zahl + kleines Label + Farbakzent ist die Standardantwort —
    nur nehmen, wenn es wirklich die beste Form ist.

## 5. Vega-Lite: Gerüst und Kernrezepte

Gerüst (so gut wie immer gültig):

```json
{
  "$schema": "https://vega.github.io/schema/vega-lite/v6.json",
  "title": "Kurzer Titel",
  "data": { "values": [{ "kategorie": "A", "wert": 3 }] },
  "mark": { "type": "bar", "color": "#4c78a8" },
  "encoding": {
    "x": { "field": "kategorie", "type": "nominal", "title": null },
    "y": { "field": "wert", "type": "quantitative", "title": "Wert (Einheit)" }
  }
}
```

**Diagrammart wählen:** Balken = Vergleich/Ranking · Linie = Verlauf über die Zeit · Fläche =
kumulierte Mengen · Punkt = Zusammenhang zweier Größen · `rect` = Heatmap · `bin` + `count` =
Verteilung. Anteile besser als Balken als als Torte.

Mini-Rezepte (vollständige, geprüfte Fassungen: `references/vega-lite-muster.md` sowie
`~/.config/opencode\plugins\opencode-inline-charts\docs\rezepte.md`):

- **Ranking**: `"y": { "field": "name", "type": "nominal", "sort": "-x", "title": null }`
- **Verlauf**: `"x": { "field": "datum", "type": "temporal" }`, `"mark": { "type": "line", "point": true }`
- **Anteile**: `"mark": "bar"` + `"color": { "field": "art", "type": "nominal" }` (stapelt automatisch)
- **Verteilung**: `"x": { "field": "ms", "type": "quantitative", "bin": { "maxbins": 8 } }`,
  `"y": { "aggregate": "count", "type": "quantitative" }`
- **Aggregiert**: `"y": { "aggregate": "mean", "field": "ms", "type": "quantitative" }`
- **Klickfilter**: `"params": [{ "name": "klick", "select": { "type": "point", "fields": ["art"] } }]`

## 6. Mermaid: Gerüst und Kernrezepte

```mermaid
flowchart LR
    A[Anfrage] --> B{Zuletzt gesehen?}
    B -->|ja| C[Cache]
    B -->|nein| D[Datenbank]
    C --> E[Ausliefern]
    D --> E
```

**Typ wählen:** `flowchart`/`graph` = Ablauf · `sequenceDiagram` = Aufrufe zwischen Beteiligten ·
`stateDiagram-v2` = Zustände · `classDiagram` = Klassen · `erDiagram` = Datenmodell · `gantt` =
Zeitplan · `mindmap` = Themenbaum · `timeline` = Chronik · `C4Context` = Systemkontext ·
`pie` = Anteile (höchstens 5 Segmente) · `xychart-beta`/`sankey-beta`/`quadrantChart`/`block-beta`
= Sonderformen (12.3.0).

Die **vollständige, gemessene Liste** der 35 anerkannten Typen steht in
`references/mermaid-typen.md`. Regeln:

- Erste Zeile = Diagrammtyp, danach ein Zeilenumbruch.
- Knoten-IDs ohne Sonderzeichen (`A`, `Start`, `db1`); Text in Klammern: `A[Klartext]`,
  `B{Entscheidung}`, `C[(Datenbank)]`, `D((Kreis))`.
- **Text mit Satzzeichen in Anführungszeichen**: `A["Kapazität (max.)"]`, `B["Schritt 1: Plan"]`.
  Unquoted `(`/`)`/`:`/`#` bricht den Parser (`got 'PS'`), auch mit `<br/>` daneben. `<br/>` und
  Kommas sind **innerhalb** der Quotes erlaubt.
- Kanten: `-->`, `---`, `-.->`, `==>`, Labels als `-->|ja|`.
- Optional `%%{init: {"theme": "forest"}}%%` als **erste** Zeile (Themen: `default`, `dark`,
  `neutral`, `forest`, `base`). `securityLevel` darfst du **nicht** setzen — das Plugin lehnt solche
  Quellen bewusst ab.
- Kommentare mit `%%`.

## 7. Interaktivität: was passiert automatisch

- **Hover zeigt Werte** bei Vega-Lite automatisch; bei „Hover hebt hervor“ und „Klick filtert“ die
  `params` aus Abschnitt 5 nutzen.
- **Zoom/Ziehen**: `"params": [{ "name": "z", "select": { "type": "interval", "encodings": ["x"] }, "bind": "scales" }]`.
- **Mermaid**: Knoten leuchten beim Hovern auf; **Strg/Cmd + Mausrad** zoomt, Doppelklick setzt
  zurück.
- Abschaltbar über die Plugin-Option `"interactive": false` (nur nötig, wenn Interaktion stört).

## 8. Fehler und Validierung

Beide Inline-Tools **prüfen vor dem Zeichnen**:

- Mermaid: eigener Parser. Bei Fehlern kommt `metadata.ok = false`, eine Meldung mit Zeilennummer und
  ein `text`-Fence (die Quelle wird **nicht** gezeichnet).
- Vega/Vega-Lite: `vega-lite.compile` + `vega.parse`. Unbekannte Marks erkennt erst das echte
  Zeichnen — dort erscheint dann eine Fehlermeldung inline.

Vorgehen bei Fehlern: Meldung lesen, Ursache beheben (fehlendes Komma, falscher Feldtyp, `type:
"nominal"` statt `"quantitative"`, unbekannter Mermaid-Typ), **erneut aufrufen**. Kein Rätselraten:
die Meldung nennt Zeile bzw. Feld. `metadata.checker` sagt, womit geprüft wurde.

**Beim Aufruf aus dem Code-Mode:** das Ergebnis **unverändert** zurückgeben (ein kurzer Satz). Den
Chartblock danach selbst in die Antwort schreiben, vollständig mit schließendem Fence — ein in JSON
verpackter oder gekürzter Fence zeichnet nichts.

## 9. Dateien und Export

Nur `serve_mermaid`/`serve_vega` erzeugen Dateien — standardmäßig in `.opencode/charts` des
Workspace, überschreibbar per `exportDir`. `format: "svg"` oder `"png"` (bzw. `"both"`) lässt den
Desktop das gerenderte Bild danebenlegen; `download: true` öffnet den nativen Speichern-Dialog.
Für Charts, die nur im Chat gebraucht werden, sind die `serve_*`-Tools **nicht** nötig.

## 10. Weiterlesen

| Datei | Inhalt |
| --- | --- |
| `references/haltung.md` | **Haltung** (übertragen aus der Frontend-Design-Skill): Subjekt, These, Struktur als Information, ein Signaturelement, Text als Gestaltungsmaterial, Bewegung, Selbstkritik, die drei Standard-Looks |
| `references/design.md` | Handwerkszeug: Titel/Text, Achsen, Farben, Zahlen, Diagrammwahl, Layout, Signaturelement-Technik, Mermaid-Ästhetik, Interaktion, Barrierefreiheit, Anti-Patterns, Checkliste |
| `references/vega-lite-muster.md` | Kanäle, Aggregate, Formate, Skalen, Schichten, Facetten, Auswahl — mit 3 Mustern zum Betonen, den Rest ruhig lassend |
| `references/mermaid-typen.md` | gemessene Liste aller Diagrammtypen + Beispiele, was nicht geht |
| `docs/rezepte.md` im Plugin | 24 vollständige, im Selfcheck geprüfte Rezepte (Mermaid + Vega-Lite) |

**Vor der Ausgabe:** die 11 Punkte der Checkliste in `references/design.md` § 14 durchgehen — Punkt 10
(„würde ich es für ein fremdes Projekt genauso bauen?“) ist der wichtigste.
