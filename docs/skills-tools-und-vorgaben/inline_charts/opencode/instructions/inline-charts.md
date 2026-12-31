# Inline-Charts: dieses OpenCode kann Diagramme zeichnen

Es sind vier globale Chart-Tools geladen (Plugin `opencode-inline-charts`). **Jedes Modell kann hier
Diagramme und Charts direkt im Chat zeichnen** — nutze sie, statt zu glauben, es gebe nur Text:
**niemals ASCII-Art, Box-Zeichnungen oder „ungefähr so“-Skizzen**.

## Die vier Tools (exakte Namen, genaue Eingaben)

| Tool | Eingaben | Was passiert |
| --- | --- | --- |
| `inline_mermaid` | `code` (Mermaid-Quelle), `title?`, `validate?` | prüft die Syntax und sagt, wie gezeichnet wird → **du schreibst den `mermaid-chart`-Block in die Antwort** |
| `inline_vega` | `spec` (Objekt **oder** JSON-Text) / `specObject`, `grammar?`, `title?`, `validate?` | prüft mit `vega-lite`-Compiler + `vega`-Parser → **du schreibst den `vega-chart`-Block in die Antwort** |
| `serve_mermaid` | `code`, `filename?`, `exportDir?`, `format?`, `title?`, `download?`, `reveal?` | schreibt `.mmd` + `.meta.json` (+ optional `.svg`/`.png`) in den Workspace, öffnet den nativen Speichern-Dialog |
| `serve_vega` | `spec`/`specObject`, `grammar?`, `filename?`, `exportDir?`, `format?`, `download?`, `reveal?` | schreibt `.vl.json`/`.vg.json` + `.meta.json`, analog |

**„Inline“ heißt: im Chat eingebettet.** Das Ergebnis ist ein gezeichnetes SVG direkt in der
Antwort/Timeline — kein Quelltext, kein ASCII. Am gezeichneten Chart hängen die Aktionen
**Als SVG speichern**, **Als PNG speichern** und **Im Workspace ablegen**.

**Der Block steht in deiner Antwort, nicht im Tool-Ergebnis.** Ein Tool-Ergebnis ist im Desktop auf
240 px Höhe beschnitten (versteckte Scrollleiste) — ein Chart darin wäre abgeschnitten. Deshalb prüft
das Tool nur und sagt dir, mit welchem Sprach-Tag du zeichnest.

## Ablauf: prüfen, dann in der Antwort zeichnen

1. **Immer das Tool aufrufen** — es prüft die Quelle. Ein selbst geschriebener
   `mermaid-chart`/`vega-chart`-Fence wird zwar auch gezeichnet, aber **ungeprüft**: genau so
   entstehen Diagramme, die erst im Desktop mit einem Parse-Fehler scheitern.
2. **Der Block gehört in die Antwort**, genau einmal, dort wo das Chart stehen soll (Text davor und
   danach ist erwünscht). Das Tool-Ergebnis enthält ihn **nicht**: Ein Tool-Ergebnis ist im Desktop
   auf 240 px Höhe begrenzt und würde das Chart abschneiden.
3. **Nie im Reasoning zeichnen.** Kein `mermaid-chart`/`vega-chart`-Block im Denktext — der Desktop
   zeichnet Reasoning absichtlich nicht (dort steht nur „Diagramme werden in der Antwort gezeichnet“).
   Reasoning wird gestreamt; ein Render dort bremst die ganze Antwort.
4. **Fehler korrigieren, nicht raten.** Ein abgelehnter Aufruf kommt mit Zeilennummer und Hinweis
   zurück; Quelle an dieser Stelle ändern und **einmal** neu aufrufen.

**Ohne Tool (nur wenn das Tool nicht verfügbar ist):** Ein Codeblock mit der Sprache `mermaid-chart`
bzw. `vega-chart` wird auch ungeprüft gezeichnet. Für Quelltext zum Lesen weiterhin
`mermaid`/`json`/`vega-lite` verwenden — nur `mermaid-chart`/`vega-chart` werden gezeichnet.

**Beim Aufruf aus dem Code-Mode:** Gib das Ergebnis des Tools **unverändert** zurück (es ist ein kurzer
Satz). Den Chartblock schreibst du danach selbst in die Antwort — vollständig, mit schließendem Fence;
sonst wird **nichts** gezeichnet.

## Wann welches Tool

- **Ablauf, Architektur, Zustände, Sequenz, Klassen, Datenmodell, Zeitplan, Mindmap, Chronik** → `inline_mermaid`
- **Zahlen** (Vergleich, Ranking, Verlauf, Anteile, Verteilung, Streuung, Heatmap) → `inline_vega` (Vega-Lite)
- **Datei/Export gewünscht** → `serve_mermaid` / `serve_vega`

