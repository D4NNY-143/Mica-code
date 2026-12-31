# lmstudio-cached-tokens

Transparenter Proxy vor LM Studio, der in jeder Antwort
`usage.prompt_tokens_details.cached_tokens` nachträgt.

LM Studio (llama.cpp) nutzt den Prompt-Cache tatsächlich — der Slot wird per
LCP-Ähnlichkeit gewählt, im Log steht dann `prompt eval time = 33.70 ms / 1 tokens`
bei 20.880 Prompt-Tokens — aber weder `/v1/chat/completions` noch
`/api/v0/chat/completions` weisen die wiederverwendeten Tokens aus. OpenCode
liest `usage.prompt_tokens_details.cached_tokens`, findet nichts und zählt
jeden Prompt-Token als neu.

---

## Start

```powershell
# sichtbar
node proxy.mjs

# oder ohne Fenster
start-hidden.vbs
```

Der Proxy lauscht auf **127.0.0.1:1235** und leitet an **127.0.0.1:1234** weiter.

Autostart: auf diesem Rechner bereits eingerichtet — eine Verknüpfung
`LMStudio Cache Proxy.lnk` liegt im Startup-Ordner des Benutzers und startet
`start-hidden.vbs` bei der Anmeldung. Auf einem anderen Rechner einmalig:

```powershell
powershell -ExecutionPolicy Bypass -File install-autostart.ps1
```

`start.cmd` prüft vorher, ob Port 1235 schon belegt ist, und startet dann nichts doppelt.

## OpenCode

In `~/.config/opencode/opencode.json`:

```jsonc
{
  "providers": {
    "lmstudio": {
      "settings": { "baseURL": "http://127.0.0.1:1235/v1" }
    }
  }
}
```

Damit laufen **alle** LM-Studio-Modelle über den Proxy; andere Provider sind
nicht betroffen. Config wird live geladen, `/reload` genügt.

## Warum LM Studio das Feld nicht selbst liefert

`/v1/chat/completions` gibt **gar kein** `prompt_tokens_details` zurück — nicht `null`,
nicht `0`, das Feld fehlt. Das ist ein offener Bug, dreifach gemeldet:

| Issue | Version | Kern |
|---|---|---|
| #778 | 0.3.18 | „No cached_tokens despite cache is used", Log zeigt `Cache reuse summary: 939/939 (100%)` |
| #2390 | 0.4.14 | fehlt in JSON **und** SSE, auch mit `stream_options.include_usage` |
| #2419 | 0.4.5 | intern vorhanden: `Prompt cache restore: cached_tokens=17408 uncached_tokens=24`, wird nur nicht ausgeliefert |

Alle drei: **open**. Die Werte existieren im Server, sie kommen nur nicht über diesen Endpoint.

### Der andere Endpoint liefert sie exakt

`POST /v1/responses` meldet `usage.input_tokens_details.cached_tokens` korrekt
(gemessen an LM Studio 1.3.3, Gemma 4 12B QAT Q4_0, gleicher Prefix zweimal):

| Lauf | input_tokens | cached_tokens | Zeit |
|---|---|---|---|
| 1 | 6.774 | 0 | 2,06 s |
| 2 | 6.774 | **6.768** | 0,28 s |

Tool-Calls funktionieren dort ebenfalls (`{"type":"function_call","name":"shell","arguments":"{\"command\":\"ls\"}"}`).
Wer exakte Werte ohne Schätzung will, kann OpenCode auf die Responses-API umstellen:

```jsonc
"providers": {
  "lmstudio": {
    "package": "@opencode/ai/providers/openai-compatible/responses",
    "settings": { "baseURL": "http://127.0.0.1:1234/v1" }
  }
}
```

Dann ist dieser Proxy nicht mehr nötig. Vorbehalt: LM Studio hatte einen Bug, bei dem
`previous_response_id`-Ketten den Kontext geometrisch neu prefillen (#2074). OpenCode
schickt die Historie selbst und nutzt das Feld nicht — ungeprüft.

## Wie die Zahl entsteht

llama.cpp setzt beim nächsten Request an der längsten gemeinsamen Zeichenfolge
des vorherigen Prompts an. Der Proxy führt dieselbe Rechnung über die letzten
24 Prompts **je Modell**:

1. Neuer Prompt enthält einen alten vollständig → dessen `prompt_tokens` (exakt).
2. Nur ein Prefix ist gemeinsam → `lcp_zeichen × (tokens / zeichen)` des
   verglichenen Prompts.
3. Immer begrenzt auf `prompt_tokens − 1`, weil llama.cpp mindestens ein Token
   neu rechnet.

Der Prompt wird in Chat-Template-Reihenfolge gebildet: Werkzeugdefinitionen
zuerst, dann die Nachrichten (inkl. `tool_calls`). Ändert sich die Werkzeugliste,
schrumpft der erkannte Prefix — genau wie beim echten Cache.

Gemessen an 8.096 Prompt-Tokens:

| Fall | cached_tokens | Zeit |
|---|---|---|
| neuer Prompt | 0 | 2,22 s |
| gleicher Prefix, anderes Ende | 8.095 | 0,16 s |
| Conversation um 2 Nachrichten gewachsen | 8.096 | 0,22 s |
| Streaming (SSE) | 8.095 | 0,11 s |

## Grenzen

- **Schätzung, keine Messung.** Die Zeichen-zuerst-Rechnung ist auf wenige
  Tokens genau, nicht exakt. LM Studio liefert die Wahrheit nicht heraus.
- **Nach einem Modell-Reload** ist der echte Cache leer, der Proxy weiß das
  nicht und meldet für einen bekannten Prompt weiter einen Treffer. Nach
  Reload/Neustart von LM Studio `proxy.mjs` neu starten oder den Verlauf über
  `POST /__cache-reset` leeren (siehe unten).
- **Nur Chat-Completions.** Andere Endpunkte werden unverändert durchgereicht.
- **Komprimierte Request-Bodies** (`content-encoding`) werden nicht geparst und
  ohne Patch weitergegeben.

## Diagnose

```
GET http://127.0.0.1:1235/__cache-stats
```

Zeigt Gesamtzahlen und den Verlauf je Modell (Zeichen und Tokens). Mit
`LMSTUDIO_PROXY_DEBUG=1` loggt der Proxy jede Ergänzung.

## Abschalten

1. Verknüpfung aus dem Startup-Ordner löschen.
2. `settings.baseURL` aus der OpenCode-Config entfernen.
3. Proxy-Prozess beenden (`Get-Process node | Stop-Process` ist zu grob —
   besser über den Port: `Get-NetTCPConnection -LocalPort 1235` → PID).
