---
name: inline-charts
description: "Diagramme und Charts inline im Vibe-Desktop-Chat zeichnen: interaktiv als MCP-App über die Tools chart_bars, chart_vega und chart_mermaid des Plugins inline-charts (Detail-Panel, Hover-Tooltips, Zoom, Pan), statisch als mermaid-Codeblock (Panel rendert nativ) oder als selbst erstellte SVG-Datei per Markdown-Bild. Enthält Gestaltungshaltung, Design-Vorgaben und Rezepte. Laden, bevor ein Diagramm, Chart, eine Grafik, eine Visualisierung oder eine Zahlen-Übersicht entsteht."
---

# Inline-Charts zeichnen (Vibe Desktop)

Nutze einen der drei Wege — **schreibe niemals ASCII-Art, Box-Zeichnungen oder „so in etwa:“-Skizzen**,
wenn ein Diagramm gemeint ist.

**Verbindlich:** `references/design-vorgaben.md`, Abschnitt 4 (Form vor Farbe, Marks, Labels, Kontrast), vor jedem Chart lesen. Bei Widerspruch gilt diese Datei vor den Kurzfassungen hier.

**Vollständig anwenden:**
- **Daten** immer mit `chart_bars` oder `chart_vega` (Tabellenansicht, deutsche Zahlen, geprüfte Palette); Mermaid nur für Abläufe und Strukturen.
- **Statisch (Weg A/B, PNG):** direkt unter das Chart eine Markdown-Tabelle mit allen Werten setzen.
- Form vor Farbe; keine Kreis-/Donutdiagramme, keine zweite Achse, höchstens 8 Serienfarben (sonst „Sonstige“ oder Small Multiples).
- Eigene Farben in Specs nur auf Nutzerwunsch; dann Kontrast und Unterscheidbarkeit prüfen.

## 1. Die drei Wege

| Weg | Wofür | Wie |
| --- | --- | --- |
| **C: MCP-App-Tools (bevorzugt für Interaktivität)** | Interaktive Charts inline in der Konversation: **`chart_bars`** (Balken-Ranking mit Detail-Panel: Hover-Vorschau, Klick fixiert, Tabelle), **`chart_vega`** (Vega-Lite-Datencharts mit Hover-Tooltips, optional Zoom/Pan) und **`chart_mermaid`** (Diagramme mit Mausrad-Zoom, Ziehen, Doppelklick-Reset) | Tools über die Tool-Suche finden (Server `inline-charts`, Plugin `~/.vibe/plugins/inline-charts`) und aufrufen. Liefert die Suche nichts, obwohl das Plugin auf der Platte liegt: nicht wiederholt suchen (Plugin-Server laden nur beim Session-Start), auf Weg A oder B ausweichen und eine neue Session empfehlen. Die Chart-App öffnet sich als Karte in der Konversation und zeichnet aus den Tool-Argumenten. |
| **A: `mermaid`-Codeblock (statisch)** | Abläufe, Zustände, Architekturen, Sequenzen, ER, Gantt, Mindmaps — ohne App, direkt im Text | Fenced Block mit Tag `mermaid` **direkt in die Antwort** — das Chat-Panel rendert ihn nativ. |
| **B: SVG-Datei + Markdown-Bild (statisch)** | Datencharts mit voller gestalterischer Kontrolle, wenn kein Tool verfügbar ist | SVG mit `write_file` ins Projekt (z. B. `charts/<name>.svg`), dann `![](charts/<name>.svg)` in die Antwort (relativer Pfad; absolut oder `file:`-URL geht auch). |

**Weg C im Detail:**
- `chart_bars` — **für Rankings mit Kontext je Kategorie** (z. B. Nachrichten je Ressort mit
  Beispiel-Schlagzeile). Argumente: `bars` (Pflicht) = Array von `{label, value, focus?, detail?}`
  in Anzeige-Reihenfolge (absteigend sortieren, bis ~9 Balken); `detail` = `{label?, text?}` für
  das Detail-Panel; optional `title` (These), `subtitle` (Einheit/Datenbasis), `unit`, `total`
  (Gesamtsumme für Anteilsangaben und Gesamt-Zeile), `tableCaption`. Interaktion: Hover oder
  Tastatur-Fokus zeigt die Vorschau im Detail-Panel (andere Balken dimmen), Klick fixiert die
  Auswahl, die Werte-Tabelle ist aufklappbar. `focus: true` setzt die Akzentfarbe
  (Signaturelement).
