# opencode-inline-charts

Ein OpenCode-Plugin, das **Mermaid**- und **Vega/Vega-Lite**-Diagramme direkt in der Timeline von
OpenCode Desktop zeichnet und dieselben Charts als Datei zum Speichern bzw. Download bereitstellt.

- Zeichnen passiert im **Renderer-Prozess** des Desktops — kein Headless-Browser, kein Daemon, kein
  Port, kein Child-Prozess.
- Alles ist **offline**: `mermaid`, `vega`, `vega-lite` und `vega-embed` stecken in einem einzigen
  `dist/gui-experimental.cjs` (kein CDN, kein Nachladen).
- Die Prüfung der Quellen läuft **synchron im Tool-Aufruf** auf dem OpenCode-Server, mit den
  offiziellen Parsern der gepinnten Bibliotheken.

Beispiel-Ausgaben, von genau diesem Code in Chromium erzeugt: [`docs/example-mermaid.svg`](docs/example-mermaid.svg),
[`docs/example-vega-lite.svg`](docs/example-vega-lite.svg).

## Die vier Tools

| Tool | Wofür |
| --- | --- |
| `inline_mermaid` | Mermaid-Quelle prüfen; das Modell zeichnet den `mermaid-chart`-Block in der Antwort |
| `inline_vega` | Vega-/Vega-Lite-Spezifikation (`spec` als Objekt oder JSON-Text) prüfen; das Modell zeichnet den `vega-chart`-Block in der Antwort |
| `serve_mermaid` | Diagramm als `.mmd` (+ `.meta.json`) in den Workspace schreiben und dem Desktop zum Speichern/Download anbieten |
| `serve_vega` | Spezifikation als `.vl.json`/`.vg.json` (+ `.meta.json`) schreiben, analog anbieten |

`serve_*` kann zusätzlich das vom Desktop gerenderte **SVG** oder **PNG** neben die Quelle legen
(`format: "svg" | "png" | "both"`) und optional den nativen Speichern-Dialog öffnen
(`download`) bzw. die Datei im Dateimanager zeigen (`reveal`).

## Bedienung im Desktop

Jedes inline gezeichnete Chart hat neben dem Copy-Button drei Aktionen:

| Aktion | Wirkung |
| --- | --- |
| **Als SVG speichern** | Nativer Speichern-Dialog (Desktop) bzw. Download (Web) mit dem SVG des gerenderten Charts |
| **Als PNG speichern** | Rastert das gerenderte SVG über Canvas und schreibt PNG-Bytes (Desktop: Main-Prozess + Dialog) |
| **Im Workspace ablegen** | Schreibt SVG und Quelle über die RPC in den Export-Ordner |

Bei jedem `serve_*`-Aufruf erscheint ein Toast mit **Ordner zeigen** und **Kopie speichern…**.
Der Befehl **Show the chart folder** (Command Palette) zeigt den Export-Ordner.

## Wo das Plugin liegt

OpenCode lädt Plugins aus dem globalen Plugin-Verzeichnis **automatisch** (Discovery, kein Eintrag in
`opencode.json` nötig). Genau dort liegt dieses Plugin:

```
~/.config/opencode\plugins\
├── gputaskman.ts                  ← vorhandenes Plugin
└── opencode-inline-charts\        ← dieses Plugin
    ├── package.json               name + exports: "." | "./rpc" | "./gui-experimental"
    ├── src\                       Server-Teil (wird als TypeScript geladen)
    ├── dist\gui-experimental.cjs  vorgebautes GUI-Bundle (~6,1 MB)
    └── node_modules\              @opencode/plugin, vega, vega-lite, mermaid + Build-Werkzeuge
```

Der Server lädt den Server-Teil über `src/index.ts`, den RPC-Vertrag über `src/rpc.ts` und den
GUI-Teil über `dist/gui-experimental.cjs` — im Log sichtbar als
`loading plugin id="…\plugins\opencode-inline-charts"` samt Watcher auf genau diese Dateien. Änderungen
an `src/` lädt der Server nach dem Speichern neu; ein Rebuild von `dist/` lädt die GUI in allen
Fenstern neu.

## Installation / Update

```powershell
cd ~/.config/opencode\plugins\opencode-inline-charts
npm install          # einmalig, falls node_modules fehlt
npm run build        # erzeugt/erneuert dist/gui-experimental.cjs
```

`npm install` fragt einmalig nach der Freigabe des `esbuild`-Installationsskripts
(`npm install-scripts approve esbuild`) — ohne diese Freigabe baut Vite nicht.

