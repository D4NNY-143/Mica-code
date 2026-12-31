# Kuratierte PDF- und Office-Vorgaben

## 1. Routing und Werkzeugwahl

| Skill | Verwenden für | Nicht verwenden für |
|---|---|---|
| `docx` | `.docx`/`.dotx` erstellen, lesen, ändern; Tracked Changes, Kommentare, Bilder, Suchen/Ersetzen | PDF, Spreadsheets, Google Docs; bei allgemeinem Dokumentwunsch ohne Formatangabe nur dann nicht, wenn der Harness einen eigenen, ausdrücklich gleichwertigen oder besseren Dokument-Weg anbietet |
| `pptx` | Jede `.pptx`/`.potx`-Datei als Input oder Output, Templates, Notes, Comments, Split/Merge | Allgemeines Deck ohne Formatwunsch nur dann nicht, wenn der Harness einen eigenen, ausdrücklich gleichwertigen oder besseren Slides-Weg anbietet |
| `xlsx` | Spreadsheet als primäres Input/Output: `.xlsx`, `.xlsm`, `.xltx`, `.csv`, `.tsv` | Word/HTML/Skript/DB-Pipeline/Google-Sheets-API als eigentliches Deliverable |
| `pdf` | PDF erzeugen und ändern, Mergen, Splitten, Rotieren, Wasserzeichen, Formulare ausfüllen, Encrypt/Decrypt, Bilder, OCR | Reine Lese-/Inspektionsstrategie, wenn `pdf-reading` besser passt |
| `pdf-reading` | Inventur, Text-/Tabellen-/Bild-/Attachment- und Formularfeld-Extraktion, Rastern und visuelle Inspektion | Erstellen, Formulare ausfüllen, Mergen, Splitten, Wasserzeichen, Verschlüsseln |

Verbindliche Route (harness-unabhängig): Lesen, visuelles Verstehen und Formularfeld-Extraktion -> `pdf-reading`; PDF-Erzeugung, inhaltliche oder strukturelle Änderungen und Formulare ausfüllen -> `pdf`. Bei explizitem Word-/PowerPoint-Format bleibt der Format-Skill maßgeblich; für XLSX und PDF gilt keine Ausnahme.

Werkzeuge laut Skills:

- DOCX: `docx`-npm-Paket für Neuerstellungen, entpacken -> `word/document.xml` -> zip für Änderungen, `pandoc -t markdown` zum Lesen, LibreOffice für Legacy-.doc-Dateien.
- PPTX: `pptxgenjs` für Neuerstellungen, XML/zip für Änderungen, `slide_text.py`, `thumbnail.py`, `add_slide.py`, `clean.py`, `apply_theme.js`.
- XLSX: `openpyxl` für Formeln/Formate, `pandas` für Bulk, `markitdown` für Quick Look, `recalc.py` mit LibreOffice für Neuberechnung.
- PDF: `pypdf`, `pdfplumber`, `reportlab`, Poppler (`pdftotext`, `pdftoppm`, `pdfimages`, `pdfinfo`, `pdffonts`, `pdfdetach`), `qpdf`, optional `pdftk`, OCR mit `pytesseract` + `pdf2image`.

## 2. DOCX: Layout und Qualität

- Bei Überschreiten des gewünschten Seitenlimits zuerst Wörter kürzen, nicht Schrift, Ränder oder Abstände stauchen. Body mit 11–12 pt und Rändern von 0,75–1 Zoll beibehalten oder die Konvention der vorhandenen Datei übernehmen. Sicherheitshinweise, Dosen, Grenzwerte, Gebühren und Vertragsklauseln in voller Bedeutung mit allen Bedingungen erhalten. Wenn das Dokument sonst nicht passt, geringfügig verkleinern (Body mindestens 10 pt) oder überlaufen lassen und die Änderung begründen. Ausdrücklichen Nutzerwünschen folgen und jeden entfernten Fakt, jeden Namen, jede Zahl und jeden Punkt auflisten.
- A4 ist Default; US Letter entspricht 12240 × 15840 DXA.
- Tabellen brauchen `columnWidths` und Zell-`width` in DXA; Summe entspricht der Tabellenbreite. PERCENTAGE bricht in Google Docs.
- Shading mit `CLEAR`, nicht `SOLID`; `SOLID` rendert schwarz.
- Keine literalen `•`-Zeichen und keine `\n` als Absatzersatz verwenden; die vorgesehenen Word-Strukturen nutzen.
- Jede Heading-Ebene vollständig stylen, einschließlich `keepNext`. TOC über `HeadingLevel.*`/`outlineLevel` aufbauen.
- Keine Tabelle als dekorative Trennlinie missbrauchen.
- Pflicht: Ergebnis als PDF rendern, mit `pdftoppm` in Bilder umwandeln und Bilder tatsächlich ansehen.
- Fremde `.docx`-Dateien nur mit pfad- und linkprüfendem Entpacken verarbeiten; die Quelle warnt vor `unzip`/Symlinks und empfiehlt Python `extractall` im jeweiligen Kontext. Im eigenen Harness zusätzlich Pfade und Links validieren. XML-Text kann über Runs fragmentiert sein; `merge_runs.py` ist dafür vorgesehen.

