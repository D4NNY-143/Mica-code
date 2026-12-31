/**
 * Everything the plugin adds on top of the chart libraries to make a chart interactive.
 *
 * Two different mechanisms, deliberately:
 *
 *   - **Vega und Vega-Lite** bringen ihre Interaktion selbst mit: Hover-Zustände (`encode.hover`),
 *     `tooltip`-Kodierungen, Auswahl-`params` und `params: [{ select: "interval", bind: "scales" }]`
 *     für Zoom und Pan. Das Plugin schaltet sie nur **frei** (siehe `render.ts`) und erfindet nichts.
 *   - **Mermaid** zeichnet ein statisches SVG. Dafür gibt es hier eine Hover-Hervorhebung (reines
 *     CSS auf Mermaids eigenen Klassen) und ein Zoom für die Karte.
 *
 * Warum der Zoom nur Mermaid betrifft: er skaliert das gezeichnete Element per CSS. Vega rechnet
 * Trefferkoordinaten aus dem Rechteck des Wurzelelements; unter einer CSS-Transformation wäre dieses
 * Rechteck skaliert, die Szene aber nicht — Tooltips und Auswahlen würden auf die falschen Marken
 * zeigen. Vegas eigener Weg (`bind: "scales"`) bleibt davon unberührt und ist der richtige.
 */

export const INTERACTIVE_CLASS = "inline-charts-interactive"

/**
 * Hover für Mermaid. Die Selektoren treffen genau die Klassen, die Mermaid selbst ausgibt
 * (`.node`, `.cluster`, `.edgePath`); `scripts/browser-harness.ts` prüft, dass sie im gerenderten SVG
 * wirklich vorkommen.
 *
 * Die Übergangszeit ist die einzige Bewegung, die das Plugin selbst beisteuert: nutzergeführt (Hover)
 * und abschaltbar — `prefers-reduced-motion: reduce` nimmt sie heraus (Qualitätsniveau ohne
 * Ankündigung, siehe `references/haltung.md` im Skill).
 */
export const MERMAID_INTERACTION_CSS = `
.${INTERACTIVE_CLASS} svg .node,
.${INTERACTIVE_CLASS} svg .cluster,
.${INTERACTIVE_CLASS} svg .edgePath {
  transition: filter 120ms ease-out;
}
.${INTERACTIVE_CLASS} svg .node:hover,
.${INTERACTIVE_CLASS} svg .cluster:hover {
  filter: brightness(1.15) saturate(1.15);
}
.${INTERACTIVE_CLASS} svg .edgePath:hover {
  filter: brightness(1.25);
}
.${INTERACTIVE_CLASS} svg .node,
.${INTERACTIVE_CLASS} svg .cluster {
  cursor: default;
}
@media (prefers-reduced-motion: reduce) {
  .${INTERACTIVE_CLASS} svg .node,
  .${INTERACTIVE_CLASS} svg .cluster,
  .${INTERACTIVE_CLASS} svg .edgePath {
    transition: none;
  }
}
`

/** Adds the interaction stylesheet to the document and returns the function that removes it again. */
export function installInteractionStyles(): () => void {
  const style = document.createElement("style")
  style.setAttribute("data-inline-charts", "interaction")
  style.textContent = MERMAID_INTERACTION_CSS
  document.head.append(style)
  return () => {
    style.remove()
  }
}

export const MIN_ZOOM = 0.5
export const MAX_ZOOM = 4
const ZOOM_STEP = 1.15

/** Keep a zoom factor inside the supported range, rounded to whole percentages. */
export function clampZoom(value: number): number {
  if (!Number.isFinite(value)) return 1
  const bounded = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, value))
  return Math.round(bounded * 100) / 100
}

/** The next zoom factor for a wheel step: up when the wheel moves up (`deltaY < 0`). */
export function nextZoom(current: number, deltaY: number): number {
  const factor = deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP
  return clampZoom(current * factor)
}

/** What a zoomed chart sets on its elements: `""` means "no inline style", so resetting is plain CSS. */
export interface ZoomStyles {
  /** The scroller reserves the zoomed size, so it can scroll to the whole chart. */
  readonly stageWidth: string
  readonly stageHeight: string
  /** The layer around the chart keeps its natural size and is only transformed. */
  readonly innerWidth: string
  readonly innerHeight: string
  readonly innerTransform: string
}

export function zoomStyles(base: { width: number; height: number }, zoom: number): ZoomStyles {
  if (zoom === 1 || base.width <= 0 || base.height <= 0) {
    return { stageWidth: "", stageHeight: "", innerWidth: "", innerHeight: "", innerTransform: "" }
  }

  return {
    stageWidth: `${Math.round(base.width * zoom)}px`,
    stageHeight: `${Math.round(base.height * zoom)}px`,
    innerWidth: `${Math.round(base.width)}px`,
    innerHeight: `${Math.round(base.height)}px`,
    innerTransform: `scale(${zoom})`,
  }
}