Ein Eintrag in `opencode.json` ist **nicht** erforderlich. Falls die Oberfläche des Desktops die
GUI-Teile einmal nicht anzeigen sollte, kann man sie zusätzlich explizit benennen (siehe
[`examples/opencode.jsonc`](examples/opencode.jsonc)):

```jsonc
// ~/.config/opencode/opencode.json(c)
{
  "plugins": [{ "package": "./plugins/opencode-inline-charts", "options": { "exportDir": ".opencode/charts" } }]
}
```

Ein Pfad ist relativ zur Config-Datei. Die Optionen können auch ohne Eintrag nicht gesetzt werden —
wer Optionen braucht, nimmt den Eintrag; wer die Standardwerte nutzt, lässt `opencode.json` in Ruhe.

Während der Entwicklung im Plugin-Ordner `npm run build:watch` laufen lassen.

## Optionen

| Option | Standard | Bedeutung |
| --- | --- | --- |
| `exportDir` | `.opencode/charts` | Zielordner für `serve_*`, relativ zum Workspace oder absolut |
| `baseNameLength` | `8` | Zeichen der Inhalts-ID im Dateinamen (4–16) |
| `defaultDownload` | `true` | `serve_*` öffnet den Speichern-Dialog, wenn der Aufruf nichts anderes sagt |
| `mermaidTheme` | `auto` | `auto` folgt Hell/Dunkel des Desktops; sonst `default`, `dark`, `neutral`, `forest`, `base` |
| `interactive` | `true` | Hover, Tooltips, Auswahl und Zoom der gezeichneten Charts |

## Design-System

`src/gui/chart-theme.ts` (Farben, Vega-Config, Mermaid-Init) und `src/gui/chart.css` (Tokens, Karte,
Tooltip, Motion) sind die eine Stelle, an der das Aussehen entschieden wird:

| Ebene | Umsetzung |
| --- | --- |
| **Palette** | Okabe–Ito, 8 Kategoriefarben, farbenblind-tauglich; eigene Hell-/Dunkel-Variante |
| **Vega-Lite** | Config mit `background: transparent`, ruhigen gestrichelten Grid-Linien, ohne Achsen-Domäne, `cornerRadiusEnd` für Balken, `strokeCap: round` für Linien, Punktetransparenz – als Embed-Option **unter** der Spec-Config, Autoren behalten Vorrang |
| **Mermaid** | `theme: "base"` mit eigenen `themeVariables` + `themeCSS` (Knoten-Radius 9 px, runde Linienenden, weicher Schatten, gestrichelte Cluster); `htmlLabels: false`, damit Labels nicht von einer DOM-Messung abhängen |
| **Karte** | `.inline-chart-card`: Radius 12 px, feiner Rand, weicher Schatten, 14 px Innenabstand; Fehler bekommen eine eigene Karte (`inline-chart-error`) mit „Quelle anzeigen“ |
| **Motion** | Balken wachsen aus der Basis, Punkte/Linien blenden gestaffelt ein (max. 220 Marks), Mermaid blendet als Ganzes ein; `prefers-reduced-motion` schaltet alles ab |
| **Steuerung** | Ein `<details>`-Panel unter jedem Chart: Vega-Bindings (Slider/Select) werden hineinverschoben, Mermaid bekommt Zoom-Stufen ×1/×2/×5 |

**Wichtig für Mermaid:** CSS-`transform` auf `.node` überschreibt Mermaids eigene
`transform="translate(…)"`-Attribute und schiebt alle Knoten auf den Ursprung — deshalb wird dort nur
das ganze SVG eingeblendet, kein einzelner Knoten animiert.

## Ein Chart, ein Render

Drei Dinge entscheiden, wie schnell sich eine Antwort mit Charts anfühlt:

| Verhalten | Warum |
| --- | --- |
| **Kein Zeichnen im Reasoning** | Der Desktop markiert eine Reasoning-Part mit `data-component="reasoning-part"`. Ein Chart-Fence dort wird nicht gerendert, sondern durch eine Zeile ersetzt — Reasoning wird gestreamt, ein Mermaid-/Vega-Render mittendrin bremst die ganze Antwort. Antwort und Tool-Ergebnis zeichnen unverändert. |
| **Das Chart steht in der Antwort, nicht im Tool-Ergebnis** | Ein Tool-Ergebnis rendert in `[data-component="tool-output"]`, das der Desktop auf `max-height: 240px` begrenzt (mit unsichtbarer Scrollleiste) — ein Chart darin wäre abgeschnitten. Die `inline_*`-Tools prüfen deshalb nur und nennen dem Modell das Sprach-Tag; den Block schreibt es einmal in die Antwort. |
| **Breite des Blocks statt 200 px** | Eine einteilige Vega-Lite-Spezifikation ohne eigenes `width`/`autosize` bekommt `width: "container"` und `autosize: {type: "fit-x"}` — das Chart füllt die Timeline-Spalte und folgt einem Resize selbst. |

