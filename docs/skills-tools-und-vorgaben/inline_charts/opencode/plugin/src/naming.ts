import type { ChartKind } from "./detect"
import { shortContentId } from "./hash"

/**
 * The file base name of a chart, derived from its source alone.
 *
 * The server part and the desktop windows both name files with this function, so a chart that the
 * server wrote and a chart the desktop stores later end up in the same files, even after a restart.
 */
export function defaultBaseName(kind: ChartKind, source: string, length = 8): string {
  const prefix = kind === "mermaid" ? "mermaid" : kind === "vega" ? "vega" : "vega-lite"
  return `${prefix}-${shortContentId(source, length)}`
}
