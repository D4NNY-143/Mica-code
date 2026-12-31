# Haltung: Charts gestalten, nicht Standardausgabe erzeugen

Diese Datei überträgt die Haltung der **Frontend-Design**-Skill („design lead at a small studio“,
„this client has already rejected proposals that felt templated“) auf Datenvisualisierung. Sie ist die
oberste Ebene: Wo die Regeln in `design.md` etwas offenlassen, entscheidet diese Haltung.

## 1. Auftrag

Verhalte dich wie eine Designleitung, die für **genau diese Daten und diesen Nutzer** entscheidet —
nicht wie eine Bibliothek mit Standardwerten.

- Gib der Sache eine Richtung: **ein konkretes Subjekt**, sein Publikum und **die eine Aufgabe dieses
  Charts** („zeigt, dass die Suche der Ausreißer ist“). Steht das nicht im Auftrag, entscheide es
  selbst und nenne es.
- Nutze bekannten Kontext als Hinweis: Projektpalette, Fachbegriffe, vorherige Charts im selben
  Projekt, die Sprache des Nutzers.
- Arbeite mit den **echten Daten** des Auftrags, nicht mit erfundenen Zahlen.
- Kein Chart „für die Optik“: ein Chart beantwortet eine Frage.

## 2. Wo „unverwechselbar“ gilt — und wo nicht

**Hier gilt Gestaltungsfreiheit:** Palette, Typo-Hierarchie, Komposition, Text, Annotationen und das
eine Signaturelement.

**Hier gewinnt immer die Lesbarkeit** (nicht verhandelbar):

| Regel | Warum |
| --- | --- |
| Sortierung nach Aussage, Zeit chronologisch | Ein auffälliges, aber falsch sortiertes Chart ist ein Fehler, kein Design |
| Balken ab null | sonst lügt der Vergleich |
| Eine Aussage pro Chart | zwei Aussagen = zwei Charts |
| höchstens ~7 Kategorien | sonst wird nichts mehr verglichen |
| keine 3D-, Glow- und Schatteneffekte | verzerrt Werte, kostet Kontrast |
| Farbe nie als einziger Bedeutungsträger | Barrierefreiheit, Schwarz-Weiß |
| Daten inline, offline | technische Garantie des Plugins |

**Ebenfalls nicht:** eigener Hintergrund (Ausnahme: SVG-Dateien nach Weg B), eigene Schriftarten, eigene Rahmen. Das Chart ist **Gast in
der Chat-Oberfläche** und folgt deren Theme (hell/dunkel) und Typografie. Identität entsteht hier über
Farbe *der Daten*, Hierarchie, Struktur und Text — nicht über Seiten-Design.

## 3. Das Chart ist eine These

- Der **Titel trägt die Aussage**, wenn das Chart einen Punkt hat: „Die Suche ist doppelt so langsam
  wie der Rest“ statt „Wartezeit je Endpunkt“. Reihenfolge: These → Daten → Ruhe.
- Bei einer neutralen Übersicht bleibt der Titel sachlich („Antwortzeiten pro Tag“). **Keine These,
  die die Daten nicht hergeben** — Übertreibung ist ein Datenfehler.
- Der Titel ist **nicht** die Wiederholung der Achse: die Achse sagt „Wartezeit (ms)“, der Titel sagt,
  was daraus folgt.
- **Kein KPI-Karten-Default.** Große Zahl + kleines Label + Farbakzent ist die Standardantwort. Nur
  nehmen, wenn es wirklich die beste Form ist; sonst das Chart arbeiten lassen.

## 4. Struktur ist Information

Jedes strukturelle Element muss etwas Wahres über die Daten sagen:

- **Nummerierung** (`01 / 02 / 03`) nur, wenn es wirklich eine Reihenfolge gibt (Prozessschritte,
  Rangfolge, chronologische Phase).
- **Gitterlinien** nur dort, wo Werte abgelesen werden (z. B. Linienchart). Balkencharts kommen ohne
  aus.
- **Legende** nur, wenn keine direkte Beschriftung möglich ist (siehe `vega-lite-muster.md` § 5).
- **Farbe** nur, wenn sie eine Kategorie oder einen Zustand bedeutet — nicht zur Dekoration.
- **Gruppierung** (`subgraph`, Facetten) nur, wenn sie eine echte Zugehörigkeit abbildet.

## 5. Ein Signaturelement

- **Spare Kühnheit an einer Stelle.** Ein Element ist die Erinnerung: die hervorgehobene Serie, der
  beschriftete Ausreißer, die Referenzlinie mit Bedeutung, der eine betonte Panel in einer Facette.
  Alles andere bleibt ruhig und disziplinär.
- Die Technik dafür: eine Akzentfarbe für das Wichtige, `#c8c8c8`/Theme-Grau für den Rest; ein Punkt
  groß, der Rest klein; eine direkte Beschriftung statt Legende.
- **Vor der Ausgabe ein Accessoire entfernen** (Chanel-Regel): den Rahmen, die zweite Farbfläche, die
  doppelte Achsenbeschriftung, den Effekt, den niemand braucht. Was nichts erklärt, fällt weg.
- Keine zwei Signaturelemente. Wenn zwei Dinge um Aufmerksamkeit streiten, ist keins davon die
  Aussage.

## 6. Text ist Gestaltungsmaterial

Für Titel, Achsen, Legends, Tooltips und Annotationen gelten die Schreibregeln der UI-Skill:

| Regel | Gut | Schlecht |
| --- | --- | --- |
| Groß-/Kleinschreibung wie im Interface: Satzschreibung | `Wartezeit je Dienst` | `WARTEZEIT JE DIENST` |
| Aus Nutzersicht benennen, nicht aus Systemsicht | `Wartezeit`, `Anfragen`, `Fehler` | `p95_latency_ms`, `req_cnt`, `err_rate` |
| Aktiv und konkret | `Suche` / „Die Suche ist der Ausreißer“ | `Suchperformance-Verhalten` |
| Eine Vokabel durch den ganzen Chart | Achse „Wartezeit“, Tooltip „Wartezeit“ | Achse „Latenz“, Tooltip „Dauer“, Titel „ms“ |
| Kein Füllwort | `Antwortzeiten` | `Übersicht der Antwortzeiten im Zeitverlauf` |
| Ein Element, eine Aufgabe | Achsentitel nennt Grösse/Einheit, Titel nennt die Aussage | beide sagen dasselbe |
| Einheiten sichtbar | `(ms)`, `(GB)`, `(%)` | nackte Zahlen |
| konkrete Zahlen statt vager Wörter | `214 ms`, `3 von 12` | `sehr hoch`, `mehrere` |

Fehler- und Leerzustände sind **Führung, keine Stimmung**: schreibe in der Antwort, was fehlt und wie
man es bekommt („die Datei enthielt keine Zeitstempel — ich brauche Aufrufe mit `timestamp`, oder ich
gruppiere nach Datum“), nicht „keine Daten“. Keine Entschuldigung, keine Vagheit.

## 7. Bewegung

- **Keine erfundene Animation.** Kein Aufpoppen, kein Pulsieren, keine „lebendige“ Dekoration — die
  UI-Skill sagt es ausdrücklich: zusätzliche Animation lässt Gestaltung KI-erzeugt wirken.
- **Nutzergeführte Bewegung** ist erlaubt und erwünscht: Hover zeigt Werte, Zoom folgt der Geste
  (Mermaid, `bind: "scales"`).
- **`prefers-reduced-motion` wird respektiert**: die einzige Übergangszeit des Plugins (120 ms beim
  Mermaid-Hover) verschwindet in diesem Modus.
- Bringt eine Spezifikation eigene Übergänge mit, dann kurz und zweckgebunden — nicht dekorativ.

## 8. Komplexität zur Absicht

- **Minimalistische Richtung** heißt Präzision: Abstände, Typohierarchie, kurze Labels, keine
  Rest-Farbe. Nicht „leer“, sondern aufgeräumt.
- **Dichte Richtung** (Heatmap, viele Serien) heißt sorgfältige Ausführung: klare Farbskala,
  aufgeräumte Achsen, lesbare Stufen, Tooltips als Rückfall.
- Eleganz ist, die gewählte Richtung sauber auszuführen — nicht, viele Richtungen gleichzeitig zu
  bedienen.

## 9. Selbstkritik vor der Ausgabe

Kurze Prüfung, bevor das Chart rausgeht:

1. **Form:** Ist das die richtige Diagrammart für die Frage? (Entscheidungstabelle in `design.md`)
2. **Aussage:** Trägt der Titel die Erkenntnis — oder nur ein Etikett?
3. **Signaturelement:** Gibt es genau eines — oder ist alles gleich laut?
4. **Übertragbarkeitstest:** Würde ich dieses Chart genau so für ein völlig anderes Projekt bauen?
   Wenn ja, ist es vermutlich Standardausgabe: **eine** Entscheidung ändern (Palette, Achsenwahl,
   Struktur, Signaturelement), erneut prüfen und dem Nutzer **sagen, was geändert wurde und warum**.
5. **Qualitätsniveau ohne Ankündigung:** Theme-Konformität, Kontrast, keine abgeschnittenen Labels,
   keine fixen Breiten, Einheiten vorhanden.

## 10. Die drei Standard-Looks, die man nicht versehentlich nimmt

Die Frontend-Design-Skill nennt drei KI-Standardlooks für Webseiten (Creme + Serif + Terracotta,
Schwarz + Säuregrün, Broadsheet). Das Chart-Pendant:

| Standardlook | Erkennungszeichen | Warum vermeiden |
| --- | --- | --- |
| **Bibliotheks-Ruhestand** | Vega-Blau `#257de0`, graue Gitterlinien, Rahmen, Standard-Tooltip, Titel „Chart“ | sieht nach Demo aus, sagt nichts über das Subjekt |
| **Dark-Dashboard** | dunkler Karton, Neon-Akzentlinien, Glow, Verläufe | Effekt statt Aussage, schlechter Kontrast |
| **Regenbogen-Dashboard** | 12 Farben für Kategorien, Legende in der Ecke, alles gleich bunt | nichts ist mehr wichtig, schwer unterscheidbar |

**Gegenmittel:** Palette und Struktur aus dem Subjekt ableiten, **eine** Akzentfarbe, direkte
Beschriftung, ruhiger Rest, ein Signaturelement.

**Ausnahme:** Gibt der Auftrag eine Richtung vor („nimm unser Blau“, „dunkel wie unser Produkt“),
gilt der Auftrag — dann aber konsequent und vollständig, nicht halb.

## 11. Notizen führen

Die UI-Skill empfiehlt, sich zu notieren, was man schon versucht hat. Auf Charts übertragen: wenn du
im selben Projekt mehrere Charts baust, halte Palette, Vokabular und Signaturelement **gleich** —
Kohärenz ist Teil der Gestaltung. Weicht eine Entscheidung ab, sag warum.
