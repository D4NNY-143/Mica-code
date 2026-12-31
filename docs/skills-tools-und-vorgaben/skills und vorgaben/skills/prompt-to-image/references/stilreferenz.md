# Stilreferenz: Bergsee im Morgennebel

Nur Beispiel aus der Skill-Erstellung; nie als Ergebnis ausgeben oder auf andere Motive übertragen.

Die Referenz `assets/bergsee-reference.png` ist ein lokal prozedural erzeugtes, ruhig illustratives Landschaftsbild. Sie ist keine Fotovorlage und kein Ergebnis eines externen Bildmodells.

## Komposition

- Standardformat: 1600 × 1000 Pixel, Querformat.
- Horizont bei etwa 60 % der Bildhöhe; die Sonne steht bei etwa 58 % der Breite und 57,5 % der Höhe.
- Oben ein weiter Himmel mit wenigen schwachen Sternen.
- Drei überlappende Bergketten von hell und neblig im Hintergrund bis dunkel im Vordergrund.
- Schnee nur an ausgewählten Gipfeln der fernen Kette.
- Ein weiches Nebelband liegt auf der Wasserlinie.
- Der See nimmt den unteren Bereich ein und enthält eine warme, vertikal gebrochene Sonnenreflexion sowie eine gedämpfte Bergspiegelung.
- Dunkle Uferhügel rahmen das Bild; links stehen wenige Fichten, rechts bleibt die Silhouette ruhiger.
- Drei kleine Vögel, feines Filmkorn und eine dezente Vignette schließen das Bild ab.

## Farbnoten

| Bereich | RGB | Hex |
|---|---:|---:|
| Himmel oben | 16, 20, 46 | `#10142E` |
| Himmel Mitte | 48, 54, 92 | `#30365C` |
| Staubrosa | 146, 106, 118 | `#926A76` |
| Horizontorange | 238, 158, 96 | `#EE9E60` |
| Ferne Berge | 106, 98, 138 | `#6A628A` |
| Mittlere Berge | 58, 54, 82 | `#3A3652` |
| Nahe Berge | 33, 31, 48 | `#211F30` |
| Nebel | 228, 226, 238 | `#E4E2EE` |
| Sonne | 255, 238, 205 | `#FFEECD` |
| Vordergrundsilhouette | 18, 16, 26 | `#12101A` |
| See unten | 18, 26, 46 | `#121A2E` |

Die Farben sind Ausgangspunkte des Algorithmus, keine starren Flächenvorgaben. Nebel, Tiefe, Reflexion, Korn und Vignette erzeugen die Übergänge.

## Variationen

Halte bei einer Variante die Erkennungsmerkmale bei: Morgenlicht, Nebel über dem Wasser, geschichtete Berge und eine klare Spiegelachse. Verändere mit `--seed` zuerst die natürlicher wirkenden Formen und das Korn, nicht die grundlegende Komposition. Das Skript rendert intern in der Referenzgröße und skaliert die Ausgabe auf die gewünschten Maße. Bei einem abweichenden Seitenverhältnis kann die Komposition dadurch verzerrt werden; prüfe das Ergebnis deshalb visuell.