Quelle: `skills/docx/docx/SKILL.md`, besonders Zeilen 22-83.

## 3. PPTX: Foliendesign

### 3.1 Palette und visuelle Hierarchie

- Themenbezogene Palette: etwa 60–70 % Dominanzfarbe, 1–2 Stütztöne und 1 Akzent.
- Dark/Light-„Sandwich“ und ein wiederkehrendes Motiv sind möglich; dekorative Farbleisten oder Akzentstreifen sind dagegen unzulässig.
- Jede Folie braucht ein visuelles Element; nicht nur Textzeilen.
- Stat-Callouts mit 60–72 pt.
- Native Charts statt Chart-Bildern; Bilder sind nur für Sankey-, Netzwerk- und Chord-Diagramme vorgesehen. Default-Charts rendern sonst „bare“: Titel, Labels und Palette explizit setzen.

### 3.2 Typografie und Abstände

| Element | Vorgabe |
|---|---|
| Titel | 36–44 pt, bold |
| Sektionsheader | 20–24 pt, bold |
| Body | 14–16 pt |
| Captions | 10–12 pt, muted |
| Untergrenze | 14 pt Body / 10 pt Caption; sonst kürzen oder Folie teilen |

- QA-sichere Fonts laut Skill: Arial, Calibri, Cambria, Times New Roman, Courier New, Bookman Old Style, Century Schoolbook.
- QA-unzuverlässig: Georgia, Trebuchet MS, Impact, Arial Black, Garamond, Consolas, Palatino Linotype, Calibri Light.
- Aptos nicht als Default.
- Mindestränder 0,5 Zoll; Blockabstände 0,3–0,5 Zoll.
- Body linksbündig. Kein Titelpunkt, keine Akzentlinien unter Titeln und keine dekorativen Bars/Stripes. Ohne Hintergrundvorgabe Weiß `FFFFFF` oder die User-Markenpalette verwenden; Cream/Beige-Defaults vermeiden. Kein Text-Overflow.

Quellen: `skills/pptx/pptx/SKILL.md`, Zeilen 49–50 und 113–194.

### 3.3 Technische Korrumpierungsfallen

- Hex-Farben nie mit `#` und nie achtstellig übergeben.
- Option-Objekte werden mutiert und nicht geteilt; Schatten-Offset >= 0; `charSpacing` statt `letterSpacing`.
- `outEnd` bei Stacked Charts korrumpiert die Datei.
- `secondaryValAxis` benötigt die dokumentierten `valAxes`+`catAxes`-Einträge, sonst verwirft PowerPoint das Chart.
- Kinder von `<p:presentation>` nicht umsortieren. `pres.company` und ein `defineSlideMaster()`-`title` werden unescaped geschrieben; dort und im passenden `masterName` `&amp;` verwenden. `title`, `subject`, `author`, Section-Titel, `objectName`, Notes und Slide-Text escaped pptxgenjs automatisch.
- Strukturarbeit vor Content-Edits. `clean.py` kann alles außerhalb `<p:sldIdLst>` löschen.
- `defusedxml.minidom` statt `xml.etree.ElementTree` verwenden, weil ElementTree beim Round-trip Namespace-Präfixe umschreibt und das Deck korrumpiert; die Quelle begründet dies nicht mit einer Sicherheitslücke.
- Duplizierte Slides referenzieren weiterhin die Chart-, SmartArt- und Embedded-Object-Teile der Quelle.

Quelle: `skills/pptx/pptx/SKILL.md`, Zeilen 38–57, 85–86 und 93.

