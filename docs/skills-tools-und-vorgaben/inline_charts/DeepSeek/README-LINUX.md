# Inline-Charts für DeepSeek Harness — Installation auf Linux

Dieses Paket macht ein zweites DeepSeek Harness (DSH) auf einem Linux-Rechner
chart-fähig: Diagramme und Datencharts erscheinen dann **direkt in der Antwort**
als lebende Karte aus einem Markdown-Zaun — ohne Server, ohne Netzwerk, ohne
externe CDNs.

Herkunft: DSH Desktop **0.2.2-rc.3** (Build `6b729fe`), Windows 11.
Gebündelte Engines (offline im Paket): **mermaid 12.3.0**, **vega 6.4.0**,
**vega-lite 6.5.0**, **vega-embed 7.3.0**.

---

## Kurzfassung

```bash
# 1. Paket ablegen — ausserhalb von ~/.dsh
mkdir -p ~/projekte
cp -r /pfad/zu/diesem/ordner/inline-charts ~/projekte/inline-charts

# 2. Integritaet pruefen (optional, empfohlen)
sha256sum -c MANIFEST.sha256

# 3. Installieren — im DSH:  Plugins > Add plugin  >  ~/projekte/inline-charts
#    (oder das Modell ruft plugin_manager install_bundle mit diesem Pfad auf)

# 4. Im DSH eine NEUE Session oeffnen und unten den Fence-Test einfuegen.
```

Nichts zu bauen, nichts zu installieren: `lib/client.js` (6,5 MB, gebaute
Browser-Hälfte) und `vendor/*.iife.js` (fertige Engines) liegen bei.

---

## 1. Was das Paket ist

Ein DSH-Bundle mit zwei Hälften, die über `package.json` deklariert sind:

| Hälfte | Datei | Wirkung |
|---|---|---|
| Host | `index.js` + `lib/tool-contract.js` + `lib/chart-html.js` | registriert vier Tools: `inline_mermaid`, `inline_vega`, `serve_mermaid`, `serve_vega` |
| Client | `lib/client.js` (aus `client/**` gebaut) | rendert die Karten im Chat **und** ersetzt `mermaid`-/`vega`-/`vega-lite`-Zäune im Antworttext |

Die Client-Hälfte kommt über `"dsh": { "client": { "platform": "web" } }` in
`package.json` automatisch in den Boot-Graph; der Host-Patch `cordis.patch.yml`
trägt die Tool-Zeile ein. Beides ist bereits korrekt gesetzt — nicht ändern.

**Die Anzeige im Chat kommt aus dem Zaun, nicht aus dem Tool.** Ein Tool-Aufruf
landet in der Tool-Zeile und wird beim Abschluss des Turns eingeklappt; ein
Zaun im Antworttext bleibt sichtbar. Deshalb ist die Modell-Anweisung
(`AGENTS-charts.md`) wichtig.

---

## 2. Was im Ordner liegt

```
inline-charts/
├── package.json            Manifest: Name, dsh.bundle, dsh.client, Skripte
├── index.js                Host: die vier Tools
├── cordis.patch.yml        Host-Patch (id inline-charts, Konfig-Defaults)
├── cordis.yml              Nur für `pnpm dsh web --patch` aus einem Quell-Checkout
├── icon.svg                Icon in der Plugin-Liste
├── locale/                 de.json, en.json (Katalogtexte der Plugin-Seite)
├── docs/
│   ├── CHART_REFERENCE.md  Referenz für Modelle: Zaun, Interaktion, Grenzen
│   ├── DETAIL.md           Stub für die Detailseite
│   └── preview.svg
├── design-guidelines.md    Gestaltungsvorgabe (Palette, Ruhe, ein Akzent)
├── README.md               Entwickler-README des Pakets (Windows-Pfade, s. u.)
├── specs.md                Spezifikation des Pakets
├── client/                 QUELLE der Browser-Hälfte + Design-System
│   ├── chart.css           Tokens, Karte, Tooltip, Skeleton, Animationen
│   ├── chart-theme.js      Paletten + Vega-Config (hell/dunkel) + Mermaid-Init
│   ├── chart-motion.js     Einblend-Messung auf dem gerenderten SVG
│   ├── chart-style.js      CSS als eine Konstante (Build-Marker)
│   ├── ui.js               Karten-Chrome, Theme-Erkennung, SVG-Werkzeuge
│   ├── mermaid-card.js, vega-card.js, fence.js, storage.js, vendor.js, index.js
├── lib/
│   ├── client.js           GEBAUTES Browser-Bundle (6,5 MB) — nicht editieren
│   ├── tool-contract.js    Tool-Vertrag (args/output/Fehler)
│   └── chart-html.js       eigenständige HTML-Seiten für serve_*
├── vendor/
│   ├── mermaid.iife.js     5,2 MB, offline
│   ├── vega.iife.js        0,86 MB, offline (vega + vega-lite + vega-embed)
│   └── README.md, pins.json, *-report.json
├── build/                  Build- und Prüfskripte (Node, keine Windows-Bindung)
└── test/                   119 Tests (nur Node-Bordmittel) + Fixtures
```

