---
name: prompt-to-image
description: Use this skill when the user asks for prompt-to-image generation, including dragons, landscapes, characters, products, or artwork, and wants a real image file. Every request produces a newly generated image of exactly the requested motif. Use FLUX through the Hugging Face MCP first when available, then a newly written JSON scene rendered locally with Pillow as fallback. Covers prompt requirements, dimensions such as 1280x720, saving and validating results, and handoff to serve-inline or serve-artifact. Do not use for only displaying an existing image.
---

# Prompt to Image

Erzeuge aus einem Textprompt **immer ein neues Bild** des angefragten Motivs (Katze, Stadt, Produkt …) und speichere es als echte Datei. Gib nie ein vorhandenes, früheres oder Beispielbild als Ergebnis aus. Neuer Auftrag = neue Generierung, neuer Dateiname, neuer Seed (außer der Nutzer will ein Bild reproduzieren oder ändern). Es gelten die Design-Vorgaben in `references/design-vorgaben.md`; Anwendung auf Bilder: `references/bild-design.md`. Die verbindliche Reihenfolge ist:

1. **FLUX über den Hugging-Face-MCP**, wenn das dokumentierte Werkzeug verfügbar ist und die externe Verarbeitung autorisiert ist.
2. **Lokaler Fallback** mit einer für diese Anfrage neu geschriebenen JSON-Szene, wenn FLUX nicht verfügbar ist, der Aufruf fehlschlägt oder kein brauchbares Bild liefert.

Wechsle die Reihenfolge nicht stillschweigend. Bei erfolgreichem FLUX nicht zusätzlich lokal generieren; nach einem Fallback den Grund kurz benennen.

## Zuständigkeiten der Skill-Suite

- `prompt-to-image`: Prompt auswerten, Bild erzeugen und lokal speichern.
- `serve-inline`: ein vorhandenes Bild direkt im Chat anzeigen.
- `serve-artifact`: ein Bild oder Chart als Datei beziehungsweise Artifact ausgeben.

Die Pakete sind als Suite gedacht. Wenn ein Paket oder sein Skill-Werkzeug nicht verfügbar ist, behaupte keine erfolgreiche Ausführung. Generiere ein Motiv nur einmal und verwende denselben Dateipfad für alle gewünschten Ausgaben.

## Ausgabe-Kompatibilität

| Skill | Übergabe aus `prompt-to-image` |
|---|---|
| `serve-inline` | Den geprüften lokalen Bildpfad unverändert übernehmen und genau einmal als Markdown-Bild einbetten. |
| `serve-artifact` | Denselben Pfad für Validierung und Datei-/Artifact-Ausgabe verwenden; nichts neu generieren. |
| `inline-charts` | Keine Prompt-PNGs übernehmen. Nur Vega-Lite-, Mermaid- und `chart_bars`-Eingaben sowie eigenständige SVG-Charts verarbeiten; Chart-Anzeige und -Export über `serve-inline` beziehungsweise `serve-artifact` abwickeln. |

## Generierungs-Workflow

1. **Anforderungen erfassen:** Übernimm Motiv, Stil, Stimmung, Bildausschnitt, Auflösung und Seitenverhältnis. Fehlende Angaben nur erfragen, wenn sie das Ergebnis wesentlich verändern.
2. **Regeln lesen:** Lies `references/bild-design.md`, `references/generator-prioritaet.md` für FLUX und `references/lokale-generierung.md` für den Fallback.
3. **FLUX zuerst:** Prüfe das aktuelle Hugging-Face-Werkzeug und sein Schema. Rufe für den aktuellen Stand `mcp_Hugging_Face.dynamic_space` mit `view_parameters` und danach `invoke` für `mcp-tools/FLUX.1-Krea-dev` beziehungsweise `FLUX_1_Krea_dev_infer` auf. Setze Prompt, Width, Height und Seed ausdrücklich und `randomize_seed` auf `false`. Speichere das zurückgegebene Bild über einen dokumentierten Datei- oder Download-Weg lokal.
4. **Fallback nur bei Bedarf:** Nach einem dokumentierten FLUX-Fehler oder fehlendem brauchbarem Ergebnis eine neue JSON-Szene für genau dieses Motiv nach `references/szenen-format.md` schreiben und den lokalen Dispatcher aus dem Projektverzeichnis ausführen. `<SKILL_DIR>` ist der Ordner mit dieser `SKILL.md`:

   ```bash
   python "<SKILL_DIR>/scripts/generate_image.py" --prompt "Eine sitzende Katze am Fenster" --scene-file "outputs/katze.json" --output "outputs/katze.png" --width 1280 --height 720 --seed 4182
   ```

5. **Ergebnis prüfen:** Kontrolliere Existenz, tatsächliches Format und Pixelmaße. Sieh das Bild mit einem verfügbaren Bildlese-Werkzeug an. Ein erfolgreicher Generatoraufruf allein beweist weder Motivtreue noch korrektes Rendering.
6. **Ausgabe übergeben:** Nutze bei vorhandener Suite `serve-inline` oder `serve-artifact` mit demselben Pfad. Ist das Skill-Werkzeug nicht verfügbar, lies die entsprechende `SKILL.md` als neutralen Fallback und weise auf die nicht getestete Skill-Registrierung hin.

7. **Aufräumen:** Nach der Bildausgabe die für diesen Auftrag erzeugten Skripte und Szenendateien (`.json`, `.py` usw.) löschen, auch nach einem Abbruch. Erst löschen, wenn keine Nachbesserung mehr läuft. Nur selbst für diesen Auftrag angelegte Dateien löschen: nie das fertige Bild, die Skripte in `<SKILL_DIR>` oder Dateien des Nutzers. Schlägt das Löschen fehl, den Pfad nennen.

## Lokaler Fallback

`scripts/generate_image.py` rendert ausschließlich die übergebene, neu geschriebene Szene (`--scene-file`). Es gibt keine motivgebundene Automatik. Ergebnis ist eine flächige Illustration, kein Fotorealismus; das dem Nutzer sagen.

`generate_dragon.py`, `generate_bergsee.py` und die PNGs in `assets/` sind nur **Beispiele** aus der Skill-Erstellung (Technik und Qualitätsniveau), nie Ausgabe oder Vorlage für andere Motive.

## Verbindliches Chat-Layout

Für Bildantworten dieses Skills gilt standardmäßig:

```text
Text vor dem Bild.

![Kurze Bildbeschreibung](outputs/bild.png)

Text nach dem Bild.
```

Das Bild steht als **eigener mittiger Absatz** zwischen zwei Textabsätzen und wird genau einmal eingebettet. Eine horizontale Zentrierung nur verwenden, wenn der Host sie dokumentiert unterstützt; keine HTML-, Table- oder Leerzeichen-Hacks. Details und Fallbacks stehen in `references/chat-einbettung.md`.

## Grenzen

- Externe Verarbeitung nur im Rahmen der Nutzerautorisierung und ohne private Daten oder Geheimnisse im Prompt.
- Installiere Abhängigkeiten nicht ohne Autorisierung.
- Veröffentliche, teile oder lade nichts zusätzlich extern hoch ohne ausdrückliche Autorisierung.
- Keine Base64- oder HTML-Workarounds und keine erfundenen Artifact-Werkzeuge.
- Nicht getestete Generator-, Skill-Routing- oder Rendering-Schritte ausdrücklich benennen.
