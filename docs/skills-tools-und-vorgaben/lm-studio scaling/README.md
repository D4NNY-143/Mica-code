# Gemma 4 12B – GGUF-Metadaten auf 1M Kontext patchen

Dokumentation vom 04.12.2026. Ziel: `gemma-4-12B-it-QAT-Q4_0.gguf` so ändern, dass LM Studio
1.048.576 Tokens Kontext anbietet – ohne Training, ohne Neukonvertierung, ohne die 7 GB neu zu schreiben.

---

## 1. Ergebnis

| | vorher | nachher |
|---|---|---|
| `gemma4.context_length` | 262144 | **1048576** |
| Datei-Größe | 6.975.879.008 B | unverändert |
| Tensor-Tabelle / Offsets | – | unverändert (verifiziert) |
| Geändert | – | 4 Bytes bei Offset 506 |

Verifikation nach dem Patch: llama.cpp meldet `n_ctx_train = 1048576`, Modell lädt, generiert
(79,2 t/s), Exit-Code 0.

---

## 2. Warum das überhaupt geht

GGUF ist binär, aber **kein monolithischer Blob**. Der Aufbau:

```
"GGUF" | version(u32) | tensor_count(u64) | kv_count(u64)
  [ Key(string) | type(u32) | value ] * kv_count      <- Metadaten, einfaches Key-Value-Feld
  [ name | n_dims | dims[] | type | offset ] * tensor_count   <- Tensor-Index
  Padding auf 32 B
  rohe Tensor-Daten
```

Die Tensor-Offsets im Index sind **absolute Dateipositionen**. Solange ein Wert **exakt gleich viele
Bytes** belegt, verschiebt sich nichts – der Rest der Datei bleibt bitidentisch. Deshalb ist ein
u32→u32-Patch ein einzelner 4-Byte-Schreibvorgang, kein Re-Export.

Nicht möglich: Strings mit anderer Länge, Arrays, oder ein Typwechsel (u32→u64). Das würde alle
folgenden Bytes verschieben und die Tensor-Offsets zerstören. Das Script lehnt das ab.

**Wichtig:** Der Wert ist eine Aussage über das Modell (`n_ctx_train`), kein Schalter. Er ändert
weder den Speicherbedarf noch die Fähigkeit des Modells. Details in Abschnitt 6.

---

## 3. Ausgangslage – die relevanten Metadaten

```
general.architecture                  gemma4
gemma4.block_count                    48
gemma4.context_length                 262144        <- n_ctx_train
gemma4.embedding_length               3840
gemma4.attention.head_count           16
gemma4.attention.head_count_kv        [8 x40, 1 x8] (48 Werte)
gemma4.attention.sliding_window       1024
gemma4.attention.sliding_window_pattern  5x true, 1x false  (40 SWA-Layer, 8 Full-Layer)
gemma4.attention.key_length           512
gemma4.attention.key_length_swa       256
gemma4.rope.freq_base                 1e6
gemma4.rope.freq_base_swa             1e4
gemma4.final_logit_softcapping        30.0
tokenizer.ggml.model                  gemma4
tokenizer.ggml.tokens                 262144 Einträge
```

Auffällig: `general.name` sagt "…Unquantized", `general.file_type` ist aber 2 = Q4_0. Das ist ein
Etikett aus dem Repack, kein Problem – die Tensoren sind Q4_0.

Header: GGUF v3, 667 Tensoren, 45 Key-Value-Paare, Metadaten enden bei Byte 15.783.316.

---

## 4. Vorgehen (die tatsächlichen Schritte)

### 4.1 Metadaten auslesen

Eigener Parser, weil kein `gguf`-Python-Paket installiert war (`gguf_dump.py`):

```powershell
python gguf_dump.py "<modell>.gguf" gemma4_meta.json
```

Er liest Magic, Version, Zähler, dann alle Key-Value-Paare inklusive Typ und schreibt sie als JSON.
Wichtig: Ausgabe mit `sys.stdout.reconfigure(encoding="utf-8")`, sonst bricht Python unter Windows
an den Token-Strings (cp1252) ab.

### 4.2 Override testen, ohne die Datei anzufassen

llama.cpp kann Metadaten beim Laden überschreiben. Typen sind `int`, `float`, `bool`, `str`
(nicht `u32`!):

```powershell
llama-cli.exe -m "<modell>.gguf" --override-kv gemma4.context_length=int:1048576 ^
              -c 4096 -n 8 -p "Say hi" -ngl 99 --no-warmup -st --simple-io -v
```

Im Log: `validate_override: Using metadata override (int) 'gemma4.context_length' = 1048576`
und `print_info: n_ctx_train = 1048576`. Damit war bewiesen: der Loader akzeptiert den Wert.

Logs landen in dieser Build-Version nicht auf stdout – `--log-file` blieb leer. Zuverlässig war:
`-v` plus `2>&1 | Out-File -Encoding utf8 <log>`.

### 4.3 Speicherbedarf messen statt schätzen

Aus dem Log bei verschiedenen `-c`:

```
-c 4096     KV:  64 MiB (Full-Layer) + 480 MiB (SWA)   = 0,53 GiB
-c 262144   KV: 4096 MiB (Full-Layer) + 480 MiB (SWA)  = 4,47 GiB
Gewichte:          6637,69 MiB CUDA0 + 787,50 MiB CPU_Mapped
```

Der SWA-Anteil ist **konstant 480 MiB**, unabhängig vom Kontext – genau das ist der Sinn von
Sliding-Window-Attention. Nur die 8 Full-Attention-Layer wachsen linear mit `n_ctx`:
8 Layer × 1024 Elemente × 2 Byte = 16 KiB pro Token.

