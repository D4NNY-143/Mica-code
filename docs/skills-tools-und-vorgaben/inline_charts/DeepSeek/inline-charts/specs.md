# inline-charts — verbindliche Spezifikation

Paketname: `@local/inline-charts` (ein Paket, Host-Hälfte + Client-Hälfte)
Stand: 2026-11-16
Zielinstallation: DeepSeek Harness (DSH) **0.2.2-rc.3**, Desktop-Profil

Diese Datei ist die einzige Quelle der Wahrheit. Code wird nur gemäß dieser Datei
geschrieben; jede Abweichung wird zuerst hier eingetragen (Abschnitt 9).

---

## 1. Harness-Schnittstelle (Phase 0)

Alle Aussagen hier sind aus der installierten Version **gelesen**, nicht geraten.
Quellen (jeweils in der laufenden Installation):

| Fakt | Quelle |
|---|---|
| `defineTool`, `parameters`, `output.schema`, `output.render`, `output.presentationMeta`, `execute` | `@deepseek-ai/dsh/docs/cookbook/adding-a-tool.md` |
| Plugin-Form (`apply`, `inject`, `Config`), absolute Pfade, `cordis.yml`-Insert | `@deepseek-ai/dsh/docs/user/develop/basic/index.md` |
| Bundle-Manifest `dsh.bundle.patch`, Export-Formen, Locale/Icon/Detail-Pflichten | `@deepseek-ai/dsh-agent-preset/skills/dsh-doc/references/host-plugin.md` |
| Client-Hälfte: `dsh.client`, `./client`, Lazy-CJS-Modultabelle, `/plugins`-Route, Paket-Assets | `@deepseek-ai/dsh/docs/subsystems/client-modules.md`, `@deepseek-ai/dsh-client-modules/README.md` |
| Tool-Karte: Slot `tool.call.toolview`, Owner-Props, Wire-Werte | `@deepseek-ai/dsh-client-ui-tool/README.md` + `src/client/contract/slots.ts` |
| Block-/Ergebnis-Typen | `@deepseek-ai/dsh-client-ui-conversation/src/client/contract/records.ts` |
| Argument-Reader | `@deepseek-ai/dsh-util-values/src/partial-json.ts` (`PartialArguments`) |
| `present`-Vertrag | `@deepseek-ai/dsh-tool-present/README.md`, `@deepseek-ai/dsh/docs/tool-catalog.md` |
| Webserver-Routen, `getOrigin()` | `@deepseek-ai/dsh-host-webserver/README.md` |
| `securityLevel`, `tools/pre-execute`, `guard` | `@deepseek-ai/dsh/docs/tool-execution-pipeline.md`, `adding-a-tool.md` |

### 1.1 Wie sieht ein Client-Plugin aus?

- Ein **einziges npm-Paket** trägt beide Hälften. `package.json` deklariert
  `dsh.bundle.patch` (Host-Bundle) **und** `dsh.client`
  (`platform: 'web'`, optional `inject`, optional `immediately`).
- Exporte: `"."` → Host-Hälfte, `"./client"` → **gebautes** Browser-Bundle.
- `cordis.patch.yml` fügt die Host-Zeile ein:

  ```yaml
  - insert:
      - id: inline-charts
        name: '@local/inline-charts'
        config: { ... }
  ```

- Die Host-Zeile lädt `"."` über den Loader; existiert eine Client-Hälfte, wird
  dasselbe Paket zusätzlich als Browser-Modulzeile in `window.__DSH_BOOT__`
  aufgenommen und über `/plugins/...` ausgeliefert.
- **Es gibt keinen Build-Schritt zur Laufzeit.** Das Browser-Bundle muss als
  Datei vorliegen (hier: `lib/client.js`), sonst schlägt die Aktivierung laut fehl
  („missing bundle“ → eine Build-Anweisung).
- Start (Quell-Checkout): `pnpm dsh web --patch ./inline-charts/cordis.yml`.
  In der **Desktop-Installation gibt es kein `pnpm dsh`** (kein Checkout); dort
  wird das Verzeichnis über **Plugins → Add plugin** (bzw. `plugin_manager
  install_bundle` mit absolutem Pfad) installiert und die Seite neu geladen.

### 1.2 Wie bekommt der Client Argumente und Ergebnis, und wie rendert er eine Karte?

- Der Client registriert sich im **keyed** Slot `tool.call.toolview` mit
  `key: '<wire tool name>'`:

  ```js
  ctx.slots.inject('tool.call.toolview', () => ctx.slots.register({
    name: 'tool.call.toolview', key: 'inline_mermaid',
  }, InlineMermaidCard))
  ```

- Der Owner liefert `ToolCallOwnerProps`: `callId`, `toolName`, `cwd`, `home`,
  `openFile`, `loadImage`, `inspect` plus die Stufen-Diskriminante:
  - `{ phase: 'preparing', block: PreparingToolCall }` — Argumente evtl. unvollständig
  - `{ phase: 'start', block: StartedToolCall }` — `block.argsRaw` vollständig
  - `{ phase: 'result', block: ToolResultNode }` — `kind: 'tool-result'`,
    `content: ContentBlock[]`, `isError`, `error?`, `meta?`, `call: { name, argsRaw } | null`
- Argumente liest man **über den Block**, total und ohne Wurf. **Wichtig:** Der
  gelieferte `PartialArguments`-Reader antwortet auf `value(key)` nur für
  **Nicht-Strings** (`dsh-util-values/src/partial-json.ts`): Für `code`, `title`,
  `theme` ist `value(key)` immer `undefined`, gelesen wird mit `text(key)`.
  `spec` kann Objekt **oder** JSON-String sein; die Karte versucht zuerst das
  Objekt und fällt sonst auf `text(key)` plus `JSON.parse` zurück.
  In `preparing` kann jeder Reader `undefined` liefern.
- Das kanonische Ergebnis liegt als JSON-Text im Ergebnis-Content
  (`content[0].text` bei `type: 'text'`); es ist derselbe Wert wie
  `output.schema`. Zusätzliche Kartenfakten können über
  `output.presentationMeta(args, value)` nach `result.meta` wandern. Der
  Projizierer läuft durch `snapshotJsonValue`, das **`undefined` verwirft**: Ein
  einziges `undefined`-Feld lässt den ganzen Aufruf mit
  `output.presentationMeta returned non-lossless JSON` scheitern. Jedes Feld muss
  deshalb ein lossless-JSON-Wert sein; fehlende Angaben werden zu `null`
  (siehe Abschnitt 3.0).
- Die Karte wird als React-Element ohne JSX gebaut (`React.createElement`), weil
  handgeschriebenes Client-Bundle keine JSX-Transformation durchläuft.
- Ressourcen (Styles, Listener) werden in `apply`/`ctx.effect` registriert und
  über den zurückgegebenen Disposer aufgeräumt.

