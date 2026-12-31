# Portables Skill-Paket: serve-inline

Der eigentliche Skill-Ordner ist `serve-inline/`. Er beschreibt die Inline-Ausgabe von Bildern sowie die bedingte Verwendung der Chart-Tools `chart_vega`, `chart_mermaid` und `chart_bars` des `inline-charts`-Plugins.

Für einen Harness mit Skill-Ordnern den gesamten inneren Ordner `serve-inline/` kopieren oder seinen Pfad in der Skill-Konfiguration eintragen. Die Chart-Werkzeuge müssen in der jeweiligen Session tatsächlich registriert sein; ihr Schema ist vor dem Aufruf erneut zu prüfen. Die Bildgenerierung bleibt bei `prompt-to-image`, die Dateiausgabe bei `serve-artifact`.
