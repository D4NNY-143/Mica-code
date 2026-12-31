# Tokenverbrauch — Skill-Dokumentation

Dieser Skill erklärt, wo opencode seit der Installation alle Token-Verbrauchsdaten speichert und wie man sie ausliest — insgesamt, pro Modell, pro Endpunkt (Provider) und pro Session bzw. pro Nachricht.

Der Skill besteht aus:

- **`SKILL.md`** — der eigentliche Skill (wird von opencode geladen). Enthält die kompakte Anleitung und alle SQL-Abfragen.
- **`Tokenverbrauch.md`** — dieses Dokument: die ausführliche Erklärung des Skills.

## 1. Was ist der Skill?

Der Skill "Tokenverbrauch" beantwortet Fragen wie:

- "Wie viele Tokens habe ich seit der Installation insgesamt verbraucht?"
- "Welches Modell verbraucht am meisten?"
- "Wie viel lief über welchen Endpunkt/Provider (z. B. `opencode`, `openrouter`, `lmstudio`)?"
- "Wie hoch war der Tokenverbrauch einer einzelnen Session?"
- "Was kosten mich die einzelnen Antworten?"

Er wird getriggert, sobald nach Tokenverbrauch, Token-Nutzung, Kosten oder einem Usage-Report gefragt wird (deutsch oder englisch).

## 2. Wo liegen die Daten?

Die einzige vollständige, lokale Quelle ist die **SQLite-Datenbank** von opencode:

| OS | Pfad |
| --- | --- |
| Windows | `%USERPROFILE%\.local\share\opencode\opencode.db` |
| Linux/macOS | `$HOME/.local/share/opencode/opencode.db` (bzw. `$XDG_DATA_HOME/opencode/opencode.db`) |

Diese Datenbank wird bei der ersten Installation angelegt und anschließend kontinuierlich erweitert. **"Seit Installation"** ist also nicht eine separate Statistik, sondern schlicht die Gesamtheit aller je angelegten Sessions in dieser einen DB — solange sie nicht gelöscht wurden. Der älteste Zeitstempel (`MIN(time_created)`) entspricht näherungsweise dem Installationszeitpunkt.

Die DB läuft im WAL-Modus (`opencode.db-wal`, `opencode.db-shm`); sie kann auch während laufender Sessions mit schreibgeschütztem Zugriff gelesen werden.

## 3. Das Datenmodell (Tabellen)

Relevante Tabellen:

### `session`

Eine Zeile pro Session. Die Token-Spalten sind **kumulierte Summen** über die gesamte Session:

| Spalte | Bedeutung |
| --- | --- |
| `id` | Session-ID (`ses_…`) |
| `title` | Titel der Session |
| `tokens_input` | Input-Tokens (Prompt) |
| `tokens_output` | Output-Tokens (Antwort) |
| `tokens_reasoning` | Reasoning-Tokens |
| `tokens_cache_read` | Cache-Tokens gelesen (Prompt-Caching) |
| `tokens_cache_write` | Cache-Tokens geschrieben |
| `cost` | Kosten in USD (kann `0` sein) |
| `model` | JSON: `{"id": "<modell>", "providerID": "<endpunkt>", "variant": "<…>"}` |
| `agent` | verwendeter Agent (z. B. `build`, `plan`) |
| `time_created`, `time_updated` | Zeitstempel (ms seit Epoch) |

### `message`

Eine Zeile pro Nachricht; das JSON-Feld `data` enthält bei Assistant-Nachrichten die **per-Antwort-Token-Details**:

```json
{
  "role": "assistant",
  "modelID": "deepseek-v4-flash-free",
  "providerID": "opencode",
  "agent": "build",
  "variant": "high",
  "cost": 0,
  "tokens": {
    "total": 9301,
    "input": 6896,
    "output": 357,
    "reasoning": 0,
    "cache": { "read": 2048, "write": 0 }
  },
  "time": { "created": 1787020108448, "completed": 1787020124609 }
}
```

Hinweis: Nicht jede Nachricht hat `tokens` (nur Assistant-Antworten, nicht z. B. reine Nutzer-Nachrichten oder `step-start`-Parts).

## 4. Wie wird ausgelesen?

Vorbedingung: Es ist kein `sqlite3`-CLI nötig, wenn Python vorhanden ist (unter Windows in der Regel `python`). Der Agent (z. B. der Build-Agent von opencode) führt die Abfragen über das Bash-Tool aus:

```
python -c "import sqlite3; c = sqlite3.connect(r'<DB-PFAD>'); print(c.execute('<SQL>').fetchall())"
```

Für größere Ausgaben empfiehlt es sich, ein temporäres Skript zu schreiben (z. B. im Temp-Verzeichnis), das die Ergebnisse hübsch formatiert.

### 4.1 Gesamt seit Installation