Windows-spezifisch und unter Linux **nicht nötig**: `sync-to-profile.ps1`
(siehe Stolpersteine).

---

## 3. Voraussetzungen

- Ein DSH mit aktivem Profil (Desktop oder CLI, mit Web-Oberfläche).
- **Kein** Netzwerk, **kein** pnpm, **kein** Build-Schritt für den Betrieb.
- Node ≥ 20 nur, wenn du die Tests laufen lassen oder neu bauen willst.
- Schreibrecht auf das Profilverzeichnis (macht der Installer).

Pfad-Fakten unter Linux: DSH nutzt `~/.dsh` (dasselbe wie unter Windows).
Das Profil liegt unter `~/.dsh/profiles/<profilname>/`; die Umgebungsvariable
`DSH_PROFILE_DIR` nennt dieses Verzeichnis in jeder Shell des Harness exakt.

---

## 4. Installieren

**Empfohlen (laut DSH-Dokumentation): das Paket außerhalb von `$DSH_HOME` ablegen**
und als lokales Verzeichnis installieren. Grund: Pakete unter `~/.dsh` können bei
Profil-Reparaturen oder Neuinstallationen mit weggeräumt werden.

1. Ordner kopieren, z. B. nach `~/projekte/inline-charts` (siehe Kurzfassung).
2. Im DSH: **Plugins → Add plugin** → lokales Verzeichnis wählen →
   `~/projekte/inline-charts`.
   Wenn dein Modell das Werkzeug `plugin_manager` hat, geht auch
   `action: install_bundle` mit genau diesem absoluten Pfad als `target`.
3. Das war es. Der Installer trägt ein:
   - `"@local/inline-charts": "link:<absoluter Pfad>"` in die
     Profil-`package.json`,
   - den Eintrag in `dsh.profile.bundles`,
   - einen Symlink `node_modules/@local/inline-charts` (unter Windows war es eine
     Junction — funktional dasselbe).

**Nicht von Hand machen:** Profil-`package.json` oder `cordis.patch.yml` editieren,
`pnpm install` im Profilverzeichnis laufen lassen. Der Installer erledigt das und
ein handgeschriebener Zustand ist die häufigste Fehlerquelle.

Nach der Installation: **neue Session** öffnen. Bereits laufende Sessions haben
die Client-Hälfte noch nicht geladen; ein Seiten-Reload (Strg+Shift+R bzw.
Ctrl+Shift+R) hilft, ein Neustart ist nicht nötig.

---

## 5. Prüfen — Checkliste

1. **Plugins-Seite**: Zeile `@local/inline-charts` existiert und ist aktiv.
2. **Neue Session**, Frage: „Welche Tools hast du für Diagramme?" →
   `inline_mermaid`, `inline_vega`, `serve_mermaid`, `serve_vega`.
3. **Fence-Test** — den folgenden Block als Antwort eines Modells erzeugen lassen
   (oder von Hand in eine Assistant-Antwort einfügen; der Client rendert ihn):

   ````text
   ```mermaid
   flowchart LR
     A[Anfrage] --> B{Zaun?}
     B -->|ja| C[Karte im Text]
     B -->|nein| D[Tool-Zeile]
   ```
   ````

   Erwartung: eine Karte mit abgerundeten Knoten, weichem Schatten, ruhigem
   Grid — nicht ein grauer Codeblock mit der Aufschrift `mermaid`.
4. **Vega-Test**:

   ````text
   ```vega-lite
   { "$schema": "https://vega.github.io/schema/vega-lite/v5.json",
     "data": { "values": [{ "k": "A", "v": 12 }, { "k": "B", "v": 19 }] },
     "mark": "bar",
     "encoding": { "x": { "field": "k", "type": "nominal" },
                   "y": { "field": "v", "type": "quantitative" } } }
   ```
   ````

   Erwartung: abgerundete Balken, gestricheltes Grid ohne Achsenlinie, Tooltip
   beim Überfahren, Balken wachsen beim Erscheinen von der Basis.
5. **Dark Mode**: System- oder App-Theme auf dunkel stellen — die Karte muss ihren
   eigenen dunklen Tokensatz ziehen (kein weißes Rechteck im dunklen Chat).
6. **Export**: an der Karte „Save SVG" → Datei öffnen; die Rundungen und der
   Schatten müssen im eigenständigen SVG erhalten sein.
7. **Reduzierte Bewegung**: `prefers-reduced-motion: reduce` im System setzen →
   keine Animationen, Chart erscheint sofort vollständig.

---

## 6. Konfiguration

Aus `cordis.patch.yml` (Defaults sind bewusst sicher):

| Schlüssel | Default | Bedeutung |
|---|---|---|
| `maxInputBytes` | `262144` | Obergrenze für Mermaid-Quelltext / Vega-Spec |
| `outputDir` | `inline-charts` | Zielordner der `serve_*`-Dateien, relativ zum Session-Arbeitsverzeichnis |
| `openInBrowser` | `false` | `true` startet nach `serve_*` `xdg-open` (kurzlebig, kein Server) |
| `allowExternalData` | `[]` | Allowlist exakter Origins für `vega` `data.url`; leer = nur `data.values` |