## 4. XLSX: Darstellung und Formeln

- Professionelle Schrift: Arial oder Times New Roman.
- Finanzmodell-Farbcode:
  - Blau `0,0,255`: Inputs,
  - Schwarz: Formeln,
  - Grün `0,128,0`: Links innerhalb der Arbeitsmappe,
  - Rot `255,0,0`: Links auf andere Dateien,
  - Gelb `255,255,0`: Annahmen/Eingabezellen.
- Zahlenformate bewusst setzen, beispielsweise `$#,##0`, Nullen als `-`, Negative in Klammern, `0.0%` als gespeicherter Bruch, `0.0x`, Jahre als Text. Jede neue Formel braucht ein eigenes `number_format`.
- Charts: `roundedCorners=False`; `overlay=False` auf Legend und jedem vergebenen Title; vorhandene Achsen mit `delete=False`. Bei `DateAxis` gilt `chart.y_axis.crossAx = 500`.
- `recalc.py` ist bei Formeln Pflicht. Ein grüner Recalc beweist Evaluierbarkeit, nicht fachliche Korrektheit. Status als JSON lesen, nicht nur Exit-Code.
- Niemals mit `data_only=True` speichern: Formeln gehen dauerhaft verloren. Nach openpyxl-Save liefern cached values bis zum Recalc `None`.
- Verbundene Zellen nur über den Top-left-Anchor bearbeiten. `.xlsm` beim Laden mit `keep_vba=True` an `load_workbook` übergeben, sonst gehen Makros verloren.
- Blattnamen mit Leerzeichen in Cross-Sheet-Referenzen in Anführungszeichen setzen.
- Beim Speichern eines Uploads gehen Textboxen, Shapes und Slicer verloren; dafür `xl/drawings/` und `xl/slicers/` prüfen und den User informieren oder gegebenenfalls das Sheet-XML bearbeiten. EMF-/WMF-Bilder gehen ebenfalls verloren, Threaded und formatierte Comments werden zu einfachen Notizen reduziert. Dafür `xl/media`, `xl/threadedComments` und `xl/comments*.xml` beziehungsweise das betroffene XML prüfen.
- Wingdings/Symbole können falsch gelesen werden (`250 µg` -> `250 mg`); vor dem Zitieren oder Speichern `symbol_rows.py` verwenden und beim Speichern gegebenenfalls `rich_text=True` laden.
- **Niemals** `XLOOKUP`, `XMATCH`, `SORT`, `FILTER`, `UNIQUE` oder `SEQUENCE` verwenden. Lookups mit `INDEX`/`MATCH` lösen; sortieren, filtern und deduplizieren in Python vor dem Schreiben. Nur die sechs Genannten `_xlfn.TEXTJOIN`, `_xlfn.CONCAT`, `_xlfn.IFS`, `_xlfn.SWITCH`, `_xlfn.MAXIFS` und `_xlfn.MINIFS` funktionieren nach 2007 mit Präfix; Excel-2007-Funktionen wie `SUMIFS`, `INDEX`, `MATCH`, `IFERROR` und `SUMPRODUCT` sind vorzuziehen.

Quelle: `skills/xlsx/xlsx/SKILL.md`, besonders Zeilen 52–98.

## 5. PDF: Erzeugen, Füllen und Lesen

### 5.1 PDF-Erzeugung

- `pypdf` für Merge/Split/Rotate/Metadaten/Encrypt, `pdfplumber` für Text/Tabellen, `reportlab` für neue PDFs.
- ReportLab: niemals Unicode-Subscripts/Superscripts wie `₀₁₂` oder `⁰¹²` verwenden. In Built-in-Fonts fehlen diese Glyphen; sie rendern als schwarze Boxen.
- Stattdessen in `Paragraph` `<sub>` und `<super>` verwenden; bei Canvas-Text Schriftgröße und Position manuell anpassen.

Quellen: `skills/pdf/pdf/SKILL.md`, Abschnitte ab Zeilen 29, 78 und 120, Regel ab Zeile 170 sowie Quick Reference Zeilen 297–306.

### 5.2 Formulare: zwei getrennte Workflows

