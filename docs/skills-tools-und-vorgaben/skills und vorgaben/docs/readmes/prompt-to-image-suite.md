# Backup: prompt-to-image Skill-Suite

Dieses Verzeichnis enthält eine lokale Sicherungskopie der portablen Skill-Suite und der zugehörigen Chart-Tools.

## Inhalt

- `skills/prompt-to-image/`: Prompt-zu-Bild-Anleitung mit der Reihenfolge **FLUX über den Hugging-Face-MCP zuerst, lokale Python-/NumPy-/Pillow-Engine als Fallback**. Enthalten sind Drachen- und Bergsee-Renderer sowie Referenzdateien.
- `skills/serve-inline/`: Inline-Ausgabe von Bildern sowie bedingte Workflows für `chart_vega`, `chart_mermaid` und `chart_bars`.
- `skills/serve-artifact/`: Datei- und Artifact-Ausgabe für Bilder, Mermaid, Vega-Lite und Chart-Tool-Eingaben.
- `skills/inline-charts/`: Inline-Charts-Anleitung für Vega-Lite, Mermaid, `chart_bars` und eigenständige SVG-Charts, ausdrücklich ohne beliebige Prompt-PNGs.
- `plugins/inline-charts/`: vollständige Kopie des lokalen `inline-charts`-Plugins einschließlich MCP-Konfiguration, Server und View-Dateien.

## Ausgabe-Kompatibilität

| Skill | Übergang aus `prompt-to-image` |
|---|---|
| `serve-inline` | Den geprüften lokalen Bildpfad unverändert übernehmen und genau einmal als Markdown-Bild einbetten. |
| `serve-artifact` | Denselben Pfad für Validierung und Datei-/Artifact-Ausgabe verwenden; nichts neu generieren. |
| `inline-charts` | Keine Prompt-PNGs übernehmen. Nur Chart-Eingaben verarbeiten und für Anzeige/Export mit `serve-inline` beziehungsweise `serve-artifact` zusammenarbeiten. |

Bei gewünschter Inline-Anzeige und Dateiausgabe desselben Motivs das Bild nur einmal generieren und denselben Dateipfad an beide Ausgabewege übergeben.

## Verwendung

Die Ordner `skills/prompt-to-image/`, `skills/serve-inline/` und `skills/serve-artifact/` sind Paketordner. Für einen Harness den jeweils inneren gleichnamigen Ordner mit der `SKILL.md` in dessen Skill-Verzeichnis kopieren oder den Pfad in der Skill-Konfiguration eintragen. `skills/inline-charts/` ist bereits der eigentliche Skill-Ordner.

Das Plugin unter `plugins/inline-charts/` nur über den dokumentierten Plugin-Mechanismus des Hosts installieren oder registrieren. Das Backup registriert weder Skills noch MCP-Server und verändert keine laufende Session.

## Sicherung

Vor der FLUX-first-Aktualisierung wurde die unveränderte Ursprungssuite unter `../prompt-to-image-original-backup` gesichert und per Verzeichnisvergleich verifiziert.

## Integrität

Das Manifest `MANIFEST.sha256` enthält SHA-256-Hashes aller Backup-Dateien außer dem Manifest selbst. Im Backup-Verzeichnis kann die Integrität mit einem SHA-256-Werkzeug geprüft werden, beispielsweise in Git Bash:

```bash
sha256sum -c MANIFEST.sha256
```

## Grenzen

Externe Bildgeneratoren und Host-Connectoren, einschließlich des verwendeten FLUX-Angebots, sind keine lokalen Plugin-Dateien und nicht Bestandteil dieses Backups. Zugangsdaten oder Tokens sind nicht enthalten. Die Verfügbarkeit der Chart-Tools und des Hugging-Face-MCP muss in der jeweiligen Session erneut über die Tool-Suche und das aktuelle Schema geprüft werden.
