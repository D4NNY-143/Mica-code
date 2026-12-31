# specs.md — `opencode-inline-charts`

Technische Spezifikation, Entscheidungen und **Belege**. Jede Aussage in dieser Datei ist entweder
aus der offiziellen OpenCode-V2-Dokumentation belegt, aus dem Quelltext/Typdefinitionen der gepinnten
Pakete abgeleitet oder durch einen reproduzierbaren Test gemessen. Wo die Dokumentation etwas
offenlässt, steht hier die konservativste Variante **und** der Grund.

Prüfdatum der gesamten Datei: **16.11.2026**.

---

## 1. Phase 0 — gelesene Quellen

Die Aufgabenstellung nannte drei Hostnamen, die nicht existieren (`opencode.aiserver`,
`opencode.aigui`, `opencode.airpc`). Die offizielle V2-Dokumentation liegt unter `opencode.ai/docs/`;
ich habe die dortigen Seiten vollständig gelesen und die gemeinten Themen darauf abgebildet:

| Gemeint in der Aufgabe | Tatsächlich gelesen |
| --- | --- |
| Plugin-Paketstruktur, Exports `.`/`./gui-experimental`/`./rpc` | <https://opencode.ai/docs/build/plugins> |
| `Plugin.define`, Tool-Schemas, `Tool.FileContent`/`Tool.TextContent`, Lifecycle-Cleanup | <https://opencode.ai/docs/build/plugins/server> |
| `@opencode/plugin/gui`, Vite-Preset, `CodeBlock`, `CodeBlockAction`, `appearance.mode()`, `system.save` | <https://opencode.ai/docs/build/plugins/gui> |
| `Rpc.define`, typsichere Kommunikation Server ↔ Desktop | <https://opencode.ai/docs/build/plugins/rpc> |
| Lokale Konfiguration, Laden über `opencode.jsonc` | <https://opencode.ai/docs/plugins>, <https://opencode.ai/docs/config> |
| Index aller V2-Seiten | <https://opencode.ai/docs/llms.txt> |

Zusätzlich als Primärquellen ausgewertet (keine Doku, sondern der ausgelieferte Vertrag):

- `@opencode/plugin@2.3.0` als npm-Tarball entpackt und die `.d.ts`-Dateien gelesen:
  `dist/gui/{core,context,registries,host-apis,solid,icon-name,main,plugin}.d.ts`,
  `dist/promise/{plugin,tool,rpc}.d.ts`, `dist/gui/vite.d.ts`.
- `@opencode/schema@2.3.0`: `dist/tool.d.ts` (`Tool.Content`, `Tool.TextContent`, `Tool.FileContent`,
  `Tool.Result`, Freeform-Format).
- Quelltext der gepinnten Chart-Pakete in `node_modules` (siehe Abschnitt 4).

Damit gilt: alle verwendeten APIs sind in der Doku **benannt** und in den Typdefinitionen der
Zielversion **vorhanden**. Keine API in diesem Plugin wurde geraten.

---

## 2. Gepinnte Versionen

| Paket | Version | Veröffentlicht | Rolle |
| --- | --- | --- | --- |
| `mermaid` | **12.3.0** | 2026-11-03 | Laufzeitabhängigkeit des Server-Teils (Syntaxprüfung), eingebündelt im GUI-Bundle |
| `vega` | **6.4.0** | 2026-08-14 | Laufzeitabhängigkeit (Parser) + Peer von `vega-embed` |
| `vega-lite` | **6.5.0** | 2026-10-08 | Laufzeitabhängigkeit (`compile`) + Peer von `vega-embed` |
| `vega-embed` | **7.3.0** | 2026-09-23 | nur Build-Zeit, im GUI-Bundle eingebündelt |
| `@opencode/plugin` | **2.3.0** | 2026-11-13 | SDK aller Plugin-Teile |
| `effect` | **4.1.0** | — | nur Typen; exakt die Version, die `@opencode/plugin@2.3.0` als Abhängigkeit führt |
| `solid-js` | 1.9.19 | 2026-11-10 | Dev-Abhängigkeit (vom Desktop bereitgestellt) |
| `vite` | 7.3.8 | — | Dev-Abhängigkeit; die GUI-Doku empfiehlt `^7.0.0`, Peer ist `>=6` |
| `vite-plugin-solid` | 2.11.16 | 2026-11-10 | Dev-Abhängigkeit |
| `typescript` | 5.9.3 | — | Dev-Abhängigkeit (bewusst 5.9 statt 6/7: nur zum Prüfen, maximale Kompatibilität) |
| `esbuild` | 0.28.2 | — | Dev-Abhängigkeit für den Selfcheck (identisch zur von Vite mitgebrachten Version) |
| `@types/node` | 26.6.6 | 2026-10-28 | Dev-Abhängigkeit |

Alle Versionen sind in `package.json` **exakt** ohne `^`/`~` gepinnt. Keine Alpha-, Beta- oder
RC-Builds: `mermaid@12.3.0`, `vega@6.4.0`, `vega-lite@6.5.0` und `vega-embed@7.3.0` sind die jeweils
aktuellen `dist-tags.latest`-Versionen ohne Vorabkennzeichen (npm-Registry-Abfrage, 16.11.2026).
`src/versions.ts` hält dieselben Nummern für Tool-Metadaten; `npm run selfcheck` bricht ab, wenn
`package.json`, `src/versions.ts` und die installierten Pakete auseinanderlaufen.

Peer-Kompatibilität (aus den Paket-Metadaten): `vega-embed@7.3.0` deklariert `vega: "*"` und
`vega-lite: "*"`; `vega-lite@6.5.0` fordert `vega: ^6.4.0`. `vega@6.4.0` erfüllt beides.

Betriebsvoraussetzung: `vega-lite@6.5.0` deklariert `engines.node >= 22`, `mermaid@12.3.0`
`>= 22.12.0`. Der OpenCode-Server, der die Server-Teile lädt, muss diese Anforderung erfüllen
(Bun ignoriert `engines`, Node nicht — dokumentiert unter „Risiken“).

---

## 3. Architektur

```
opencode-inline-charts/
├── package.json         exports: "." | "./rpc" | "./gui-experimental"
├── src/
│   ├── index.ts         Server-Teil: 4 Tools + RPC-Implementierung
│   ├── rpc.ts           RPC-Vertrag (JSON Schema), von Server und GUI importiert
│   ├── detect.ts        Diagramm-/Grammatik-Erkennung (Server + GUI)
│   ├── hash.ts          Inhalts-ID (FNV-1a), identisch auf beiden Seiten
│   ├── naming.ts        Dateinamen aus Inhalts-ID (Server + GUI)
│   ├── options.ts       Plugin-Optionen (Server + GUI)
│   ├── versions.ts      gepinnte Versionen für Metadaten
│   ├── text.ts          Fence-Bau, Bytes-Formatierung, Diagnose-Zeilen
│   ├── export.ts        Dateisystem Schreiber, Namensbereinigung, Auflistung
│   ├── validate/        mermaid.ts, vega.ts  — echte Parser-Prüfungen
│   └── gui/             definition, i18n, contract, main, window, code-block,
│                        render, raster, registry, pending, store, save,
│                        rpc-client, actions, saved-events, link-handler
├── dist/gui-experimental.cjs   ein einziges CommonJS-Bundle (~6,1 MB)
├── scripts/             selfcheck.mjs, selfcheck-entry.ts, browser-harness.ts
└── docs/                gerenderte Beispiel-Charts (im echten Chromium erzeugt)
```

