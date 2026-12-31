# Portables Skill-Paket: serve-artifact

Der eigentliche Skill-Ordner ist `serve-artifact/`. Er beschreibt die Erstellung, Validierung und Ausgabe von Bild- und Chart-Dateien, einschließlich Mermaid, Vega-Lite sowie der Ausgaben von `chart_vega`, `chart_mermaid` und `chart_bars`.

Für einen Harness mit Skill-Ordnern den gesamten inneren Ordner `serve-artifact/` kopieren oder seinen Pfad in der Skill-Konfiguration eintragen. Die Chart-Tools liefern normalerweise inline App-Bestätigungen, keine fertigen Bilddateien; native Quell-Exporte und optionale Render-Exporte sind deshalb getrennt behandelt. Ein Artifact-Upload erfolgt nur über einen dokumentierten Mechanismus des Hosts. Die Bildgenerierung bleibt bei `prompt-to-image`, die Inline-Anzeige bei `serve-inline`.
