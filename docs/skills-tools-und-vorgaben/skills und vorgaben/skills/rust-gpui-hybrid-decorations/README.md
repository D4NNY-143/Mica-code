# Rust-GPUI-HybridDecorations

Portables Skill-Paket für das hybride Mica-Fensterdesign: Die App besitzt die 48-px-Titelleiste und das Verschieben des Fensters, der Compositor zeichnet nur Minimieren, Maximieren/Wiederherstellen und Schließen in einem 138×32-px-Bereich oben rechts.

## Für ein anderes LLM

1. Zuerst `SKILL.md` laden. Dort stehen die verbindlichen Maße, die GPUI-Integration, die Übertragungs-Checkliste und die Sicherheitsgrenzen.
2. Für die App-Seite bei Bedarf diese Referenzen lesen:
   - `references/gpui-hybrid_chrome.rs`
   - `references/gpui-window-options.rs`
   - `references/gpui-row-example.md`
3. Für Compositor-Änderungen zuerst `references/compositor-integration.md` lesen. Die Dateien unter `references/compositor/` und `references/tests/` sind ein Referenz-Snapshot, keine Drop-in-Ersatzdateien.
4. Die exakte Wayland-App-ID der Ziel-App eintragen und nur diese ID freischalten. Niemals den Hybridmodus global oder für X11 aktivieren.

## Änderungen in dieser Fassung

- Die Ziehfläche reicht über die ganze Zeile; der tote Bereich unter den SSD-Buttons entfällt, ebenso `ssd_spacer()`.
- Das Verschieben startet erst bei Mausbewegung (über 4 px), damit der Doppelklick ankommt.
- Bedienelemente müssen `.occlude()` aufrufen.
- Ordnername und Skill-Name stimmen überein.
- Hinweis zum Verhalten außerhalb von Mica, Code-Auszüge und GPL-3.0-Text ergänzt.

Die Compositor-Dateien und Tests sind unverändert.

## Herkunft und Beweisstand

Exportiert aus dem vorhandenen Skill `mica-hybrid-window` und dem Referenzstand in `Mika Einstellungen/fixes/worktree`. Dieser Worktree enthielt bei der Sicherung uncommittete Änderungen. Die Referenzdateien daher nicht vollständig über einen anderen Compositor kopieren, sondern nur die geprüften Hybrid-Abschnitte übertragen und alle übrigen lokalen Änderungen erhalten.

Im ursprünglichen isolierten Build wurden 10/10 `HybridDecoration`- und 4/4 gewöhnliche `Decorations`-Tests bestanden. Das ist kein Beweis für einen anderen Build und keine Aussage über eine produktive Installation. Vor einer produktiven Änderung sind ein isolierter Test, ein Wiederherstellungspunkt, ein Rollback-Plan und eine ausdrückliche Freigabe erforderlich.

## Integrität prüfen

Im Paketordner:

```bash
sha256sum -c SHA256SUMS
```

`SHA256SUMS` enthält alle Paketdateien außer sich selbst.

## Lizenz

Die Dateien mit SPDX-Kopf (`references/compositor/`, `references/tests/`) stehen unter GPL-3.0-or-later, Text in `LICENSE`. Für die übrigen Dateien ist keine Lizenz angegeben.

## Prüfstand der GPUI-Änderungen

Die neue `gpui-hybrid_chrome.rs` wurde nur gegen eine nachgebaute Minimal-Schnittstelle übersetzt und getestet, nicht gegen echtes GPUI und nicht auf Mica. Die 10/10- und 4/4-Ergebnisse oben betreffen den Compositor-Stand.
