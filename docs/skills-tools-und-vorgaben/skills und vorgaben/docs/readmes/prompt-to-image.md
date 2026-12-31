# Portables Skill-Paket: prompt-to-image

Der eigentliche Skill-Ordner ist `prompt-to-image/`. Die Generierung folgt der festen Reihenfolge **FLUX über den Hugging-Face-MCP zuerst, lokale Python-/NumPy-/Pillow-Engine als Fallback**. Enthalten sind Anleitungen für beide Wege, ein lokaler Prompt-Dispatcher, Drachen- und Bergsee-Renderer, Referenzbilder und die Chat-Einbettung.

Für einen Harness mit Skill-Ordnern den gesamten inneren Ordner `prompt-to-image/` in dessen Skill-Verzeichnis kopieren oder den Pfad in der Skill-Konfiguration eintragen. Vorausgesetzt werden `SKILL.md` mit YAML-Frontmatter (`name`, `description`) und relative Referenzdateien. Der FLUX-Weg benötigt den jeweils dokumentierten Hugging-Face-MCP; ohne ihn wird der lokale Fallback verwendet.

Die optionale Suite bleibt erhalten: `serve-inline` zeigt das erzeugte Bild im Chat, `serve-artifact` gibt es als Datei oder Artifact aus. Ohne diese Pakete enthält `prompt-to-image` eine eigene portable Einbettungsanleitung mit dem Standardlayout **Text vor dem Bild → Bild als eigener mittiger Absatz → Text nach dem Bild**.
