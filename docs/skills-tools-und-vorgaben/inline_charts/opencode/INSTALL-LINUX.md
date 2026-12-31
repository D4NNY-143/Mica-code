# Inline-Charts für OpenCode Desktop — Installation auf Linux

Dieser Ordner enthält alles, was ein anderes OpenCode (Linux) braucht, damit es Diagramme als
gezeichnete Karten direkt im Chat anzeigt — Mermaid und Vega-Lite, mit Steuerung, Tooltips und
Animation.

```
opencode skills/
├── INSTALL-LINUX.md        ← diese Anleitung
├── instructions/
│   └── inline-charts.md    ← Regeln, die jede Sitzung im Kontext hat
├── skills/
│   └── inline-charts/      ← Skill mit SKILL.md + references/*.md
│       ├── SKILL.md
│       └── references/{haltung,design,vega-lite-muster,mermaid-typen}.md
└── plugin/                 ← das Plugin selbst (Server- + GUI-Teil)
    ├── src/                ← Quelltext (TypeScript)
    ├── dist/               ← vorgebautes GUI-Bundle
    ├── scripts/            ← selfcheck + Browser-Harness
    ├── docs/rezepte.md     ← 24 geprüfte Vorlagen
    ├── specs.md            ← jede Design-Entscheidung mit Messung
    └── package.json        ← Abhängigkeiten + Skripte
```

## 1. Voraussetzungen

- **OpenCode Desktop** (Linux: AppImage oder `.deb`) — die Inline-Karten sind eine Funktion der
  Desktop-Oberfläche, nicht der TUI.
- **Node.js ≥ 20** und `npm` (`node -v`).
- Schreibrechte auf `~/.config/opencode/`.

## 2. Plugin installieren

```bash
mkdir -p ~/.config/opencode/plugins
cp -r "opencode skills/plugin" ~/.config/opencode/plugins/opencode-inline-charts
cd ~/.config/opencode/plugins/opencode-inline-charts
npm install
npm run build
```

- `npm install` lädt `mermaid`, `vega`, `vega-lite`, `vega-embed`, `solid-js` und `@opencode/plugin`.
  `node_modules` ist absichtlich **nicht** mitgeliefert (enthält plattformspezifische Binaries).
- Fragt npm beim ersten Mal nach der Freigabe des `esbuild`-Installationsskripts:
  `npm install-scripts approve esbuild` (oder `npm config set ignore-scripts false`).
- `npm run build` erzeugt `dist/gui-experimental.cjs`. Das mitgelieferte Bundle stammt von einem
  Windows-Build, ist aber reines CommonJS und damit plattformunabhängig — neu bauen ist trotzdem
  sauberer, weil dabei die Linux-Pfade im Quelltext mitgehen.

**Prüfen (optional, empfohlen):**

```bash
npm run typecheck      # tsc --noEmit
npm run selfcheck      # 153 Prüfungen: Tools, Parser, Offline-Loader, Rezepte, Bundle
```

Ein Eintrag in `opencode.json` ist **nicht** nötig: OpenCode lädt Plugins aus
`~/.config/opencode/plugins/` automatisch.

## 3. Skill und Instruktion ablegen

```bash
mkdir -p ~/.config/opencode/skills ~/.config/opencode/instructions
cp -r "opencode skills/skills/inline-charts" ~/.config/opencode/skills/
cp "opencode skills/instructions/inline-charts.md" ~/.config/opencode/instructions/
```

Damit das Modell die Regeln **immer** im Kontext hat, in `~/.config/opencode/opencode.json`
(oder `opencode.jsonc`) eintragen:

```jsonc
{
  "instructions": [
    "~/.config/opencode/instructions/inline-charts.md"
  ]
}
```

Der Skill (`~/.config/opencode/skills/inline-charts/SKILL.md`) wird über seine Beschreibung
automatisch gefunden und bei Bedarf geladen; die `references/*.md` liest das Modell nur, wenn es sie
braucht.

## 4. Was danach passiert

1. Das Modell ruft `inline_mermaid` bzw. `inline_vega` auf. Das Tool **prüft** die Quelle
   (Mermaid-Parser bzw. `vega-lite.compile` + `vega.parse`) und antwortet mit einem Satz.
2. Den gezeichneten Block (` ```mermaid-chart ` / ` ```vega-chart `) schreibt das Modell **in die
   Antwort** — nicht ins Tool-Ergebnis (das ist im Desktop auf 240 px beschnitten) und nicht ins
   Reasoning (dort wird bewusst nicht gezeichnet).
3. Der Desktop ersetzt den Block durch die Karte: runde Balken, ruhiges Grid, Tooltip, Animation,
   einklappbares Steuerungsmenü, Zoom bei Mermaid.

## 5. Funktioniert es? Kurztest

Im Chat fragen: *„Zeichne ein Mermaid-Diagramm mit drei Knoten und ein Vega-Lite-Balkendiagramm mit
Slider.“* Erwartet:

- zwei Karten mit Rahmen, Radius und Schatten,
- beim Balkendiagramm ein „Steuerung“-Panel mit Regler und Auswahl, die die Werte live ändern,
- beim Mermaid-Diagramm „Steuerung“ mit ×1/×2/×5, Hover auf Knoten, Strg+Mausrad zoomt.

Wenn stattdessen Quelltext erscheint: Der Block hatte den falschen Sprach-Tag (`mermaid` statt
`mermaid-chart`) oder das GUI-Bundle wurde nicht geladen (`npm run build` erneut, App neu starten).

## 6. Optionen (optional)

In `opencode.json`, wenn das Plugin explizit genannt werden soll:

```jsonc
{
  "plugins": [
    {
      "package": "~/.config/opencode/plugins/opencode-inline-charts",
      "options": {
        "exportDir": ".opencode/charts",
        "mermaidTheme": "auto",
        "interactive": true,
        "defaultDownload": true
      }
    }
  ]
}
```

| Option | Standard | Bedeutung |
| --- | --- | --- |
| `exportDir` | `.opencode/charts` | Zielordner für `serve_*` |
| `mermaidTheme` | `auto` | `auto` = Design-System (hell/dunkel folgt der App), sonst `default`/`dark`/`neutral`/`forest`/`base` |
| `interactive` | `true` | Hover, Tooltips, Zoom, Steuerungspanel |
| `defaultDownload` | `true` | `serve_*` öffnet den Speichern-Dialog |

## 7. Grenzen

- **Kein Netzwerk**: der Renderer lädt keine Daten nach; Werte gehören in `data.values`. `data.url`
  mit `http(s)` wird abgelehnt (bewusste Entscheidung, siehe `plugin/specs.md` §4.1).
- **Mermaid `securityLevel`** bleibt auf `strict`; eine Quelle, die das ändern will, wird abgelehnt.
- **Mermaid-Animation** läuft nur auf dem ganzen SVG — CSS-`transform` auf einzelnen Knoten würde
  Mermaids eigene Positionierung überschreiben (siehe `plugin/specs.md` §4.9a).