### 1.3 Wie werden Dateien geliefert, die der Nutzer öffnen kann (`present`-Vertrag)?

- `present` deklariert **existierende, reguläre Dateien** als Deliverables.
  Relative Pfade werden gegen das Session-Arbeitsverzeichnis aufgelöst,
  absolute Pfade werden wörtlich gespeichert. Verzeichnisse, fehlende Dateien und
  symbolische Endlinks scheitern mit `FsError`.
- `present` ist ein **eigenes Tool** und wird vom Modell aufgerufen — nicht vom
  Plugin. Das Plugin kann es nicht programmatisch auslösen.
- Konsequenz für `serve_*`: Das Tool gibt den **absoluten Pfad** im kanonischen
  Wert zurück und weist im Modelltext an, die Datei mit `present` zu übergeben.
  Beschreibungstext von `serve_*` nennt diesen Folgeschritt explizit.

### 1.4 Bundler- und Kompatibilitätsgrenzen des Browser-Teils

- Die Modultabelle ist **Lazy-CJS**. Ein Bundle registriert nur eine Factory
  (`window.__ModuleLoader__.load({ id, factory })`); `factory(require)` liefert
  die Exporte. `require` kennt **nur** die Plattform-Tabelle (`react`,
  `react/jsx-runtime`, …) und deklarierte dynamische Zeilen — ein `require` auf
  `mermaid` würde zur Laufzeit werfen.
- **Deshalb wird kein Drittanbieter-Paket per `require`/`import` geladen.** Die
  Vendor-Bundles reisen als Base64-String **innerhalb** von `lib/client.js` und
  werden im Browser einmalig dekodiert und in einem Funktionsscope ausgeführt
  (Abschnitt 4). Das ist konsistent mit dem Client-Bundle selbst, das als
  klassisches `<script>` daherkommt und `new Function` zulässt.
- `<script>`-Elemente für Bundles werden von einer Basis-URL der Seite aufgelöst
  (die Web-Oberfläche setzt `<base href="./">`). Absolute Pfade sind deshalb
  verboten; alle Pfadangaben in diesem Plugin sind relativ zum Dokument bzw.
  relativ zum Paket.
- Kein CDN, kein `import()`, kein Worker, kein `<iframe>`, kein zweiter
  React-Baum, kein Zugriff auf fremdes DOM.
- Zielplattform: die im Desktop mitgelieferte Electron-Chromium-Version →
  ES2022 als Bundler-Ziel ist zulässig (kein Top-Level-`await`).

---

## 2. Architektur und Verzeichnisstruktur

Ein Paket, zwei Hälften:

```
inline-charts/
├── specs.md                     ← diese Datei (verbindlich)
├── README.md                    ← Eintrag in cordis.yml, Config, Beispiele
├── package.json                 ← dsh.bundle.patch + dsh.client + gepinnte devDeps
├── cordis.patch.yml             ← Host-Zeile + Config
├── index.js                     ← HOST-Hälfte (Quelltext, direkt geladen)
├── lib/
│   └── client.js                ← CLIENT-Hälfte, GENERIERT (Bundle + Vendor-Base64)
├── client/
│   ├── index.js                 ← Client-Quelltext (wird in lib/client.js eingebettet)
│   ├── mermaid-card.js          ← Karte + Renderer für Mermaid
│   ├── vega-card.js             ← Karte + Renderer für Vega/Vega-Lite
│   ├── vendor.js                ← Dekodierung + Ausführung der Vendor-Bundles
│   ├── ui.js                    ← React-Helfer ohne JSX, Theme-Tokens, Download
│   └── storage.js               ← Workspace-Datei-Schreibpfad für serve_*
├── build/
│   ├── build-vendor.mjs         ← esbuild → vendor/*.iife.js
│   └── build-client.mjs         ← client/** + vendor/*.iife.js → lib/client.js
├── vendor/
│   ├── entries/mermaid-entry.js ← Bundle-Entry (setzt globalThis.__DSH_INLINE_CHARTS__)
│   ├── entries/vega-entry.js
│   ├── mermaid.iife.js          ← GENERIERT, gepinnt
│   ├── vega.iife.js             ← GENERIERT, gepinnt
│   └── README.md                ← Versionen, Datum, Baukommando, Größen
├── locale/{en,de}.json          ← meta.title/meta.description/meta.detail
├── docs/DETAIL.md               ← Detailseite des Bundles
├── icon.svg                     ← eigenes Icon
└── test/
    ├── host.test.mjs            ← Tool-Contract-Tests (node --test)
    ├── html.test.mjs            ← HTML-Erzeugung, Offline-Beweis, Prozess/Port-Beweis
    └── fixtures/*.json          ← Beispiel-Diagramme und -Specs
```

Schreibgrenzen: `index.js` + `test/**` gehören der Host-Aufgabe, `client/**` +
`lib/client.js` der Client-Aufgabe, `build/**` + `vendor/**` + `package.json` der
Vendor-Aufgabe. `specs.md` gehört dem Lead.

---

## 3. Tool-Spezifikationen

Gemeinsame Regeln für alle vier Tools:

- Registrierung über `ctx.tools.register(defineTool({...}))` innerhalb `apply`.
- `output.schema` ist ein Objekt mit `additionalProperties: false`; jedes Feld hat
  eine Bedeutung für das Modell. `output.render` erzeugt **einen** Textblock.
- Erwartete Fehler werfen mit klarer deutscher/englischer Meldung; die Registry
  setzt daraus `isError`. Meldungen nennen Position und Ursache.
- Eingabegrenze: `maxInputBytes` (Config, Default 262144 = 256 KiB) geprüft gegen
  die UTF-8-Byte-Länge der Quelle (`code` bzw. der serialisierten `spec`).
- `exec.signal` wird respektiert (Abbruch → `AbortError` durchreichen).

### 3.0 Gemeinsame Ausgabefelder und Kartenmetadaten

Alle vier Tools liefern `kind`, `title` und `bytes`; `serve_*` zusätzlich `path`
und `filename`, `inline_mermaid`/`serve_mermaid` zusätzlich `theme` und
`diagramType` bzw. `mermaidVersion`, `inline_vega`/`serve_vega` zusätzlich
`specFormat` und die Vega-Versionen.

Jedes Tool projiziert dieselben Kartenfakten über
`output.presentationMeta(args, value)`:

```json
{ "kind": "<tool name>", "title": "<string>", "chartKind": "<string|null>", "bytes": <number>, "path": "<string|null>" }
```

`chartKind` ist `diagramType`, sonst `specFormat`, sonst `theme` — das ist nötig,
weil `serve_mermaid` keines der ersten beiden Felder hat und ein `undefined` den
gesamten Aufruf scheitern ließe (der Harness verwirft nicht-lossless JSON mit
`output.presentationMeta returned non-lossless JSON`). Diese Regel ist ein
**getesteter Vertrag**: Für alle vier Tools wird das projizierte Objekt mit dem
gelieferten `snapshotJsonValue` validiert.

