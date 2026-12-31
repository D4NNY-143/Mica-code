# inline-charts — Diagramme und Charts inline im DSH-Chat

Ein DeepSeek-Harness-Bundle mit **vier Tools** und einer eigenen Chat-Karte:

| Tool | Wirkung |
|---|---|
| `inline_mermaid` | rendert ein Mermaid-Diagramm **inline** als SVG-Karte im Chat |
| `inline_vega` | rendert ein Vega-/Vega-Lite-Chart **inline** als SVG-Karte im Chat |
| `serve_mermaid` | schreibt **eine** selbstständige Offline-HTML-Datei in den Workspace und gibt den absoluten Pfad zurück |
| `serve_vega` | dasselbe für Vega/Vega-Lite, mit vega-embed-Actions-Menü |

**Kein Hintergrundprogramm.** Kein Daemon, kein eigener HTTP-Server, kein Port,
kein WebSocket, kein Headless-Browser, keine Renderer-Worker, keine
Kindprozesse, die den Tool-Aufruf überleben. Die Diagramme werden im
Browser-Teil des Web-Clients gezeichnet; die `serve_*`-Dateien schreibt der Host
synchron im Prozess. Nach jedem Tool-Aufruf läuft nichts weiter.

**Offline.** Mermaid, Vega, Vega-Lite und vega-embed sind gebündelt
(`vendor/*.iife.js`) und reisen im Client-Bundle mit. Zur Laufzeit gibt es keinen
CDN-Zugriff und keine Netzwerkzugriffe aus Diagrammen.

Die verbindliche Spezifikation steht in [specs.md](specs.md).

---

## Installation

### Variante A — Quell-Checkout des Harness

```sh
pnpm dsh web --patch ./inline-charts/cordis.yml
```

`cordis.yml` liegt genau für diesen Aufruf im Paket-Root und ist inhaltlich
identisch mit `cordis.patch.yml` (das der Plugin-Manager der installierten App
liest). **Der Pfad in `name:` muss absolut sein**, damit der Loader das Paket
auflösen kann — bei einem anderen Ablageort also die Zeile anpassen:

```yaml
- insert:
    - id: inline-charts
      name: '<ABSOLUTER_PFAD_ZU_DIESEM_ORDNER>'
      config:
        maxInputBytes: 262144
        outputDir: inline-charts
        openInBrowser: false
        allowExternalData: []
```

### Variante B — installierte DSH-App (Desktop)

Die Desktop-Installation hat keinen Quell-Checkout und damit kein `pnpm dsh`.
Dort wird das Verzeichnis als Bundle installiert: **Plugins → Add plugin** und
den **absoluten** Pfad zu diesem Ordner wählen, oder über den Plugin-Manager
`install_bundle` mit dem absoluten Pfad aufrufen. Danach die Seite neu laden.

Der absolute Pfad zu diesem Ordner (Beispiel):

```text
<PFAD_ZUM_REPO>/inline_charts/DeepSeek/inline-charts/cordis.patch.yml
<PFAD_ZUM_REPO>/inline_charts/DeepSeek/inline-charts
```

### Nach der Installation

1. Neue Session öffnen (der Tool-Katalog wird beim Start zusammengesetzt).
2. `inline_mermaid` mit einem Flowchart aufrufen — die Karte erscheint im Chat.
3. `serve_mermaid` aufrufen, den zurückgegebenen Pfad öffnen; die Datei muss
   ohne Netzwerk funktionieren.

---

## Dateistruktur

```text
inline-charts/
├── specs.md               verbindliche Spezifikation
├── README.md              diese Datei
├── package.json           Bundle-Manifest (dsh.bundle.patch + dsh.client)
├── cordis.patch.yml       Host-Zeile + Config (vom Plugin-Manager gelesen)
├── cordis.yml             dieselbe Zeile für `pnpm dsh web --patch`
├── index.js               Host-Hälfte: vier Tools, HTML-Bau, Schreiben
├── lib/client.js          Client-Hälfte: gebautes Browser-Bundle
├── client/                Quelltext der Client-Hälfte (React ohne JSX)
├── build/                 Build-Skripte (Vendor-Bundles, Client-Bundle)
├── vendor/                gebündelte Offline-Bibliotheken (mermaid, vega)
├── test/                  Unit-Tests (node --test)
├── locale/                Anzeigemetadaten (en, de)
├── docs/                  Detailseite des Bundles + Vorschaubild
└── icon.svg               Icon des Bundles
```

<!-- otto:config -->
## Configuration

Alle Schlüssel sind optional; ein fehlender Wert bedeutet den Default.
`index.js` validiert die Config **von Hand** (kein schemastery): unbekannte
Schlüssel, falsche Typen und Werte außerhalb des zulässigen Bereichs lassen die
Aktivierung mit einer klaren Fehlermeldung scheitern — ein Tippfehler in
`cordis.patch.yml` fällt sofort auf, nicht erst beim ersten Tool-Aufruf.

