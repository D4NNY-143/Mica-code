import type { EmbedOptions, Result as EmbedResult, VisualizationSpec } from "vega-embed"
import { detectGrammar, type Grammar } from "../detect.js"
import type { MermaidTheme } from "../options.js"
import { animateChart } from "./animate.js"
import { mermaidInit, vegaConfig } from "./chart-theme.js"

/**
 * Rendering inside a desktop window.
 *
 * Both libraries are bundled into this one file (no CDN, no loader, no worker) and both are used the
 * way their own documentation intends:
 *
 *   - Mermaid is initialized with `securityLevel: "strict"` and asked to `parse` before every
 *     `render`, so a bad source fails with Mermaid's own message instead of injecting an error
 *     diagram into the page.
 *   - Vega is embedded with `renderer: "svg"` and a loader whose `http` refuses every network
 *     scheme, so no chart can reach the network, and the SVG markup is taken from the live DOM after
 *     the view is built.
 *
 * The offline loader is not just a nicety. Measured against the pinned versions, Vega's documented
 * `loader: { http: false }` option does **not** stop a request: `vega.loader({ http: false })` still
 * hands an `http` function to `load()`, and a real `fetch` is attempted (see `scripts/selfcheck.mjs`,
 * which re-runs that measurement). `vega-embed` accepts a complete loader object instead — all it
 * looks for is a `load` property — so the plugin builds its own loader, keeps the documented option
 * on it, and replaces `http` with a function that rejects every non-`data:` URL before anything is
 * fetched.
 *
 * Interactivity is not invented here either, it is switched on. `vega-embed` only wires the
 * vega-tooltip handler when `tooltip !== false` and only applies `view.hover(...)` when `hover` is
 * truthy — and it defaults `hover` to `mode === "vega"`, so a Vega-Lite chart gets no hover at all
 * unless the caller asks (measured in `node_modules/vega-embed/build/embed.js`). The plugin passes
 * both from the `interactive` option, so specs can use `tooltip`, `encode.hover`, selection `params`
 * and `params: [{ select: "interval", bind: "scales" }]` for pan and zoom.
 */

export type ChartRenderFailure = "unsafe-config" | "render-failed"

export class ChartRenderError extends Error {
  readonly code: ChartRenderFailure

  constructor(code: ChartRenderFailure, message: string) {
    super(message)
    this.name = "ChartRenderError"
    this.code = code
  }
}

interface MermaidLike {
  initialize(config: Record<string, unknown>): void
  parse(text: string, options?: { suppressErrors?: boolean }): Promise<unknown>
  render(id: string, text: string): Promise<{ svg: string; bindFunctions?: (element: HTMLElement) => void }>
}

type EmbedFunction = (element: HTMLElement, spec: VisualizationSpec, options?: EmbedOptions) => Promise<EmbedResult>

/** What the plugin needs from Vega's loader: it may be replaced wholesale, `vega-embed` only checks for `load`. */
interface VegaLoaderLike {
  http: (url: string, options?: unknown) => Promise<unknown>
  [key: string]: unknown
}

interface VegaNamespaceLike {
  loader(options?: Record<string, unknown>): VegaLoaderLike
}

interface VegaRuntime {
  readonly embed: EmbedFunction
  /** A fresh loader per render, so refusals can be attributed to the chart that caused them. */
  readonly createLoader: () => { loader: VegaLoaderLike; refusals: string[] }
}

const OFFLINE_MESSAGE = "This plugin renders charts offline: loading remote data is disabled."

let mermaidPromise: Promise<MermaidLike> | undefined
let vegaRuntimePromise: Promise<VegaRuntime> | undefined
let mermaidCounter = 0

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

async function loadMermaid(): Promise<MermaidLike> {
  mermaidPromise ??= import("mermaid").then((module) => {
    const candidate = (module as { default?: MermaidLike }).default ?? (module as unknown as MermaidLike)
    if (typeof candidate?.render !== "function") {
      throw new ChartRenderError("render-failed", "The bundled Mermaid module has no render function.")
    }
    return candidate
  })
  return mermaidPromise
}

