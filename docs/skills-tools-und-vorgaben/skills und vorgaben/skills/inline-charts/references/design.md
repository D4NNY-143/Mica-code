# Design- und Stilregeln für Inline-Charts

Gilt für Mermaid- und Vega-Lite-Charts. Ziel: **auf einen Blick verständlich**, ruhig im Aussehen,
theme-konform (hell/dunkel) und ohne dekorativen Ballast.

Die übergreifende Haltung — Subjekt, These, Signaturelement, Selbstkritik, die drei Standard-Looks —
steht in **`haltung.md`**. Dieses Dokument ist das Handwerkszeug dazu. Wo beide sich widersprechen
könnten, entscheidet **`haltung.md` § 2**: Lesbarkeit und Datenkonventionen gewinnen immer.

## 1. Grundsätze

1. **Eine Aussage pro Chart.** Wenn zwei Aussagen nötig sind, zwei Charts.
2. **Echte Daten.** Zahlen aus der Umgebung (Messung, Datei, Befehl) oder klar als Beispiel
   gekennzeichnete Werte — nichts stillschweigend erfinden.
3. **Kein Chart ohne Frage.** Ein Chart beantwortet „wie viel / wie verläuft / wie hängt zusammen /
   in welcher Reihenfolge“. Wenn die Antwort ein Satz ist, reicht der Satz.
4. **Kein ASCII.** Für alles Diagrammartige gibt es die vier Tools.
5. **Erst die Richtung, dann die Details.** Subjekt, Publikum, eine Aufgabe — und daraus Palette,
   Struktur und Signaturelement ableiten (nicht umgekehrt).

## 2. Titel und Beschriftung

**Der Titel trägt die Aussage**, wenn das Chart einen Punkt hat; bei neutraler Übersicht bleibt er
sachlich. Die Achse nennt die Größe, der Titel die Erkenntnis — nie dasselbe zweimal.

| Regel | Gut | Schlecht |
| --- | --- | --- |
| These statt Etikett (wenn es eine gibt) | `Die Suche ist der Ausreißer` | `Wartezeit je Endpunkt` (bei einem Ausreißer-Chart) |
| Sachlich, wenn es keine These gibt | `Antwortzeiten pro Tag` | `Endlich Klarheit über die Antwortzeiten!` |
| Kurzer Titel, ohne Schlusspunkt | `Antwortzeiten pro Tag` | `Hier sieht man die Antwortzeiten pro Tag.` |
| Einheit an die Achse | `"title": "Antwortzeit (ms)"` | `"title": "ms"` oder Einheit im Titel |
| Achsentitel weglassen, wenn selbsterklärend | `"title": null` bei `Mo, Di, Mi` | `"title": "Wochentag"` |
| Keine Abkürzungen ohne Erklärung | `Anfragen`, `Fehlerquote (%)` | `rps`, `err%`, `Q` |
| Sprache des Nutzers | Deutsch bei deutscher Anfrage | gemischt |
| Keine These ohne Daten | `p95 stieg um 40 %` (gemessen) | `Die Performance bricht ein` (nicht belegt) |

## 3. Text im Chart

Titel, Achsen, Legends, Tooltips und Annotationen sind **Gestaltungsmaterial, nicht Dekoration**.
Schreibe aus der Sicht des Nutzers, nicht des Systems.

| Regel | Gut | Schlecht |
| --- | --- | --- |
| Systemsicht vermeiden | `Wartezeit`, `Anfragen`, `Fehler` | `p95_latency_ms`, `req_cnt`, `err_rate` |
| Eine Vokabel durch den ganzen Chart | Achse `Wartezeit`, Tooltip `Wartezeit` | Achse `Latenz`, Tooltip `Dauer` |
| Aktiv und konkret | `Speicherverbrauch je Dienst` | `Speicherverbrauchsverhalten` |
| Kein Füllwort | `Antwortzeiten pro Tag` | `Übersicht der Antwortzeiten im Zeitverlauf` |
| Ein Element, eine Aufgabe | Achsentitel = Größe+Einheit, Titel = Aussage | beide sagen dasselbe |
| Satzschreibung wie im Interface | `Wartezeit je Dienst` | `WARTEZEIT JE DIENST` |
| Konkrete Zahlen statt vager Wörter | `214 ms`, `3 von 12` | `sehr hoch`, `mehrere` |