- `chart_vega`: Argument `spec` = Vega-Lite-Spec als **Objekt** mit inline `data.values`
  (`data.url` wird abgelehnt — die Sandbox hat kein Netz), optional `title`. Hover-Tooltips
  aktiviert die App automatisch, wenn nirgends gesetzt. Für Zoom/Pan in die Spec einbauen:
  `"params": [{"name": "zoom", "select": {"type": "interval", "encodings": ["x"], "bind": "scales"}}]`.
  Für Rankings mit Detail-Infos je Kategorie stattdessen `chart_bars` verwenden.
- `chart_mermaid`: Argument `code` = Mermaid-Quelltext, optional `title`. Die App bietet
  Mausrad-Zoom, Ziehen zum Verschieben und Doppelklick zum Zurücksetzen.
- Nach dem Aufruf erscheint die App-Karte in der Konversation; das Tool-Ergebnis ist nur eine
  kurze Bestätigung. Die Aussage steht im Chart, nicht in Prosa.
- Fällt ein Tool aus (Server nicht geladen, App zeigt Fehler), auf Weg A oder B ausweichen und
  dem Nutzer kurz sagen, welcher Weg verwendet wurde.

**Grenzen (ehrlich benannt):**
- **Weg C:** Die App läuft in einer Sandbox **ohne Netz** — alles muss inline sein (Daten als
  `data.values`, keine externen Scripts/Fonts/Bilder). Die App folgt dem Host-Theme (hell/dunkel).
- **Weg A:** Kein Validate-Tool; ungültige Syntax zeigt das Panel als Fehlermeldung. Einfache,
  standardkonforme Quellen schreiben (Abschnitt 3).
- **Weg B:** Das SVG wird als **Bild** eingebettet: keine Skripte, kein Nachladen, **kein
  automatisches Theme**, keine Interaktivität. Deshalb einen hellen Hintergrund ins SVG zeichnen.

**Drei Regeln, die Zeit sparen:**
1. **Der Chart steht in der Antwort** (App-Karte, Block oder Bild) — nicht im Reasoning.
2. **Genau ein Chart pro Aussage**, mit Text davor und danach.
3. **Weg A vor dem Absenden gedanklich prüfen**: fehlender Zeilenumbruch nach dem Diagrammtyp,
   Sonderzeichen in Knoten-IDs und unquoted Satzzeichen sind die häufigsten Fehler.

## 2. Haltung (aus der Frontend-Design-Skill)

Behandle jedes Chart als **Gestaltungsaufgabe**, nicht als Standardausgabe. Fünf Entscheidungen,
die vor dem Schreiben fallen:

1. **Subjekt und Aufgabe benennen**: Wer liest das, und was ist die eine Frage („zeigt, dass die
   Suche der Ausreißer ist“)? Ohne Subjekt gibt es keine Farbe, keine Struktur und kein
   Signaturelement, die etwas bedeuten.
2. **Eine These im Titel**, wenn das Chart einen Punkt hat („Die Suche ist der Ausreißer“), sonst
   sachlich („Antwortzeiten pro Endpoint“). Nie eine These, die die Daten nicht hergeben.
3. **Ein Signaturelement**: eine hervorgehobene Serie, ein beschrifteter Ausreißer, eine
   Referenzlinie. Eine Akzentfarbe für das Wichtige, der Rest ruhig/grau. Alles andere fällt weg.
4. **Text ist Gestaltungsmaterial**: Nutzervokabular statt Systemsicht, ein Begriff pro Sache,
   Satzschreibung, Einheiten sichtbar.
5. **Selbstkritik**: „Würde ich dieses Chart genau so für ein völlig anderes Projekt bauen?“ Wenn ja,
   ist es Standardausgabe — eine Entscheidung ändern und dem Nutzer **sagen, welche und warum**.

**Grenze der Freiheit:** Lesbarkeit und Datenkonventionen gewinnen immer. Ein auffälliges, falsch
sortiertes oder irreführend skaliertes Chart ist ein Fehler, kein Design.

## 3. Weg A: Mermaid — Gerüst und Regeln

```mermaid
flowchart LR
    A[Anfrage] --> B{"Cache getroffen?"}
    B -->|ja| C[Aus Cache liefern]
    B -->|nein| D[Datenbank]
    D --> C
```

**Typ wählen:** `flowchart`/`graph` = Ablauf · `sequenceDiagram` = Aufrufe zwischen Beteiligten ·
`stateDiagram-v2` = Zustände · `classDiagram` = Klassen · `erDiagram` = Datenmodell · `gantt` =
Zeitplan · `mindmap` = Themenbaum · `timeline` = Chronik · `pie` nur auf ausdrücklichen Wunsch (Zeile `%% allow-pie`), sonst Balken ·
`xychart-beta` = Balken/Linie · `quadrantChart`, `sankey-beta`, `block-beta`, `gitGraph` =
Sonderformen. Gemessene Liste mit Beispielen: `references/mermaid-typen.md`.

