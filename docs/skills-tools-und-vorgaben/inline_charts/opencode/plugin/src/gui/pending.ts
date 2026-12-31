import type { ChartKind, Grammar } from "../detect.js"

/**
 * Charts a `serve_*` tool asked the desktop to finish.
 *
 * The server writes the source and emits `saved`; the desktop then renders the SVG or PNG from the
 * same source and stores it beside the source through the RPC. The request is remembered here until
 * a window has rendered the chart, so it does not matter whether the event or the chart arrives
 * first, and a retry after a failure is still possible.
 */

export interface PendingChart {
  readonly id: string
  readonly kind: ChartKind
  readonly grammar?: Grammar
  readonly source: string
  readonly directory: string
  /** Empty, `svg`, `png` or `svg+png`. */
  readonly wanted: string
  readonly title: string
}

const pending = new Map<string, PendingChart>()

export function rememberPending(chart: PendingChart): void {
  if (chart.wanted === "") return
  pending.set(chart.id, chart)
}

export function pendingChart(id: string): PendingChart | undefined {
  return pending.get(id)
}

export function clearPending(id: string): void {
  pending.delete(id)
}

/** Test seam: how many requests are waiting for a rendered artifact. */
export function pendingCount(): number {
  return pending.size
}