**Fehler- und Leerzustände sind Führung:** Sage, was fehlt und wie man es bekommt („die Datei enthielt
keine Zeitstempel — ich brauche Aufrufe mit `timestamp`, oder ich gruppiere nach Datum“), nicht „keine
Daten“. Keine Entschuldigung, keine Vagheit.

## 4. Achsen und Skalen

- **Zeit** immer `"type": "temporal"` (nicht `ordinal`), dann stimmen Abstände.
- **Rankings** absteigend sortieren: `"sort": "-x"` (bei horizontalen Balken) — nie alphabetisch,
  wenn die Größe gemeint ist. Für ausdrückliche Reihenfolge: `"sort": [1, 2, 3]`.
- **Balken starten bei null** (Standard). Bei Linien/Punkten sind Ausschnitte erlaubt:
  `"scale": { "zero": false }`.
- **Große Spannen** logarithmisch: `"scale": { "type": "log" }` (nur bei Verhältnis-Aussagen).
- **Prozent** als Zahl mit `%` im Achsentitel, nicht als String (`"2.4"` → `2.4` mit Typ
  `quantitative`).
- **Kategorien mit Ordinalbezug** („Q1, Q2, …“, „klein, mittel, groß“) als `ordinal` mit explizitem
  `sort`, nicht als `nominal` und schon gar nicht als `quantitative`.
- **Gitterlinien** nur, wo Werte abgelesen werden (Liniencharts); Balkencharts kommen ohne aus.

## 5. Farben

| Zweck | Feld | Beispiel |
| --- | --- | --- |
| Einzelne Reihe (Standard) | `"color": "#257de0"` am Mark | ruhiger Blauton |
| **Das Wichtige** (Signaturelement) | derselbe Ton, Rest auf `#c8c8c8` | eine Serie betont |
| Hervorhebung / Warnung | `"#ec4647"` | Fehlerquote, Grenzwert |
| Kategorien (bis ~7) | keine eigene Farbskala setzen (Plugin-Palette) | automatisch hell/dunkel-tauglich |
| Werteverlauf (sequenziell) | `"scheme": "blues"`, `"greens"`, `"viridis"` | Heatmaps, Dichte |
| Gegensätzliche Werte | `"scheme": "redblue"` | Abweichung um einen Mittelwert |

- **Eine Akzentfarbe pro Chart.** Sie bedeutet etwas.
- **Keine Regenbogen-Paletten** für geordnete Kategorien, **keine** selbst gesetzten Hintergründe
  oder Schriftfarben — das Desktop-Theme (hell/dunkel) regelt Hintergrund und Text.
- **Nie Farbe als einziger Bedeutungsträger**: ergänze Tooltips, Text oder Achsenposition
  (Barrierefreiheit, Schwarz-Weiß-Druck).
- Bei mehr als ~7 Kategorien: aggregieren, Top-N zeigen oder Facetten nutzen.
- Gibt der Auftrag eine Palette vor (Projektfarbe, Produktfarben), gilt sie — konsequent an allen
  Stellen des Charts.

## 6. Zahlen und Formate

| Fall | Feldschreibweise |
| --- | --- |
| Ganze Zahlen | `"format": ".0f"` |
| Tausenderpunkte | `"format": ",.0f"` |
| Prozent mit einer Stelle | `"format": ".1f"` + `%` im Achsentitel |
| SI-Kurzform (`1.2k`, `3.4M`) | `"format": "~s"` |
| Währung | `"axis": { "format": ",.0f" }` und `EUR` im Achsentitel |
| Datum | `"type": "temporal"` und `"format": "%d.%m.%Y"` in der Achse |

Gerundet, wo es der Aussage dient: `1.234,5678` interessiert nur bei Messgenauigkeit.
In Tooltips darf es genauer sein als in der Achse.

## 7. Diagrammart wählen