**Syntax-Regeln:**
- Erste Zeile = Diagrammtyp, danach ein Zeilenumbruch.
- Knoten-IDs ohne Sonderzeichen (`A`, `Start`, `db1`); Text in Klammern: `A[Klartext]`,
  `B{Entscheidung}`, `C[(Datenbank)]`, `D((Kreis))`.
- **Text mit Satzzeichen in Anführungszeichen**: `A["Kapazität (max.)"]`.
  Unquoted `(`/`)`/`:`/`#` bricht den Parser, auch mit `<br/>` daneben. `<br/>` und Kommas sind
  **innerhalb** der Quotes erlaubt.
- Kanten: `-->`, `---`, `-.->`, `==>`, Labels als `-->|ja|`.
- Kommentare mit `%%`. **`securityLevel`-Direktiven und `click`-Links nicht setzen.**
- **Klein halten**: höchstens ~15 Knoten, Knotentexte ≤ 3 Wörter, `LR` für Prozesse, `TD` für
  Hierarchien, `subgraph` für Gruppen — und auch dort nur **ein** betontes Element.

Dieselben Regeln gelten für `code` bei `chart_mermaid` (Weg C).

## 4. Weg B: SVG — Gerüst und Rezepte

**Ablauf:** SVG mit `write_file` ins Projekt schreiben (z. B. `charts/antwortzeiten.svg`), dann in
der Antwort als Markdown-Bild einbetten:

```markdown
![](charts/antwortzeiten.svg)
```

**Grundgerüst (Ranking als horizontale Balken, vollständig und kopierfähig):**

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="640" height="264" viewBox="0 0 640 264"
     font-family="system-ui, sans-serif">
  <rect width="640" height="264" fill="#fff"/>
  <text x="24" y="36" font-size="20" font-weight="600" fill="#444">Die Suche ist der Ausreißer</text>
  <text x="24" y="58" font-size="12" fill="#666">Antwortzeit (ms), Median pro Endpoint</text>
  <text x="108" y="104" font-size="12" fill="#555" text-anchor="end">Suche</text>
  <path d="M120 88h476a4 4 0 0 1 4 4v16a4 4 0 0 1-4 4h-476z" fill="#257de0"/>
  <text x="608" y="104" font-size="12" fill="#444">240</text>
  <text x="108" y="144" font-size="12" fill="#555" text-anchor="end">Warenkorb</text>
  <path d="M120 128h236a4 4 0 0 1 4 4v16a4 4 0 0 1-4 4h-236z" fill="#c8c8c8"/>
  <text x="368" y="144" font-size="12" fill="#444">120</text>
  <text x="108" y="184" font-size="12" fill="#555" text-anchor="end">Login</text>
  <path d="M120 168h176a4 4 0 0 1 4 4v16a4 4 0 0 1-4 4h-176z" fill="#c8c8c8"/>
  <text x="308" y="184" font-size="12" fill="#444">90</text>
  <text x="108" y="224" font-size="12" fill="#555" text-anchor="end">Profil</text>
  <path d="M120 208h116a4 4 0 0 1 4 4v16a4 4 0 0 1-4 4h-116z" fill="#c8c8c8"/>
  <text x="248" y="224" font-size="12" fill="#444">60</text>
  <line x1="120" y1="80" x2="120" y2="240" stroke="#999"/>
</svg>
```

**Rezepte:**
- **Skala selbst rechnen**: Plotbereich festlegen (hier x = 120…620 für 0…250 ms, also 2 px/ms),
  Balkenlänge = Wert × Skala, höchstens 24 px dick, Datenende 4 px gerundet. **Nullbasis nie stauchen.**
- **Sortieren** nach Aussage: Ranking absteigend, Zeit chronologisch, Kategorien nach Bedeutung.
- **Wenige Kategorien**: bis ~7 pro Chart, darüber aggregieren oder Top-N zeigen.
- **Farben**: Akzent `#257de0`, Warnung `#ec4647`, übrige Serien `#c8c8c8`, Achsen `#999`,
  Text `#444`/`#555`/`#666`. Keine Regenbögen. Weißen Hintergrund als erstes `<rect>` setzen:
  dunkle Schrift ist auf transparentem SVG im dunklen Theme kaum lesbar.
- **Beschriftung**: Wert an der Balkenspitze, Kategorie links davor, Einheit in Untertitel oder
  Achse, Zahlen runden, Text aus Nutzersicht (`Wartezeit` statt `p95_latency_ms`).
- **XML wohlgeformt**: alle Tags schließen, `&` als `&amp;`, `<` als `&lt;` in Texten. Umlaute und `ß`
  direkt als UTF-8 schreiben; HTML-Entities wie `&auml;` sind in SVG ungültig, und nie doppelt
  escapen (`&amp;#228;` erscheint wörtlich als `&#228;`). Prüfen, wenn Python verfügbar ist:
  `python -c "import xml.dom.minidom,sys; xml.dom.minidom.parse(sys.argv[1]); print('OK')" charts/<name>.svg`
