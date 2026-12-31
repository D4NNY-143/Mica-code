import type { ChartKind, Grammar } from "../detect.js"
import { contentId } from "../hash.js"

/**
 * The SVG of every chart a window has drawn.
 *
 * A code block renders the chart and the code block's action buttons export it. The two are separate
 * contributions that only share the block's source text, so the rendered markup is kept here, keyed
 * by the content id of that source. The map is small and bounded, and a block removes its own entry
 * when it unmounts.
 */

export interface RenderedChart {
  readonly svg: string
  readonly kind: ChartKind
  readonly grammar?: Grammar
  /**
   * The appearance (Mermaid theme plus light/dark) the markup was drawn in. A block only reuses a
   * cached drawing for the appearance it is about to use itself.
   */
  readonly appearance?: string
}

const MAX_ENTRIES = 48
const entries = new Map<string, RenderedChart>()

/** The key of a chart: the content id of its source, which the server computes the same way. */
export function chartKey(source: string): string {
  return contentId(source)
}

export function rememberChart(key: string, chart: RenderedChart): void {
  // Re-inserting refreshes the insertion order, so the bound drops the least recently used chart.
  entries.delete(key)
  entries.set(key, chart)
  while (entries.size > MAX_ENTRIES) {
    const oldest = entries.keys().next()
    if (oldest.done) break
    entries.delete(oldest.value)
  }
}

export function forgetChart(key: string): void {
  entries.delete(key)
}

export function lookupChart(key: string): RenderedChart | undefined {
  return entries.get(key)
}

/** Test seam: how many charts are currently held. */
export function chartCount(): number {
  return entries.size
}