| Aussage | Wahl |
| --- | --- |
| Rangfolge, Vergleich weniger Kategorien | Balken (`bar`), sortiert |
| Verlauf über die Zeit | Linie (`line`), optional `point: true` |
| Mengen summieren sich über Kategorien | gestapelter Balken oder Fläche (`area`) |
| Zusammenhang zweier Größen | Punkt (`point`), `filled: true` |
| Verteilung | Histogramm (`bar` + `bin`), ggf. `boxplot` |
| Intensität zweier Dimensionen | Heatmap (`rect` + Farbskala) |
| Anteile eines Ganzen | gestapelter Balken, **keine** Torte (nur auf ausdrücklichen Nutzerwunsch) |
| Große und kleine Werte zugleich | zwei Achsen (`resolve: { scale: { y: "independent" } }`) oder zwei Charts |
| Mehrere Umgebungen/Segmente | kleine Vielfache (`facet`), Spaltenzahl begrenzen |
| Ablauf, Zustand, Architektur, Zeitplan, Datenmodell | Mermaid (§ 10) |

**Nicht** in ein Chart, was ein Satz sagt. **Nicht** die KPI-Karte als Standardantwort (große Zahl +
kleines Label + Farbakzent) — nur, wenn sie wirklich die beste Form ist.

## 8. Layout und Größe

- **Keine festen Pixelbreiten** in Vega-Lite: `width` weglassen, das Chart füllt die Spalte.
- **Viele Kategorien**: `"height": { "step": 22 }` — eine Zeile pro Wert, nichts wird abgeschnitten.
- **Facetten**: `"columns": 2` oder `3`, sonst wird es unlesbar schmal.
- **Mark-Größen** sparsam: `"size": 60`–`140` bei Punkten; Balken ohne `size`.
- **Gestapelte Balken** mit `"cornerRadiusEnd": 3` wirken ruhiger; keine 3D-Effekte, keine Muster.
- **Mermaid-Richtung**: `LR` für Prozesse/Abläufe, `TD` für Hierarchien/Bäume.
- Ein Chart soll **in eine Bildschirmhöhe passen**; sonst aufteilen oder aggregieren.

## 9. Das eine Signaturelement

Spare Kühnheit an einer Stelle (Details: `haltung.md` § 5). Techniken, die das Chart selbst kann:

| Signaturelement | Technik |
| --- | --- |
| Eine Serie betonen, Rest ruhig | `"color": { "condition": { "test": "…", "value": "#257de0" }, "value": "#c8c8c8" }` |
| Ausreißer markieren | Punkt größer, Rest klein (`size` mit `condition`) |
| Bedeutsame Referenzlinie | Layer mit `mark: { "type": "rule", "strokeDash": [4, 4] }` + Textlabel |
| Direkte Beschriftung statt Legende | Text-Layer an den Serienenden, `color` ohne `legend` |
| Ein Panel in einer Facette betonen | Farbe per `condition` im Facetten-Spec |
| Zahl als Aussage | `mark: { "type": "text" }` groß, Einheit klein darunter — **nur** wenn es die beste Form ist |

**Vor der Ausgabe ein Accessoire entfernen:** Rahmen, doppelte Achsenbeschriftung, zweite Farbfläche,
unnötige Legende, Effekt ohne Aussage. Was nichts erklärt, fällt weg.

## 10. Mermaid-Ästhetik

- **Höchstens ~15 Knoten**, Knotentext **≤ 3 Wörter** („Cache prüfen“, nicht „Hier wird geprüft, ob
  der Wert im Cache liegt“).
- **Aussagekräftige IDs**, aber ohne Sonderzeichen: `Anfrage`, `Cache`, `DB`.
- **Formen als Bedeutung**: `A[Schritt]`, `B{Entscheidung}`, `C[(Datenbank)]`, `D((Start))`,
  `E[/Eingabe/]`.
- **Gruppen** mit `subgraph Name … end`, nur bei echter Zugehörigkeit; Gruppen-Titel kurz.
- **Kantenlabels knapp**: `-->|ja|`, `-->|Timeout|`.
- **`classDef`/`style` sparsam** — Mermaids Theme passt bereits zu hell/dunkel. Falls nötig:
  `classDef betont fill:#257de0,color:#fff` und `class A betont`. Auch hier: **ein** betontes Element.
- **Kommentare** mit `%%` nur, wo sie beim Verstehen helfen.
- Diese Dinge **nicht** nutzen: `click`-Links (bleiben aus), `securityLevel`-Direktiven (werden
  abgelehnt), HTML-Tags in Labels.

## 11. Interaktion bewusst einsetzen

