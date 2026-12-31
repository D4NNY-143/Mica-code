# Chat-Einbettung ohne Harness-Abhängigkeit

## Standard

Bette die geprüfte Bilddatei genau einmal in die Abschlussantwort ein:

```markdown
![Kurze Beschreibung des Motivs](outputs/bild.png)
```

Verwende einen relativen Pfad, wenn die Chat-Oberfläche ihn zum aktuellen Projekt auflöst. Der relative Ausgabepfad und der Markdown-Pfad müssen denselben Projektordner beziehen. Der Alt-Text beschreibt das Motiv kurz und ersetzt keine Bildprüfung.

## Verbindliches Layout: Text vor und nach dem Bild

Setze das Bild als eigenen mittigen Absatz zwischen zwei Textabsätze:

```text
Einleitender Text.

![Bildbeschreibung](outputs/bild.png)

Abschließender Text.
```

Das ist die portable Umsetzung von „Bild mittig, Text davor und danach“. Eine horizontale Zentrierung ist mit Standard-Markdown nicht garantiert; dafür keine HTML-, Table- oder Leerzeichen-Hacks verwenden.

## Wenn der relative Pfad nicht dargestellt wird

Verwende den absoluten Datei-URI mit Vorwärtsschrägstrichen, beispielsweise nach dem Schema `file:///absolute/path/outputs/bild.png`. Unter Windows lautet das Laufwerk in einem URI beispielsweise `file:///C:/...`; Leerzeichen und reservierte Zeichen müssen URI-kodiert sein.

## Wenn lokale Bilder nicht unterstützt werden

1. Prüfe, ob der Harness ein dokumentiertes Inline-, Bild- oder Artifact-Werkzeug hat, und lies dessen Regeln vor der Verwendung.
2. Ohne ein solches Werkzeug kein Inline-HTML, Base64 oder einen erfundenen Publish-Aufruf verwenden.
3. Gib einen beschreibenden Markdown-Link auf die lokale Datei aus und weise darauf hin, dass die Oberfläche keine Inline-Vorschau unterstützt.

## Qualitätsregeln

- Das Bild vor der Einbettung auf Existenz, Format und Abmessungen prüfen.
- Das Bild nach Möglichkeit selbst ansehen; ein erfolgreicher Generator- oder Skriptlauf allein beweist kein korrektes Rendering.
- Das Bild genau einmal in der Antwort einbetten, nicht als unbeabsichtigtes Duplikat.
- Keine externe Veröffentlichung, Freigabe oder Löschung ohne ausdrückliche Autorisierung.
- Niemals behaupten, eine Vorschau sei sichtbar, wenn das Chat-Panel lokale Bilder nicht rendert.