### 4.4 Patchen

```powershell
python gguf_patch_meta.py "<modell>.gguf" --set gemma4.context_length=1048576 --dry-run
python gguf_patch_meta.py "<modell>.gguf" --set gemma4.context_length=1048576
```

Das Script:

1. parst den Header und merkt sich Offset + Länge jedes Werts,
2. kodiert den neuen Wert und **vergleicht die Byte-Länge** (Abbruch bei Abweichung),
3. schreibt nur diese Bytes (`r+b`, `seek`),
4. parst die Datei neu und prüft: Tensor-Tabelle identisch, Dateigröße identisch, Datenstart identisch,
5. legt ein Backup der Original-Bytes als JSON daneben (kein 7-GB-Copy nötig).

Ergebnis:

```
gemma4.context_length: 262144 -> 1048576  (4 bytes at offset 506)
verify gemma4.context_length = 1048576
tensor table + offsets unchanged: True
```

Little Endian: `00 00 04 00` (0x00040000) → `00 00 10 00` (0x00100000).

### 4.5 Verifizieren

```powershell
llama-cli.exe -m "<modell>.gguf" -c 4096 -n 6 -p "Say hi" -ngl 99 --no-warmup --temp 0 -st --simple-io -v
```

Ohne Override: `n_ctx_train = 1048576`, `n_ctx_seq (4096) < n_ctx_train (1048576)`, Generierung läuft.

### 4.6 Zurücksetzen

```powershell
python gguf_patch_meta.py "<modell>.gguf" --restore "<modell>.gguf.meta-backup.json"
```

Schreibt die 4 Original-Bytes zurück. Das JSON enthält Offset, Länge und `orig_hex`.

---

## 5. Werkzeuge / Referenzbefehle

```powershell
# Alle Metadaten auflisten
python gguf_patch_meta.py "<modell>.gguf" --list

# Beliebigen gleich großen Wert setzen (u32/i32/f32/u64/i64/f64/bool, String gleicher Länge)
python gguf_patch_meta.py "<modell>.gguf" --set KEY=WERT --dry-run

# Laden mit YaRN (nötig oberhalb 256k)
llama-cli.exe -m "<modell>.gguf" -c 1048576 -ngl 99 `
  --rope-scaling yarn --rope-scale 4 --yarn-orig-ctx 262144
```

Gemessen mit llama.cpp 1.1.0-dev, Build b12948 (commit 18264f8ee), Clang 22.1.8, CUDA.

---

## 6. Die Grenzen (das eigentliche Ergebnis der Analyse)

### 6.1 Hardware

RTX 5070 Ti, 15,92 GB VRAM, 31,84 GB RAM.

| Kontext | KV f16 | KV q8_0 | KV q4_0 | Summe mit Gewichten (f16 / q4_0) | passt? |
|---|---|---|---|---|---|
| 4k (gemessen) | 0,5 GiB | – | – | 15,9 GiB belegt | ja, knapp |
| 256k | 4,5 GiB | 2,3 GiB | 1,2 GiB | 11,2 / 8,0 GiB | nur ab q8_0 |
| **1M** | **16,4 GiB** | 8,2 GiB | 4,3 GiB | 24 / 11,7 GiB | **nur mit q4_0** |

Bei 1M mit f16 müssten ~9 GiB auf die CPU → einzelne Full-Attention-Layer im RAM, Decoding bricht
auf wenige Tokens/s ein. Für 1M in LM Studio: **KV-Cache-Quantisierung Q4_0**, dann passen 12,4 GiB.
Prefill eines vollen 1M-Prompts dauert trotzdem Minuten bis deutlich länger.

### 6.2 Qualität / RoPE

Das Modell ist auf 256k trainiert. 1M sind 4× Extrapolation. llama.cpp skaliert RoPE **nicht**
automatisch, es warnt nur.

**Der Haken am Patch:** Mit `context_length = 1048576` nimmt llama.cpp 1M als Trainings-Kontext an,
damit wird der YaRN-Faktor 1 – die Kompensation entfällt. Wer oberhalb 256k Qualität will, muss
`--yarn-orig-ctx 262144` **explizit** mitgeben. LM Studio bietet dafür kein UI-Feld, dort läuft es
ohne RoPE-Scaling. Unter 256k ist alles exakt wie vorher.

### 6.3 Sliding Window vergrößern: bewusst nicht gemacht

`gemma4.attention.sliding_window` = 1024 ist antrainiert. Ein größeres Fenster lässt die 40 lokalen
Layer über Positionen aggregieren, für die sie keine Gewichte gelernt haben – kostet Speicher
(1024→4096: 480 MiB → 1.920 MiB) und riskiert Qualitätsverlust, ohne echten Gewinn: die globale
Abdeckung leisten schon die 8 Full-Attention-Layer. Der Key ist patchbar (Offset 1190, u32), falls
du es trotzdem testen willst.

---

## 7. Inhalt dieses Ordners

| Datei | Zweck |
|---|---|
| `README.md` | diese Dokumentation |
| `gguf_patch_meta.py` | Patcher: `--list`, `--set`, `--dry-run`, `--restore` |
| `gguf_dump.py` | reiner Metadaten-Dumper (JSON-Export) |
| `gemma4_meta_before.json` | kompletter Metadatensatz vor dem Patch |
| `gemma-4-12B-it-QAT-Q4_0.gguf.meta-backup.json` | die 4 Original-Bytes + Offset (für `--restore`) |

Die Backup-JSON liegt zusätzlich neben der Modelldatei. Beim erneuten Download des Modells ist die
Kopie hier die einzige Möglichkeit, den Originalwert exakt wiederherzustellen (er ist aber bekannt:
262144).