### 3.1 `inline_mermaid`

Beschreibung für das Modell (wörtlich in `index.js`):

> Render a Mermaid diagram inline in the chat. Use for flowcharts, sequence,
> class, ER, Gantt, state and pie diagrams that the user should read directly in
> the conversation. The diagram is drawn in the browser from the code you pass;
> nothing is written to disk and no file is produced. Pass complete, valid
> Mermaid source: a syntax error returns the failing line and message so you can
> correct it. After a successful render, explain briefly what the diagram shows;
> do not repeat the source.

| Parameter | Typ | Pflicht | Default | Beschreibung |
|---|---|---|---|---|
| `code` | string | ja | — | vollständiger Mermaid-Quelltext (ohne ```-Zaun) |
| `theme` | string enum `default\|dark\|neutral\|forest` | nein | `default` | Mermaid-Theme |
| `title` | string | nein | — | Überschrift der Karte (max. 200 Zeichen) |

`output.schema`:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["kind", "title", "code", "theme", "diagramType", "bytes"],
  "properties": {
    "kind": { "type": "string", "enum": ["inline_mermaid"] },
    "title": { "type": "string" },
    "code": { "type": "string" },
    "theme": { "type": "string", "enum": ["default", "dark", "neutral", "forest"] },
    "diagramType": { "type": "string" },
    "bytes": { "type": "number" }
  }
}
```

Modelltext bei Erfolg: `Mermaid diagram shown inline (<diagramType>, <bytes> B).`
Fehlerfälle:
- leeres `code` → `ToolArgsError`-artiger Fehler „code must not be empty“
- Übergröße → „code is N bytes; limit is M bytes (inlineCharts.maxInputBytes)“
- unbekannter Diagrammtyp / Syntaxfehler → Fehler mit erster Fehlerzeile und
  Klartextmeldung, damit das Modell korrigieren kann.

Host-Prüfung (synchron im Prozess, ohne DOM):
1. Byte-Länge, Leerstring, `theme`-Enum (bereits durch DSL), `title`-Länge.
2. **Erkennung des Diagrammtyps** über das erste aussagekräftige Schlüsselwort
   der Quelle (`flowchart`, `graph`, `sequenceDiagram`, `classDiagram`,
   `erDiagram`, `gantt`, `stateDiagram-v2`, `pie`, `journey`, `mindmap`,
   `timeline`, `quadrantChart`, `xychart-beta`, `block-beta`, `gitGraph`).
   Unbekannt → Fehler mit Liste der unterstützten Typen.
3. **Basis-Prüfung der Struktur**: Klammern-/Quote-Bilanz, erlaubte
   Zeichenkodierung (UTF-8), keine Null-Bytes, mindestens eine Kante/Zeile nach
   dem Kopf. Keine vollständige Grammatikprüfung.

**Entscheidung (dokumentiert):** `mermaid.parse()` ist im Host **nicht**
aufrufbar. Mermaid braucht für Konfiguration und Fehlerpfad
`document`/`window`; es gibt kein DOM im Host-Prozess, und ein DOM-Shim wäre eine
nicht zwingend nötige Abhängigkeit (Vorgabe 1). Deshalb validiert der Host nur
Basics, und die **vollständige** Syntaxprüfung macht `mermaid.parse(code)` im
Browser vor dem Rendern; deren Fehler landet als Kartenfehler mit Meldung und
Quelltext in der Karte. Der Host lehnt bereits offensichtlich Unbrauchbares ab,
damit das Modell im häufigen Fall sofort korrigieren kann.

### 3.2 `inline_vega`

Beschreibung für das Modell (wörtlich):

> Render a Vega or Vega-Lite chart inline in the chat. Use for data-driven charts
> (bar, line, scatter, area, layered composites) that the user should read
> directly in the conversation. The card is interactive: tooltips are always on,
> and Vega-Lite `params` give the reader click/legend filtering and
> drag-to-zoom (`{"select": {"type": "interval"}, "bind": "scales"}`). Pass the
> spec as a JSON object or JSON string; Vega-Lite is detected from $schema and
> compiled with vega-lite before parsing. Data must be inline in `data.values`;
> `data.url` and file:// sources are rejected. **Keep a parameterised spec to a
> single mark**: Vega-Lite in this pin cannot compile selection parameters inside
> a `layer` spec (`Duplicate signal name`), so layer the static parts and keep the
> interaction on one mark. After a successful render, explain briefly what the
> chart shows and which interactions it offers; do not repeat the spec.

| Parameter | Typ | Pflicht | Default | Beschreibung |
|---|---|---|---|---|
| `spec` | json (Objekt **oder** String) | ja | — | Vega-Lite- oder Vega-Spec |
| `title` | string | nein | — | Überschrift der Karte |

`output.schema`:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["kind", "title", "spec", "specFormat", "bytes"],
  "properties": {
    "kind": { "type": "string", "enum": ["inline_vega"] },
    "title": { "type": "string" },
    "spec": { "type": "object" },
    "specFormat": { "type": "string", "enum": ["vega", "vega-lite"] },
    "bytes": { "type": "number" }
  }
}
```

`spec` im Ergebnis ist das **normalisierte Objekt** (bei String-Eingabe geparst).
Modelltext bei Erfolg: `Vega-Lite chart shown inline (bar, <bytes> B).`
Fehlerfälle: ungültiges JSON (Position + Meldung), fehlendes `$schema`/nicht
erkennbarer Typ, `data.url`/`file://`/`http(s)://` blockiert, `data.values`
fehlt bei nicht-leerer Datensatzangabe, `vega-lite`-Compile-Fehler,
`vega.parse`-Fehler — jeweils mit Pfad (`/marks/0/...`) und Meldung.

Host-Prüfung (synchron im Prozess, ohne DOM):
1. `spec` normalisieren (String → `JSON.parse`, Objekt → unverändert).
2. Typ aus `$schema` erkennen: enthält `vega-lite` → Vega-Lite, sonst `vega`;
   fehlt `$schema`, gilt konservativ **Vega-Lite**, wenn `mark` oder `encoding`
   vorhanden ist, sonst **Vega**, wenn `marks` vorhanden ist, sonst Fehler.
3. Bei Vega-Lite: `vegaLite.compile(spec).spec` → dann `vega.parse(...)`.
   Bei Vega: direkt `vega.parse(spec)`.
   Beide laufen im Host ohne DOM, ohne Netzwerk und ohne Kindprozess.
4. Sicherheitsprüfung vor dem Compile (Abschnitt 5).

### 3.3 `serve_mermaid`

Beschreibung für das Modell (wörtlich):

