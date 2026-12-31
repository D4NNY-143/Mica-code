# Mermaid: Diagrammtypen und Syntax

Die Beispiele hier sind **Quelltext** (Fence `mermaid`) und werden als Dokumentation angezeigt. Zum
Zeichnen im Chat `inline_mermaid` aufrufen oder den Fence `mermaid-chart` nennen — nur
`mermaid-chart`-Blöcke ersetzt der Desktop durch das Diagramm.

**Gemessen**, nicht abgeschrieben: `npm run mermaid:types` im Plugin prüft jedes Kandidaten-Schlüsselwort
gegen den Parser der gepinnten Version (Mermaid meldet für unbekannte Typen „No diagram type
detected“; jedes andere Ergebnis beweist, dass der Typ existiert). Stand: **mermaid 12.3.0**,
Messung vom 16.11.2026 — Ergebnis: **35 anerkannte Typen**.

## 1. Anerkannt (35)

| Zweck | Schlüsselwörter |
| --- | --- |
| Ablauf | `flowchart`, `graph` (Altform) |
| Aufrufe zwischen Beteiligten | `sequenceDiagram` |
| Klassen / Dienste | `classDiagram`, `classDiagram-v2` |
| Zustände | `stateDiagram`, `stateDiagram-v2` |
| Datenmodell | `erDiagram` |
| Nutzerreise | `journey` |
| Zeitplan | `gantt` |
| Anteile (nur auf Wunsch, mit `%% allow-pie`) | `pie` |
| Vier-Quadranten-Analyse | `quadrantChart` |
| Anforderungen | `requirementDiagram` |
| Commit-Verlauf | `gitGraph` |
| Systemkontext (C4) | `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment` |
| Themenbaum | `mindmap` |
| Chronik | `timeline` |
| Flussdiagramm mit Anteilen | `sankey-beta` |
| Achsen-Chart | `xychart-beta` |
| Bausteine | `block-beta` |
| Netzwerkpakete | `packet-beta` |
| Kanban-Board | `kanban` |
| Architektur mit Symbolen | `architecture-beta` |
| Werte-Radar | `radar-beta` |
| Hierarchie als Flächen | `treemap-beta` |
| Mengen/Venn | `venn-beta` |
| Landkarten-ähnliche Anordnung | `wardley-beta` |
| Entscheidungsrahmen | `cynefin-beta` |
| Ursachenanalyse | `ishikawa` |
| Ereignis-/Prozessmodell | `eventmodeling` |
| Reine Information | `info` |

## 2. Nicht per Schlüsselwort erreichbar (9 geprüft)

`zenuml`, `treeView`, `usecase`, `swimlanes`, `agentflow`, `railroad`, `railroad-ebnf`,
`railroad-abnf`, `railroad-peg`

Diese Module liegen zwar im Paket (`node_modules/mermaid/dist/diagrams/…`), aber ein Diagramm, das mit
diesem Wort beginnt, wird von Mermaid 12.3.0 **nicht** erkannt („No diagram type detected“). Nutze
stattdessen die anerkannten Typen: `zenuml` → `sequenceDiagram`, `usecase` → `flowchart`,
`swimlanes` → `flowchart` mit `subgraph`, `treeView` → `flowchart TD` oder `mindmap`, `railroad` →
`xychart-beta` oder `flowchart`.

## 3. Kleinste gültige Beispiele je Gruppe

```mermaid
flowchart LR
    A[Start] --> B{Prüfen}
    B -->|ok| C[Fertig]
    B -->|Fehler| D[Log]
```

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Server
    C->>S: Anfrage
    S-->>C: Antwort
```

```mermaid
stateDiagram-v2
    [*] --> Offen
    Offen --> Bezahlt
    Bezahlt --> [*]
```

```mermaid
erDiagram
    KUNDE ||--o{ BESTELLUNG : hat
```

```mermaid
classDiagram
    class Dienst {
        +start() void
    }
```

```mermaid
gantt
    title Plan
    dateFormat YYYY-MM-DD
    section Phase 1
    Analyse :a1, 2026-01-05, 5d
```

```mermaid
%% allow-pie
pie title Verteilung
    "A" : 60
    "B" : 40
```

```mermaid
mindmap
  root((Thema))
    Zweig 1
      Detail
    Zweig 2
```

```mermaid
timeline
    title Chronik
    2025 : Start
    2026 : Ausbau
```

```mermaid
xychart-beta
    title "Werte"
    x-axis [Q1, Q2, Q3]
    y-axis 0 --> 100
    bar [40, 70, 55]
```

```mermaid
sankey-beta
    Quelle,Ziel,10
    Ziel,Senke,10
```

```mermaid
quadrantChart
    title Aufwand und Nutzen
    x-axis kleiner Aufwand --> grosser Aufwand
    y-axis kleiner Nutzen --> grosser Nutzen
    "Idee A": [0.2, 0.8]
    "Idee B": [0.7, 0.3]
```

## 4. Regeln und Stolperfallen

1. **Erste Zeile** = Typ. Vorher nur optional die Theme-Direktive `%%{init: {"theme": "forest"}}%%`.
2. **Knoten-IDs** ohne Sonderzeichen; Klartext in Klammern: `A[Text]`, `B{Text}`, `C[(DB)]`.
3. **Labels mit Sonderzeichen** in Anführungszeichen: `A["Text (mit Klammern)"]`.
4. **`end`** als Knotentext bricht `subgraph`-Blöcke — schreibe `Ende`.
5. **Kanten**: `-->`, `---`, `-.->`, `==>`, mit Label `-->|ja|`; Sequenz: `->>`, `-->>`, `-x`, `-)`.
6. **`gantt`** braucht `dateFormat YYYY-MM-DD` und Aufgaben der Form `Name :id, 2026-01-05, 5d`.
7. **`erDiagram`**-Beziehungen: `||--o{`, `}o--||`, `||--|{` usw. — Kardinalität links und rechts.
8. **`classDiagram`**-Beziehungen: `<|--` (Vererbung), `*--` (Komposition), `o--` (Aggregation),
   `..>` (Abhängigkeit), `-->` (Assoziation).
9. **`securityLevel`** darf nicht gesetzt werden — das Plugin lehnt die Quelle ab (Schutz vor
   abgeschalteter Label-Bereinigung). `click`-Links bleiben ebenfalls aus.
10. **Größe**: höchstens ~15 Knoten, kurze Labels; Details in die Erklärung, nicht ins Diagramm.
11. Bei Unsicherheit: Tool aufrufen — ein unbekannter Typ kommt als Fehler mit Zeilennummer zurück.

## 5. Liste neu erzeugen

Nach einem Mermaid-Update im Plugin-Ordner:

```bash
cd ~/.config/opencode\plugins\opencode-inline-charts
npm run mermaid:types
```
