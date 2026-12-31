# Lokaler Fallback für die Bildgenerierung

## Verbindliche Richtung

Die lokale Engine ist der **Fallback nach FLUX über den Hugging-Face-MCP**. Sie arbeitet mit Python, NumPy und Pillow ohne weitere externe Modelle oder APIs. Die Primär- und Fallback-Regeln stehen in `references/generator-prioritaet.md`.

Jede Anfrage bekommt eine neu geschriebene Szene. Der Fallback ist kein semantisches KI-Modell und liefert flächige Illustrationen, keinen Fotorealismus.

## Prompt analysieren

| Angabe | Was übernehmen |
|---|---|
| Motiv | Hauptobjekt und wichtige Merkmale, zum Beispiel dunkler Drache mit ausgebreiteten Flügeln |
| Stimmung | hell, düster, ruhig, dramatisch; Objekt- und Hintergrundhelligkeit getrennt betrachten |
| Komposition | Vorder-/Hintergrund, Blickrichtung, Bildausschnitt und Platz für das Hauptmotiv |
| Technik | PNG, Breite, Höhe, Seitenverhältnis und gewünschte Seed-Variation |
| Ausgabe | projektlokaler Pfad und gewünschte Inline-/Dateiausgabe |

Bei Widersprüchen nicht raten. „Heller Himmel mit dunklem Drachen“ bedeutet beispielsweise einen hellen Hintergrund und ein dunkles Hauptmotiv, nicht ein insgesamt abgedunkeltes Bild.

## Ablauf

1. Motiv in Hintergrund, Flächen, Hauptfigur, Details und Licht zerlegen (`references/bild-design.md`).
2. Neue JSON-Szene nach `references/szenen-format.md` schreiben.
3. Rendern: `generate_image.py --prompt "..." --scene-file szene.json --output outputs/<motiv>.png --seed <neu>`
4. Ansehen. Ist das Motiv nicht eindeutig erkennbar, Szene nachbessern und unter neuem Dateinamen neu rendern.
5. Nach der Bildausgabe die erzeugte Szenendatei und etwaige Hilfsskripte löschen (`SKILL.md`, Schritt „Aufräumen“). Spätere Änderungswünsche bekommen eine neu geschriebene Szene.

`generate_dragon.py` und `generate_bergsee.py` sind nur Beispiele aus der Skill-Erstellung und werden nicht automatisch gewählt.

## Pflichtprüfung

- Den Grund für den Wechsel von FLUX zum lokalen Fallback kurz dokumentieren.
- Python 3, NumPy und Pillow sind verfügbar; nichts ohne Autorisierung installieren.
- Die Ausgabedatei existiert und ist tatsächlich ein PNG mit den gewünschten Pixelmaßen.
- Das Bild wurde nach Möglichkeit selbst angesehen; Motiv, Helligkeit und Lesbarkeit sind geprüft.
- Der gleiche Dateipfad wird für Inline- und Datei-Ausgabe wiederverwendet.
- Nicht geprüfte Punkte werden ausdrücklich genannt.
