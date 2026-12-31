# Generatorpriorität: FLUX zuerst, lokal als Fallback

## 1. Primär: FLUX über den Hugging-Face-MCP

Die aktuelle Nutzervorgabe ist **FLUX über den Hugging-Face-MCP zuerst**. Verwende dafür das tatsächlich registrierte Werkzeug `mcp_Hugging_Face.dynamic_space`; prüfe Namen und Schema vor jedem Aufruf über die Werkzeugsuche, statt eine abweichende Signatur zu erfinden.

Für den aktuellen Stand ist der Space `mcp-tools/FLUX.1-Krea-dev` mit dem Tool `FLUX_1_Krea_dev_infer` vorgesehen:

1. `dynamic_space` mit `operation: "view_parameters"` und `space_name` aufrufen und die Parameter lesen.
2. Mit `operation: "invoke"`, `space_name`, `tool_name` und einem Parameterobjekt generieren.
3. `prompt`, `width`, `height` und `seed` ausdrücklich setzen. `randomize_seed` auf `false` setzen (Standard ist `true`, dann wird `seed` ignoriert). Prompt auf etwa 60 bis 70 Wörter begrenzen. `num_inference_steps` und `guidance_scale` nur im dokumentierten Schema verwenden. Meldet `invoke`, dass `gradio=none` gesetzt ist, ist die Ausführung in der MCP-Konfiguration abgeschaltet: Nutzer informieren und lokal erzeugen.
4. Die zurückgegebene Bilddatei oder dokumentierte Download-URL mit den verfügbaren Dateiwerkzeugen lokal speichern. Keine Zugangsdaten oder Tokens ausgeben.
5. Tatsächliches Format und Pixelmaße prüfen und das Bild nach Möglichkeit selbst ansehen. Bei Bedarf in eine PNG-Datei umwandeln.

Externe Verarbeitung nur im Rahmen der Nutzerautorisierung und ohne private Daten oder Geheimnisse im Prompt. Die Generierung ist keine Veröffentlichung; zusätzliches Hochladen, Teilen oder Veröffentlichen bleibt gesondert zu autorisieren.

## 2. Fallback: lokale Engine

Wechsle zum lokalen Dispatcher, wenn mindestens einer dieser Fälle eintritt:

- Der Hugging-Face-MCP oder `dynamic_space` ist nicht verfügbar.
- Space oder Tool sind nicht auffindbar oder das Schema passt nicht.
- Der Aufruf schlägt fehl oder läuft in einen Timeout.
- Es wird kein Bild, keine verwendbare URL oder kein lesbares Bild zurückgegeben.
- Die heruntergeladene Datei ist beschädigt oder erfüllt nicht die angegebenen Anforderungen.

Den Grund kurz festhalten und danach ausführen:

```bash
python "<SKILL_DIR>/scripts/generate_image.py" --prompt "Eine sitzende Katze am Fenster" --scene-file "outputs/katze.json" --output "outputs/katze.png" --width 1280 --height 720 --seed 4182
```

`<SKILL_DIR>` ist der Ordner mit der `SKILL.md`. Für jede Anfrage die Szene neu nach `references/szenen-format.md` schreiben (Details: `references/lokale-generierung.md`); keinen zweiten externen Generator stillschweigend einsetzen.

## 3. Gemeinsame Ausgabe

- Nur einmal generieren: Nach erfolgreichem FLUX nicht zusätzlich lokal erzeugen.
- Dieselbe geprüfte Datei an `serve-inline` oder `serve-artifact` übergeben.
- Ist das Skill-Werkzeug nicht verfügbar, die entsprechende `SKILL.md` lesen und diese Einschränkung ausdrücklich nennen.
- Standardlayout: **Text vor dem Bild → Bild als eigener mittiger Absatz → Text nach dem Bild**.
- Niemals behaupten, ein Skill wurde geladen oder eine Vorschau wurde gerendert, wenn das nicht bestätigt ist.
