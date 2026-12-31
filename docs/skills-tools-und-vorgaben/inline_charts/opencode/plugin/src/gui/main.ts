import { writeFile } from "node:fs/promises"
import { dialog } from "electron"
import type { Plugin } from "@opencode/plugin/gui"
import { ChartFiles } from "./contract"

/** Extensions the save dialog offers for a file name. */
function filtersFor(name: string): { name: string; extensions: string[] }[] {
  const extension = name.includes(".") ? name.slice(name.lastIndexOf(".") + 1) : ""
  if (extension.length === 0) return []
  return [{ name: extension.toUpperCase(), extensions: [extension] }]
}

/**
 * The main-process part of the plugin.
 *
 * It runs once per app, has Node built-ins and `electron`, and does exactly one thing: show the
 * native save dialog for a rendered chart and write its bytes. No window, no timer, no listener —
 * the provider is withdrawn by the host when the plugin stops.
 */
export const main: Plugin.MainSetup = (ctx) => {
  ctx.provide(ChartFiles, {
    saveBinary: async (input) => {
      const options = {
        title: `Save ${input.name}`,
        defaultPath: input.name,
        filters: filtersFor(input.name),
      }
      const result = await dialog.showSaveDialog(options)
      if (result.canceled || !result.filePath) return { saved: false, path: "" }

      await writeFile(result.filePath, Buffer.from(input.base64, "base64"))
      ctx.log.write("info", "chart file written", { path: result.filePath, mime: input.mime })
      return { saved: true, path: result.filePath }
    },
  })
}
