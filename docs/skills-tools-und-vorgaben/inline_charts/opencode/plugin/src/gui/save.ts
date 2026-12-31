import type { SetupContext } from "@opencode/plugin/gui"
import { ChartFiles } from "./contract.js"
import type { definition } from "./definition.js"
import { downloadBase64 } from "./raster.js"

/** The window context, typed from the plugin's declarations. */
export type GuiContext = SetupContext<typeof definition>

/**
 * Getting bytes out of the window, through the app.
 *
 * `ctx.system.save` takes text — an SVG file is exactly that. A PNG is binary, so on desktop it goes
 * through the plugin's main process (`ChartFiles.saveBinary`), and on the web target it becomes an
 * ordinary browser download, which is what a web page is allowed to do. Neither path puts a file
 * anywhere by itself.
 */

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/** Save text through the app: a native save dialog on desktop, a download on the web. */
export async function saveText(ctx: GuiContext, name: string, content: string): Promise<boolean> {
  return ctx.system.save({ name, content })
}

/** Save binary content. Returns the chosen path, or an empty string when nothing was written. */
export async function saveBinary(
  ctx: GuiContext,
  name: string,
  mime: string,
  base64: string,
): Promise<{ saved: boolean; path: string; via: "dialog" | "download" }> {
  if (ctx.app.platform === "desktop") {
    const result = await ctx.main(ChartFiles).saveBinary({ name, mime, base64 })
    return { ...result, via: "dialog" }
  }

  downloadBase64(name, mime, base64)
  return { saved: true, path: "", via: "download" }
}

/** A short, user-facing description of a failure. */
export function describeError(error: unknown): string {
  return messageOf(error)
}
