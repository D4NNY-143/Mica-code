import css from "./chart.css?inline"

/**
 * The one stylesheet the plugin adds to a window.
 *
 * It carries the design tokens, the card, the tooltip, the control panel and the motion. `?inline`
 * makes Vite hand the file over as a string, so the plugin needs no CSS loader at runtime and the
 * host does not have to serve a stylesheet.
 */

const STYLE_ID = "inline-charts-surface"

export const CHART_CSS = css

/** Add the stylesheet once per document. Returns a cleanup that removes it. */
export function installChartStyles(): () => void {
  if (typeof document === "undefined") return () => {}
  const existing = document.getElementById(STYLE_ID)
  if (existing) return () => existing.remove()
  const style = document.createElement("style")
  style.id = STYLE_ID
  style.textContent = css
  document.head.append(style)
  return () => style.remove()
}