Änderungen über die Plugin-Liste/Einstellungen des DSH oder den Patch des
installierenden Bundles — nicht per Direkt-Edit im Profil.

---

## 7. Modell-Anweisung (wichtig für „ohne Nachfragen")

Ohne Anweisung beschreibt ein Modell Diagramme in Worten statt sie zu zeichnen.
`AGENTS-charts.md` in diesem Ordner ist der fertige Abschnitt für die `AGENTS.md`
des Ziel-Harness (z. B. `~/.dsh/AGENTS.md` oder die `AGENTS.md` des
Workspace-Roots). Übernehmen und den Pfad zur Referenz anpassen:

```text
… installierten Plugin-Ordner: ~/projekte/inline-charts/docs/CHART_REFERENCE.md
```

---

## 8. Was `serve_mermaid` / `serve_vega` tun

Sie schreiben **eine** eigenständige Offline-HTML in `./inline-charts/` (relativ
zum Session-Arbeitsverzeichnis), mit Zoom/Pan, Theme-Umschalter und SVG/PNG-Export.
Kein Server, kein Port, kein Hintergrundprozess. `openInBrowser: true` startet
zusätzlich `xdg-open` (unter Linux) und kehrt sofort zurück.

---

## 9. Neu bauen und Tests (optional)

Im Paket ist alles fertig gebaut. Nur nötig, wenn du `client/**` oder
`vendor/README`-Themen änderst:

```bash
cd ~/projekte/inline-charts

# Browser-Hälfte neu bauen — braucht NUR Node, nutzt die vorhandenen vendor/*.iife.js
node build/build-client.mjs

# Engines neu bündeln — braucht pnpm + Netz (laedt die gepinnten Versionen)
pnpm install
node build/build-vendor.mjs
```

Prüfen:

```bash
node --test "test/*.test.mjs"            # 119 Tests, nur Node-Bordmittel
node build/verify-design-system.mjs      # braucht vega/vega-lite (pnpm install)
```

Das Design-System änderst du in `client/chart.css` (Tokens:
`--chart-radius`, `--chart-shadow`, `--chart-font`, `--chart-duration`,
`--chart-c1 … --chart-c8`) und in `client/chart-theme.js` (Paletten, Vega-Config,
Mermaid-Init). Danach `node build/build-client.mjs` und die Seite neu laden.

---

## 10. Stolpersteine

| Symptom / Datei | Ursache und Abhilfe |
|---|---|
| `cordis.yml` enthält `name: '<ABSOLUTER_PFAD_ZU_DIESEM_ORDNER>'` | Nur für den Start aus einem Quell-Checkout (`pnpm dsh web --patch ./inline-charts/cordis.yml`). Vorher den Platzhalter durch den absoluten Pfad dieses Ordners ersetzen, z. B. `/home/du/projekte/inline-charts`. Für die normale Installation irrelevant. |
| `sync-to-profile.ps1` | Windows-PowerShell-Hilfsskript (kopiert Arbeitsquelle → installiertes Profil). Unter Linux nicht nötig; die Installation macht der Plugin-Manager. |
| `README.md`, `vendor/README.md`, `build/build-vendor.mjs` nennen `node ./build/build-vendor.mjs` | Nur Kommentare/Beispiele, kein Code-Pfad. |
| Zäune bleiben Codeblock | Client-Hälfte nicht geladen: Seite neu laden, prüfen ob die Plugin-Zeile aktiv ist, `lib/client.js` muss vorhanden sein. |
| „Mermaid could not render" | Syntaxfehler im Diagramm; die Karte zeigt Meldung + Quelle. `click`-Direktiven, `%%{init}%%`, externe URLs und Bilder sind absichtlich gesperrt. |
| Charts ohne Farbe/Rundung | Eine veraltete `lib/client.js` liegt im Paket — neu bauen (`node build/build-client.mjs`). |
| `lib/client.js` von Hand editieren | Nein: es ist ein Build-Artefakt (enthält die Engines als String-Literale). Quelle ist `client/**`. |
| Groß-/Kleinschreibung | Linux ist case-sensitiv; die Dateinamen im Paket sind durchgängig klein geschrieben. Beim Entpacken nichts umbenennen. |
| Kein Netz im Zielsystem | Kein Problem: Engines und Client sind eingebettet. Nur `build/build-vendor.mjs` und `pnpm install` brauchen Netz. |

---

## 11. Integrität

`MANIFEST.sha256` listet jede Datei dieses Ordners mit SHA-256 (Format von
`sha256sum`). Prüfen mit:

```bash
cd "/pfad/zu/DeepSeek" && sha256sum -c MANIFEST.sha256
```

61 Paketdateien plus diese beiden Anleitungen und das Manifest — 64 Dateien,
~12,8 MB (davon 6,5 MB gebautes Client-Bundle und 6,1 MB Engine-Bundles).