```sql
SELECT COUNT(*) AS sessions,
       SUM(tokens_input) AS input,
       SUM(tokens_output) AS output,
       SUM(tokens_reasoning) AS reasoning,
       SUM(tokens_cache_read) AS cache_read,
       SUM(tokens_cache_write) AS cache_write,
       SUM(tokens_input + tokens_output + tokens_reasoning
           + tokens_cache_read + tokens_cache_write) AS total_tokens,
       SUM(cost) AS cost
FROM session;
```

### 4.2 Pro Modell

```sql
SELECT json_extract(model, '$.id') AS model,
       COUNT(*) AS sessions,
       SUM(tokens_input) AS input,
       SUM(tokens_output) AS output,
       SUM(tokens_reasoning) AS reasoning,
       SUM(tokens_cache_read) AS cache_read,
       SUM(tokens_cache_write) AS cache_write,
       SUM(tokens_input + tokens_output + tokens_reasoning
           + tokens_cache_read + tokens_cache_write) AS total_tokens,
       SUM(cost) AS cost
FROM session
GROUP BY json_extract(model, '$.id')
ORDER BY total_tokens DESC;
```

### 4.3 Pro Endpunkt / Provider

```sql
SELECT json_extract(model, '$.providerID') AS provider,
       COUNT(*) AS sessions,
       SUM(tokens_input) AS input,
       SUM(tokens_output) AS output,
       SUM(tokens_input + tokens_output + tokens_reasoning) AS total_tokens,
       SUM(cost) AS cost
FROM session
GROUP BY json_extract(model, '$.providerID')
ORDER BY total_tokens DESC;
```

### 4.4 Pro Session (chronologisch)

```sql
SELECT id, title,
       json_extract(model, '$.id') AS model,
       json_extract(model, '$.providerID') AS provider,
       tokens_input, tokens_output, tokens_reasoning,
       tokens_cache_read, tokens_cache_write, cost,
       datetime(time_created/1000, 'unixepoch', 'localtime') AS created
FROM session
ORDER BY time_created DESC;
```

### 4.5 Pro Nachricht (feingranular)

```sql
SELECT session_id,
       json_extract(data, '$.modelID') AS model,
       json_extract(data, '$.providerID') AS provider,
       json_extract(data, '$.tokens.input') AS input,
       json_extract(data, '$.tokens.output') AS output,
       json_extract(data, '$.tokens.reasoning') AS reasoning,
       json_extract(data, '$.tokens.cache.read') AS cache_read,
       json_extract(data, '$.tokens.cache.write') AS cache_write,
       json_extract(data, '$.cost') AS cost,
       datetime(json_extract(data, '$.time.created')/1000, 'unixepoch', 'localtime') AS created
FROM message
WHERE json_extract(data, '$.tokens') IS NOT NULL
ORDER BY created DESC;
```

### 4.6 Installationszeitpunkt

```sql
SELECT MIN(time_created) FROM session;
```

## 5. Alternative: Server-API

Während die TUI läuft (oder mit `opencode serve`, Standard-Port 4096), steht eine HTTP-API bereit:

- `GET /session/:id` → Session-Objekt inkl. `tokens_input`, `tokens_output`, `cost` usw.
- Für Summen über alle Sessions ist die direkte DB-Abfrage (Abschnitt 4) einfacher und vollständiger.

## 6. Besonderheiten & Fallstricke

- **`cost = 0`** bedeutet nicht "kostenlos": Manche Provider (lokale LM-Studio-Modelle, kostenlose Endpunkte) melden schlicht keine Kosten. Die Token-Zahlen sind dagegen zuverlässig.
- **Cache-Tokens** (`tokens_cache_read`/`write`) sind in der Token-Summe enthalten. Beim Vergleich mit einem Provider-Dashboard muss das berücksichtigt werden, weil Cache-Tokens oft separat/günstiger abgerechnet werden.
- **Konsistenz**: Summiert man `message.data.tokens` einer Session, ergeben sich (näherungsweise) die Werte in `session`. Kleinere Abweichungen durch Compaction sind möglich.
- **Löschung**: Wird eine Session gelöscht, verschwinden ihre Token-Daten endgültig. Ein "Seit Installation"-Wert kann daher kleiner sein, wenn der Nutzer Sessions entfernt hat.
- **Variants**: Dasselbe Modell kann über `variant` (z. B. `low`/`high`) mehrfach in der Modell-Auswertung auftauchen; bei Bedarf zusätzlich nach `json_extract(model, '$.variant')` gruppieren.

## 7. Anwendungsbeispiel

Frage: "Zeig mir meinen Tokenverbrauch seit Installation."

Vorgehen:
1. DB-Pfad bestimmen (Windows: `%USERPROFILE%\.local\share\opencode\opencode.db`).
2. Abfrage 4.1 ausführen → Gesamtsummen.
3. Abfrage 4.2 und 4.3 ausführen → Aufschlüsselung nach Modell und Endpunkt.
4. Abfrage 4.4 ausführen → Liste der Sessions (falls gewünscht).

Ergebnis für den Nutzer: kompakte Tabelle mit `Sessions`, `Input`, `Output`, `Reasoning`, `Cache read`, `Cache write`, `Total`, `Cost`.
