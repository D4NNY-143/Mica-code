import type { LinkHandler } from "@opencode/plugin/gui"
import type { GuiContext } from "./save.js"

/**
 * Chart files written by `serve_mermaid` and `serve_vega` are linked from the tool result as
 * `file://` URLs. This handler opens them the way the desktop can: reveal in the file manager, or
 * hand the URL to the default application.
 *
 * The priority is deliberately at the bottom of the range: whatever the app or another plugin
 * already does with a `file://` link — for example showing it in a panel — keeps winning. This
 * handler only claims chart links nothing else claims.
 */

const CHART_FILE = /\.(mmd|svg|png|vl\.json|vg\.json)$/i

/** `file:///C:/tmp/chart.svg` → `C:/tmp/chart.svg`. */
function nativePath(href: string): string | undefined {
  const withoutScheme = href.slice("file://".length)
  const path = withoutScheme.replace(/^\/([A-Za-z]:)/, "$1")
  try {
    return decodeURIComponent(path)
  } catch {
    return path
  }
}

export function chartLinkHandler(ctx: GuiContext): LinkHandler {
  return {
    priority: 1,
    match: (link) => /^file:\/\//i.test(link.href) && CHART_FILE.test(link.href),
    exists: () => true,
    open: (link) => {
      const path = nativePath(link.href)
      if (ctx.desktop && path) {
        void ctx.desktop.reveal(path)
        return
      }
      ctx.system.openExternal(link.href)
    },
  }
}
