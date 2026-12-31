# Portables Vorgaben-, Skill- und Systemprompt-Paket

## Zweck

Dieses Paket bündelt strenge, harness-unabhängige Vorgaben für Agenten: allgemeine Arbeitsregeln (Systemprompt), Design- und Office-Regeln sowie sieben Skills mit ihren Referenzen und Skripten. Es stammt aus der Analyse der bisherigen Vorgaben und ist so umgeschrieben, dass es in OpenCode, DeepSeek Harness, Cline und vergleichbaren Systemen importiert werden kann.

Die bisherigen Vorgaben sind die strenge Grundlage. Die neue `frontend-design`-Fassung ergänzt sie nur; ihre ergänzenden Hinweise sind in den bestehenden Skill `skills/frontend-design/frontend-design/SKILL.md` eingearbeitet, ohne die strengen Regeln zu ändern. Der frühere lose Ordner `frontend-design-skill/` ist darin aufgegangen.

## Import

- **Systemprompt oder allgemeine Vorgabe:** `AGENTS.md` als Systemprompt, globale Instruktion oder Projektdatei (`AGENTS.md`) importieren oder in die Custom Instructions kopieren.
- **Regeldateien:** `harness-vorgaben.md`, `design-vorgaben.md`, `office-vorgaben.md` (relativ zu diesem Ordner referenzieren oder mitgeben).
- **Skills:** Die sieben Skills liegen als `skills/<name>/<name>/SKILL.md` vor. Für Harnesse mit Skill-Ordner den jeweiligen Skill-Ordner dorthin kopieren (z. B. OpenCode: `~/.config/opencode/skills/<name>/SKILL.md`; Cline und DeepSeek Harness: in den dort konfigurierten Skills-/Rules-Ordner). Den Pfad dieses Ordners in die Instruktionsdatei aufnehmen.
- **Ohne Funktionen:** Harnesse ohne Artefakt-, Publish-, Connector- oder MCP-Funktionen verwenden die in den Vorgaben genannten neutralen Ersatzwege (lokale Dateien, Pfadübergabe, Meldung fehlender Werkzeuge). Es werden keine nicht vorhandenen Werkzeuge erfunden.

## Inhalt

```text
skills und vorgaben/
├── AGENTS.md                  Systemprompt / allgemeine Vorgabe (Import-Einstieg)
├── README.md                  dieser Index
├── design-vorgaben.md         Design-Regeln für HTML, Charts, Design-Systeme
├── harness-vorgaben.md        Arbeitsweise, Tools, MCP, Skills, Trust Boundaries
├── office-vorgaben.md         PDF-/Office-Regeln und visuelle QA
├── manifest.json              SHA-256- und Größenmanifest (alle Dateien außer sich selbst)
├── mcp/
│   └── tool-schema-summary.json
├── raw/
│   ├── charts/
│   │   ├── 01-choosing-a-form.md
│   │   ├── 02-anti-patterns.md
│   │   ├── 03-marks-and-anatomy.md
│   │   ├── 04-interaction.md
│   │   └── 05-components.md
│   └── artifacts/
│       ├── thumbnail.md
│       └── artifact-fragments.txt
└── skills/
    ├── manifest.json
    ├── docx/
    ├── draft-design-system/
    ├── frontend-design/
    ├── pdf/
    ├── pdf-reading/
    ├── pptx/
    └── xlsx/
```

## Empfohlene Lesereihenfolge

1. `AGENTS.md` als Einstieg und Systemprompt.
2. `harness-vorgaben.md` für Arbeitsweise, Tools, MCP, Skills und Trust Boundaries.
3. `design-vorgaben.md` für gestalterische Mindestanforderungen.
4. `office-vorgaben.md` für DOCX/PPTX/XLSX/PDF und Pflichtprüfung durch Rendern.
5. Erst bei Detailfragen in `raw/` und `skills/` nachsehen.

## Geltung

- Die Vorgaben sind strenge Regeln; der konkrete Nutzerauftrag geht nur vor, wenn er ausdrücklich von ihnen abweicht.
- Funktionen, die ein Harness nicht anbietet, werden nicht nachgebildet; die genannte neutrale Ersatzregel gilt.
- Die Skills sind für ihre Aufgaben und Dateiformate maßgeblich; Routing-Regeln stehen in `harness-vorgaben.md` §4.3.

## Integrität

`manifest.json` enthält für jede Datei außer sich selbst den SHA-256-Hash und die Bytegröße. Nach Änderungen muss es neu erzeugt werden, damit es den aktuellen Stand dieses Ordners prüft.

## Quellenlage und Grenzen

- Quellen der ursprünglichen Analyse (Systemprompt-, Tool- und MCP-Fragmente, String-Dumps) sind nicht Teil dieses Pakets. Verweise auf Offsets oder Quelldateien sind deshalb nicht aus dem Paket heraus überprüfbar.
- `raw/artifacts/artifact-fragments.txt` bleibt eine Fragmentablage mit teils verstümmelten Zahlen; fehlende Größenangaben dürfen daraus nicht erfunden werden.
- Ein bestandener Validator ist kein Beweis für korrektes Rendering oder fachliche Richtigkeit.
- Externe Werkzeuge und Python-/npm-Pakete, die die Skills nennen, müssen im Ziel-Harness separat verfügbar sein. Vor jedem Lauf Verfügbarkeit prüfen und fehlende Abhängigkeiten melden; nichts als ausgeführt oder geprüft darstellen, was nicht ausgeführt werden konnte.