Zusätzlich legt der Block ein bereits gezeichnetes Mermaid-SVG im Registry-Cache ab: ein
Sitzungswechsel (der alle Blöcke neu mountet) setzt es ein, statt Mermaid erneut zu befragen. Dieselbe
Regel nutzt `serve_*`: was auf dem Bildschirm schon gezeichnet ist, wird für den Export nicht noch
einmal gerendert.

## Interaktiv

Die Diagramme reagieren auf Zeiger und Tastatur — dabei macht jede Bibliothek, was sie selbst kann:

| Chart | Interaktion |
| --- | --- |
| **Vega-Lite** | Werte beim Hovern (bei einfachen Charts automatisch), eigene `params` für Auswahl, Filter und `params: [{ select: "interval", bind: "scales" }]` für Zoom/Pan |
| **Vega** | `tooltip`-Kodierungen und Hover-Zustände (`encode: { hover: … }`), alles, was die Spezifikation definiert |
| **Mermaid** | Knoten/Cluster/Kanten leuchten beim Hovern auf; **Strg/Cmd + Mausrad** zoomt (Doppelklick setzt zurück) |

Zoom für Vega läuft bewusst **nicht** über die Plugin-Bedienung, sondern über `params: [{ select: "interval", bind: "scales" }]` in der Spezifikation: Ein CSS-Zoom würde Vegas Treffererkennung verschieben, sodass Tooltips und Auswahlen auf die falschen Marken zeigen.

Mermaids `click`-Links bleiben deaktiviert — der Renderer hält `securityLevel` auf `strict`, damit eine Modell-Quelle die Label-Bereinigung nicht abschalten kann.

Mit `"interactive": false` schaltet man all das ab (dann wird auch kein vega-tooltip-Handler eingehängt und Mermaids Hover-CSS nicht geladen).

## Beispiele für den Modell-Aufruf

`inline_mermaid`:

````text
inline_mermaid(code="flowchart TD\n  A[Anfrage] --> B{Zuletzt gesehen?}\n  B -->|ja| C[Cache]\n  B -->|nein| D[Datenbank]\n  C --> E[Ausliefern]\n  D --> E")
````

`inline_vega` (Vega-Lite, als JSON-Text oder als Objekt in `specObject`):

```json
{
  "spec": "{\"$schema\":\"https://vega.github.io/schema/vega-lite/v6.json\",\"data\":{\"values\":[{\"a\":\"x\",\"b\":3}]},\"mark\":\"bar\",\"encoding\":{\"x\":{\"field\":\"a\",\"type\":\"nominal\"},\"y\":{\"field\":\"b\",\"type\":\"quantitative\"}}}"
}
```

`serve_mermaid` mit gerendertem SVG und Speichern-Dialog:

```json
{ "code": "sequenceDiagram\n  A->>B: Frage\n  B-->>A: Antwort", "format": "svg", "filename": "ablauf" }
```

## Designsprache

Charts sind hier **Gestaltungsaufgabe, nicht Standardausgabe der Bibliothek**. Die Haltung der
Frontend-Design-Skill ist auf Datenvisualisierung übertragen und in die Modell-Dokumentation
eingebaut (Details und die bewussten Grenzen: `specs.md` § 9.5):

- **Subjekt und die eine Frage** des Charts bestimmen Palette, Struktur und das **eine
  Signaturelement** (eine betonte Serie, ein beschrifteter Ausreißer, eine Referenzlinie — der Rest
  bleibt ruhig/grau). Vor der Ausgabe: ein Accessoire entfernen.
- **Der Titel trägt die Aussage**, wenn es eine gibt („Die Suche ist der Ausreißer“); die Achse nennt
  die Größe und Einheit. Text aus Nutzersicht, ein Begriff pro Sache, keine Füllwörter.
- **Lesbarkeit gewinnt immer**: Sortierung, Nullbasis, eine Aussage pro Chart, ≤ ~7 Kategorien,
  keine 3D-/Glow-Effekte. Kein eigener Hintergrund und keine eigene Schrift — das Chart ist Gast in
  der Chat-Oberfläche und folgt deren Theme.