**Prozesse.** Der Server-Teil läuft im OpenCode-Server. `setup` der GUI läuft in jedem
Desktop-Fenster, `main` einmal im Electron-Main-Prozess. Es gibt keinen weiteren Prozess, keinen
Daemon, keinen Port, keinen Socket, keinen Worker und keinen Child-Prozess.

**Tools** (IDs exakt wie vorgegeben, ohne `chart`-Namespace):

| Tool | Eingaben (Kurzform) | Wirkung |
| --- | --- | --- |
| `inline_mermaid` | `code`, `title?`, `validate?` | prüft die Mermaid-Quelle und nennt das Sprach-Tag; den ` ```mermaid-chart `-Block schreibt das Modell in die Antwort (§4.10.2) |
| `inline_vega` | `spec` \| `specObject`, `grammar?`, `title?`, `validate?` | prüft Vega/-Lite, nennt das Sprach-Tag; den ` ```vega-chart `-Block schreibt das Modell in die Antwort |
| `serve_mermaid` | `code`, `filename?`, `exportDir?`, `format?`, `title?`, `validate?`, `download?`, `reveal?` | schreibt `.mmd` + `.meta.json`, emittiert `saved` |
| `serve_vega` | wie oben, plus `spec`/`specObject`/`grammar?` | schreibt `.vl.json`/`.vg.json` + `.meta.json`, emittiert `saved` |

Warum exakte IDs statt Namespace: OpenCode faltet Zeichen außerhalb `[a-z0-9_]` zu `_` (Doku,
`/build/plugins/server`, Abschnitt „Tools“). Mit `options.namespace: "chart"` hießen die Tools
`chart_inline_mermaid` usw.; die Aufgabe erlaubt beides, die kürzeren IDs sind die vorhersehbarere
Variante. Alle Tools sind zusätzlich mit `options.codemode: true` für den Code-Mode verfügbar.

**RPC-Vertrag** (`src/rpc.ts`, ID `inline_charts`):

- Methode `persist` (Eingabe `id`, `kind`, `source`, `format` ∈ {`svg`,`png`}, `data`, `filename?`,
  `exportDir?`) — schreibt gerendertes SVG/PNG neben die Quelle. Fehler `write_failed`.
- Methode `describe` (Eingabe `exportDir?`) — listet die Chart-Dateien im Export-Verzeichnis.
- Event `saved` (`id`, `kind`, `source`, `directory`, `files`, `wanted`, `download`, `reveal`,
  `title`) — der Server sagt dem Desktop, was geschrieben wurde und was noch fehlt.

Enums sind in den Schemata bewusst **nicht** verwendet (nur `type`/`properties`/`required`/
`additionalProperties`, also genau die Formen aus dem RPC-Doku-Beispiel); die Werte werden im
Handler geprüft und mit klaren Meldungen abgelehnt.

**Datenfluss `serve_*`.** Tool schreibt Quelle → emittiert `saved` → Fenster zeigt Toast, öffnet auf
Wunsch den nativen Speichern-Dialog und rendert das angeforderte SVG/PNG aus derselben Quelle →
schreibt es über `persist` zurück. Beide Reihenfolgen funktionieren, weil das Fenster die Anfrage in
`pending.ts` hält und der Code-Block beim Rendern zusätzlich `completePending` aufruft.

**Datenfluss Export-Buttons.** `CodeBlockAction` liest das SVG aus `registry.ts` (das ist genau das
gerenderte DOM), fällt bei nicht mehr eingehängtem Block auf einen Offscreen-Render zurück und ruft
`ctx.system.save` (SVG), den Main-Prozess (PNG) oder die RPC (Workspace) auf.

---

## 4. Abweichungen und offene Punkte — mit Belegen

### 4.1 `loader: { http: false }` verhindert in Vega 6.4.0 **keinen** Netzwerkzugriff

Vorgabe war „keine externen Netzwerk-Loader (`loader: { http: false }` in Vega)“. Gemessen mit den
gepinnten Versionen ist `http` im Loader die interne HTTP-*Funktion*, nicht ein Schalter:

- `vega-loader@5.1.3`, `src/loader.js`: die Loader-Fabrik liefert
  `{ options, sanitize, load, fileAccess, file, http: httpLoader }` — `http` stammt **nicht** aus den
  Optionen. `load()` ruft `this.http(url, …)`.
- `sanitize()` liest aus den Optionen nur `baseURL`, `mode`, `defaultProtocol`, `target`, `rel`,
  `crossOrigin`. `http: false` wird nirgends ausgewertet.
- Messung (`probe3`, in `selfcheck.mjs` als Fall erhalten):
  `vega.loader({ http: false })` besitzt `typeof loader.http === "function"`, und
  `loader.load("http://127.0.0.1:9/probe")` führt einen echten `fetch` aus (`TypeError: fetch failed`).
- Gegenprobe im echten Chromium (Browser-Harness): erster Versuch mit `loader: { http: false }`
  erzeugte eine Netzwerkanfrage; nach dem Umbau ist `browser.network.list` **leer bis auf die beiden
  `file://`-Ladevorgänge und die Inline-`data:`-URL**.

**Umsetzung:** `vega-embed` akzeptiert statt eines Optionsobjekts ein vollständiges Loader-Objekt —
`isLoader(o)` prüft nur `'load' in o` (`vega-embed/build/embed.js`). Das Plugin baut daher pro Render
`vega.loader({ http: false })` (das geforderte Literal bleibt erhalten), ersetzt `http` durch eine
Funktion, die jede URL außer `data:` ablehnt, und übergibt dieses Objekt als `loader`.
Zusätzlich: Vega protokolliert einen fehlgeschlagenen Datenladevorgang nur als **Warnung** und
rendert trotzdem (`view.runAsync` wirft nicht). Der Offscreen-/Inline-Render sammelt die
abgelehnten URLs und wirft anschließend einen `ChartRenderError` mit Klartext, damit der Nutzer
kein stillschweigend unvollständiges Diagramm sieht.

**Beleg:** `scripts/selfcheck.mjs` (Abschnitt „offline vega loader“) und
`scripts/browser-harness.ts` (Fälle „a real render cannot load remote data“, „an inline data: URL
still renders“).

