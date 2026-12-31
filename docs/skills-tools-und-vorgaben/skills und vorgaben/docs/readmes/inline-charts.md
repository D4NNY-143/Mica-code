# Backup: inline-charts (Chart-Tools für Vibe Desktop)

Lokale Sicherungskopie des `inline-charts`-Plugins und seines Skills. Stellt die Tools
`chart_bars`, `chart_vega` und `chart_mermaid` bereit — interaktive Diagramme als MCP-App
direkt inline im Chat (Balken-Ranking mit Detail-Panel, Vega-Lite, Mermaid).

## Inhalt

- `plugins/inline-charts/`: vollständige Plugin-Kopie (`plugin.json`, `mcp.json`, `server.mjs`,
  `view/` mit allen gebündelten Views; keine externen Abhängigkeiten zur Laufzeit).
- `skills/inline-charts/`: Skill-Anleitung (`SKILL.md`) mit Referenzen (Haltung, Design,
  Mermaid-Typen, Vega-Lite-Muster).

## Wiederherstellen

- Plugin: Inhalt von `plugins/inline-charts/` nach `~/.vibe/plugins/inline-charts/` kopieren,
  dann eine **neue** Session starten (MCP-Server des Plugins werden nur beim Session-Start geladen).
- Skill: Inhalt von `skills/inline-charts/` nach `~/.vibe/skills/inline-charts/` kopieren.
- Das Backup registriert weder Skills noch MCP-Server und verändert keine laufende Session.

## Portabilität

`mcp.json` enthält den festen Windows-Pfad `C:\Program Files\nodejs\node.exe`. Auf anderen
Systemen oder bei anderem Installationsort `command` anpassen (z. B. `node`, sofern im `PATH`
des Hosts).

## Zusammenarbeit mit anderen Skills

- `serve-inline` (Inline-Anzeige im Chat) und `serve-artifact` (Datei-/Artifact-Export) liegen
  im Nachbarpaket `../prompt-to-image/skills/` und dokumentieren Workflows für alle drei
  Chart-Tools (Schemas dort schema-genau beschrieben).
- `skills/inline-charts/` verweist auf dieselben Tools; bei Inline- und Datei-Ausgabe desselben
  Charts dieselben Eingaben (Spec/Code/Bars) verwenden.

## Integrität

`MANIFEST.sha256` enthält die SHA-256-Hashes aller Dateien außer sich selbst
(relative Pfade, sortiert). Prüfen im Paketordner:

```bash
sha256sum -c MANIFEST.sha256
```

## Grenzen

Externe Generatoren, Connectoren und Zugangsdaten sind nicht enthalten. Die Verfügbarkeit der
Chart-Tools muss in der jeweiligen Session über die Tool-Suche geprüft werden; nach dem
Wiederherstellen ist eine neue Session erforderlich.