| Schlüssel | Typ | Default | Bedeutung |
|---|---|---|---|
| `maxInputBytes` | Integer, `1024`…`16777216` | `262144` | Obergrenze der UTF-8-Byte-Länge von `code` bzw. der serialisierten `spec`. Geprüft vor jeder weiteren Arbeit; Überschreitung liefert die Byte-Zahl und das Limit (`… limit is N bytes (inlineCharts.maxInputBytes)`). |
| `outputDir` | relativer String | `inline-charts` | Zielverzeichnis der `serve_*`-Dateien, relativ zum Session-Arbeitsverzeichnis (ohne Session-Kontext: relativ zum Prozess-Arbeitsverzeichnis). Absolut, mit Laufwerksbuchstabe, mit führendem `/` bzw. `\` oder mit `..`-Segment wird verweigert — beim Laden **und** erneut beim Schreiben. Der aufgelöste Pfad muss unterhalb des Arbeitsverzeichnisses liegen. Um die Dateien direkt neben dem Projekt abzulegen, hier `"."` eintragen; der Ordner `inline-charts` wird bei Bedarf angelegt. |
| `openInBrowser` | Boolean | `false` | `true` startet nach dem Schreiben **genau einen** kurzlebigen Systembefehl (`cmd /c start "" <pfad>` unter Windows, `xdg-open <pfad>` sonst) über `node:child_process.spawn` mit `{ detached: true, stdio: 'ignore', windowsHide: true, shell: false }` und ruft sofort `unref()` auf. Das Programm ist keine Shell: Befehlsname und Argumentvektor werden getrennt übergeben, `shell: false` hält den Pfad inert. Kein wartender Prozess, kein Port. |
| `allowExternalData` | Array exakter Origins | `[]` | Allowlist für externe Ressourcen, z. B. `["https://example.com"]`. Verglichen wird der **exakte** Origin (kein Pfad, kein abschließender Slash, keine Duplikate). Leer = extern ist blockiert. Betrifft Vega (`data.url`, jeder `url`-Schlüssel, `loader`, `file://`, `http(s)://`, protokoll-relatives `//`) und Mermaid (URL-Literale, `\includegraphics`, `@{ img: … }`). |

### Woher kommt das Session-Arbeitsverzeichnis?

`serve_*` schreibt relativ zum **Session-Arbeitsverzeichnis**. Der Tool-Kontext
(`ToolRunContext`) trägt dieses Verzeichnis nicht selbst: seine Felder sind
`token, callId, rootCallId, name, signal, agent?, deferContext, concludeTurn,
arguments` — zur Laufzeit über die ausgelieferte Pipeline beobachtet, **es gibt
kein `exec.cwd`**. Der Host liest deshalb in dieser Reihenfolge:
`exec.cwd` → `exec.workingDirectory` → `exec.agent.cwd` →
**`ctx.get('workingDirectory')?.get(exec.agent.session)`** →
`exec.agent.session.header.cwd` → sonst `process.cwd()`.

Der Dienst `workingDirectory` wird **optional** gelesen (`ctx.get(...)` mit
Undefined-Prüfung), nicht in `inject` erzwungen: Eine Komposition ohne diesen
Dienst funktioniert weiter und fällt auf `header.cwd` zurück. Ist er vorhanden,
gewinnt er — damit landet die Datei auch nach einem `cd` in der Session im
effektiven Verzeichnis, nicht im ursprünglichen Projekt.

### Versionen im Ergebnis

`serve_mermaid`/`serve_vega` nennen die Versionen aus `vendor/versions.json`
(vom Vendor-Build erzeugt, nicht hartkodiert). Fehlt die Datei oder ein Feld,
steht dort `"unknown"`. Fehlt ein Vendor-Bundle selbst, schlägt der Aufruf mit
einer Meldung fehl, die auf `vendor/README.md` und den Build verweist.

### Zusätzliche Mermaid-Sperren

Der Host lehnt Quellen ab, die Ressourcen aus dem Diagramm nachladen könnten:
`click`-Direktiven, `%%{init}%%`-Overrides, `\includegraphics`, die
Image-Shape `A@{ img: "…" }` und jedes `http://`-, `https://`-, `file://`- oder
protokoll-relative `//`-URL-Literal. Jede Meldung nennt das Konstrukt und die
Position (`line N, column M`), damit das Modell gezielt korrigieren kann;
allowlistete Origins bleiben erlaubt. Zusätzlich prüft der Host Klammer- und
Anführungsbilanz (Mermaids eigene Notation wie ER-Kardinalitäten `o{`/`}o` und
asymmetrische Shapes wie `id>text]` sind davon ausgenommen) sowie eine
nicht-leere Diagramm-Body. Die vollständige Syntaxprüfung macht
`mermaid.parse()` im Browser vor dem Rendern.

## Beispiele

