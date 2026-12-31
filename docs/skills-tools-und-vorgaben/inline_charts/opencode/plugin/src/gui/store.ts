import { kindFromLanguage, type ChartKind } from "../detect.js"
import { contentId } from "../hash.js"
import { defaultBaseName } from "../naming.js"
import { readOptions } from "../options.js"
import { clearPending, pendingChart, type PendingChart } from "./pending.js"
import { chartKey, lookupChart, rememberChart, type RenderedChart } from "./registry.js"
import { renderMermaid, renderVegaSvg } from "./render.js"
import { rasterizeSvg } from "./raster.js"
import { persistRendered, type StoredFiles } from "./rpc-client.js"
import { saveBinary, saveText, type GuiContext } from "./save.js"

/**
 * The two things every export path needs: the rendered markup of a chart, and the way to store it.
 *
 * Rendering is taken from the registry first — that is the markup the user is looking at — and only
 * re-rendered offscreen when the inline block is gone or was never mounted.
 */

/** A chart block as a `CodeBlock` render and a `CodeBlockAction` receive it. */
export interface ChartBlockInput {
  readonly code: string
  readonly language: string
}

/** Render a chart of a known kind and remember it. */
async function renderForKind(ctx: GuiContext, kind: ChartKind, source: string): Promise<RenderedChart> {
  const dark = ctx.appearance.mode() === "dark"
  const options = readOptions(ctx.options)

  // The block on screen already drew this chart: exporting it must not draw it a second time.
  const cached = lookupChart(chartKey(source))
  if (cached && cached.kind === kind) return cached

  const fontFamily = getComputedStyle(document.body).fontFamily

  if (kind === "mermaid") {
    const rendered = await renderMermaid(source, { theme: options.mermaidTheme, dark, fontFamily })
    const chart: RenderedChart = {
      svg: rendered.svg,
      kind: "mermaid",
      appearance: `${options.mermaidTheme}:${dark ? "dark" : "light"}`,
    }
    rememberChart(chartKey(source), chart)
    return chart
  }

  const rendered = await renderVegaSvg(source, { dark, interactive: options.interactive })
  // `renderVegaSvg` already reads the document font for the offscreen container.
  const chart: RenderedChart = {
    svg: rendered.svg,
    kind: rendered.grammar,
    grammar: rendered.grammar,
    appearance: `${options.mermaidTheme}:${dark ? "dark" : "light"}`,
  }
  rememberChart(chartKey(source), chart)
  return chart
}

export async function resolveChart(ctx: GuiContext, input: ChartBlockInput): Promise<RenderedChart> {
  const cached = lookupChart(chartKey(input.code))
  if (cached) return cached

  const kind = kindFromLanguage(input.language)
  if (kind === undefined) {
    throw new Error(`The language "${input.language}" is not a chart this plugin renders.`)
  }
  return renderForKind(ctx, kind, input.code)
}

export function baseName(ctx: GuiContext, kind: ChartKind, source: string): string {
  return defaultBaseName(kind, source, readOptions(ctx.options).baseNameLength)
}

/** Save a chart as an SVG file through the app's save dialog (desktop) or a download (web). */
export async function saveSvgFile(ctx: GuiContext, chart: RenderedChart, source: string): Promise<boolean> {
  return saveText(ctx, `${baseName(ctx, chart.kind, source)}.svg`, chart.svg)
}

/** Save a chart as a PNG file. */
export async function savePngFile(
  ctx: GuiContext,
  chart: RenderedChart,
  source: string,
): Promise<{ saved: boolean; path: string; via: "dialog" | "download" }> {
  const png = await rasterizeSvg(chart.svg, { dark: ctx.appearance.mode() === "dark" })
  return saveBinary(ctx, `${baseName(ctx, chart.kind, source)}.png`, "image/png", png.base64)
}

/**
 * Store rendered output in the workspace beside its source, through the server part's RPC.
 */
export async function storeRendered(
  ctx: GuiContext,
  chart: RenderedChart,
  source: string,
  format: "svg" | "png",
): Promise<StoredFiles> {
  const data = format === "svg" ? chart.svg : (await rasterizeSvg(chart.svg, { dark: ctx.appearance.mode() === "dark" })).base64

  return persistRendered(ctx, {
    id: contentId(source),
    kind: chart.kind,
    source,
    format,
    data,
    filename: baseName(ctx, chart.kind, source),
    exportDir: readOptions(ctx.options).exportDir ?? "",
  })
}

export interface Completion {
  readonly storedPaths: readonly string[]
  readonly savedName: string
  readonly cancelled: boolean
}

/**
 * Complete a `serve_*` request: render what the tool asked for, store it beside the source, and open
 * the native save dialog when the call asked for it.
 *
 * Called when a chart mounts and when a `saved` event arrives, so either order works. The pending
 * request is cleared only once the requested artifact was written.
 */
export async function completePending(ctx: GuiContext, id: string, download: boolean): Promise<Completion | undefined> {
  const request: PendingChart | undefined = pendingChart(id)
  if (!request) return undefined
  if (request.wanted === "" && !download) return undefined

  const chart = await renderForKind(ctx, request.kind, request.source)
  const formats: ("svg" | "png")[] = request.wanted === "svg" ? ["svg"] : request.wanted === "png" ? ["png"] : request.wanted === "svg+png" ? ["svg", "png"] : []

  const storedPaths: string[] = []
  for (const format of formats) {
    const result = await storeRendered(ctx, chart, request.source, format)
    storedPaths.push(...result.files.map((file) => file.path))
  }
  if (formats.length > 0) clearPending(id)

  let savedName = ""
  let cancelled = false
  if (download) {
    // The rendered SVG is what the caller asked to keep; fall back to the source for `format: source`.
    if (request.wanted.includes("svg") || request.wanted === "") {
      savedName = `${baseName(ctx, chart.kind, request.source)}.svg`
      cancelled = !(await saveSvgFile(ctx, chart, request.source))
    } else {
      savedName = `${baseName(ctx, chart.kind, request.source)}.png`
      const result = await savePngFile(ctx, chart, request.source)
      cancelled = !result.saved
      if (result.path) savedName = result.path
    }
  }

  return { storedPaths, savedName, cancelled }
}