async function loadVegaRuntime(): Promise<VegaRuntime> {
  vegaRuntimePromise ??= import("vega-embed").then((module) => {
    const vega = module.vega as unknown as VegaNamespaceLike
    return {
      embed: module.default as unknown as EmbedFunction,
      createLoader: () => {
        // The documented option goes on the loader, and the guarantee comes from replacing `http`.
        const loader = vega.loader({ http: false })
        const refusals: string[] = []
        const originalHttp = loader.http
        loader.http = (url: string) => {
          if (typeof url === "string" && /^data:/i.test(url)) return originalHttp(url)
          refusals.push(String(url))
          return Promise.reject(new Error(`${OFFLINE_MESSAGE} (${String(url).slice(0, 120)})`))
        }
        return { loader, refusals }
      },
    }
  })
  return vegaRuntimePromise
}

/** A loader that refuses every network scheme. Exported for `scripts/selfcheck.mjs` and the harness. */
export async function offlineVegaLoader(): Promise<VegaLoaderLike> {
  return (await loadVegaRuntime()).createLoader().loader
}

/**
 * Mermaid configuration directives inside the source are merged over the configuration this plugin
 * sets. `securityLevel` is the one key that must not be overridable: it decides whether label
 * content is sanitized, and the source comes from a model. A source that tries to change it is
 * refused instead of rendered with a weakened renderer.
 */
export function assertSafeMermaidSource(source: string): void {
  const directives = source.match(/%%\{[\s\S]*?\}%%/g) ?? []
  if (directives.some((directive) => /securityLevel/i.test(directive))) {
    throw new ChartRenderError("unsafe-config", "The source tries to change Mermaid's securityLevel.")
  }
}

/** The result of a Mermaid render: the markup plus Mermaid's own binding step. */
export interface MermaidRender {
  readonly svg: string
  /**
   * Mermaid's `bindFunctions`. It must run after the markup is in the document; it wires whatever
   * Mermaid put into the diagram (titles/tooltips, and click handlers where it allows them — with
   * `securityLevel: "strict"` link clicks stay off, see `interaction.ts`).
   */
  bind(element: HTMLElement): void
}