Alle vier Tools werden vom Modell aufgerufen; die JSON-Blöcke sind die
Argumente des Tool-Aufrufs.

### 1. `inline_mermaid` — Diagramm direkt im Chat

```json
{
  "code": "flowchart TD\n  A[Client] --> B{Token gültig?}\n  B -->|ja| C[Session laden]\n  B -->|nein| D[401 zurückgeben]\n  C --> E[Antwort streamen]",
  "theme": "default",
  "title": "Auth-Ablauf"
}
```

Ergebnis: `Mermaid diagram shown inline (flowchart, 138 B).` Die Karte zeichnet
das SVG im Browser; auf der Platte entsteht nichts.

### 2. `inline_vega` — datengetriebenes Chart direkt im Chat

```json
{
  "spec": {
    "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
    "data": {
      "values": [
        { "tool": "inline_mermaid", "calls": 12 },
        { "tool": "inline_vega", "calls": 7 },
        { "tool": "serve_mermaid", "calls": 3 },
        { "tool": "serve_vega", "calls": 2 }
      ]
    },
    "mark": "bar",
    "encoding": {
      "x": { "field": "tool", "type": "nominal" },
      "y": { "field": "calls", "type": "quantitative" }
    }
  },
  "title": "Tool-Aufrufe"
}
```

`spec` darf auch ein JSON-String sein. Der Host erkennt das Format aus
`$schema`, kompiliert Vega-Lite mit `vega-lite` und parst das Ergebnis mit
`vega.parse` — synchron im Prozess, ohne DOM, ohne Netzwerk.

### 3. `serve_mermaid` — Offline-Datei für große oder interaktive Diagramme

```json
{
  "code": "sequenceDiagram\n  participant U as Nutzer\n  participant H as Harness\n  U->>H: Frage\n  H-->>U: Antwort",
  "theme": "dark",
  "title": "Chat-Ablauf",
  "filename": "chat-ablauf"
}
```

Ergebnis: `Wrote <absoluter Pfad> (<bytes> B, self-contained, offline). Use
present to hand it to the user.` Die Datei liegt unter
`<Session>/inline-charts/chat-ablauf.html` und enthält Mermaid inline
(Zoom/Pan, Theme-Umschalter, SVG-/PNG-Export) — kein `src`, kein CDN.

### 4. `serve_vega` — Offline-Chart mit vega-embed-Actions

```json
{
  "spec": {
    "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
    "data": { "values": [{ "x": 1, "y": 4 }, { "x": 2, "y": 9 }, { "x": 3, "y": 6 }] },
    "mark": { "type": "line", "point": true },
    "encoding": {
      "x": { "field": "x", "type": "quantitative" },
      "y": { "field": "y", "type": "quantitative" }
    }
  },
  "title": "Messreihe"
}
```

Anschließend den Rückgabepfad mit `present` übergeben, damit die Datei als
Deliverable erscheint.

### 5. `openInBrowser` einmal ausprobieren

```yaml
- insert:
    - id: inline-charts
      name: '@local/inline-charts'
      config:
        outputDir: inline-charts
        openInBrowser: true
        allowExternalData: []
```

Der nächste `serve_*`-Aufruf schreibt die Datei und startet sie zusätzlich im
Standardbrowser; der Tool-Aufruf kehrt sofort zurück.
<!-- /otto:config -->

---

## Sicherheit

- Mermaid läuft mit `securityLevel: "strict"` und ohne HTML-Labels; keine
  Click-Handler. Quellen mit `click`-Direktiven oder `%%{init`-Overrides werden
  vom Host abgelehnt.
- Vega-Specs werden rekursiv geprüft: `data.url`, `file://`, `http(s)://` und
  Loader-Zugriffe sind blockiert. Nur `data.values` ist erlaubt; ein Opt-in über
  die Config-Allowlist `allowExternalData` ist möglich, Default ist leer.
- Eingaben sind auf `maxInputBytes` begrenzt (Default 256 KiB) und dürfen keine
  Null-Bytes enthalten.
- Dateinamen werden saniert (kein Pfad-Traversal, keine reservierten
  Windows-Namen, kein Überschreiben) und nur **innerhalb** des
  Session-Arbeitsverzeichnisses geschrieben.
- Keine Shell: `openInBrowser` startet den Systembefehl mit `shell: false`,
  Argumentliste und sofortigem `unref()`.
- Das Plugin baut **keine** eigene Deployment-Policy. Diese bleibt beim Harness:
  `tools/pre-execute` für erweiterbare Allow/Deny/Ask-Policy, `ctx.tools.guard()`
  für den finalen monotone Deny.

---

## Abweichungen und offene Punkte

Die Liste der bewussten Abweichungen von der Aufgabenstellung steht in
[specs.md, Abschnitt 9](specs.md#9-bewusste-abweichungen-von-der-aufgabenstellung)
und wird dort laufend gepflegt.