> Write a self-contained, offline Mermaid HTML file into the workspace and return
> its absolute path. Use for large or interactive diagrams the user should open
> as a file: the page has zoom/pan, a theme switch and SVG/PNG export, and it
> embeds Mermaid inline — it needs no network. No server is started; the file is
> written synchronously and the tool returns. Recommend the file to the user with
> the `present` tool so it appears as a deliverable.

| Parameter | Typ | Pflicht | Default | Beschreibung |
|---|---|---|---|---|
| `code` | string | ja | — | Mermaid-Quelltext |
| `theme` | enum `default\|dark\|neutral\|forest` | nein | `default` | Start-Theme |
| `title` | string | nein | — | Seitentitel + Dateiname-Basis |
| `filename` | string | nein | abgeleitet | Dateiname, wird saniert |

`output.schema`: `{ kind:'serve_mermaid', path (string, absolut), filename,
bytes, mermaidVersion, theme, title }`.

Modelltext: `Wrote <absoluter Pfad> (<bytes> B, self-contained, offline). Use
present to hand it to the user.`

### 3.4 `serve_vega`

Beschreibung für das Modell (wörtlich):

> Write a self-contained, offline Vega/Vega-Lite HTML file into the workspace and
> return its absolute path. Use for large or interactive charts the user should
> open as a file: the page embeds vega-embed with tooltips, interaction and an
> actions menu (export, view spec), and needs no network. `data.url` and
> file:// sources are rejected. No server is started. Recommend the file with the
> `present` tool.

Parameter wie 3.3, aber `spec` statt `code`/`theme`. `output.schema`:
`{ kind:'serve_vega', path, filename, bytes, specFormat, vegaVersion,
vegaLiteVersion, vegaEmbedVersion, title }`.

Modelltext wie 3.3.

### 3.5 Dateiname-Sanitisierung und Schreibziel (beide `serve_*`)

1. Basisname aus `filename` oder `title` oder `kind` + Zeitstempel.
2. Ersetze alles außer `[A-Za-z0-9._-]` durch `-`; entferne führende Punkte und
   Bindestriche; erzwinge Endung `.html`; kappe auf 80 Zeichen Basisnamen.