/** Render Mermaid source to SVG markup and hand back Mermaid's binding function. */
export async function renderMermaid(
  source: string,
  options: { theme: MermaidTheme; dark: boolean; fontFamily?: string },
): Promise<MermaidRender> {
  assertSafeMermaidSource(source)

  const mermaid = await loadMermaid()
  // `auto` is the design system (see `chart-theme.ts`); an explicit theme is the author's decision.
  const init =
    options.theme === "auto"
      ? mermaidInit(options.dark ? "dark" : "light", options.fontFamily)
      : { startOnLoad: false, securityLevel: "strict", suppressErrorRendering: true, theme: options.theme, fontFamily: options.fontFamily ?? "inherit" }
  mermaid.initialize(init)

  // Mermaid's own parser, this time with a DOM available, so it checks strictly and reports precisely.
  await mermaid.parse(source, { suppressErrors: false })

  mermaidCounter += 1
  const rendered = await mermaid.render(`opencode-inline-charts-${mermaidCounter}`, source)
  if (typeof rendered.svg !== "string" || !rendered.svg.includes("<svg")) {
    throw new ChartRenderError("render-failed", "Mermaid returned no SVG markup.")
  }

  return {
    svg: rendered.svg,
    bind: (element: HTMLElement) => {
      rendered.bindFunctions?.(element)
    },
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

/**
 * Top-level keys that make a Vega-Lite specification more than one *layout* view.
 *
 * `layer` is deliberately not in this list: layers share one x/y space and one top-level `width`,
 * so a layered chart (a bar plus its value labels, for example) is exactly the case that should
 * follow the container. `concat`, `facet` and `repeat` build several views, where one container
 * width would be a guess.
 */
const MULTI_VIEW_KEYS = ["concat", "hconcat", "vconcat", "facet", "repeat", "spec"] as const

/** Below this width a "fill the container" request would draw a chart that cannot be read. */
const MIN_RESPONSIVE_WIDTH = 160
/** The width used when no container width can be measured (a hidden block, a test harness). */
const FALLBACK_WIDTH = 600

/**
 * Let a plain Vega-Lite chart use the width of the block it is drawn in.
 *
 * Without this, Vega-Lite draws at its own default (about 200 px) and a chart in a 700 px timeline
 * looks like a thumbnail. `width: "container"` is Vega-Lite's documented way to follow the enclosing
 * element: measured with the pinned compiler it becomes
 * `{"name":"width","init":"isFinite(containerSize()[0]) ? containerSize()[0] : 300"}` with a
 * `container:resize` event, so the chart also follows a window or panel resize on its own.
 *
 * Only a single view is sized this way: a layer/concat/facet specification sets its own widths, and
 * a specification that already names `width` or `autosize` made its own decision.
 */
export function withContainerWidth(spec: unknown, grammar: Grammar, containerWidth: number): unknown {
  if (grammar !== "vega-lite" || !isRecord(spec)) return spec
  if (MULTI_VIEW_KEYS.some((key) => key in spec)) return spec
  if (spec.width !== undefined || spec.autosize !== undefined) return spec

  if (containerWidth >= MIN_RESPONSIVE_WIDTH) {
    return { ...spec, width: "container", autosize: { type: "fit-x", contains: "padding" } }
  }
  return { ...spec, width: FALLBACK_WIDTH }
}

/**
 * Give a plain Vega-Lite chart values on hover.
 *
 * Vega-Lite only shows tooltips when the specification asks for them. A single-view specification
 * that asks for nothing gets `tooltip: true` on its mark — Vega-Lite's own shorthand for "show the
 * encoded values" — so hovering a bar or point answers "what is this number?" without the caller
 * having to write anything. Anything else is left untouched, because guessing would fight the author:
 * multi-view specifications keep their marks elsewhere, and a specification with `params`,
 * `selection` or its own `tooltip` already decided how it wants to be interactive.
 */
export function withAutoTooltip(spec: unknown, grammar: Grammar): unknown {
  if (grammar !== "vega-lite" || !isRecord(spec)) return spec
  if (["layer", "concat", "hconcat", "vconcat", "facet", "repeat", "spec"].some((key) => key in spec)) return spec
  if (spec.params !== undefined || spec.selection !== undefined) return spec

  const encoding = spec.encoding
  if (isRecord(encoding) && encoding.tooltip !== undefined) return spec

  const mark = spec.mark
  if (typeof mark === "string") return { ...spec, mark: { type: mark, tooltip: true } }
  if (isRecord(mark) && mark.tooltip === undefined) return { ...spec, mark: { ...mark, tooltip: true } }
  return spec
}

function grammarOf(spec: unknown): Grammar {
  try {
    return detectGrammar(spec).grammar
  } catch {
    return "vega-lite"
  }
}

export interface VegaRender {
  /** The SVG markup of the rendered chart, taken from the container after the view was built. */
  readonly svg: string
  readonly grammar: Grammar
  /**
   * What vega-embed resolved: its `view` is the live Vega view, so a caller can read selection state
   * or drive the tooltip path. Used by `scripts/browser-harness.ts`.
   */
  readonly embedded: unknown
  /** Releases the Vega view. Idempotent, and safe to call from a cleanup function. */
  finalize(): void
}

export interface VegaRenderOptions {
  readonly dark: boolean
  /**
   * Extra width for an offscreen render; an inline chart leaves it undefined and fills the block it
   * was given (see `withContainerWidth`).
   */
  readonly width?: number
  /** Wire hover and tooltips, and let Vega-Lite answer "what is this value?". */
  readonly interactive: boolean
  /** The font family of the surface the chart sits on, so its text matches the conversation. */
  readonly fontFamily?: string
}

/**
 * The config every chart gets, unless its author decided otherwise.
 *
 * It comes from the design system (`chart-theme.ts`) and is passed as an embed option, not as a spec
 * field: Vega-Lite merges the specification's own `config` over it, so anything an author writes
 * wins. That is also why the `dark` theme is not passed any more — it painted `background: "#333"`
 * and a `#888` frame, which showed up as a grey box inside the conversation.
 */
function chatBaseline(dark: boolean, fontFamily?: string): Record<string, unknown> {
  return vegaConfig(dark ? "dark" : "light", fontFamily)
}

/**
 * Build a Vega or Vega-Lite chart inside `container` and hand back its SVG markup.
 *
 * The caller owns the container: an inline chart mounts it in the timeline, an export mounts it
 * offscreen and removes it afterwards.
 */
export async function mountVega(container: HTMLElement, source: string, options: VegaRenderOptions): Promise<VegaRender> {
  let spec: unknown
  try {
    spec = JSON.parse(source) as unknown
  } catch (error) {
    throw new ChartRenderError("render-failed", `The specification is not valid JSON: ${messageOf(error)}`)
  }

  const grammar = grammarOf(spec)
  const runtime = await loadVegaRuntime()
  const { loader, refusals } = runtime.createLoader()
  const prepared = options.interactive ? withAutoTooltip(spec, grammar) : spec
  // An inline chart fills the block it is drawn in; an offscreen render (export, `serve_*`) keeps
  // the fixed width its caller measured.
  const sized = options.width === undefined ? withContainerWidth(prepared, grammar, container.clientWidth) : prepared

  const result = await runtime.embed(container, sized as VisualizationSpec, {
    actions: false,
    renderer: "svg",
    mode: grammar,
    ast: false,
    // vega-embed only applies view.hover(...) when this is truthy, so passing it is what enables
    // hover encodings in a Vega specification at all.
    hover: options.interactive,
    // ... and it only installs the tooltip handler when this is not `false`.
    tooltip: options.interactive,
    // The loader that refuses every network scheme; `vega-embed` takes a complete loader object.
    loader: loader as unknown as EmbedOptions["loader"],
    // Under the specification's own `config`, over vega-embed's defaults (see `chatBaseline`).
    config: chatBaseline(options.dark, options.fontFamily) as EmbedOptions["config"],
    ...(options.width === undefined ? {} : { width: options.width }),
  })

  // Vega logs a refused load as a warning and renders around the missing data, which would leave the
  // user with a silently incomplete chart. Turn it into a real, explainable failure instead.
  if (refusals.length > 0) {
    result.finalize?.()
    container.replaceChildren()
    throw new ChartRenderError(
      "render-failed",
      `This chart needs data the offline renderer refuses to load: ${[...new Set(refusals)].join(", ")}. Inline the values in "data.values" instead.`,
    )
  }

  const element = container.querySelector("svg")
  if (!element) throw new ChartRenderError("render-failed", "Vega produced no SVG element.")

  // The entrance animation belongs to the finished drawing, not to the specification.
  animateChart(element as SVGSVGElement, "vega")

  let finalized = false
  return {
    svg: element.outerHTML,
    grammar,
    embedded: result,
    finalize: () => {
      if (finalized) return
      finalized = true
      result.finalize?.()
    },
  }
}

/**
 * Render a chart into a container that is technically in the document but off screen.
 *
 * This is the fallback used by the export buttons when the inline block is no longer mounted, and
 * the path `serve_*` uses to store an SVG for a chart that is not on screen. The viewport is fixed
 * at 720×420 CSS pixels, which only matters for a specification that uses `"container"` sizing.
 */
export async function renderOffscreen<T>(
  run: (container: HTMLElement) => Promise<T>,
  size: { width: number; height: number } = { width: 720, height: 420 },
): Promise<T> {
  const container = document.createElement("div")
  container.setAttribute("aria-hidden", "true")
  container.style.cssText = `position:fixed;left:-100000px;top:0;width:${size.width}px;height:${size.height}px;overflow:hidden;pointer-events:none;`
  document.body.append(container)
  try {
    return await run(container)
  } finally {
    container.remove()
  }
}

/** Render a Vega or Vega-Lite source to SVG markup, offscreen. */
export async function renderVegaSvg(
  source: string,
  options: { dark: boolean; interactive: boolean },
): Promise<VegaRender> {
  const fontFamily = typeof document === "undefined" ? undefined : getComputedStyle(document.body).fontFamily
  return renderOffscreen(async (container) => {
    const render = await mountVega(container, source, {
      dark: options.dark,
      interactive: options.interactive,
      fontFamily,
    })
    render.finalize()
    return render
  })
}
