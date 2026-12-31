<div align="center">
  <img src="assets/mica-code-256.png" width="112" alt="Mica-code" />
  <h1>Mica-code</h1>
  <p><strong>Ruhiger KI-Desktop-Chat in Rust und GPUI – mit Coding-Sandbox, nativen Dokumentwerkzeugen und statischen Diagrammen. Vollständig offline baubar für Windows und Linux.</strong></p>

[![Lizenz: MIT](https://img.shields.io/badge/Lizenz-MIT-2f855a?style=flat-square)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/Rust-1.88%2B-dea584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
![GPUI](https://img.shields.io/badge/UI-GPUI-1f6feb?style=flat-square)
[![Plattform: Windows x64 | Linux x64](https://img.shields.io/badge/Plattform-Windows%20x64%20%7C%20Linux%20x64-475569?style=flat-square)](#offline-build)
[![Laufzeiten: Deno 2.9.0 · Pyodide 314.0.0](https://img.shields.io/badge/Laufzeiten-Deno%202.9.0%20%C2%B7%20Pyodide%20314.0.0-0f766e?style=flat-square)](#sandbox-und-laufzeiten)
[![Git LFS](https://img.shields.io/badge/Git-LFS-f97316?style=flat-square)](.gitattributes)

[Funktionen](#funktionen) · [Schnellstart](#schnellstart) · [Sandbox](#sandbox-und-laufzeiten) · [Offline-Build](#offline-build) · [Bundle-Inhalt](#bundle-inhalt)

</div>

---

Mica-code ist eine eigenständige Desktop-App für Windows und Linux. Sie verbindet eine aufgeräumte Chat-Oberfläche mit austauschbaren Modell-Providern, einer abgeschotteten Coding-Sandbox und Werkzeugen, die Dateien, Office-Dokumente und PDFs direkt auf dem Rechner verarbeiten. Diagramme entstehen lokal als statische SVGs.

Die App braucht keine DeepSeek-Harness-Installation und verändert keine vorhandene Harness-Konfiguration. Dieses Repository ist ein **vollständiges Selbstbau-Bundle**: Quellcode, 1.437 vendorte Crates, app-lokale Laufzeiten, Assets, Lizenzen und Build-Skripte. Fertige Binaries, `target/` und `dist/` sind nicht enthalten.

## Funktionen

- **Chat mit Transparenz** — Thinking-, Tool- und Dateiänderungsanzeige sowie Token-, Kontext- und Kostendarstellung direkt im Gespräch.
- **Provider im Composer** — LM Studio, Mistral API, OpenRouter und ClinePass werden unterstützt und lassen sich pro Sitzung wechseln.
- **Chat- und Code-Modus** — Sitzungen mit eigenem Projektordner; der normale Chat bleibt erhalten, die Sandbox dient für Berechnungen, Code-Tests und Werkzeugaufrufe.
- **Optionale Sandbox-Konsole** — manuelle TypeScript-Tests direkt in der App.
- **Native Werkzeuge** — Datei-, Office- und PDF-Werkzeuge sowie app-lokale Deno- und Pyodide-Laufzeiten für Code und Python.
- **MCP-Connectoren** — Exa Websuche und Hugging Face als Streamable-HTTP-MCP-Server.
- **Statische Diagramme** — Mermaid, Vega und Vega-Lite werden lokal als SVG gerendert; keine HTML-/JavaScript-Interaktivität in Diagrammkarten, keine externen Chart-Origins ohne Freigabe.
- **Hybride Titelleiste unter Linux/Wayland** — 48-px-Zeile mit voller Drag-Fläche, Verschieben erst ab 4 px Bewegung, Doppelklick-Zoom und selektiv okkludierten Bedienelementen.
- **Helles, dunkles oder systemabhängiges Erscheinungsbild.**

## Architektur

```mermaid
flowchart LR
    App["mica-app<br/>GPUI-Oberfläche"] --> Backend["mica-backend<br/>Engine und Werkzeuge"]
    Backend --> Domain["mica-domain<br/>Konfiguration, Sitzungen, Nutzung"]
    Backend --> Providers["LM Studio · Mistral · OpenRouter · ClinePass"]
    Backend --> MCP["Exa und Hugging Face (MCP)"]
    Backend --> Sandbox["Deno-Sandbox und Pyodide"]
    Backend --> Docs["Datei-, Office- und PDF-Werkzeuge"]
    Backend --> Charts["Mermaid · Vega · Vega-Lite → SVG"]
```

| Crate | Aufgabe |
| --- | --- |
| `crates/mica-domain` | Datenmodell: Konfiguration, Sitzungen, Projekte, Nutzung, Modell- und Skill-Einstellungen |
| `crates/mica-backend` | Engine, Werkzeuge, Sandbox-Läufe, MCP, Diagramme, Freigaben, Zeitpläne |
| `crates/mica-app` | GPUI-Oberfläche inklusive Chat-, Einstellungs- und Aktivitätsdarstellung sowie Hybrid-Titelleiste |

## Schnellstart

```bash
git lfs install
git clone https://github.com/D4NNY-143/Mica-code.git
cd Mica-code
```

Die beiden Deno-Binaries werden über Git LFS verwaltet. Ohne `git lfs install` landen nur Platzhalter auf der Platte und die Sandbox-Laufzeiten fehlen.

Beim ersten Start ohne lokale Konfiguration gelten die Defaults aus `AppConfig::default()` (siehe [Standardwerte](#standardwerte)). Danach in den **Einstellungen** Anbieter und Modell wählen. API-Schlüssel liegen im nativen Betriebssystem-Keyring unter dem Service `org.mica.code` — Windows Credential Manager, macOS Keychain oder unter Linux der Secret Service — alternativ in Umgebungsvariablen. Die App lädt keine `.env`-Datei automatisch.

| Anbieter/Connector | Standard-URL | Umgebungsvariable |
| --- | --- | --- |
| LM Studio | `http://127.0.0.1:1234/v1` | `LMSTUDIO_API_TOKEN` (optional) |
| Mistral API | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` |
| OpenRouter | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |
| ClinePass | `https://api.cline.bot/api/v1` | `CLINE_API_KEY` |
| Exa MCP | `https://mcp.exa.ai/mcp` | `EXA_API_KEY` |
| Hugging Face MCP | `https://huggingface.co/mcp` | `HF_TOKEN` |

`.env.example` enthält ausschließlich leere Werte als Vorlage. Secrets gehören nicht in den Chat, in `config.json` oder in Commits. Lokale Einstellungen speichert die App über `ProjectDirs` unter der App-ID `org.Mica.Mica-code`.

## Sandbox und Laufzeiten

`run_code` startet jeden Aufruf in einem frischen Deno-Prozess: Netzwerk, Umgebung, Systemzugriffe, Subprozesse und FFI sind gesperrt, Zugriffe bleiben auf den ausgewählten Workspace begrenzt. Zeitlimits, Prozessabbruch, Output-Limits und serielle verschachtelte Aufrufe sind eingebaut. `run_python` nutzt dieselbe Deno-Laufzeit mit Pyodide.

Die Runtime-Suche verwendet weder `PATH` noch unversionierte `tools/deno`-Dateien oder beliebige Vorfahrenordner. Sie prüft:

1. ein absolut gesetztes `MICA_TOOLS_DIR`,
2. `tools/` direkt neben der Anwendungs-EXE im stagierten Layout,
3. `<bundle>/tools` beim bekannten Cargo-Layout `target/<triple>/<profil>/`,
4. das bisherige AppData-Tools-Verzeichnis als Fallback.

Akzeptiert werden nur die versionierte Plattformablage `deno-2.9.0/<os>-<arch>/` und die frühere versionierte AppData-Ablage. Dadurch funktioniert sowohl ein Build direkt aus diesem Verzeichnis als auch eine kopierte EXE mit benachbartem `tools/`-Ordner. Wähle für den Code-Modus ein **separates Projektverzeichnis** — der erkannte Bundle-Stamm, seine Laufzeiten und die AppData-Pfade werden als Sandbox-Projektordner ausdrücklich abgelehnt.

Datei-, Patch- und Projektwerkzeuge verwenden dieselbe Workspace-Grenze. Löschen, Verschieben und Computer-use-Aktionen benötigen ausdrückliche Freigaben; der Plan Mode erzwingt Read-only-Zugriffe. Websuche läuft ausschließlich über den konfigurierten Exa-MCP-Connector.

Die optionalen qpdf-, Info-ZIP- und Tesseract-Fallbacks sind ohne Konfiguration deaktiviert. Für ihre Nutzung müssen `MICA_QPDF_EXECUTABLE`, `MICA_INFOZIP_EXECUTABLE`, `MICA_TESSERACT_EXECUTABLE` und `MICA_TESSDATA_DIR` in der Prozessumgebung auf absolute Pfade zeigen — auch hier ohne `PATH`-Suche. Die nativen Rust-Werkzeuge benötigen diese Fallbacks nicht.

## Bundle-Inhalt

| Pfad | Inhalt |
| --- | --- |
| `crates/`, `Cargo.toml`, `Cargo.lock` | Vollständiger Rust-Workspace und gepinnte Abhängigkeitsversionen |
| `.cargo/config.toml` | Source-Ersatz durch `vendor/` und erzwungener Offline-Modus |
| `vendor/` | 1.437 Crate-Verzeichnisse einschließlich ihrer jeweiligen Lizenzdateien |
| `assets/`, `licenses/` | Anwendungsicons und Projekt-/Referenzlizenzen |
| `references/rust-gpui-hybrid-decorations/` | Vollständiges, unverändertes Hybrid-Referenzpaket mit SHA-256-Manifest und Provenienz; Compositor-Dateien nur als Snapshot |
| `tools/deno-2.9.0/windows-x86_64/` | Gepinnte Deno-Laufzeit für Windows x64 (Git LFS) |
| `tools/deno-2.9.0/linux-x86_64/` | Gepinnte Deno-Laufzeit für Linux x64 (Git LFS) |
| `tools/pyodide-314.0.0/` | Pyodide, Standardbibliothek und benötigte Wheels |
| `tools/licenses/` | Deno-, Pyodide- und Wheel-Lizenzen mit Quell- und Hash-Nachweisen |
| `tools/runtime-manifest.json` | Versionen, offizielle Quellen und SHA-256-Werte der Laufzeiten |
| `scripts/` | Offline-Build und Staging für Windows und Linux |
| `docs/skills-tools-und-vorgaben/` | Kuratierte Vorgaben, Skills und Werkzeuge: `skills und vorgaben` (`AGENTS.md`, Design-/Office-/Harness-Regeln, sieben Skills), `System-Prompt`, Inline-Charts, LM-Studio-Helfer, Tokenverbrauch und Hybrid-Referenz |

Dieselben Vorgaben, Skills und Werkzeuge stehen als eigenständiges Import-Repository unter [D4NNY-143/Mica-Code-prompts](https://github.com/D4NNY-143/Mica-Code-prompts) bereit — mit `IMPORT.md`, `import/import.mjs` und direkter Installation für OpenCode, DeepSeek Harness, Cline oder generische Ziele.

Rust-Compiler, Linker, MSVC-/Linux-Systembibliotheken und sonstige Betriebssystem-Buildvoraussetzungen sind **nicht** Bestandteil des Bundles.

## Offline-Build

Voraussetzung ist Rust 1.88 oder neuer. Alle Builds verwenden `--locked --offline` und die relative `.cargo/config.toml`.

### Windows x64

Benötigt werden die MSVC-Rust-Toolchain, Visual Studio 2022 Build Tools mit C++-Werkzeugen und libclang. Passe die beiden Pfade an deine Installation an und starte das Skript:

```bat
set "VCVARS64=C:\build-tools\vcvars64.bat"
set "LIBCLANG_PATH=C:\build-tools\libclang\bin"
scripts\build-windows.cmd
```

Alternativ direkt:

```bat
cargo +stable-x86_64-pc-windows-msvc build --locked --offline --release -p mica-app --target x86_64-pc-windows-msvc
```

### Linux x64

Benötigt werden Rust, ein C-Linker, libclang, `pkg-config`, `sha256sum`, die GPUI-Systembibliotheken und D-Bus-Entwicklungsdateien, unter Debian/Ubuntu beispielsweise `libdbus-1-dev`. Das Skript prüft Architektur, Cargo, `pkg-config`, D-Bus, das Hybridmodul und die Hybrid-Referenz-Hashes, installiert aber nichts:

```bash
bash scripts/build-linux.sh
```

Alternativ direkt:

```bash
cargo build --locked --offline --release -p mica-app --target x86_64-unknown-linux-gnu
```

### Linux-Hybrid-GPUI

Die Linux-Darstellung verwendet `crates/mica-app/src/hybrid_chrome.rs` mit Wayland-App-ID `mica-code`, `WindowDecorations::Server`, einer 48-px-Zeile und der aktuellen 4-px-Drag-Logik aus der mitgelieferten Referenz. Die Dateien unter `references/rust-gpui-hybrid-decorations/` sind Bestandteil des Bundles; `build-linux.sh` prüft deren SHA-256-Manifeste vor dem Kompilieren.

Für die drei vom Compositor gezeichneten Buttons muss der verwendete Mica-Compositor die App-ID `mica-code` in seiner geprüften Hybrid-Allowlist führen. Der mitgelieferte C-Snapshot ist keine Drop-in-Ersatzdatei und wird weder kompiliert noch installiert; das Build-Skript verändert keine Compositor-Konfiguration. Ohne dieses Opt-in kann eine normale Server-Titelleiste erscheinen. X11 wird nicht in den Hybridmodus geschaltet.

Beide Skripte erzeugen nach erfolgreichem Build `dist/windows-x86_64` beziehungsweise `dist/linux-x86_64` mit EXE beziehungsweise Binärdatei, `tools/`, Assets und Lizenzen. Ein vorhandener Zielordner wird aus Sicherheitsgründen nicht überschrieben; benenne oder entferne ihn vor einem erneuten Staging selbst.

## Tests

Die Tests verwenden ebenfalls die vendorten Quellen:

```bash
cargo test --locked --offline -p mica-domain
cargo test --locked --offline -p mica-backend
cargo test --locked --offline -p mica-app
```

Mit nativen Charts unter Windows/MSVC:

```bat
cargo +stable-x86_64-pc-windows-msvc test --locked --offline -p mica-backend --features charts --target x86_64-pc-windows-msvc
```

Umgebungsabhängige Tests für installierte Laufzeiten oder lokale Mock-Server sind entsprechend gekennzeichnet und werden nicht still als erfolgreich behandelt, wenn ihre Voraussetzungen fehlen.

## Standardwerte

| Einstellung | Standard |
| --- | --- |
| Ausgewählter Provider | LM Studio |
| LM-Studio-Basis-URL | `http://127.0.0.1:1234/v1` |
| Modell | leer; im UI auswählen |
| Farbschema | System |
| Reasoning Effort | Auto |
| Exa- und Hugging-Face-MCP | deaktiviert |
| Modellstandardwerte und versteckte Modelle | keine Einträge |
| KoboldCpp-Overrides | keine Einträge; Backend nur vorbereitet |
| Externe Chart-Origins | keine Freigaben |
| API-Schlüssel und Tokens | leer beziehungsweise nicht im Repository |
| Runtime-Verzeichnis | Bundle-Erkennung, danach AppData; `MICA_TOOLS_DIR` ist leer |
| Optionale qpdf-/Info-ZIP-/Tesseract-Fallbacks | nicht konfiguriert; native Rust-Werkzeuge bleiben aktiv |

Die übrigen Provider verwenden ihre dokumentierten Standard-URLs ohne im Bundle hinterlegte Zugangsdaten.

## Bekannte Grenzen

- Modellstandardwerte und KoboldCpp sind vorbereitete Einstellungen und verändern derzeit keine ChatRequests oder Prozesse.
- Die Kontext- und KV-Anzeige verwendet konfigurierte Kapazitäten und Schätzwerte, keine kontinuierliche Live-KV-Messung.
- Diagramme sind statische SVGs, keine interaktiven HTML-/JavaScript-Charts.
- Das Bundle enthält keine fertige Linux-Binärdatei. Die Hybrid-App-Seite ist im Linux-Build enthalten; Compositor-Allowlist, Ziehen, Doppelklick, Fensterbuttons, Fullscreen und Skalierung müssen auf dem Zielsystem gebaut und interaktiv geprüft werden.
- `vendor/` ersetzt keine Rust-Toolchain und keine Betriebssystem-SDKs.

## Lizenz und Hinweise

Siehe [LICENSE](LICENSE) und [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Zusätzliche Lizenztexte und Quellenachweise liegen unter `tools/licenses/`; die Crate-eigenen Lizenzen bleiben in `vendor/` erhalten. Das Hybrid-Referenzpaket unter `references/rust-gpui-hybrid-decorations/` stammt unverändert aus dem mitgelieferten `rust-gpui-hybrid-decorations`-Paket. Projekt- und Drittanbieternamen bleiben aus Funktions- und Lizenzgründen erhalten; persönliche lokale Daten sind nicht Bestandteil dieses Bundles.