- **Standard ist gut**: Hover zeigt Werte (Vega-Lite automatisch).
- **Hervorheben** beim Hovern statt Farbwechsel-Flackern: `opacity` mit `condition`.
- **Zoom/Ziehen** nur bei dichten Zeitreihen oder vielen Wertepaaren (`"bind": "scales"`).
- **Klickfilter** nur, wenn der Nutzer Details erforschen soll — sonst verwirrt die leere Ansicht.
- **Keine erfundene Animation.** Nutzergeführte Bewegung (Zoom, Hover) ja, Deko nein.
- **Reduzierte Bewegung respektieren**: das Plugin nimmt seine Hover-Übergangszeit bei
  `prefers-reduced-motion: reduce` heraus; von Hand gebaute Effekte müssen das ebenfalls tun.

## 12. Barrierefreiheit und Qualitätsniveau

Ohne Ankündigung zu erfüllen:

- Kontrast aus dem Theme nutzen; eigene Farben nur mit ausreichendem Kontrast.
- Bedeutung nie allein über Farbe.
- `description` in Vega-Lite setzen (zugängliche Beschreibung), `title` als sichtbarer Titel.
- Mermaid-Knoten mit Klartext statt Symbolen.
- Keine abgeschnittenen Labels (`labelLimit` setzen, wenn nötig), keine fixen Breiten.
- Responsive: das Chart passt sich der Spaltenbreite an.
- Reduzierte Bewegung, sichtbarer Fokus und Tastaturbedienung sind Sache der Oberfläche — das Chart
  darf sie nicht stören (keine `tabindex`, keine Tastatur-Fallen, keine eigene Scroll-Falle).

## 13. Anti-Patterns

| Nicht machen | Stattdessen |
| --- | --- |
| ASCII-Diagramme | `inline_mermaid`/`inline_vega` |
| Chart **und** dieselbe Aussage in Prosa | Chart + ein Satz Einordnung |
| Zwei Themen in einem Chart | zwei Charts |
| **Bibliotheks-Ruhestand**: Vega-Blau, graue Gitterlinien, Rahmen, Titel „Chart“ | Farben und Struktur aus dem Subjekt |
| **Dark-Dashboard**: Neonlinien, Glow, Verläufe | eine Akzentfarbe, Effekte weglassen |
| **Regenbogen-Dashboard**: 12 Kategorien bunt, alles gleich laut | aggregieren, ein Element betonen |
| KPI-Karte als Standardantwort (Zahl + Label + Akzent) | das Chart arbeiten lassen |
| Regenbogenfarben, 3D, Schatten | eine Akzentfarbe, Theme-Farben |
| Nicht-nullbasierte Balken | `zero` beibehalten |
| 30 Kategorien als Balken ohne `step`-Höhe | Top-N oder `"height": { "step": 22 }` |
| `data.url` mit `https://…` | Werte inline in `data.values` |
| `$schema` für Vega-Lite v5 | v6-Schema |
| Zahlen mit 6 Nachkommastellen | `"format": ".0f"` |
| Chart ohne Titel oder Einheit | Titel (Aussage) + Einheit an der Achse |
| Systemvokabular (`p95_latency_ms`) | Nutzervokabular (`Wartezeit`) |
| Legende, wo direkte Beschriftung passt | Text-Layer an den Serienenden |

## 14. Checkliste vor dem Aufruf

1. Kenne ich Subjekt, Publikum und die eine Aufgabe dieses Charts?
2. Ist die Diagrammart passend zur Aussage (§ 7)?
3. Trägt der Titel die Erkenntnis — oder nur ein Etikett? (§ 2)
4. Einheiten an der Achse, Vokabular aus Nutzersicht und durchgängig? (§ 3)
5. Sinnvoll sortiert (Ranking absteigend, Zeit chronologisch)? (§ 4)
6. Höchstens ~7 Kategorien bzw. `height: { step: … }`? (§ 8)
7. Eine Akzentfarbe, Farbskala nur wo nötig, Kontrast gesichert? (§ 5, § 12)
8. Genau **ein** Signaturelement — oder alles gleich laut? (§ 9)
9. Zahlen gerundet und formatiert, Daten inline, keine URLs? (§ 6)
10. Würde ich es für ein fremdes Projekt genauso bauen? Wenn ja: eine Entscheidung ändern und dem
    Nutzer sagen, welche und warum (`haltung.md` § 9).
11. Würde ein Satz denselben Zweck erfüllen? (Dann reicht der Satz.)