- **Ansehen**: XML-Validität allein genügt nicht. Nach Möglichkeit rastern und visuell prüfen
  (Umlaute, Überlappungen, abgeschnittener Text); sonst offen sagen, dass es ungeprüft ist.

## 5. Design-Vorgaben (Kurzfassung)

1. **Titel immer**, kurz, ohne Schlusspunkt — und wenn das Chart einen Punkt hat, **trägt der Titel
   die Aussage**, nicht ein Etikett.
2. **Einheiten an die Achse**, nicht in die Zahlen.
3. **Sortieren** nach Aussage (Ranking absteigend, Zeit chronologisch).
4. **Wenige Kategorien** (bis ~7), darüber aggregieren.
5. **Zahlen rund**; keine 6 Nachkommastellen, kein Rohdaten-Müll.
6. **Eine Aussage pro Chart.** Nicht zwei Themen in ein Bild zwingen.
7. **Eine Akzentfarbe** `#257de0`, Kontrast/Warnung `#ec4647`, Rest ruhig/grau. Keine Regenbögen.
8. **Ein Signaturelement** (Abschnitt 2): das Wichtige betonen, den Rest ruhig lassen. Vor der
   Ausgabe ein Accessoire entfernen.
9. **Text aus Nutzersicht**: ein Begriff pro Sache, Satzschreibung, keine Füllwörter, konkrete
   Zahlen statt „sehr hoch“.
10. **Beschriftungen in der Sprache des Nutzers** (Deutsch, wenn er Deutsch schreibt); keine
    unerklärten Abkürzungen.
11. **Nichts Externes**: keine referenzierten Bilder, Fonts oder CSS — bei Weg B muss das SVG allein
    stehen, bei Weg C gelten dieselben Offline-Regeln (inline `data.values`).
12. **Keine erfundene Animation**; nutzergeführte Interaktion (Hover, Zoom) ja, Deko nein.
13. **Nur Anzeigen, keine Quellcode-Duplikate**: App-Karte, Mermaid-Block oder Markdown-Bild genau
    einmal ausgeben; Quelltexte nicht zusätzlich in die Antwort kopieren (außer der Nutzer will sie).
14. **Kein KPI-Karten-Default**: große Zahl + kleines Label + Farbakzent nur, wenn es wirklich die
    beste Form ist.

Die ausführliche Fassung mit Checkliste: `references/design.md`; die Haltung dahinter:
`references/haltung.md`; Muster für Datencharts (Kanäle, Aggregate, Skalen — als Design-Quelle für
Weg C und B): `references/vega-lite-muster.md`.

## 6. Dateien und Export

- Weg B legt die SVG-Datei im Projekt ab — das **ist** der Export.
- Weg C zeigt das Chart in der App-Karte; ein Datei-Export ist nicht eingebaut (die Sandbox hat
  kein Netz und keine Download-Ablage).
- PNG nur erzeugen, wenn ein Rasterizer nachweislich verfügbar ist; nicht voraussetzen.

## 7. Technik (zur Orientierung)

- Weg C ist ein natives Vibe-Plugin (`~/.vibe/plugins/inline-charts`): ein stdio-MCP-Server
  (`server.mjs`, ohne Abhängigkeiten) mit drei Tools (`chart_bars`, `chart_vega`, `chart_mermaid`),
  die nach SEP-1865 (MCP Apps) je eine `ui://`-HTML-Ressource deklarieren
  (`_meta.ui.resourceUri`, MIME `text/html;profile=mcp-app`).
  Vibe Desktop rendert die App inline in der Konversation. Die View bündelt das offizielle SDK
  `@modelcontextprotocol/ext-apps` sowie Vega-Lite bzw. Mermaid — alles inline, offline.
- Die App empfängt die Tool-Argumente über `ui/notifications/tool-input` und zeichnet daraus.

## 8. Abgrenzung zu prompt-to-image

`prompt-to-image` liefert Rasterbilder wie PNG. Diese werden mit `serve-inline` angezeigt oder mit `serve-artifact` als Datei ausgegeben. Dieses Skill verarbeitet keine beliebigen Prompt-Bilder, sondern Chart-Eingaben: Vega-Lite-Specs, Mermaid-Code, `chart_bars`-Daten oder eigenständige SVG-Charts. Für Chart-Anzeige und Chart-Export dieselbe Chart-Eingabe an `serve-inline` beziehungsweise `serve-artifact` übergeben; kein Prompt-PNG in `chart_vega`, `chart_mermaid` oder `chart_bars` laden.
