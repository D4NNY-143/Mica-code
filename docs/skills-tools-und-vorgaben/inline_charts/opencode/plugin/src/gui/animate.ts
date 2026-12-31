/**
 * The entrance animation of a drawn chart.
 *
 * Vega-Lite has no reveal animation of its own and Mermaid's is tied to its own theme, so the motion
 * is applied to the finished SVG: bars grow from their baseline, lines and areas fade in, points and
 * nodes rise. Everything is `transform`/`opacity`, staggered by a few tens of milliseconds, and it is
 * skipped entirely when the user asked for reduced motion or when the drawing has so many marks that
 * the animation would cost more than it is worth.
 */

export type ChartKindForMotion = "mermaid" | "vega"

/** Above this many marks the entrance animation is skipped; the chart is read, not watched. */
const MAX_ANIMATED_MARKS = 220
/** The stagger between marks; the whole reveal stays below ~600 ms. */
const STAGGER_MS = 22
const MAX_STAGGER_STEPS = 10

interface MotionOptions {
  /** The document's reduced-motion preference; `true` disables everything. */
  readonly reduceMotion?: boolean
  /** Marks the caller already counted, if it knows better. */
  readonly markCount?: number
}

function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches
}

/**
 * Animate the marks of a rendered chart once.
 *
 * @param svg - The drawn SVG, already in the document.
 * @param kind - Which renderer produced it; Mermaid groups its marks differently from Vega.
 */
export function animateChart(svg: SVGSVGElement | null | undefined, kind: ChartKindForMotion, options: MotionOptions = {}): void {
  if (!svg) return
  if (options.reduceMotion ?? prefersReducedMotion()) return

  // Mermaid delivers a finished, self-contained drawing whose nodes carry their own transforms and
  // markers. Per-node classes fought that layout, so the diagram fades in as a whole — and without
  // `fill-mode`, a skipped animation leaves it visible instead of at opacity 0.
  if (kind === "mermaid") {
    svg.style.animation = "chart-fade var(--chart-duration, 420ms) var(--chart-ease, ease-out)"
    return
  }

  const selectors = ["g.mark-rect path", "g.mark-bar path", "g.mark-symbol path", "g.mark-line path", "g.mark-area path", "g.mark-arc path"]

  const marks: Element[] = []
  for (const selector of selectors) {
    for (const element of svg.querySelectorAll(selector)) marks.push(element)
  }
  if (marks.length === 0) return
  if ((options.markCount ?? marks.length) > MAX_ANIMATED_MARKS) {
    // Too many marks: one fade for the whole drawing instead of a per-mark cascade.
    svg.style.animation = "chart-fade 240ms ease-out both"
    return
  }

  marks.forEach((mark, index) => {
    const element = mark as SVGElement
    const step = Math.min(index, MAX_STAGGER_STEPS)
    element.style.animationDelay = `${step * STAGGER_MS}ms`

    if (element.parentElement?.classList.contains("mark-rect") || element.parentElement?.classList.contains("mark-bar")) {
      // A bar grows from the baseline. Which baseline depends on the orientation, so the drawing
      // decides: a bar taller than wide grows upwards, a flat one grows to the right.
      const box = (element as SVGGraphicsElement).getBBox()
      element.classList.add(box.height >= box.width ? "chart-anim-grow-y" : "chart-anim-grow-x")
      return
    }
    if (element.parentElement?.classList.contains("mark-line") || element.parentElement?.classList.contains("mark-area")) {
      element.classList.add("chart-anim-fade")
      return
    }
    element.classList.add("chart-anim-rise")
  })
}