- **Fillable Felder**: den Fillable-Pfad mit `fill_fillable_fields.py` verwenden und Feld-IDs sowie Werte validieren.
- **Non-fillable Felder/Annotationen**: vor `fill_pdf_form_with_annotations.py` mit `check_bounding_boxes.py` auf Überschneidungen und zu kleine Boxen prüfen. Die Ausgabe anschließend rastern und Platzierung, Lesbarkeit und Overflow visuell kontrollieren.
- `FORMS.md` enthält einen internen y-Achsen-Konflikt: Feld-`rect` wird mit y=0 unten beschrieben, ein späterer Approach mit y=0 oben. Die Hybrid-Umrechnung enthält keinen y-Flip. Diese Konvention vor produktiver Übernahme anhand eines Test-PDFs klären.

Quelle: `skills/pdf/pdf/FORMS.md`, insbesondere Zeilen 75, 166 und 270–294.

### 5.3 PDF lesen

- Zuerst Inventur: `pdfinfo`, `pdffonts`, Textprobe, `pdfimages -list`, `pdfdetach -list`.
- Die Textextraktion ist blind für Charts, Diagramme und Spaltenlayout. Bei visueller Relevanz die betreffenden Seiten rastern und die Bilder lesen.
- Token-Budget beachten: Text etwa 200–400 Tokens/Seite, Raster etwa 1.600 Tokens/Seite bei 150 DPI; daher nur relevante Seiten rastern.
- `pdfimages` sieht keine Vektorgrafiken wie matplotlib-/Excel-Charts; Seite rastern.
- Bei Scans ohne Fonts: nicht auf `pdftotext` bestehen, direkt rastern/OCR.
- Bei Mojibake Font-Diagnostik prüfen (Embedding, Custom/Identity-H) und visuell gegenprüfen.
- Attachment-Namen können Pfade enthalten und beim Speichern Dateien überschreiben; nummerierte, sichere Namen verwenden.

Quelle: `skills/pdf-reading/pdf-reading/SKILL.md` und `REFERENCE.md`.

## 6. Pflicht-Validierung

| Format | Mindestprüfung |
|---|---|
| DOCX | PDF rendern -> `pdftoppm` -> Bildsichtung; `validate.py` mit den dokumentierten Original-/Repair-Optionen; Redlining gesondert prüfen |
| PPTX | Content-QA mit `slide_text.py` und Platzhalter-Suche; File-QA `validate.py` bei Templates immer mit `--original`; jedes Slide-Bild visuell prüfen |
| XLSX | Formeln mit `recalc.py` neu berechnen; JSON-Status auswerten; Stichproben fachlich prüfen |
| PDF-Formular, fillable | `fill_fillable_fields.py` verwenden; Feld-IDs und Werte validieren |
| PDF-Formular, non-fillable | Vor den Annotationen Bounding-Box-Check; Ausgabe rastern und visuell prüfen |
| PDF-Lesen | Text und visuelle Elemente getrennt prüfen; bei Layout/Charts Rasterbilder verwenden |

Ein bestandener Validator ist kein Beweis für korrektes Rendering oder fachliche Richtigkeit.

## 7. Dependencies, Widersprüche und offene Prüfung

- Systemwerkzeuge gesondert bereitstellen: pandoc, LibreOffice, Poppler, qpdf, `zip`, die Tesseract-Engine, optional pdftk und ImageMagick.
- Python-Pakete: `openpyxl`, `pandas`, `markitdown`, `python-pptx`, `Pillow`, `defusedxml`, `lxml`, `pypdf`, `pdfplumber`, `reportlab`, `pytesseract`, `pdf2image`, `pikepdf` und `PyMuPDF`; optional `pypdfium2` aus der PDF-Referenz und `numpy` für deren optionales Bildverarbeitungsbeispiel.
- npm-Pakete: `docx`, `pptxgenjs`, `react`, `react-dom`, `react-icons` und `sharp`; optional `pdf-lib` und `pdfjs-dist` aus der PDF-Referenz.
- Die Existenz der mitkopierten Skripte wurde geprüft; ihre dokumentierten Flags und Funktionen wurden nicht vollständig gegen den Skriptcode verifiziert.
- `pdf` und `pdf-reading` überlappen beim Lesen; die Harness-Route muss eindeutig sein.
- `pdftk` wird einmal mit `if available`, einmal ohne diesen Vorbehalt verwendet.
- Die `office/`-Hilfsbibliothek liegt als bytegleiche Kopie in den Skills `docx`, `pptx` und `xlsx` (identische SHA-256-Hashes).