### 4.2 Mermaid hat keinen DOM-freien Renderer — aber einen DOM-freien Parser

Mermaid ist eine Browser-API (DOMPurify + DOM), und die Aufgabe verbietet jeglichen
Headless-Browser. Gemessen im Node-Prozess des Servers (`mermaid@12.3.0`):

| Eingabe | Ergebnis |
| --- | --- |
| gültiges Diagramm | `mermaid.parse` wirft `DOMPurify.addHook is not a function` (Umgebungsfehler **nach** dem Parse-Vorgang) |
| `flowchart TD\n A[Start --> B` | `Parse error on line 4: … Expecting 'SQE', …` (echte Syntaxmeldung) |
| `this is not a diagram at all` | `No diagram type detected matching given configuration …` |

`mermaid.detectType()` allein funktioniert ohne `initialize()` **nicht** (wirft auch für gültige
Quellen „No diagram type detected“) und wird deshalb nicht verwendet.

**Umsetzung:** `src/validate/mermaid.ts` sondiert den Parser **einmal** beim Plugin-Start mit einem
bekannten gültigen Diagramm:

- Probe gelingt → `checker: "mermaid.parse"`, jede Prüfung ist echt.
- Probe wirft einen Umgebungsfehler (`DOMPurify`, `document/window/navigator is not defined`) →
  `checker: "mermaid.parse (syntax only)"`. Dieser Fehler wird als Sentinel gemerkt: wirft eine
  spätere Prüfung **genau diese Art** Fehler, war die Syntax in Ordnung (Warnung im Ergebnis); jeder
  andere Fehler ist ein Syntaxfehler.
- Probe scheitert anders (Modul nicht ladbar) → `checker: "unavailable"` plus ausdrückliche
  Warnung. Es wird **nie** behauptet, es sei geprüft worden.

**Beleg:** `npm run selfcheck` (Fälle „a valid diagram validates“, „a broken diagram is rejected“,
„the parse error carries a line number“, „an unknown diagram type is rejected“).

**Beobachtete Streuung im echten Server.** Zwei Live-Aufrufe gegen den laufenden OpenCode-Server
meldeten einmal `mermaid.parse (syntax only)` und einmal `mermaid.parse` (vollständig) für dieselbe
Art Quelle — der Server (Bun) verhält sich bei der DOMPurify-Initialisierung also nicht stabil. Genau
deshalb ist der Modus **gemessen** und wird im Tool-Ergebnis benannt, statt fest verdrahtet zu sein:
beide Meldungen sind für ihren Lauf wahr, und die Syntaxprüfung selbst ist in beiden Modi echt
(ein kaputtes Diagramm wird in beiden Fällen mit Zeilennummer abgelehnt).

### 4.3 Vega-Prüfung: was sie wirklich abdeckt

| Prüfung | Ergebnis | Beleg |
| --- | --- | --- |
| Vega-Lite: `compile()` | erkennt ungültige Feldtypen, unbekannte Marks („Cannot read properties of undefined (reading 'filled')“), Pflichtfeld-Fehler | selfcheck „vega-lite compile rejects an invalid field type“ |
| danach `vega.parse()` auf die kompilierte Spezifikation | unbekannte Transform-Typen („Unrecognized transform type“), kaputte Ausdrücke („Expression parse error“), Nicht-Objekte („Input Vega specification must be an object“) | selfcheck „vega.parse rejects an unknown transform/expression/non-object“ |
| **nicht** erkannt | unbekannte **Mark-Typen** in reinem Vega: `vega.parse` löst sie nicht auf | selfcheck „vega.parse does NOT resolve mark types (documented limitation)“ |

`vega-lite@6.5.0` liefert **keine** `warnings` mehr (`compile()` → `{spec, normalized}`); das Plugin
wertet deshalb nur Ausnahmen aus. Die endgültige Autorität bleibt der echte Render im Fenster, wo
Vega die Mark-Typen auflöst und Fehler inline angezeigt werden.

Zusätzlich warnt die Prüfung bei `url`-Werten mit `http(s)`/`ftp`-Schema, weil der Renderer offline
ist (§4.1) — die Meldung nennt die URL und den Ausweg („Inline die Werte in `data.values`“).

### 4.4 Diagramm-Themen pro Chart sind über den `CodeBlock`-Vertrag nicht möglich

`CodeBlockProps` liefert nur `code`, `language` und `session` (Typdefinition
`dist/gui/registries.d.ts`) — **nicht** den vollen Info-String des Fence. Ein `title="…"`-Attribut
erreicht den Renderer also nicht. Konsequenz:

- Das Thema ist eine Plugin-Option (`mermaidTheme`, `auto` folgt `ctx.appearance.mode()`).
- Ein Titel im Fence (` ```mermaid-chart title="Umsatz" `) ist rein kosmetisch für den Markdown-Text.
- Wer ein bestimmtes Thema pro Chart will, nutzt Mermaids eigene Direktive
  `%%{init: {"theme": "forest"}}%%` — die wird vom Renderer respektiert.

### 4.5 PNG-Export braucht den Main-Prozess

`ctx.system.save({ name, content })` nimmt **Text** (Typdefinition `dist/gui/host-apis.d.ts`), ein
PNG ist binär. Umsetzung daher: das Fenster rastert das gerenderte SVG über Canvas zu PNG-Bytes und
übergibt sie base64 an den Main-Prozess, der `dialog.showSaveDialog` zeigt und mit `node:fs/promises`
schreibt (Ipc `inline_charts.files`). Auf der Web-Zielscheibe (`platform === "web"`, kein Main-Teil)
fällt der Export auf einen normalen Browser-Download zurück — das ist die einzige Aktion, die eine
Webseite ohne Dialog darf.

Belegt ist der Rasterer im Browser-Harness („PNG rasterizing produces PNG bytes“: 380×860 px,
~26 KB, Präfix `iVBORw0KGgo`). Der native Dialog selbst ist **nicht** verifiziert (siehe §7).

### 4.6 „Im Browser-Panel öffnen“ hat keine dokumentierte API

Für `file://`-Links gibt es in der GUI-Doku keine offene „öffne im Panel“-Funktion. Konservativ
umgesetzt: `serve_*` liefert die Datei als Markdown-Link (`file://…`) und als `Tool.FileContent`;
ein `LinkHandler` mit **niedrigster** Priorität (1) übernimmt nur Chart-Endungen (`.mmd`, `.svg`,
`.png`, `.vl.json`, `.vg.json`), die kein anderer Handler beansprucht, und zeigt die Datei im
Dateimanager (`ctx.desktop.reveal`) bzw. öffnet sie mit der Standardanwendung
(`ctx.system.openExternal`). Existiert ein App-eigener Handler mit höherer Priorität, gewinnt dieser
— dann öffnet die App die Datei in ihrer eigenen Ansicht. Beides erfüllt „Datei bereitstellen“,
keine Variante ist geraten.

### 4.7 Ein Fehler bei der Validierung lässt den Schritt nicht scheitern

`inline_*` wirft **nicht**, wenn die Quelle ungültig ist, sondern antwortet mit
`metadata.ok = false`, einer Klartextdiagnose und einem ` ```text `-Fence (damit der Renderer die
Quelle nicht als Chart zeichnet). Grund: die Doku stellt einer Tool-Ablehnung „a plain rejection ends
the current step“ gegenüber; ein falsch geschriebenes Diagramm darf die Sitzung nicht beenden. Der
Model sieht denselben Text, den ein Fehler tragen würde.

### 4.8 Interaktivität: was die Bibliotheken liefern und was das Plugin beisteuert

**Vega/Vega-Lite.** Die Interaktion ist Bibliotheksfunktion; das Plugin schaltet sie nur frei. Belege
aus `node_modules/vega-embed/build/embed.js`:

```js
if (opts.tooltip !== false) { … view.tooltip(handler); }        // vega-tooltip nur bei !== false
let { hover } = opts;
if (hover === undefined) { hover = mode === 'vega'; }           // Default: nur für die Vega-Grammatik
if (hover) { const { hoverSet, updateSet } = …; view.hover(hoverSet, updateSet); }
```

Vorher übergab das Plugin `hover: false, tooltip: false` und schaltete damit **beides ab** — inklusive
der Vega-Lite-Tooltips. Jetzt folgen beide Flags der Option `interactive` (Standard `true`), und
Spezifikationen können `tooltip`, `encode.hover`, Auswahl-`params` und
`params: [{ select: "interval", bind: "scales" }]` (Pan/Zoom) nutzen.

**Automatischer Tooltip für einfache Vega-Lite-Charts.** `withAutoTooltip` ergänzt `tooltip: true` am
Mark — Vega-Lites eigene Kurzform für „zeig die kodierten Werte“ — und zwar nur, wenn die
Spezifikation nichts dergleichen verlangt: kein Mehrfach-View (`layer`/`concat`/`facet`/`repeat`),
keine `params`/`selection`, keine `tooltip`-Kodierung, kein vorhandenes `mark.tooltip`. Alles andere
bleibt unangetastet, weil Raten dem Autor widersprechen würde.

**Mermaid.** `render()` liefert laut eigener Typdefinition `{ svg, bindFunctions }`, und Mermaids
eigener Beispielcode macht `element.innerHTML = svg; bindFunctions?.(element)`. Das Plugin ruft
`bind` nach dem Einhängen auf. Die Hover-Hervorhebung ist reines CSS auf Mermaids eigenen Klassen
(`.node`, `.cluster`, `.edgePath`), das einmal pro Fenster in den `head` gelegt und beim Entladen
wieder entfernt wird. `click`-Links bleiben aus, weil das Plugin `securityLevel` auf `strict` hält (§4.9) und das nicht
aufweicht.

**Zoom nur für Mermaid.** Ein CSS-Zoom skaliert das gezeichnete Element; Vega rechnet
Trefferkoordinaten aber über `getScreenCTM()`/`getBoundingClientRect()` des Wurzelelements. Unter einer
CSS-Transformation wären die Koordinaten skaliert, die Szene nicht — Tooltips und Auswahlen würden auf
die falschen Marken zeigen. Für Mermaid (kein eigenes Zoom) nutzt das Plugin deshalb
`Ctrl`/`Cmd` + Mausrad mit Doppelklick-Reset: der Scroller reserviert die gezoomte Größe, damit das
ganze Diagramm erreichbar bleibt. Die reine Rechnung (`clampZoom`, `nextZoom`, `zoomStyles`) ist
DOM-frei und wird im Selfcheck geprüft.



### 4.9 Sicherheitsentscheidungen

- **Mermaid `securityLevel` ist nicht überschreibbar.** Mermaids `%%{init: …}%%`-Direktiven werden
  über die Plugin-Konfiguration gemergt. Eine Quelle aus einem Modell könnte damit
  `securityLevel: "loose"` setzen und die DOMPurify-Bereinigung der Labels abschalten. Das Plugin
  prüft Direktiven vor dem Rendern und **lehnt** eine solche Quelle ab
  (`assertSafeMermaidSource`). Andere Direktiven (z. B. `theme`) bleiben erlaubt.
  Belegt im Harness („mermaid refuses a securityLevel override“, „the securityLevel guard is
  reachable from the window“).
- **Dateinamen** werden auf das letzte Pfadsegment reduziert, von Windows-reservierten Zeichen,
  Steuerzeichen und Gerätenamen (`con`, `nul`, `com1` …) befreit, auf 80 Zeichen gekürzt; zusätzlich
  prüft `assertInside`, dass der Zielpfad im Exportverzeichnis liegt. Belegt im Selfcheck
  (`../../evil` → `evil`, `con` → `_con`, `///` → Fallback).
- **PNG-Daten** werden auf Base64-Zeichen geprüft, bevor `Buffer.from(data, "base64")` läuft.
- **RPC `persist`** verifiziert die Inhalts-ID gegen die Quelle, damit zwei Charts nie dieselbe Datei
  überschreiben.

### 4.9a Design-System (`chart-theme.ts` + `chart.css`)

Zwei Dateien tragen das Aussehen; alles andere liest daraus:

- **`chart-theme.ts`**: `categoryPalette()` (Okabe–Ito hell/dunkel), `vegaConfig()` (transparent, leise
  Grid-Linien, keine Achsen-Domäne, `cornerRadiusEnd`, `strokeCap/Join: round`, Punkt-Transparenz,
  Titel-/Legend-Hierarchie) und `mermaidInit()` (`theme: "base"` + `themeVariables` + `themeCSS`).
  Die Vega-Config wird als `vegaEmbed`-Option übergeben und liegt damit **unter** der Spec-Config —
  Autoren behalten Vorrang.
- **`chart.css`**: Tokens (`--chart-radius`, `--chart-shadow`, `--chart-c1…c8`, `--chart-duration`),
  Karte, Tooltip (`#vg-tooltip-element`, Blur + Schatten), Steuerungspanel, Fehlerkarte, Keyframes.

**Zwei Befunde aus der Messung** (beide im Harness abgesichert):

1. Ein CSS-`transform` auf Mermaid-Knoten (`.node`) überschreibt Mermaids Positions-Attribut
   `transform="translate(x,y)"`; damit landen alle Knoten übereinander im Ursprung — im Chat war nur
   ein Knoten sichtbar. Mermaid wird deshalb **als ganzes SVG** eingeblendet (`chart-fade`), nie
   knotenweise animiert.
2. `flowchart.htmlLabels: false`: HTML-Labels in `foreignObject` hängen an einer `getBBox`-Messung;
   SVG-Text labels werden vom Renderer selbst gesetzt und sind in einer virtualisierten Timeline
   robuster.

Harness: „the card carries the design tokens“, „an animated Mermaid diagram is visible after the
animation“ (Knoten-Opacity 1 nach der Animation), „the stylesheet carries tokens, card, motion and
reduced motion“.

### 4.10 Wo gezeichnet wird: Reasoning, Duplikate, Breite

Drei Beobachtungen aus dem laufenden Betrieb, jede mit einer Entscheidung:

**1. Reasoning wird nicht gezeichnet.** Der Desktop rendert Markdown auch in der Reasoning-Part, also
lief dort ein vollständiger Mermaid-/Vega-Render — während der Denktext noch streamt, und in einem
Bereich, den der Leser später zuklappt. Die Part ist im Renderer-CSS als
`[data-component="reasoning-part"]` adressiert (gemessen im ausgelieferten
`out/renderer/assets/main-*.css` der Desktop-App). `src/gui/placement.ts` liest genau dieses Attribut
über `closest()`; ein Block dort zeigt statt des Charts eine Zeile
(„Diagramme werden in der Antwort gezeichnet, nicht im Reasoning.“). Antwort und Tool-Ergebnis sind
nicht betroffen. Fehlt das Attribut (andere Oberfläche, Test-DOM), wird normal gezeichnet — ein
Fehlalarm würde ein echtes Chart verstecken, ein verpasster Reasoning-Block kostet nur Zeit.

**2. Ein Chart wird einmal gezeichnet — in der Antwort, nicht im Tool-Ergebnis.** Zwei Messungen im
ausgelieferten Renderer der Desktop-App (`out/renderer/assets/main-*.css`):

- Ein Tool-Ergebnis rendert in `<div data-component="tool-output" data-scrollable>` und die Regel
  `[data-component=tool-output][data-scrollable]{height:auto;max-height:240px;overflow-y:auto}`
  begrenzt es auf **240 px** — mit `scrollbar-width:none`, also einer *unsichtbaren* Scrollleiste.
  Ein Chart ist höher (der Harness misst 342 px für ein einfaches Balkendiagramm), wäre also
  abgeschnitten, ohne dass man es merkt.
- Ein Tool-Ergebnis steckt außerdem in einem `collapsible` (aufklappbar) — ein Chart dort ist einen
  Klick entfernt.

Konsequenz: `inline_*` gibt **keinen** Fence mehr zurück, sondern einen kurzen Satz mit dem exakten
Sprach-Tag („Draw it in your answer as exactly one fenced block whose language tag is
`mermaid-chart`…“). Die Antwort hat keine Höhenbegrenzung, und Text davor/danach ist genau die
Struktur, die ein Chart braucht. Preis: das Modell schreibt die Quelle selbst noch einmal, und die
Server-Prüfung gilt für die Quelle, die es *dem Tool* gegeben hat. Dafür gibt es genau einen Render
statt zwei, und der sichtbare Chart ist der, den die Prüfung abgesegnet hat, solange das Modell den
Block unverändert übernimmt (die Tool-Antwort sagt das ausdrücklich).

**3. Ein Chart füllt seinen Block.** Ohne `width` zeichnet Vega-Lite in seiner Standardbreite; im
Harness war das gemessene SVG **84 px** breit (§5.2). `withContainerWidth()` setzt für eine
**einteilige** Vega-Lite-Spezifikation ohne eigenes `width`/`autosize` jetzt
`width: "container"` + `autosize: {type: "fit-x", contains: "padding"}`. Mit dem gepinnten Compiler
gemessen ergibt das
`{"name":"width","init":"isFinite(containerSize()[0]) ? containerSize()[0] : 300"}` mit
`window:resize` **und** `container:resize` — das Chart folgt also auch einem Resize von Fenster oder
Seitenleiste. Nicht angefasst werden: reines Vega, Multi-View-Spezifikationen (`layer`, `concat`,
`facet`, `repeat`, `spec`) und Spezifikationen, die `width`/`autosize` selbst setzen. Ist der Block
nicht messbar (< 160 px, z. B. ausgeblendet), wird mit 600 px gezeichnet statt mit 0.

Zusätzlich merkt sich `src/gui/registry.ts` das Aussehen (`mermaidTheme` + hell/dunkel) eines
gezeichneten Charts: ein erneuter Mount desselben Quelltextes (Sitzungswechsel) setzt ein
Mermaid-SVG aus dem Cache ein, und `serve_*` exportiert das bereits gezeichnete SVG statt ein zweites
Mal zu rendern.

---

## 5. Verifikation

Alle Befehle laufen im Plugin-Ordner.

| Befehl | Prüft | Ergebnis (16.11.2026) |
| --- | --- | --- |
| `npm run typecheck` | `tsc --noEmit` über `src` und `scripts` (strict, `verbatimModuleSyntax`, `noUnusedLocals`) | keine Fehler |
| `npm run build` | Vite-Preset `@opencode/plugin/gui/vite`; ein einziges CJS-Bundle, Dynamic Imports inline, Shared Modules external | `dist/gui-experimental.cjs`, ~6,1 MB |
| `npm run selfcheck` | **153** Prüfungen: Versionen, alle vier Tools gegen einen Stub-Kontext, RPC-Handler, Parser-Verhalten (inkl. Quoting-Hinweis), Offline-Loader, Zoom-Rechnung, Tooltip-Ergänzung, Objekt-`spec`, Helfer, 24 Rezepte in `docs/rezepte.md`, Bundle-Inspektion | **153/153 bestanden** |
| `npm run selfcheck` mit `SELFCHECK_DOC_DIRS` | zusätzlich **jeder** Codeblock in der Skill-Dokumentation (Mermaid-Typenliste, Vega-Lite-Muster) | **171/171 bestanden** |
| `npm run harness` + Browser | **33** Prüfungen in echtem Chromium: Mermaid-Render, Fehlerfälle, `bindFunctions`, Hover-CSS, Vega-Render, Tooltip-Pfad, Blockbreite (gemessen: Block 700 px → SVG 700 px), Reasoning-Erkennung, Offline-Ablehnung, Inline-`data:`, PNG-Rasterung, Offscreen-Render | **33/33 bestanden** |

Was der Selfcheck unter anderem **misst** (nicht nur behauptet):

- Alle vier Tools sind registriert. `inline_*` nennen das exakte Sprach-Tag (`mermaid-chart`,
  `vega-chart`), halten den Block aber aus dem Tool-Ergebnis heraus (§4.10.2); bei Ablehnung kommt die
  Quelle in einem ` ```text `-Fence zurück, damit das Modell sie an der genannten Zeile korrigieren
  kann.
- `serve_mermaid` schreibt genau zwei Dateien, die `.mmd` enthält zeichengleich die Quelle, das
  `saved`-Event ist JSON-serialisierbar und fordert `wanted: "svg"`.
- `serve_vega` mit `filename: "../../evil name"` schreibt eine Datei **innerhalb** des
  Exportverzeichnisses.
- `persist` schreibt genau die Bytes zurück, die der Desktop gerendert hat; falsche
  Inhalts-ID und Nicht-Base64-PNG werden als `write_failed` abgelehnt.
- `setup` gibt eine Cleanup-Funktion zurück, die beide Registrierungen (`tool.transform`,
  `rpc.register`) verwirft.
- Das GUI-Bundle enthält `require("@opencode/plugin/gui")`, `require("@opencode/plugin/rpc")`,
  `require("solid-js")`, `require("effect")`, `require("electron")` und **kein**
  `require("mermaid"|"vega"|"vega-lite"|"vega-embed")`, keine überlebende `import()`-Anweisung,
  keine CDN-Hostnamen und genau eine `.cjs`-Datei.

### 5.2 Interaktivität, gemessen

Der Tooltip-Pfad wurde in echtem Chromium über Vegas eigene Mechanik geprüft, nicht über geratene
DOM-Events: Der Harness läuft den Szenengraphen ab, holt das echte Mark-Item und ruft damit
`view._handler.handleTooltip(…)` auf — genau den Code, den Vega beim Hovern ausführt. Ergebnis:
`item tooltip {"a":"x","b":"3"} → box "axb3" (visible: true)`, d. h. der Wert kommt beim Mark an, der
Handler läuft und vega-tooltip rendert eine sichtbare Box mit den Werten.

**Warum das synthetische Hovern vorher „leer“ aussah** (dokumentiert, weil es sonst wie ein Fehler
aussieht): Vega löst das Item unter dem Zeiger über `getScreenCTM()`/`getBoundingClientRect()` neu auf
(`resolveItem` → `Marks[type].tip(items, p)`). Im Harness war das gezeigte SVG nur **84 px breit**,
während die Testkoordinaten mitten in der Seite lagen — der Zeiger traf also kein Mark, und
`handleTooltip` lief mit `value = null`, was vega-tooltip korrekt als „verbergen“ umsetzt (das Element
blieb ohne `visible`-Klasse). Für den Test wird das Chart jetzt mit fester Breite gemountet und der
Item-Pfad direkt gefahren; die Bedingung „Zeiger trifft Mark“ gehört in die Anwendung, nicht in den
Test. (Die 84 px waren zugleich der Befund hinter §4.10.3: ein Inline-Chart bekam keine Breite.
Seitdem misst der Harness zusätzlich „an inline chart fills its block“ —
Block 700 px → SVG **700×342 px**.)

Die Belegdateien liegen im Projekt: `docs/example-mermaid.svg` und `docs/example-vega-lite.svg`
wurden von genau diesem Rendering-Code in Chromium erzeugt und über den Download-Pfad des
Desktops zurückgeholt.

### 5.1 Live-Verifikation im laufenden OpenCode (16.11.2026)

Nach dem Verschieben in das globale Plugin-Verzeichnis
`~/.config/opencode/plugins/opencode-inline-charts` hat der laufende OpenCode-Dienst das Plugin
selbst geladen. Belege:

- Log `~/.local/share/opencode/log/opencode.log`:
  `msg="loading plugin" id="~/.config/opencode\plugins\opencode-inline-charts"`,
  dazu Watcher auf genau die Teile des Plugins: `src/index.ts` und seine relativen Importe
  (`detect.ts`, `export.ts`, `hash.ts`, `naming.ts`, `options.ts`, `rpc.ts`, `text.ts`, `versions.ts`,
  `validate/mermaid.ts`, `validate/vega.ts`) sowie `dist/gui-experimental.cjs`. Dass der GUI-Bundle
  mitgewacht wird, ist der Nachweis, dass auch der `./gui-experimental`-Teil aufgelöst wurde.
- Der Tool-Katalog der Sitzung enthielt danach `inline_mermaid`, `inline_vega`, `serve_mermaid` und
  `serve_vega` — genau die vier IDs aus Abschnitt 3, ohne Umbenennung.
- Aufrufe gegen den echten Server:

| Aufruf | Ergebnis |
| --- | --- |
| `inline_mermaid` mit gültigem Flowchart | `Mermaid chart checked with mermaid.parse (syntax only).` + Warnung über die fehlende DOM-Bereinigung + `Draw it in your answer as exactly one fenced block whose language tag is \`mermaid-chart\` …` (Stand nach §4.10.2; vorher kam hier der Fence zurück) |
| `inline_mermaid` mit `A[Anfang --> B` | Ablehnung mit `Error: (line 3) Parse error on line 3: … Expecting 'SQE' …` und ` ```text `-Fence |
| `inline_mermaid` mit `A[Text (x)]` | Ablehnung plus Hinweis `Quote label text that contains punctuation: A["Text (example)"] …` |
| `inline_vega` mit Vega-Lite (Objekt in `spec`) | `Vega-Lite chart checked with vega-lite compile + vega parse.` + dieselbe Zeichenanweisung für `vega-chart` |
| `serve_mermaid` mit `exportDir` in Temp, `download: false` | schreibt `plugin-smoke-test.mmd` (143 B) und `plugin-smoke-test.meta.json` (426 B); das Sidecar enthält Inhalts-ID, angefordertes Format und die gepinnten Versionen |

Damit ist der Server-Teil **im Zielsystem** verifiziert: Discovery, Registrierung, Validierung,
Zeichenanweisung, Dateischreiben und Sidecar.

---

## 6. Offline-Garantie

1. `mermaid`, `vega`, `vega-lite` und `vega-embed` sind vollständig in
   `dist/gui-experimental.cjs` eingebündelt (kein `require`, kein Chunk, kein CDN).
2. Kein `import()` überlebt den Build; der Desktop lädt nur eine Datei.
3. Vegas Loader lehnt jede URL außer `data:` ab (siehe §4.1), gemessen auf Netzwerkebene.
4. Mermaid rendert vollständig lokal; Schriften werden nicht nachgeladen (kein `@font-face`-Import).
5. Der Server-Teil liest nur lokale Dateien und lädt nichts nach.

Der Browser-Harness belegt Punkt 3 mit `browser.network.list`: nach einem vollständigen Durchlauf
existieren ausschließlich die beiden `file://`-Ladevorgänge der Seite selbst und eine
`data:`-URL der PNG-Rasterung.

---

## 7. Was **nicht** verifiziert ist

Ehrlichkeit über die Grenzen dieser Lieferung:

- **Die Desktop-Oberfläche selbst ist nicht visuell verifiziert.** Der Server-Teil läuft live im
  Zielsystem (§5.1), und der GUI-Teil wird vom Server aufgelöst und überwacht (Log), aber es gibt
  hier keinen OpenCode-Desktop, in dem man ein Chart *anschauen* könnte. Verifiziert sind daher:
  Build, Exports, Single-File-Regel, Server-Verhalten live im echten OpenCode, Rendering in echtem
  Chromium (Harness). Nicht verifiziert sind: das Erscheinungsbild im Timeline-Layout, das
  Ein-/Ausblenden der `CodeBlockAction`-Buttons, der native Speichern-Dialog, der Ipc-Rundlauf zum
  Main-Prozess und die Auslieferung des `saved`-Events an ein Fenster.
- **Der RPC-Event-Weg ist nur indirekt geprüft.** Der Selfcheck ruft den `persist`-Handler direkt auf
  und prüft, dass `saved` emittiert wird; ob ein Desktop-Fenster das Event erhält, ist offen (siehe
  den nächsten Punkt).
- **RPC-Event-Abos überleben keinen Server-Neustart.** `ctx.client` wechselt laut Doku nach einem
  Neustart des Servers; das Abo in `saved-events.ts` hängt am Client zum Zeitpunkt des `setup`.
  Deshalb ist der Tool-Ergebnis-Text selbst vollständig (Pfade, Inline-Chart, Buttons) und das
  Fenster braucht das Event nicht, um nützlich zu sein.
- **Mehrere Fenster** reagieren jeweils auf `saved` (kein fensterübergreifendes Dedup möglich). Bei
  einer Instanz mit einem Fenster ist das irrelevant; dokumentiert.
- **Bundlegröße.** 6,1 MB (1,79 MB gzip) pro Fenster, weil alle vier Bibliotheken eingebündelt sind.
  Mit `inlineDynamicImports` hoisted Rollup die Modulkörper in die eine Datei; Mermaids eigene
  Diagramm-Imports laufen also beim Laden der Datei. Das ist der Preis der Ein-Datei-Regel und wurde
  bewusst akzeptiert (die Doku verbietet einen zweiten Chunk).
- **Node-Altersgrenze.** `vega-lite`/`mermaid` verlangen Node ≥ 22 bzw. ≥ 22.12. Läuft der
  OpenCode-Server auf Bun (Normalfall), ist das irrelevant; unter einem sehr alten Node schlägt das
  Laden der Server-Abhängigkeiten fehl. `npm install` warnt dann bereits.

---

## 8. Ressourcen und Aufräumen

- Server: `setup` gibt eine Cleanup-Funktion zurück, die `toolRegistration.dispose()` und
  `rpcRegistration.dispose()` awaited. Beide sind idempotent.
- GUI-Fenster: `setup` sammelt alle `ctx.add(...)`-Rückgaben und das RPC-Abo und ruft sie in seiner
  Cleanup-Funktion; der Host entzieht ohnehin alles beim Stoppen des Plugins.
- `ChartBlock`: `createEffect` + `onCleanup` geben den Vega-View frei (`finalize`, idempotent) und
  entfernen den Registry-Eintrag. Die Registry ist auf 48 Einträge begrenzt (LRU).
- `rasterizeSvg`: Offscreen-Container werden in `finally` entfernt; Dimensionen sind auf 16 Mio.
  Pixel begrenzt.
- `serve_*` gibt es keine Hintergrundarbeit: jeder Tool-Aufruf endet, bevor `execute` auflöst.

---

## 9. Model-facing Dokumentation

Damit **jedes** Modell in **jeder** Sitzung weiß, dass es Diagramme zeichnen kann (statt Text und
ASCII), gibt es drei Ebenen. Alle drei sind auf dieser Maschine eingerichtet und geprüft.

### 9.1 Instruction (immer im Kontext)

- Datei: `~/.config/opencode/instructions/inline-charts.md`
- Eingetragen im `instructions`-Array der globalen `opencode.json` (Sicherung:
  `opencode.json.bak-vor-inline-charts`).
- Inhalt: die vier Tool-Namen mit ihren Eingaben, **„inline = im Chat eingebettet“**, die
  Zeichenreihenfolge aus §4.10 (prüfen → Block in der Antwort, nicht im Reasoning, nicht im
  Tool-Ergebnis), die gepinnten Versionen mit Prüfdatum, die harten Regeln in Kurzform, Verweise auf
  Skill und Rezepte.
- Nachweis: Der laufende Dienst hat die Datei unmittelbar nach dem Speichern übernommen (Meldung
  „New instructions apply from: …\instructions\inline-charts.md“ im Sitzungskontext).

### 9.2 Skill (bei Bedarf geladen)

- Ordner: `~/.config/opencode/skills/inline-charts/` → ID **`inline-charts`** (Pfad bestimmt die ID).
- `SKILL.md` – Ablauf, Werkzeugwahl, Design-Kurzfassung, Kernrezepte beider Systeme, Interaktivität,
  Fehlerbehandlung, Export.
- `references/design.md` – vollständige Design- und Stilregeln (Titel, Achsen, Farben, Formate,
  Diagrammwahl, Layout, Mermaid-Ästhetik, Barrierefreiheit, Anti-Patterns, Checkliste).
- `references/vega-lite-muster.md` – Kanäle, Datentypen, Aggregate, Transformationen, Formate,
  Skalen, `params`-Auswahlen, 12 geprüfte Muster.
- `references/mermaid-typen.md` – die **gemessene** Typenliste, kleinste Beispiele, Stolperfallen.
- Die Beschreibung des Skills enthält die Auslöser („Diagramm, Chart, Grafik, Visualisierung“), damit
  Modelle ihn finden; der Hinweis erscheint ab dem nächsten Schritt in ihrer Skill-Liste.

### 9.3 Geprüfte Rezepte

- `docs/rezepte.md` im Plugin: 24 vollständige Rezepte (9 Mermaid, 15 Vega-Lite).
- Der Selfcheck extrahiert **jeden** Block und validiert ihn mit Mermaids Parser bzw.
  `vega-lite.compile` + `vega.parse`. Mit `SELFCHECK_DOC_DIRS` werden zusätzlich alle Markdown-Dateien
  weiterer Ordner geprüft — auf dieser Maschine der Skill-Ordner. Ergebnis: 171/171, also **kein
  einziges Dokumentationsbeispiel ist ungeprüft**.

### 9.4 Mermaid-Diagrammtypen: gemessen, nicht geraten

`scripts/mermaid-types.mjs` (`npm run mermaid:types`) prüft jedes Kandidaten-Schlüsselwort mit
Mermaids Parser. Mermaid meldet für unbekannte Typen „No diagram type detected matching given
configuration“; jedes andere Ergebnis — erfolgreicher Parse **oder** Syntaxfehler im Rumpf — beweist,
dass der Typ existiert. Ergebnis für mermaid 12.3.0 (16.11.2026):

- **35 anerkannte Typen**: `flowchart`, `graph`, `sequenceDiagram`, `classDiagram`,
  `classDiagram-v2`, `stateDiagram`, `stateDiagram-v2`, `erDiagram`, `journey`, `gantt`, `pie`,
  `quadrantChart`, `requirementDiagram`, `gitGraph`, `info`, `C4Context`, `C4Container`,
  `C4Component`, `C4Dynamic`, `C4Deployment`, `mindmap`, `timeline`, `sankey-beta`, `xychart-beta`,
  `block-beta`, `packet-beta`, `kanban`, `architecture-beta`, `radar-beta`, `treemap-beta`,
  `venn-beta`, `wardley-beta`, `cynefin-beta`, `ishikawa`, `eventmodeling`.
- **9 nicht erreichbar**: `zenuml`, `treeView`, `usecase`, `swimlanes`, `agentflow`, `railroad`,
  `railroad-ebnf`, `railroad-abnf`, `railroad-peg`. Die Module liegen im Paket
  (`dist/diagrams/…`), aber ein Diagramm mit diesem Anfangswort wird nicht erkannt. Die Doku nennt
  deshalb ausdrücklich Ersatztypen — statt zu behaupten, Mermaid könne „alles“.



### 9.5 Frontend-Design-Skill: integriert, mit benannter Grenze

Die Haltung der `frontend-design`-Skill („design lead at a small studio“, „this client has already
rejected proposals that felt templated“) ist auf Datenvisualisierung übertragen und in die
Chart-Dokumentation **eingebaut** — nicht angehängt:

| Ort | Was übernommen wurde |
| --- | --- |
| `references/haltung.md` (neu) | Vollständige Übertragung: Subjekt/Auftrag, „das Chart ist eine These“, Struktur ist Information, ein Signaturelement („einen Accessoire entfernen“), Text als Gestaltungsmaterial, Bewegung, Komplexität zur Absicht, Fehler-/Leerzustände als Führung, Selbstkritik mit Übertragbarkeitstest, die drei Standard-Looks (Bibliotheks-Ruhestand, Dark-Dashboard, Regenbogen-Dashboard), Notizen für Kohärenz im Projekt |
| `references/design.md` (überarbeitet) | Titel als These (§ 2), neuer Abschnitt „Text im Chart“ (§ 3), Signaturelement-Techniken (§ 9), Bewegung inkl. reduzierter Bewegung (§ 11), Qualitätsniveau ohne Ankündigung (§ 12), Anti-Patterns um die drei Chart-Standardlooks und die KPI-Karte erweitert (§ 13), Checkliste auf 11 Punkte inkl. Übertragbarkeitstest (§ 14) |
| `references/vega-lite-muster.md` § 5 (neu) | Drei geprüfte Techniken fürs Betonen: eine Serie hervorheben (Rest `#c8c8c8`), Referenzlinie mit Bedeutung, direkte Beschriftung statt Legende |
| `SKILL.md` § 0 (neu) | Haltung und die fünf Vorentscheidungen vor dem Schreiben |
| Instruction-Datei | Regeln 3, 4, 6, 12, 14 und 15 ergänzt: Signaturelement, Titel als These, Text aus Nutzersicht, keine erfundene Animation, Selbstkritik, kein KPI-Default |
| Code | `@media (prefers-reduced-motion: reduce)` nimmt die einzige Übergangszeit des Plugins (120 ms Hover im Mermaid-CSS) heraus — „build to a quality floor without announcing it“ |

**Was bewusst nicht übernommen wurde** — und warum:

1. **„Distinctive, opinionated, avoid templated defaults“** gilt für **Farbe, Struktur, Text und
   Signaturelement**, nicht für die Kodierung. Sortierung, Nullbasis bei Balken, eine Aussage pro
   Chart, höchstens ~7 Kategorien, keine 3D-/Glow-Effekte und Farbe nie als einziger Träger bleiben
   Pflicht: ein unkonventionelles, aber falsch lesbares Chart ist ein Fehler, kein Design. Diese
   Grenze steht ausdrücklich in `haltung.md` § 2 und wird in `design.md` zitiert.
2. **Eigene Schriften und Hintergründe** kommen nicht in Frage: das Chart ist Gast in der
   Chat-Oberfläche und folgt deren Theme und Typografie. Die UI-Skill verlangt selbst Kohärenz mit
   der Umgebung („the vocabulary of an interface is the signposting“, Qualitätsniveau); ein eigenes
   Display-Gesicht im Chat wäre der Bruch, nicht die Gestaltung. „Typografie trägt die Persönlichkeit“
   wird deshalb als **Hierarchie und Zurückhaltung** umgesetzt (kurze Titel, direkte Beschriftung,
   Einheiten, keine Großschreibung), nicht als Schriftimport.
3. **Die KPI-Karte wird nicht verboten, aber entthront**: die UI-Skill nennt „big number + small label
   + gradient accent“ ausdrücklich als Template-Antwort — sie bleibt erlaubt, wenn sie wirklich die
   beste Form ist (`haltung.md` § 3).
4. **`click`-Links und `securityLevel`-Direktiven** bleiben gesperrt (§ 4.9), auch wenn „interaktive
   Momente“ zur Haltung passen: Sicherheit gewinnt.

**Verifikation.** Die neuen Muster werden vom Selfcheck mitgeprüft (drei zusätzliche Vega-Lite-Muster
mit `vega-lite compile + vega parse`), die reduced-motion-Auflage in der CSS-Konstante wird im
Selfcheck **und** im Browser-Harness geprüft. Stand: **175/175** mit eingelesener Skill-Dokumentation.



## 10. Reproduktion

```bash
cd ~/.config/opencode\plugins\opencode-inline-charts
npm install                 # benötigt einmalig `npm install-scripts approve esbuild`
npm run typecheck
npm run build               # erzeugt dist/gui-experimental.cjs
npm run selfcheck           # schreibt nur in den Temp-Ordner
npm run harness             # .harness/index.html für einen echten Browser
npm run mermaid:types       # Liste der Diagrammtypen des gepinnten Mermaid neu messen
```

Dokumentations-Beispiele mitprüfen (Ordner mit Markdown-Dateien, `;`-getrennt):

```powershell
$env:SELFCHECK_DOC_DIRS="~/.config/opencode\skills\inline-charts"
npm run selfcheck
```

**Installationsort.** Das Plugin liegt im globalen Plugin-Verzeichnis
`~/.config/opencode/plugins/opencode-inline-charts` und wird dort automatisch entdeckt — ein Eintrag
in `opencode.json` ist dafür nicht nötig. Nur für eigene Optionswerte ist ein Eintrag sinnvoll
(Vorlage in `examples/opencode.jsonc`, Pfad relativ zur Config-Datei):

```jsonc
{
  "plugins": [{ "package": "./plugins/opencode-inline-charts", "options": { "exportDir": ".opencode/charts" } }]
}
```

`src/*.ts` lädt der Server als TypeScript; `dist/gui-experimental.cjs` ist der vorgebaute GUI-Teil und
muss nach Änderungen an `src/gui/**` neu gebaut werden.