3. Reservierte Windows-Namen (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`)
   werden mit `-` präfigiert; Groß-/Kleinschreibung egal.
4. Zielverzeichnis: `inlineCharts.outputDir` (Config) relativ zum
   Session-Arbeitsverzeichnis (`cwd` aus dem Tool-Kontext), ohne
   `..`-Segmente; Default `inline-charts/`. Absolute `outputDir`-Werte werden
   verweigert. Der aufgelöste Pfad muss unterhalb des Arbeitsverzeichnisses
   liegen (`path.relative` darf nicht mit `..` beginnen) — sonst Fehler.
5. Existiert die Datei, wird `-2`, `-3`, … vor der Endung eingefügt (kein
   Überschreiben).
6. `openInBrowser: true` (Config, Default `false`) startet **einen kurzlebigen**
   Systembefehl (`start ""` unter Windows, `xdg-open` sonst) über
   `node:child_process.spawn` mit `detached: true`, `stdio: 'ignore'`,
   `windowsHide: true`, und ruft sofort `child.unref()`; der Aufruf blockiert
   nicht und der Prozess überlebt den Tool-Aufruf nicht als Kind des Harness.
   Der Befehl wird nur mit dem **validierten absoluten Dateipfad** als Argument
   aufgerufen (kein Shell-String, `shell: false`).

---

## 4. Render-Pipeline und gepinnte Abhängigkeiten

### 4.1 Vendor-Bundles

| Bundle | Inhalt | Global |
|---|---|---|
| `vendor/mermaid.iife.js` | `mermaid` 12.3.0; der ESM-Core-Eintrag wird gebündelt, wobei esbuild alle 37 literalen Lazy-Chunk-`import()`s (`flowDiagram-*.mjs` usw.) einbettet — **alle** Diagrammtypen liegen im Artefakt | `globalThis.__DSH_INLINE_CHARTS__.mermaid`, `…mermaidVersion` |
| `vendor/vega.iife.js` | `vega` 6.4.0, `vega-lite` 6.5.0, `vega-embed` 7.3.0 (eine Vega-Instanz) | `globalThis.__DSH_INLINE_CHARTS__.vega` = `{ vega, vegaLite, vegaEmbed, version }` |

Gepinnte Versionen (exakt, mit Datum) stehen in **Abschnitt 8** und in
`vendor/README.md`; die Registry-Fakten sind in `vendor/pins.json` eingefroren,
die Laufzeitfakten in `vendor/versions.json`. Ein Rebuild ohne geänderte Pins
erzeugt byte-identische Artefakte; geänderte Bytes erneuern `sha256` in
`vendor/README.md`, `vendor/versions.json` und `vendor/build-report.json`.

Der Host liest `vendor/versions.json` zur Laufzeit, damit die `serve_*`-Ausgabe
die tatsächlich gebündelten Versionen meldet statt hart kodierter Zahlen.

**Größe:** Die beiden Artefakte sind zusammen 5,95 MiB. Sie reisen einmal pro
Paket: in der Serverseite inline in jede `serve_*`-Datei und in der
Browser-Hälfte eingebettet im Client-Bundle. Der Mermaid-Anteil ist groß, weil
alle Diagrammtypen (inklusive der von ihnen benötigten Bibliotheken wie elk,
cytoscape, KaTeX und roughjs) offline mitgeliefert werden müssen; die Alternative
wäre ein Nachladen zur Laufzeit und damit ein Netzwerkzugriff.

### 4.2 Inline-Karte (`inline_*`)

1. Tool-Antwort kommt als Ergebnis-Content an; die Karte liest
   `block.args.value('code'|'spec')` bzw. das Ergebnis-JSON.
2. `vendor.js` dekodiert das Base64-Bundle **einmal pro Seite** (Modulcache) und
   führt es aus:
   `new Function('globalThis','self','window','document', '__DSH_VENDOR__' + code)(...)`.
   Der Aufruf erfolgt in einem `try/catch`; ein Fehler wird als Kartenfehler
   angezeigt, nie als Wurf während des Renderns.
3. Mermaid-Karte: `mermaid.initialize({ startOnLoad: false, securityLevel:
   'strict', theme, fontFamily: 'inherit' })`; `await mermaid.parse(code)`;
   `const { svg } = await mermaid.render('inline-charts-' + nonce, code)`;
   SVG in den Kartenkörper setzen (`dangerouslySetInnerHTML`). Der Kartenkopf
   folgt dem UI-Theme über die Theme-Tokens der Slots (`useTheme`, sofern
   vorhanden) und andernfalls über `prefers-color-scheme`; Mermaid erhält
   `theme: 'dark'` bei dunklem UI, sonst den gewählten Wert.
   Fehlerfall: Meldung + `<pre>` mit dem Quelltext.
4. Vega-Karte: `vegaEmbed(node, spec, { renderer: 'svg', actions: { export:
   true, source: true, compiled: false, editor: false }, tooltip: true,
   hover: true, theme: dark ? 'dark' : undefined, config: { background:
   'transparent' }, ast: false })`. Tooltip und Interaktion kommen aus
   vega-embed. Externe Daten sind bereits im Host blockiert.
5. Export „SVG speichern“ / „PNG speichern“ in der Karte: SVG wird aus dem
   gerenderten Knoten serialisiert; PNG entsteht über ein `<canvas>` im Browser
   (Größe aus `viewBox`, Skalierung 2×) und wird als Download angeboten. Es wird
   nichts auf den Host geschrieben.

### 4.3 `serve_*`-HTML

Eine Datei, kein Netzwerk:

1. Host liest die Vendor-Bundles synchron (`node:fs.readFileSync`).
2. Host baut HTML mit:
   - `<meta charset>`, `<title>`, Inline-CSS (hell/dunkel über
     `prefers-color-scheme` **und** einem Theme-Umschalter-Button),
   - `<script>` mit dem Vendor-Bundle **inline** (kein `src`, keine URL),
   - `<script>` mit dem gerenderten Diagramm-Aufruf,
   - Zoom/Pan (Mausrad + Ziehen, Reset-Button), Theme-Umschalter,
   - Export-Buttons SVG/PNG (Blob-Download via `URL.createObjectURL`),
   - `serve_vega` zusätzlich: vega-embed-Actions-Menü (Export PNG/SVG, Spec
     anzeigen).
3. Sicherheitsregeln: Der Mermaid-Quelltext wird als JSON-String in den
   HTML-Aufruf eingebettet (`JSON.stringify(...)` plus Escaping von `<`, `>`,
   `&`, U+2028/29). Er wird **nicht** als Markup eingesetzt. Die Vega-Spec wird
   ebenfalls als JSON eingebettet und vorher durch Abschnitt 5 geprüft.
4. Nach dem Schreiben ist das Tool fertig. Kein Port, kein Prozess; der
   optionale `openInBrowser`-Befehl läuft losgelöst und sofort beendet.

---

## 5. Sicherheit

- **Mermaid**: `securityLevel: 'strict'`, `htmlLabels: false`, keine
  `click`-Direktiven, keine `%%{init}%%`-Overrides aus der Nutzereingabe. Der
  Host lehnt Quellen ab, die `click ` oder `%%{init` enthalten (konservative
  Variante), und dokumentiert das.
- **Mermaid-Bildquellen (aus dem Vendor-Audit).** Der Vendor-Bericht
  (`vendor/README.md`, Abschnitt „newImageSites“) weist genau einen
  netzwerkfähigen Restpfad im Mermaid-Bundle nach: die Bild-Form
  (`A@{ img: "..." }`) und KaTeX `\includegraphics` erzeugen ein `Image`-Objekt
  und laden eine URL aus dem Diagrammquelltext. Deshalb lehnt der Host in
  `inline_mermaid` und `serve_mermaid` zusätzlich ab, sofern die URL nicht über
  `inlineCharts.allowExternalData` freigegeben ist: `img:` innerhalb einer
  `@{ … }`-Form, `\includegraphics`, sowie jedes `http://`, `https://` oder
  protokollrelative `//`-URL-Literal. Die Meldung nennt Konstrukt und Position.
- **Vega**: Rekursiv wird jeder Knoten geprüft: Schlüssel `url`, `loader`,
  `signals[].update`-Ausdrücke mit `load(`/`read(`/`http`, `data[].source`
  außerhalb erlaubter Werte, `$schema`-Werte mit `file:`/`http:`. `data.url`,
  `file://`, `http://`, `https://`, `//` → Fehler, außer der Host steht in
  `inlineCharts.allowExternalData` (Allowlist exakter Origins), Default **leer**.
  Die Expression-Sandbox von Vega wird nicht verändert und nicht umgangen.
- **Eingaben**: `maxInputBytes` (Default 262144). Null-Bytes verboten.
- **Pfade**: wie 3.5; Schreiben nur innerhalb des Session-Arbeitsverzeichnisses,
  kein `..`, keine absoluten Ziele, kein Symlink-Ziel.
- **Keine Shell**: `shell: false`, Argumente als Array, nur der validierte Pfad.
- **Policy**: Das Plugin baut **keine** eigene Deployment-Policy. Erweiterbare
  Allow/Deny-Policy bleibt bei `tools/pre-execute`, der monotone Deny bei
  `ctx.tools.guard()` — beides wird hier nur erwähnt und nicht dupliziert.
- **Kein Hintergrundprogramm**: keine Daemons, keine Ports, keine WebSockets,
  keine Worker, kein Headless-Browser, keine Renderer-Kindprozesse. Alles, was
  lebt, hängt an `ctx.effect()`-Disposern.

---

## 6. Teststrategie

Unit-Tests mit `node --test` (kein Testframework nötig, keine Netzwerkzugriffe):

**Host/Contract** (`test/host.test.mjs`) — je Fall über den echten Tool-Contract
(`defineTool`-Objekt injizieren, `execute` mit gefälschtem `exec` aufrufen,
`output.schema` gegen das Ergebnis validieren):
1. Schema-Validierung: fehlendes `code`/`spec`, falscher Typ, unbekanntes
   `theme`, Übergröße, Null-Byte.
2. `inline_mermaid`: leerer Code, unbekannter Typ, erfolgreicher Fall je
   Diagrammtyp (flowchart, sequence, class, er, gantt, state, pie).
3. `inline_vega`: kaputtes JSON, `data.url` (http/https/file), `data.values`
   fehlt, erfolgreicher Fall je Vega-Typ (bar, line, scatter, layered) — jeweils
   Vega-Lite kompiliert und geparst.
4. `serve_mermaid`/`serve_vega`: Datei entsteht, absoluter Rückgabepfad,
   Dateiname-Sanitisierung (Traversal, reservierte Namen, Kollision),
   `outputDir`-Ausbruch verweigert.
5. **Offline-Beweis** (`test/html.test.mjs`): erzeugtes HTML enthält keine
   `http://`-/`https://`-/`//`-Referenzen außerhalb des Beschreibungstexts und
   keine `src=`-/`href=`-Verweise; Vendor-Code ist inline.
6. **Kein Prozess/Port** (`test/html.test.mjs`): vor/nach je einem
   `serve_*`-Aufruf werden `process.listenerCount`-frei geprüft:
   - Anzahl aktiver Handles (`process._getActiveHandles().length`) darf nicht
     steigen,
   - TCP-Ports des eigenen Prozesses über `node:net`-Server-Liste (kein
     Listen-Socket neu),
   - `child_process` wird ohne `openInBrowser` nie aufgerufen (Spy),
   - mit `openInBrowser: true` wird genau ein `spawn` mit `detached: true` und
     `unref()` beobachtet (gemockt, kein echter Start).
7. **Vendor-Bundles** (`test/vendor.test.mjs`): beide Dateien existieren, sind
   nicht leer, laden in `vm` mit minimalem `document`-Stub und exportieren die
   erwarteten Funktionen; Bundles enthalten keinen dynamischen `import(` und
   keine CDN-URLs.

**Abnahme (manuell, Web-UI)**: Installation im Desktop-Profil, neue Session,
je ein Aufruf pro Tool, Sichtprüfung der Karten (hell + dunkel), Öffnen der
`serve_*`-Datei aus dem Workspace.

### 6.1 Abnahmestand (2026-11-16)

| Prüfung | Ergebnis |
|---|---|
| `node --test` (Client + Host + HTML) | **112 Tests, 112 bestanden, 0 fehlgeschlagen, 0 übersprungen** |
| `node --test test/host.test.mjs test/html.test.mjs` | 101 Tests, 101 bestanden (Host 88 + HTML 13) |
| Regression zum Live-Fund | `presentationMeta` lieferte für `serve_mermaid` `chartKind: undefined`; `snapshotJsonValue` verwirft `undefined`, der ganze Aufruf scheiterte mit `output.presentationMeta returned non-lossless JSON`. Behoben (`?? value.theme`, dann `?? null`); der neue Test „demonstrates that the pre-fix projector fails this assertion" **schlägt auf dem alten Code fehl** und belegt damit, dass der Test greift |
| `node build/verify-vendor.mjs` | **35/35 Prüfungen bestanden** (Offline-, Global-, Versions- und Netzwerk-Assertions auf den ausgelieferten Artefakten) |
| Anzeigeressourcen | `locale/en.json`, `locale/de.json`, `docs/DETAIL.md`, `docs/preview.svg` (640×300), `icon.svg` (36×36) vorhanden, XML-valide, ohne Skript/Event-Handler/`foreignObject` |
| Syntax der Laufzeitdateien | `node --check` für `index.js`, `lib/tool-contract.js`, `lib/chart-html.js`, `lib/client.js` |
| Laufzeitabhängigkeiten | `index.js` und `lib/*.js` importieren **ausschließlich** `node:*` und `./…`. Kein `@deepseek-ai/*` zur Laufzeit; ein Test kopiert `index.js` + `lib/*.js` in ein Verzeichnis **ohne** `node_modules` und aktiviert es dort erfolgreich (4 Tools, beide Schemas akzeptiert) |
| Installierter `exec`-Kontext | zur Laufzeit beobachtet: `token, callId, rootCallId, name, signal, agent, deferContext, concludeTurn, arguments` — kein `cwd` |
| Kein Prozess, kein Port | Test „no background process or port": vor/nach `serve_*` wächst weder die Handle-Zahl, noch entsteht ein Socket oder Kindprozess; `openInBrowser: true` erzeugt genau einen `spawn` mit `{ detached: true, stdio: 'ignore', shell: false }` und `unref()` (Spy, kein echter Start) |
| Offline im HTML | Test „offline proof with the shipped vendor bundles": beide Bundles werden byte-identisch inline eingebettet, das Markup ist referenzfrei (kein `src=`/`href=`/CDN) |
| Echte Installation | `plugin_manager install_bundle` im Desktop-Profil: `application: applied`, `warnings: []`, `packageDir` = `<Profil>/node_modules/@local/inline-charts` |
| Tools im Katalog | `cordis_inspect_query` → `Tool.listTools` listet `inline_mermaid`, `inline_vega`, `serve_mermaid`, `serve_vega` mit ihren Schemas |
| Client-Karten live | `cordis_inspect_query` → `Slots.listSubTree('tool.call.toolview')`: belegte Schlüssel `inline_mermaid` und `inline_vega`, beide `active: true`, Registrant aus dem Boot-Graph-Bundle |
| Echte Tool-Aufrufe | `inline_mermaid` (flowchart, 245 B) und `inline_vega` (bar, 326 B) gerendert; `serve_mermaid` schrieb 5388401 B, `serve_vega` 872165 B; ein absichtlich kaputtes Diagramm kam als `isError` mit Zeilen-/Klammermeldung zurück |
| Erzeugte Datei | 3 inline-`<script>`-Blöcke, **0** Treffer für `src=http`, `href=http`, `//cdn`, `<script src`, `<link `, `@import`; Herkunftskommentar nennt vega 6.4.0, vega-lite 6.5.0, vega-embed 7.3.0 |
| Kein Port | Auf dem Host-Prozess lauscht nach den Tool-Aufrufen genau **ein** Socket auf `127.0.0.1:61777` — der GUI-Server, der schon vor der Installation lief; kein neuer Listener, kein zusätzlicher Kindprozess |

Nicht automatisiert und daher offen: die **Sichtprüfung** der Karten im
Web-UI in hellem und dunklem Theme sowie das Öffnen der erzeugten HTML-Datei
durch einen Menschen. Beides bleibt manueller Abnahmeschritt (Abschnitt 9,
„offene Punkte").

---

## 7. Vorgaben für das aufrufende Modell

Diese Regeln stehen wörtlich in den Tool-Beschreibungen:

1. `inline_*` für Diagramme, die direkt im Chat gelesen werden sollen;
   `serve_*` für große oder interaktive Diagramme, die als Datei geöffnet
   werden sollen.
2. Mermaid für Abläufe, Sequenz-, Klassen-, ER-, Gantt- und Zustandsdiagramme.
   Vega/Vega-Lite für datengetriebene Charts.
3. Quelle bzw. Spec immer **vollständig und valide** liefern. Bei einem Fehler:
   Meldung lesen, korrigieren, **einmal** neu versuchen.
4. Daten gehören in `data.values`; `data.url` ist blockiert.
5. Nach dem Rendern kurz erklären, was das Diagramm zeigt — den Quelltext nicht
   wiederholen.
6. `serve_*` erzeugt nur die Datei; der Nutzer sieht sie erst als Deliverable,
   wenn `present` sie nennt.

---

## 8. Gepinnte Abhängigkeiten

| Paket | Version | npm-Veröffentlichung (UTC) | Zweck |
|---|---|---|---|
| `mermaid` | **12.3.0** | 2026-11-03T13:18:31Z | Mermaid-Rendering (inline + `serve_`) |
| `vega` | **6.4.0** | 2026-08-14T17:16:29Z | Vega-Parser/Renderer (Host-Validierung + Browser) |
| `vega-lite` | **6.5.0** | 2026-10-08T14:30:35Z | Kompilierung Vega-Lite → Vega |
| `vega-embed` | **7.3.0** | 2026-09-23T17:37:00Z | Browser-Einbettung mit Tooltip/Actions/Export |
| `esbuild` | **0.28.2** | 2026-08-08T20:00:55Z | Baut die beiden Offline-Bundles (nur Build-Zeit) |

Abgefragt am 2026-11-16 gegen `https://registry.npmjs.org`; die vollständigen
`sha512`-Integritätswerte und Tarball-URLs stehen unveränderlich in
[`vendor/pins.json`](vendor/pins.json), die Laufzeitfakten der Artefakte in
[`vendor/versions.json`](vendor/versions.json). `vega-embed@7.3.0` deklariert
`peerDependencies: { vega: '*', vega-lite: '*' }`; pnpm verlinkt diese Peers auf
die gepinnten Installationen, sodass das Bundle genau **eine** Vega-Instanz
enthält.

Erzeugte Artefakte:

| Artefakt | Bytes | sha256 | Strategie |
|---|---|---|---|
| `vendor/mermaid.iife.js` | 5378308 | `22e3743d…de85f1` | ESM-Core-Eintrag, alle 37 literalen `import()`-Chunks von esbuild eingebettet |
| `vendor/vega.iife.js` | 861113 | `bfbce057…ff0b82` | ESM-Eintrag mit `vega`, `vega-lite`, `vega-embed` |
| **Summe** | **6239421** | | |

Geprüft (nicht angenommen), Details und Fundstellen in
[`vendor/README.md`](vendor/README.md) und `vendor/build-report.json`:

- beide Artefakte enthalten **0** dynamische `import(`-Stellen und **0**
  `import.meta`; `document.currentScript` kommt nicht vor, sie sind also nicht
  auf ein `<script>`-Laden angewiesen,
- alle Diagrammtypen sind im Mermaid-Artefakt registriert und werden beim
  `parse` ohne Netzwerkzugriff geladen (ein `fetch`-Rekorder bleibt leer),
- die einzigen netzwerkfähigen Restpfade sind nutzergetriebene externe Daten
  (`data.url` in Vega) und Mermaid-Bildquellen; beide werden vom Host
  abgelehnt (Abschnitt 5).

Begründung der Pinnung: Vorgabe 2 verlangt Offline-Betrieb; jede unpinned
Version würde das Bundle bei einem Rebuild unbemerkt ändern. Die exakten
Versionsnummern + Prüfdatum + SHA-Integrität der Registry-Antwort werden nach
Abschluss der Vendor-Aufgabe hier und in `vendor/README.md` eingetragen.

---

## 9. Bewusste Abweichungen von der Aufgabenstellung

Diese Liste hält jede bewusste Abweichung zwischen Auftrag, dieser Spezifikation
und dem gelieferten Code fest, jeweils mit Begründung.

1. **`mermaid.parse()` läuft nicht im Host.** Mermaid 12.3.0 braucht für
   Konfiguration und Fehlerpfad `document`/`window`. Ein DOM-Shim wäre eine nicht
   zwingend nötige Abhängigkeit und würde die Vorgabe „kein Hintergrundprogramm,
   nichts Unnötiges" verletzen. Der Host prüft deshalb nur Basics (Byte-Länge,
   Diagrammtyp, Klammer-/Quote-Bilanz, Null-Bytes); die vollständige
   Syntaxprüfung macht `mermaid.parse(code)` in der Browser-Karte, deren Fehler
   mit Meldung und Quelltext angezeigt wird. Siehe Abschnitt 3.1.
2. **Argument-Reader `text()` statt `value()`.** `PartialArguments.value(key)`
   liefert für String-Felder `undefined`; die Karte liest Textargumente mit
   `text(key)` und `spec` zuerst als Objekt, dann als JSON-String.
3. **Vendor-Transport im Client-Bundle als JSON-String-Literal, nicht Base64.**
   Base64 hätte den Payload um 34 % aufgeblasen (6 474 446 B → 8 393 035 B für
   `lib/client.js`). Der Build erzeugt `var MERMAID_SRC = "<JSON-Literal>"`, prüft
   die Byte-Identität gegen `vendor/*.iife.js` und maskiert U+2028/U+2029
   explizit, weil `JSON.stringify` sie in V8 nicht escaped.
4. **Kein Theme-Prop im Toolview-Vertrag.** Der Slot `tool.call.toolview` liefert
   kein `useTheme`. Die Karte erkennt das UI-Theme über den echten Applier des
   Clients (`body[data-ds-dark-theme]`, `html[data-ds-theme-source]`,
   `color-scheme`) und fällt auf `prefers-color-scheme` zurück; ein vorhandenes
   `props.useTheme` wird respektiert. Siehe Abschnitt 4.2.
5. **Keine `ctx.effect`-Registrierung in der Client-Hälfte.** Der Vertrag
   verlangt, dass nach dem Unmount nichts zurückbleibt. Statt einer
   Registrierung in `apply` werden das `<style>`-Element und die Theme-Listener
   pro Karte referenzgezählt beim Mount angelegt und beim Unmount vollständig
   entfernt — das beobachtbare Ergebnis ist dasselbe.
6. **Client-Hälfte bereinigt fremdes SVG defensiv.** Vor dem Einsetzen des von
   Mermaid/Vega erzeugten SVG entfernt die Karte `script`, `foreignObject`,
   `iframe`, `embed`, `object`, `on*`-Attribute sowie `href`/`src`-Werte, die
   weder `#` noch `data:image/` sind. Mermaid läuft zusätzlich mit
   `securityLevel: 'strict'` und `htmlLabels: false`.
7. **`serve_*` präsentiert die Datei nicht selbst.** `present` ist ein eigenes,
   vom Modell aufgerufenes Tool; das Plugin kann es nicht auslösen. Die
   Tool-Beschreibung fordert das Modell auf, den Pfad mit `present` zu übergeben.
   Siehe Abschnitt 1.3.
8. **`openInBrowser` ist Opt-in und Default `false`.** Der Auftrag erlaubt es;
   für die Abnahme bleibt es aus, damit die Tests beweisen können, dass kein
   Prozess entsteht.
9. **`node --test test/` ist auf Node 24.21 nicht ausführbar** (Node versucht
   `test` als Modul zu laden). Das Skript lautet deshalb
   `node --test "test/*.test.mjs"`, und `node --test` ohne Argument findet die
   drei Testdateien ebenfalls.
10. **Kein `cwd` im Tool-Run-Kontext.** `exec` hat real die Schlüssel
    `token, callId, rootCallId, name, signal, agent, deferContext, concludeTurn,
    arguments` — kein `cwd`. Das Arbeitsverzeichnis wird in dieser Reihenfolge
    ermittelt: `exec.cwd` → `exec.workingDirectory` → `exec.agent.cwd` →
    `ctx.get('workingDirectory')?.get(exec.agent.session)` (optionaler Zugriff,
    keine harte Abhängigkeit) → `exec.agent.session.header.cwd` →
    `process.cwd()`. Nur die letzte Stufe ist ein Kompromiss.
11. **Testharness liest ASAR nicht direkt.** Ein gewöhnliches Node kann
    `createRequire('<asar>/dsh/package.json')` nicht auflösen (Electron-as-node
    schon). Der Harness spiegelt deshalb die `@deepseek-ai/dsh-tools`-Closure
    einmalig in ein temporäres Verzeichnis (`%TEMP%\inline-charts-tests\harness`,
    überschreibbar über `DSH_APP_ASAR` / `DSH_INLINE_CHARTS_CACHE`) und
    importiert eine byte-identische Kopie von `index.js` von dort. Das ist reine
    Testinfrastruktur; das ausgelieferte Paket braucht sie nicht.
12. **Vega/Vega-Lite werden nicht per `require` geladen.** vega 6.4.0 und
    vega-lite 6.5.0 sind reines ESM, vega enthält Top-Level-`await`
    (`ERR_REQUIRE_ASYNC_MODULE`). Der Host benutzt `createRequire` nur zum
    *Auflösen* (`require.resolve`) und lädt dann über
    `import(pathToFileURL(entry))`; das Ergebnis wird in einem Promise gecacht.
    Die Prüfung bleibt DOM-frei, Kindprozess-frei und netzwerkfrei, `execute`
    bleibt asynchron.
13. **`$schema` mit `http(s)`** wird nur für den kanonischen Vega-Host
    `vega.github.io` oder eine per `allowExternalData` freigegebene Origin
    akzeptiert; `file:` immer abgelehnt, andere Hosts namentlich. Wörtlich
    angewandt hätte Abschnitt 5 sonst jede reale Spec abgelehnt.
14. **Mermaid-Strukturprüfung toleriert Mermaid-Notation.** Die Klammer-Bilanz
    berücksichtigt ER-Notation (`o{`, `}o`) und asymmetrische Formen (`id>text]`),
    und das Richtungstoken wird vor der „Body nach Header"-Prüfung entfernt;
    sonst wären gültige ER-Diagramme abgelehnt worden.
15. **`bytes`-Bedeutung.** `serve_*` meldet die Größe der geschriebenen
    HTML-Datei (`statSync`), `inline_*` die UTF-8-Länge der Quelle bzw. der
    serialisierten Spec.
16. **`serve_vega` durchläuft die volle Pipeline** (Compile + Parse), nicht nur
    den Sicherheits-Scan: Eine Spec, die nicht parst, scheitert, bevor eine Datei
    entsteht.
17. **`title`-Default.** `inline_*` → leerer String; `serve_*` → der sanierte
    Dateinamen-Basisname (ohne `title`/`filename`: `<kind>-<ISO-Zeitstempel>`).

### 6.2 Karten-Fehler bleiben in der Karte

Die Shell umhüllt **jeden** Tool-View-Eintrag mit einer eigenen Error-Boundary
(`SlotErrorBoundary` in `dsh-client-ui-renderer/src/client/scoped-slots.tsx`).
Bei einem Fehler in der Karten-Komponente gilt für den `keyed`-Slot
`tool.call.toolview`: der Eintrag **abdiziert**, die Zelle hat keinen weiteren
Überlebenden und rendert die **generische Tool-Zeile** (`deadCell()` bzw.
`opts.fallback`). Die Karte verschwindet also nach dem ersten geglückten
Zeichnen und wird durch reinen Text ersetzt; sichtbar bleibt nur
`console.error("slot entry crashed in 'tool.call.toolview':", error)`.

Deshalb umschließt `guardCard()` in `client/ui.js` jede Karte mit einer
**eigenen** `CardBoundary`, die vor der Shell-Boundary greift und den Fehler
**sichtbar in der Karte** zeigt (`data-inline-charts-card="crash"`, Meldung +
Stack). Zwei Konsequenzen:

- Ein Kartenfehler ist ohne Browser-Konsole diagnostizierbar, weil die Meldung
  im Chat steht.
- Die Registrierung wird nicht abdiziert, der Eintrag bleibt aktiv.

Ein Client-Test verifiziert für beide Karten, dass die Registrierung die
Boundary trägt und die Boundary die echte Karte umschließt; er erkennt die Hülle
über `Symbol.for('inline-charts.card-guard')`, weil das ausgelieferte Bundle
minifiziert ist und `Function.name` dort nicht stabil bleibt.

Offene Punkte (nicht Abweichungen, sondern Grenzen):

- **Interaktion nur mit einem Mark.** Vega-Lite 6.5.0 kompiliert Selektions-
  `params` nicht in einer `layer`-Spec: der Compiler emittiert denselben
  Tuple-Signalnamen zweimal und `vega.parse` bricht mit
  `Duplicate signal name: "<param>_tuple"` ab (gemessen: `layer` ohne `params`
  kompiliert, `layer` **mit** `point`- oder `interval`-Parameter scheitert,
  einzelner Mark mit beiden Parametern kompiliert). Das ist ein Upstream-Fehler
  der gepinnten Version, nicht des Plugins; die Tool-Beschreibung nennt die
  Regel, damit das Modell sie einhält, und `layer` bleibt für die statischen
  Teile verfügbar (z. B. eine Referenzlinie per `datum`).
  Ebenso warnt Vega-Lite bei `bind: "scales"` auf einer ungebundenen,
  kontinuierlichen Achse — das ist nur eine Warnung; wirksam wird das Zoomen auf
  kontinuierlichen Skalen (hier `x`/`y` quantitativ).

- Der Mermaid-Anteil des Offline-Payloads ist 5,13 MiB, weil alle Diagrammtypen
  samt ihrer Abhängigkeiten (elk, cytoscape, KaTeX, roughjs) gebündelt sind. Ein
  kleineres Bundle würde Laufzeit-Nachladen und damit Netzwerkzugriff bedeuten.
- `lib/client.js` ist 6,47 MB (Vendor-Payload + Kartencode). `package.json`
  deklariert nur `platform: 'web'` — **kein** `immediately`, **kein** `inject`:
  Der Client lädt das Bundle erst, wenn die Oberfläche den Slot tatsächlich
  materialisiert, und die Reihenfolge gegenüber `dsh-client-ui-tool` ergibt sich
  aus dem Cordis-Service-Wait in `apply` (verifiziert: beide Karten sind live im
  Slot registriert, ohne `immediately`).
- Die manuelle Sichtprüfung im Web-UI (helles und dunkles Theme, je ein Aufruf
  pro Tool) ist in dieser Umgebung nicht automatisiert; sie bleibt ein
  manueller Abnahmeschritt und ist unten als offen markiert.