- **Keine erfundene Animation**; nutzergeführte Bewegung (Hover, Zoom) ja, reduzierte Bewegung wird
  respektiert.
- **Die drei Standard-Looks**, die man nicht versehentlich nimmt: Bibliotheks-Ruhestand (Vega-Blau +
  graue Gitter), Dark-Dashboard (Neonlinien, Glow), Regenbogen-Dashboard (12 bunte Serien).

Vollständig in den Referenzen der Skill `inline-charts`: `references/haltung.md` (Haltung),
`references/design.md` (Regeln, Checkliste), `references/vega-lite-muster.md` (Techniken).

## Was geprüft wird

- **Mermaid**: Syntax mit Mermaids eigenem Parser. Im Server läuft er ohne DOM (Mermaid braucht
  DOMPurify nur zum Bereinigen), im Fenster vollständig vor jedem Render.
- **Vega**: `vega-lite.compile()` und anschließend `vega.parse()` der kompilierten Spezifikation;
  reines Vega direkt mit `vega.parse()`. Unbekannte Mark-Typen erkennt erst das echte Rendern.
- **Offline**: Daten-URLs mit `http(s)` werden gemeldet, und der Renderer lehnt sie ab — siehe
  [`specs.md`](specs.md) §4.1 für die Messung hinter dieser Entscheidung.

## Entwicklung und Verifikation

```bash
npm run typecheck     # tsc --noEmit (strict)
npm run build         # GUI-Bundle
npm run selfcheck     # Prüfungen: Versionen, Tools gegen einen Stub-Kontext, Parser, Rezepte, Bundle
npm run harness       # .harness/index.html: Render-Prüfungen in einem echten Browser
npm run mermaid:types # erzeugt die Liste der Diagrammtypen des gepinnten Mermaid
```

`SELFCHECK_DOC_DIRS="<dir>;<dir>"` lässt den Selfcheck zusätzlich alle Markdown-Dateien dieser
Ordner nach Codeblöcken durchsuchen und **jeden** Block mit den echten Parsern validieren — damit
kann keine Dokumentation still veralten (die Anleitung in der globalen Konfiguration wird so
mitgeprüft).

`docs/rezepte.md` enthält 24 vollständige Rezepte (Mermaid + Vega-Lite); jeder Block darin wird vom
Selfcheck validiert.

## Damit jedes Modell davon weiß

Drei Ebenen, damit kein Modell auf die Idee kommt, nur Text und ASCII zu können:

| Ebene | Ort | Wirkung |
| --- | --- | --- |
| **Instruction** (immer im Kontext) | `~/.config/opencode/instructions/inline-charts.md`, eingetragen im `instructions`-Array | Jede Sitzung kennt die vier Tools, die Versionen, „inline = im Chat eingebettet“, die Gestaltungshaltung und die harten Regeln |
| **Skill** (bei Bedarf geladen) | `~/.config/opencode/skills/inline-charts/` (ID `inline-charts`) | Vollständige Anleitung: Haltung (`references/haltung.md`), Design-Regeln und Checkliste (`references/design.md`), Vega-Lite-Muster, gemessene Mermaid-Typenliste |
| **Geprüfte Rezepte** | `docs/rezepte.md` hier im Plugin | 24 Beispiele, die der Selfcheck mit den echten Parsern validiert |

Die Tool-Beschreibungen selbst nennen außerdem Zweck, Eingaben und die Interaktivität, damit auch
Modelle ohne geladenen Skill die Tools richtig aufrufen.

`specs.md` hält jede Entscheidung, jede Abweichung von der Vorgabe und die zugehörigen Messungen
fest — inklusive der Punkte, die **nicht** verifiziert werden konnten.

## Aufbau

```
src/index.ts            Server-Teil (Tools + RPC)
src/rpc.ts              RPC-Vertrag
src/validate/           Mermaid- und Vega-Prüfung
src/export.ts           Workspace-Dateien schreiben
src/gui.tsx             ./gui-experimental (setup + main)
src/gui/window.tsx      Registrierungen im Fenster
src/gui/code-block.tsx  Inline-Rendering im Timeline-Block
src/gui/render.ts       Mermaid/Vega-Rendering + Offline-Loader
src/gui/raster.ts       SVG → PNG
src/gui/store.ts        Export-Pfade
```

## Lizenz

MIT