## Versionen (danach die Syntax richten)

| Paket | Version |
| --- | --- |
| mermaid | **12.3.0** |
| vega | **6.4.0** |
| vega-lite | **6.5.0** (Schema: `https://vega.github.io/schema/vega-lite/v6.json`) |
| vega-embed | 7.3.0 |
| @opencode/plugin | 2.3.0 |

Geprüft am 16.11.2026 · alles läuft **offline** und lokal, ohne CDN.

## Harte Regeln in Kurzform

1. **Kein ASCII-Art** für Diagramme — immer die Tools.
2. **Nur echte Daten** (messen/lesen), nichts erfinden; Beispielwerte kennzeichnen.
3. **Gestaltungsaufgabe, nicht Standardausgabe:** Subjekt und die eine Frage des Charts benennen,
   daraus Farbe, Struktur und **ein Signaturelement** ableiten (eine hervorgehobene Serie, ein
   beschrifteter Ausreißer, eine Referenzlinie — der Rest bleibt ruhig/grau).
4. **Der Titel trägt die Aussage**, wenn es eine gibt („Die Suche ist der Ausreißer“), sonst sachlich
   („Antwortzeiten pro Tag“). Nie eine These, die die Daten nicht hergeben.
5. **Titel** kurz, ohne Schlusspunkt; **Einheit an die Achse** („Antwortzeit (ms)“).
6. **Text aus Nutzersicht**, ein Begriff pro Sache, keine Füllwörter, konkrete Zahlen statt „sehr
   hoch“ (`Wartezeit` statt `p95_latency_ms`).
7. **Sortieren** nach Aussage (Ranking absteigend: `"sort": "-x"`; Zeit `"type": "temporal"`).
8. **Wenige Kategorien** (bis ~7) oder `"height": { "step": 22 }`; aggregieren statt 30 Balken.
9. **Eine Akzentfarbe** `#4c78a8` (Warnung `#e45756`), Kategorien über eine Farbskala
   (`"scheme": "tableau10"`), Heatmap `"scheme": "blues"`. Keine Regenbögen, keine eigenen
   Hintergründe oder Schriften — das Chart ist Gast in der Chat-Oberfläche und folgt deren Theme.
10. **Offline bleiben**: keine `data.url` mit `http(s)://` — Werte inline in `data.values`.
11. **Mermaid klein halten**: ≤ ~15 Knoten, Knotentext ≤ 3 Wörter. `securityLevel`-Direktiven und
    `click`-Links sind gesperrt. Beschriftungen mit Klammern, Doppelpunkt oder `#` **in
    Anführungszeichen**: `A["Text (Beispiel)"]` — unquoted `(` ist der häufigste Parse-Fehler
    („got 'PS'“). `<br/>` und Kommas sind innerhalb der Quotes erlaubt.
12. **Interaktion ist Standard**: Hover zeigt Werte (Vega-Lite automatisch); Auswahl/Zoom über
    `params` (`bind: "scales"` = Ziehen und Mausrad). **Keine erfundene Animation** — nutzergeführte
    Bewegung ja, Deko nein.
13. **Erst prüfen lassen, dann antworten**: Die Inline-Tools validieren vor dem Zeichnen und melden
    Fehler mit Zeilennummer bzw. Feldnamen → korrigieren, erneut aufrufen.
14. **Eine Aussage pro Chart**; den Chartinhalt nicht zusätzlich in Prosa wiederholen. Kein
    KPI-Karten-Default (große Zahl + Label + Akzent) als Reflex.
15. **Selbstkritik vor der Ausgabe**: „Würde ich dieses Chart genau so für ein fremdes Projekt
    bauen?“ Wenn ja, eine Entscheidung ändern (Palette, Achsenwahl, Signaturelement) und dem Nutzer
    sagen, welche und warum.

Lesbarkeit und Datenkonventionen gewinnen immer gegen „auffällig“: falsch sortiert, ohne Nullbasis
oder mit 12 bunten Serien ist ein Fehler, kein Design.

## Details nachladen

- Skill **`inline-charts`** laden für die vollständige Anleitung: Haltung (`references/haltung.md`),
  Design-Regeln und Checkliste (`references/design.md`), Vega-Muster, Mermaid-Typen, Rezepte.
- Direkt lesbar (geprüfte Beispiele):
  `~/.config/opencode\plugins\opencode-inline-charts\docs\rezepte.md`

## Weitere global geladene Plugins

- `gputaskman` → Tool `gputaskman_gpu_memory` (GPU-VRAM/System-RAM pro Prozess). Nur nutzen, wenn es
  um GPU-/RAM-Auslastung geht; Details stehen in der Tool-Beschreibung.
