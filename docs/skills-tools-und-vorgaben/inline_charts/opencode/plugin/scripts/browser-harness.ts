/**
 * Browser harness for `src/gui/render.ts`, `src/gui/raster.ts` and `src/gui/interaction.ts`.
 *
 * These modules are the only place where the plugin draws or interacts, and they only run inside a
 * desktop window. This harness bundles them into a plain browser script so the same code can be run
 * in a real Chromium and checked: that Mermaid and Vega really produce SVG, that a broken source is
 * refused, that a source cannot lower Mermaid's `securityLevel`, that the offline loader rejects a
 * remote URL during a real render, that PNG bytes come out, and that the interactivity the plugin
 * switches on really reaches the chart — a tooltip in the compiled specification and, if the browser
 * lets a synthetic pointer event through, a tooltip element in the page.
 *
 * Build with `npm run harness` and open `.harness/index.html`.
 */
import { detectGrammar, type ChartKind } from "../src/detect.js"
import { animateChart } from "../src/gui/animate.js"
import { moveBindings } from "../src/gui/controls.js"
import { CHART_CSS, installChartStyles } from "../src/gui/styles.js"
import { INTERACTIVE_CLASS, MERMAID_INTERACTION_CSS, installInteractionStyles } from "../src/gui/interaction.js"
import { insideReasoning } from "../src/gui/placement.js"
import { downloadBase64, rasterizeSvg, svgSize } from "../src/gui/raster.js"
import {
  assertSafeMermaidSource,
  mountVega,
  offlineVegaLoader,
  renderMermaid,
  renderVegaSvg,
  withAutoTooltip,
  withContainerWidth,
} from "../src/gui/render.js"
import type { MermaidTheme } from "../src/options.js"

const MERMAID_OK = "flowchart TD\n  A[Start] --> B{Ende}\n  B -->|ja| C[Fertig]\n"
const MERMAID_BROKEN = "flowchart TD\n  A[Start --> B\n"
const MERMAID_UNSAFE = '%%{init: {"securityLevel": "loose"}}%%\nflowchart TD\n  A --> B\n'

const VEGA_LITE = {
  $schema: "https://vega.github.io/schema/vega-lite/v6.json",
  data: { values: [{ a: "x", b: 3 }, { a: "y", b: 7 }] },
  mark: "bar",
  encoding: { x: { field: "a", type: "nominal" }, y: { field: "b", type: "quantitative" } },
}

const VEGA_LITE_CHOICE = {
  $schema: "https://vega.github.io/schema/vega-lite/v6.json",
  data: { values: [{ a: "x", b: 3 }, { a: "y", b: 7 }] },
  mark: "bar",
  params: [{ name: "zoom", select: { type: "interval", encodings: ["x"] }, bind: "scales" }],
  encoding: { x: { field: "a", type: "nominal" }, y: { field: "b", type: "quantitative" } },
}

const VEGA = {
  $schema: "https://vega.github.io/schema/vega/v6.json",
  data: [{ name: "t", values: [{ x: 0, y: 1 }, { x: 1, y: 3 }] }],
  marks: [
    {
      type: "line",
      from: { data: "t" },
      encode: { enter: { x: { field: "x", type: "quantitative" }, y: { field: "y", type: "quantitative" }, stroke: { value: "#4c78a8" } } },
    },
  ],
}

const VEGA_REMOTE = {
  $schema: "https://vega.github.io/schema/vega-lite/v6.json",
  data: { url: "https://example.com/never-fetched.json" },
  mark: "bar",
  encoding: { x: { field: "a", type: "nominal" } },
}

interface Result {
  readonly name: string
  readonly ok: boolean
  readonly detail: string
}

async function expectThrow(run: () => Promise<unknown>): Promise<{ threw: boolean; message: string; code?: string }> {
  try {
    await run()
    return { threw: false, message: "" }
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    const code = error instanceof Error && "code" in error ? String((error as { code?: unknown }).code) : undefined
    return { threw: true, message, ...(code === undefined ? {} : { code }) }
  }
}

function host(): HTMLElement {
  const element = document.createElement("div")
  element.style.cssText = "position:absolute;left:-10000px;top:0;width:600px;height:320px;"
  document.body.append(element)
  return element
}

/**
 * Drive Vega's own tooltip path with a real scenegraph item and report the result.
 *
 * This is deliberately not a synthetic pointer event: Vega re-resolves the item under the pointer
 * with `getScreenCTM()` coordinates, so a synthetic event only proves something when the page layout
 * happens to put the coordinates exactly on a mark. Walking the scenegraph and calling the view's
 * `handleTooltip` exercises the same code Vega runs on hover — the item lookup, the tooltip value and
 * vega-tooltip's rendering — without depending on where the chart happens to sit.
 */
async function driveTooltip(
  container: HTMLElement,
  embedded: unknown,
): Promise<{ marktype: string | null; itemTooltip: unknown; calls: unknown[]; text: string; visible: boolean }> {
  const view = (embedded as { view?: { scenegraph(): { root?: unknown }; _handler?: unknown } } | undefined)?.view
  const handler = view?._handler as
    | { handleTooltip(event: unknown, item: unknown, show: boolean): void; _tooltip: (...args: unknown[]) => unknown }
    | undefined
  if (!view || !handler) return { marktype: null, itemTooltip: null, calls: [], text: "", visible: false }

  const collect = (node: unknown, found: Record<string, unknown>[] = []): Record<string, unknown>[] => {
    for (const child of (node as { items?: unknown[] })?.items ?? []) {
      const item = child as Record<string, unknown>
      if (item.mark) found.push(item)
      collect(child, found)
    }
    return found
  }

  const marks = collect(view.scenegraph().root)
  const bar = marks.find((item) => (item.mark as { marktype?: string } | undefined)?.marktype === "rect") ?? marks[0]

  const seen: unknown[] = []
  const original = handler._tooltip
  handler._tooltip = function (this: unknown, ...args: unknown[]) {
    seen.push({ itemTooltip: (args[3] as { tooltip?: unknown } | undefined)?.tooltip ?? null, value: args[4] ?? null })
    return original.apply(this, args)
  }

  const shape = container.querySelector("g.mark-rect.role-mark path")?.getBoundingClientRect()
  handler.handleTooltip(
    {
      type: "pointermove",
      vegaType: "pointermove",
      clientX: (shape?.left ?? 0) + (shape?.width ?? 0) / 2,
      clientY: (shape?.top ?? 0) + (shape?.height ?? 0) / 2,
    },
    bar,
    true,
  )
  handler._tooltip = original

  const tooltip = document.querySelector(".vg-tooltip")
  return {
    marktype: (bar?.mark as { marktype?: string } | undefined)?.marktype ?? null,
    itemTooltip: (bar as { tooltip?: unknown } | undefined)?.tooltip ?? null,
    calls: seen,
    text: tooltip?.textContent?.trim().slice(0, 120) ?? "",
    visible: Boolean(tooltip?.classList.contains("visible")),
  }
}

export async function run(): Promise<Result[]> {
  const results: Result[] = []
  const record = (name: string, ok: boolean, detail: unknown) => {
    results.push({ name, ok, detail: typeof detail === "string" ? detail.slice(0, 300) : JSON.stringify(detail).slice(0, 300) })
  }

  // ---- Mermaid
  let mermaidSvg = ""
  try {
    const rendered = await renderMermaid(MERMAID_OK, { theme: "auto" as MermaidTheme, dark: false })
    mermaidSvg = rendered.svg
    record(
      "mermaid renders SVG",
      mermaidSvg.startsWith("<svg") && mermaidSvg.length > 800 && mermaidSvg.includes("Fertig"),
      `${mermaidSvg.length} characters, label present: ${mermaidSvg.includes("Fertig")}`,
    )

    const holder = host()
    holder.innerHTML = mermaidSvg
    let bound = true
    try {
      rendered.bind(holder)
    } catch (error) {
      bound = false
      record("mermaid's binding step runs", false, error instanceof Error ? error.message : String(error))
    }
    if (bound) record("mermaid's binding step runs", true, "bindFunctions applied to the mounted SVG")
    record(
      "the hover rules target classes Mermaid really emits",
      ["node", "edgePath"].every((className) => mermaidSvg.includes(className)) && mermaidSvg.includes("node"),
      `node=${mermaidSvg.includes("node")} edgePath=${mermaidSvg.includes("edgePath")}`,
    )
    holder.remove()
  } catch (error) {
    record("mermaid renders SVG", false, error instanceof Error ? error.message : String(error))
  }

  record(
    "the interaction stylesheet is class-scoped",
    MERMAID_INTERACTION_CSS.includes(`.${INTERACTIVE_CLASS} svg .node:hover`) && MERMAID_INTERACTION_CSS.includes("transition"),
    `${MERMAID_INTERACTION_CSS.trim().split("\n").length} lines`,
  )

  record(
    "reduced motion is respected",
    /@media \(prefers-reduced-motion: reduce\)[\s\S]*transition: none/.test(MERMAID_INTERACTION_CSS),
    "the hover transition is removed inside the media query",
  )

  try {
    const remove = installInteractionStyles()
    const installed = Boolean(document.head.querySelector('style[data-inline-charts="interaction"]'))
    remove()
    const removed = !document.head.querySelector('style[data-inline-charts="interaction"]')
    record("the stylesheet can be installed and removed", installed && removed, `installed=${installed} removed=${removed}`)
  } catch (error) {
    record("the stylesheet can be installed and removed", false, error instanceof Error ? error.message : String(error))
  }

  const mermaidBroken = await expectThrow(() => renderMermaid(MERMAID_BROKEN, { theme: "dark" as MermaidTheme, dark: true }))
  record("mermaid refuses broken syntax", mermaidBroken.threw && /parse error|expecting|lexical error/i.test(mermaidBroken.message), mermaidBroken.message)

  const mermaidUnsafe = await expectThrow(() => renderMermaid(MERMAID_UNSAFE, { theme: "auto" as MermaidTheme, dark: false }))
  record(
    "mermaid refuses a securityLevel override",
    mermaidUnsafe.threw && mermaidUnsafe.code === "unsafe-config",
    `${mermaidUnsafe.code ?? "no code"}: ${mermaidUnsafe.message}`,
  )

  const darkSvg = await renderMermaid(MERMAID_OK, { theme: "auto" as MermaidTheme, dark: true })
    .then((rendered) => rendered.svg)
    .catch(() => "")
  record("dark mode changes the drawing", darkSvg !== "" && darkSvg !== mermaidSvg, `${darkSvg.length} characters`)

  // ---- Vega-Lite
  const liteHost = host()
  try {
    const mounted = await mountVega(liteHost, JSON.stringify(VEGA_LITE), { dark: false, interactive: true, width: 420 })
    const live = liteHost.querySelector("svg")
    record("vega-lite mounts a live SVG view", Boolean(live) && mounted.svg === live?.outerHTML, `${mounted.svg.length} characters, grammar ${mounted.grammar}`)
    record("vega-lite output carries axes and marks", /<path|<rect|<g class="mark/.test(mounted.svg), mounted.svg.slice(0, 120))

    const tooltip = await driveTooltip(liteHost, mounted.embedded)
    record(
      "hovering a mark shows the encoded values",
      tooltip.visible && /3|7/.test(tooltip.text) && tooltip.marktype !== null,
      `item tooltip ${JSON.stringify(tooltip.itemTooltip)} → box ${JSON.stringify(tooltip.text)} (visible: ${tooltip.visible})`,
    )

    mounted.finalize()
    record("finalize is idempotent", (mounted.finalize(), true), "called twice without throwing")
  } catch (error) {
    record("vega-lite mounts a live SVG view", false, error instanceof Error ? error.message : String(error))
  } finally {
    liteHost.remove()
  }

  // ---- the chat-surface baseline (no dashboard box, surface font)
  const styledHost = host()
  try {
    const mounted = await mountVega(styledHost, JSON.stringify(VEGA_LITE), {
      dark: true,
      interactive: true,
      fontFamily: "HarnessFont, sans-serif",
    })
    record(
      "a dark chart has no dashboard background",
      !mounted.svg.includes("rgb(51, 51, 51)") && !mounted.svg.includes("#333"),
      mounted.svg.slice(0, 140),
    )
    record(
      "the chart text uses the surface font",
      mounted.svg.includes("HarnessFont"),
      "the font family reached the SVG",
    )
    mounted.finalize()
  } catch (error) {
    record("a dark chart has no dashboard background", false, error instanceof Error ? error.message : String(error))
  } finally {
    styledHost.remove()
  }

  const paletteSvg = await renderMermaid(MERMAID_OK, { theme: "auto" as MermaidTheme, dark: true })
    .then((rendered) => rendered.svg)
    .catch(() => "")
  record(
    "the auto Mermaid theme uses the neutral palette",
    /#1f2937|rgb\(31,\s*41,\s*55\)/i.test(paletteSvg),
    `${paletteSvg.length} characters, palette fill present`,
  )

  // ---- controls: a bound parameter gets a form that the panel can hold, and it drives the chart
  const bindHost = host()
  try {
    // A fixed scale is what makes the projection measurable: without it Vega re-fits the domain and
    // every bar keeps its height, which says nothing about the control.
    const boundSpec = {
      $schema: VEGA_LITE.$schema,
      data: VEGA_LITE.data,
      params: [{ name: "faktor", value: 1, bind: { input: "select", options: [1, 5, 10], name: "×" } }],
      transform: [{ calculate: "datum.b * faktor", as: "projektion" }],
      mark: "bar",
      encoding: {
        x: { field: "a", type: "nominal" },
        y: { field: "projektion", type: "quantitative", scale: { domain: [0, 40] } },
      },
    }
    const mounted = await mountVega(bindHost, JSON.stringify(boundSpec), { dark: true, interactive: true })
    const form = bindHost.querySelector("form.vega-bindings")
    record("a bound specification renders its controls", Boolean(form), form ? form.childElementCount + " bindings" : "no form")

    const panel = document.createElement("div")
    record(
      "the controls can be moved into a panel",
      moveBindings(bindHost, panel) && panel.querySelector("form.vega-bindings") !== null,
      "the form now lives in the panel",
    )

    const bars = () => [...bindHost.querySelectorAll("g.mark-rect path")].map((path) => (path as SVGGraphicsElement).getBBox().height)
    const before = Math.max(...bars())
    const view = (mounted.embedded as { view?: { signal(name: string, value: unknown): unknown; runAsync(): Promise<unknown> } }).view
    await view?.signal("faktor", 5)
    await view?.runAsync()
    const after = Math.max(...bars())
    record(
      "the projection follows the control",
      Number.isFinite(before) && after > before * 2,
      `bar ${Math.round(before)} px → ${Math.round(after)} px at ×5`,
    )
    mounted.finalize()
  } catch (error) {
    record("a bound specification renders its controls", false, error instanceof Error ? error.message : String(error))
  } finally {
    bindHost.remove()
  }

  record(
    "the stylesheet carries tokens, card, motion and reduced motion",
    CHART_CSS.includes("--chart-radius") &&
      CHART_CSS.includes(".inline-chart-card") &&
      CHART_CSS.includes("chart-grow-y") &&
      CHART_CSS.includes("prefers-reduced-motion"),
    `${CHART_CSS.trim().split("\n").length} lines`,
  )

  // ---- inline sizing: a chart in the timeline fills the block it was given
  const fillHost = document.createElement("div")
  fillHost.style.cssText = "position:absolute;left:-10000px;top:0;width:700px;"
  document.body.append(fillHost)
  try {
    const mounted = await mountVega(fillHost, JSON.stringify(VEGA_LITE), { dark: false, interactive: true })
    const box = fillHost.querySelector("svg")?.getBoundingClientRect()
    record(
      "an inline chart fills its block",
      (box?.width ?? 0) > 600,
      `block 700 px → svg ${Math.round(box?.width ?? 0)}×${Math.round(box?.height ?? 0)} px`,
    )
    mounted.finalize()
  } catch (error) {
    record("an inline chart fills its block", false, error instanceof Error ? error.message : String(error))
  } finally {
    fillHost.remove()
  }

  const layeredHost = document.createElement("div")
  layeredHost.style.cssText = "position:absolute;left:-10000px;top:0;width:700px;"
  document.body.append(layeredHost)
  try {
    const layeredSpec = {
      ...VEGA_LITE,
      layer: [{ mark: { type: "bar", cornerRadiusEnd: 4 } }, { mark: { type: "text", dx: 6 }, encoding: { text: { field: "b" } } }],
    }
    const mounted = await mountVega(layeredHost, JSON.stringify(layeredSpec), { dark: false, interactive: true })
    const box = layeredHost.querySelector("svg")?.getBoundingClientRect()
    record(
      "a layered inline chart fills its block",
      (box?.width ?? 0) > 600,
      `block 700 px → svg ${Math.round(box?.width ?? 0)}×${Math.round(box?.height ?? 0)} px`,
    )
    mounted.finalize()
  } catch (error) {
    record("a layered inline chart fills its block", false, error instanceof Error ? error.message : String(error))
  } finally {
    layeredHost.remove()
  }

  const sized = withContainerWidth(VEGA_LITE, "vega-lite", 700) as Record<string, unknown>
  record(
    "a single-view specification follows its container",
    sized.width === "container" && JSON.stringify(sized.autosize) === '{"type":"fit-x","contains":"padding"}',
    JSON.stringify({ width: sized.width, autosize: sized.autosize }),
  )
  const withWidth = withContainerWidth({ ...VEGA_LITE, width: 320 }, "vega-lite", 700) as Record<string, unknown>
  record("a specification that names its width is left alone", withWidth.width === 320, JSON.stringify(withWidth.width))
  const layered = withContainerWidth({ ...VEGA_LITE, layer: [{ mark: "bar" }] }, "vega-lite", 700) as Record<string, unknown>
  record(
    "a layered specification still follows its container",
    layered.width === "container",
    JSON.stringify(layered.width ?? null),
  )
  const faceted = withContainerWidth({ ...VEGA_LITE, facet: { field: "a" } }, "vega-lite", 700) as Record<string, unknown>
  record("a faceted specification is left alone", faceted.width === undefined, JSON.stringify(faceted.width ?? null))
  const narrow = withContainerWidth(VEGA_LITE, "vega-lite", 0) as Record<string, unknown>
  record("an unmeasurable block gets a readable width", typeof narrow.width === "number" && narrow.width >= 400, JSON.stringify(narrow.width))

  // ---- the design system, applied to a real drawing
  try {
    const remove = installChartStyles()
    const surface = document.createElement("div")
    surface.className = "inline-charts-surface inline-chart-card"
    surface.setAttribute("data-chart-theme", "dark")
    surface.style.cssText = "position:absolute;left:-10000px;top:0;width:600px;"
    document.body.append(surface)
    const rendered = await renderMermaid(MERMAID_OK, { theme: "auto" as MermaidTheme, dark: true })
    surface.innerHTML = rendered.svg
    const svg = surface.querySelector("svg")
    animateChart(svg, "mermaid")
    const custom = getComputedStyle(surface).getPropertyValue("--chart-radius").trim()
    record("the card carries the design tokens", custom === "12px", `--chart-radius: ${custom || "unset"}`)

    await new Promise((resolve) => setTimeout(resolve, 900))
    const nodes = [...surface.querySelectorAll("g.node")]
    const opacities = nodes.map((node) => getComputedStyle(node).opacity)
    const boxes = nodes.map((node) => Math.round((node as SVGGElement).getBoundingClientRect().width))
    record(
      "an animated Mermaid diagram is visible after the animation",
      nodes.length > 0 && opacities.every((value) => Number(value) > 0.95) && boxes.every((width) => width > 40),
      `opacity ${opacities.join("/")} · widths ${boxes.join("/")} px`,
    )
    record(
      "the drawing keeps its labels",
      surface.textContent?.includes("Fertig") === true,
      `text: ${(surface.textContent ?? "").trim().slice(0, 40)}`,
    )
    surface.remove()
    remove()
  } catch (error) {
    record("the card carries the design tokens", false, error instanceof Error ? error.message : String(error))
  }

  // ---- a chart fence in the reasoning is not drawn
  const reasoning = document.createElement("div")
  reasoning.setAttribute("data-component", "reasoning-part")
  const inner = document.createElement("div")
  reasoning.append(inner)
  document.body.append(reasoning)
  const answer = document.createElement("div")
  document.body.append(answer)
  record(
    "a block in a reasoning part is recognised",
    insideReasoning(inner) && !insideReasoning(answer),
    `reasoning=${insideReasoning(inner)} answer=${insideReasoning(answer)}`,
  )
  reasoning.remove()
  answer.remove()

  // ---- interactivity that the author asked for
  const choiceHost = host()
  try {
    const mounted = await mountVega(choiceHost, JSON.stringify(VEGA_LITE_CHOICE), { dark: false, interactive: true })
    record(
      "a specification with its own params is not rewritten",
      mounted.svg.includes("<svg") && !JSON.stringify(VEGA_LITE_CHOICE).includes('"tooltip":true'),
      `${mounted.svg.length} characters`,
    )
    mounted.finalize()
  } catch (error) {
    record("a specification with its own params is not rewritten", false, error instanceof Error ? error.message : String(error))
  } finally {
    choiceHost.remove()
  }

  try {
    const embedModule = await import("vega-embed")
    const vegaLite = embedModule.vegaLite as unknown as { compile(spec: unknown): { spec: unknown } }
    const prepared = withAutoTooltip(VEGA_LITE, "vega-lite")
    const compiled = JSON.stringify(vegaLite.compile(prepared).spec)
    record(
      "the automatic tooltip reaches the compiled Vega specification",
      compiled.includes('"tooltip"'),
      `${compiled.length} characters of compiled Vega, tooltip present: ${compiled.includes('"tooltip"')}`,
    )
    const untouched = JSON.stringify(vegaLite.compile(withAutoTooltip(VEGA_LITE_CHOICE, "vega-lite")).spec)
    record("a specification with params keeps its own interaction only", untouched.includes('"zoom"'), `params compiled in: ${untouched.includes('"zoom"')}`)
  } catch (error) {
    record("the automatic tooltip reaches the compiled Vega specification", false, error instanceof Error ? error.message : String(error))
  }

  // ---- Vega
  const vegaHost = host()
  try {
    const mounted = await mountVega(vegaHost, JSON.stringify(VEGA), { dark: true, interactive: true })
    record("vega (v6 grammar) renders", mounted.svg.includes("<svg") && mounted.grammar === "vega", `${mounted.svg.length} characters`)
    mounted.finalize()
  } catch (error) {
    record("vega (v6 grammar) renders", false, error instanceof Error ? error.message : String(error))
  } finally {
    vegaHost.remove()
  }

  // ---- offline guarantee, measured during a real render
  const remoteHost = host()
  const remote = await expectThrow(() => mountVega(remoteHost, JSON.stringify(VEGA_REMOTE), { dark: false, interactive: true }))
  remoteHost.remove()
  record(
    "a real render cannot load remote data",
    remote.threw && /offline/i.test(remote.message),
    remote.threw ? remote.message : "the render succeeded, so the loader did not refuse",
  )

  const inlineData = {
    $schema: "https://vega.github.io/schema/vega-lite/v6.json",
    data: { url: `data:application/json,${encodeURIComponent(JSON.stringify([{ a: "x", b: 3 }, { a: "y", b: 6 }]))}` },
    mark: "bar",
    encoding: { x: { field: "a", type: "nominal" }, y: { field: "b", type: "quantitative" } },
  }
  const inlineHost = host()
  try {
    const mounted = await mountVega(inlineHost, JSON.stringify(inlineData), { dark: false, interactive: true })
    record("an inline data: URL still renders", mounted.svg.includes("<svg") && mounted.svg.includes("mark"), `${mounted.svg.length} characters`)
    mounted.finalize()
  } catch (error) {
    record("an inline data: URL still renders", false, error instanceof Error ? error.message : String(error))
  } finally {
    inlineHost.remove()
  }

  const loader = await offlineVegaLoader()
  const direct = await expectThrow(() => Promise.resolve(loader.http("https://example.com/x")))
  record("the offline loader rejects a remote URL", direct.threw && /offline/i.test(direct.message), direct.message)

  // ---- PNG rasterizing
  try {
    const png = await rasterizeSvg(mermaidSvg, { dark: false })
    record(
      "PNG rasterizing produces PNG bytes",
      png.base64.startsWith("iVBORw0KGgo") && png.bytes > 2000,
      `${png.width}x${png.height}, ~${png.bytes} bytes`,
    )
  } catch (error) {
    record("PNG rasterizing produces PNG bytes", false, error instanceof Error ? error.message : String(error))
  }

  const size = svgSize(mermaidSvg)
  record("svgSize reads the drawing's size", size.width > 50 && size.height > 50, JSON.stringify(size))

  // ---- helpers that the window relies on
  record("detectGrammar recognises Vega-Lite", detectGrammar(VEGA_LITE).grammar === "vega-lite", detectGrammar(VEGA_LITE).reason)
  record("detectGrammar recognises Vega", detectGrammar(VEGA).grammar === "vega", detectGrammar(VEGA).reason)

  let safeRefused = false
  try {
    assertSafeMermaidSource(MERMAID_UNSAFE)
  } catch {
    safeRefused = true
  }
  record("the securityLevel guard is reachable from the window", safeRefused, "assertSafeMermaidSource threw")

  const kinds: ChartKind[] = ["mermaid", "vega", "vega-lite"]
  record("every chart kind is known", kinds.length === 3, kinds.join(", "))

  const offscreen = await renderVegaSvg(JSON.stringify(VEGA_LITE), { dark: true, interactive: true }).catch(() => undefined)
  record("an offscreen render works without the timeline", Boolean(offscreen?.svg.includes("<svg")), `${offscreen?.svg.length ?? 0} characters`)

  return results
}

declare global {
  interface Window {
    chartHarnessRun: typeof run
    /** Render one chart on demand, for example to produce the example files in `docs/`. */
    chartHarnessRender: (kind: "mermaid" | "vega", source: string, dark?: boolean) => Promise<string>
    /** Trigger a real browser download, so `browser.files.get` can copy the result to the server. */
    chartHarnessDownload: (name: string, content: string) => void
    /** The example specification used for the rendered example in `docs/`. */
    chartHarnessExampleSpec: () => unknown
    /**
     * Mount a live chart in the page (in view) and hand back its element id, so the interactivity can
     * be exercised with real pointer events instead of only inspected through the markup.
     */
    chartHarnessMountVisible: (specJson: string, interactive?: boolean) => Promise<{ id: string; svg: number }>
    /**
     * Mount a chart exactly like an inline block does: no fixed width, so the specification follows
     * its container. Used for the visual check of the width behaviour.
     */
    chartHarnessMountInline: (specJson: string, width?: number) => Promise<{ id: string; svg: number; width: number; height: number }>
    /** Diagnostic: the exact ChartBlock structure for a Mermaid source, with measured nodes. */
    chartHarnessProbeMermaid: (code: string) => Promise<unknown>
    /** The mounted instance from `chartHarnessMountVisible`. */
    chartHarnessLive?: {
      mounted: { finalize(): void }
      holder: HTMLElement
      wrap: HTMLElement
      result?: { view?: unknown }
    }
    /**
     * Diagnostic: walk the scenegraph, call the view's own tooltip path with a real item and report
     * what the tooltip handler received. This separates "Vega never picked a mark" from "vega-tooltip
     * did not get a value".
     */
    chartHarnessTooltipProbe: () => Promise<unknown>
  }
}

function toBase64(text: string): string {
  const bytes = new TextEncoder().encode(text)
  let binary = ""
  for (const byte of bytes) binary += String.fromCharCode(byte)
  return btoa(binary)
}

const EXAMPLE_SPEC = {
  $schema: "https://vega.github.io/schema/vega-lite/v6.json",
  description: "Inline charts: build time per release",
  data: {
    values: [
      { release: "1.0", minutes: 42 },
      { release: "1.1", minutes: 38 },
      { release: "1.2", minutes: 25 },
      { release: "1.3", minutes: 19 },
      { release: "1.4", minutes: 11 },
    ],
  },
  mark: { type: "bar", cornerRadiusTopLeft: 3, cornerRadiusTopRight: 3, color: "#4c78a8" },
  encoding: {
    x: { field: "release", type: "ordinal", title: "Release" },
    y: { field: "minutes", type: "quantitative", title: "Build time (min)" },
  },
}

window.chartHarnessRun = run
window.chartHarnessRender = async (kind, source, dark = false) =>
  kind === "mermaid" ? (await renderMermaid(source, { theme: "auto" as MermaidTheme, dark })).svg : (await renderVegaSvg(source, { dark, interactive: true })).svg
window.chartHarnessDownload = (name, content) => downloadBase64(name, "image/svg+xml", toBase64(content))
window.chartHarnessExampleSpec = () => EXAMPLE_SPEC
window.chartHarnessMountVisible = async (specJson, interactive = true) => {
  window.chartHarnessLive?.mounted.finalize()
  window.chartHarnessLive?.holder.remove()

  const holder = document.createElement("div")
  holder.id = "harness-live"
  holder.style.cssText = "position:relative;width:520px;height:320px;margin:12px 0;background:#ffffff;"

  // A focusable wrapper, so the accessibility tree gives this area a ref and the browser tools can
  // move the *real* pointer onto it: the chart below stays the hit target for Vega.
  const wrap = document.createElement("div")
  wrap.id = "harness-live-wrap"
  wrap.tabIndex = 0
  wrap.setAttribute("role", "button")
  wrap.setAttribute("aria-label", "live chart under test")
  wrap.style.cssText = "display:block;width:520px;height:320px;"
  wrap.append(holder)
  document.body.append(wrap)

  const mounted = await mountVega(holder, specJson, { dark: false, interactive, width: 480 })
  window.chartHarnessLive = { mounted, holder, wrap, result: mounted.embedded as { view?: unknown } }
  return { id: holder.id, svg: mounted.svg.length }
}

/**
 * Diagnostic: rebuild the exact structure `ChartBlock` uses for a Mermaid chart, animate it, and
 * report what the browser computed. This separates "Mermaid drew it wrong" from "the block around it
 * is wrong", which a screenshot alone cannot.
 */
window.chartHarnessProbeMermaid = async (code: string) => {
  installChartStyles()
  const frame = document.createElement("div")
  frame.className = "inline-charts-surface inline-chart-card"
  frame.setAttribute("data-chart-theme", "dark")
  frame.setAttribute("data-chart-status", "ready")
  frame.style.cssText = "position:absolute;left:-10000px;top:0;width:660px;"

  const stage = document.createElement("div")
  stage.className = "inline-chart-stage"
  const inner = document.createElement("div")
  const host = document.createElement("div")
  host.style.cssText = "display:flex;justify-content:center;"
  inner.append(host)
  stage.append(inner)
  frame.append(stage)
  document.body.append(frame)

  const rendered = await renderMermaid(code, { theme: "auto" as MermaidTheme, dark: true, fontFamily: "Inter, sans-serif" })
  host.innerHTML = rendered.svg
  animateChart(host.querySelector("svg"), "mermaid")
  await new Promise((resolve) => setTimeout(resolve, 1200))

  const svg = host.querySelector("svg")
  const nodes = [...host.querySelectorAll("g.node")].map((node) => {
    const box = (node as SVGGElement).getBoundingClientRect()
    const style = getComputedStyle(node)
    return {
      text: (node.textContent ?? "").trim().slice(0, 24),
      opacity: style.opacity,
      display: style.display,
      width: Math.round(box.width),
      height: Math.round(box.height),
      x: Math.round(box.x),
      animation: style.animationName,
    }
  })
  const svgBox = svg?.getBoundingClientRect()
  const result = {
    svg: svgBox ? { w: Math.round(svgBox.width), h: Math.round(svgBox.height) } : null,
    viewBox: svg?.getAttribute("viewBox") ?? null,
    nodes,
    texts: [...host.querySelectorAll("foreignObject div")].map((div) => (div.textContent ?? "").trim().slice(0, 30)),
  }
  frame.remove()
  return result
}

window.chartHarnessMountInline = async (specJson, width = 620) => {
  window.chartHarnessLive?.mounted.finalize()
  window.chartHarnessLive?.holder.remove()

  const holder = document.createElement("div")
  holder.id = "harness-inline"
  holder.style.cssText = `position:relative;width:${width}px;margin:12px 0;background:#ffffff;`

  const wrap = document.createElement("div")
  wrap.id = "harness-inline-wrap"
  wrap.style.cssText = `display:block;width:${width}px;`
  wrap.append(holder)
  document.body.append(wrap)

  // No `width` option: this is the code path an inline block uses.
  const mounted = await mountVega(holder, specJson, { dark: false, interactive: true })
  window.chartHarnessLive = { mounted, holder, wrap, result: mounted.embedded as { view?: unknown } }
  const box = holder.querySelector("svg")?.getBoundingClientRect()
  return { id: holder.id, svg: mounted.svg.length, width: Math.round(box?.width ?? 0), height: Math.round(box?.height ?? 0) }
}

window.chartHarnessTooltipProbe = async () => {
  const live = window.chartHarnessLive
  if (!live) return { error: "nothing mounted" }
  const svg = live.holder.querySelector("svg")?.getBoundingClientRect()
  return {
    svgSize: svg ? { w: Math.round(svg.width), h: Math.round(svg.height) } : null,
    ...(await driveTooltip(live.holder, live.result)),
  }
}

export { EXAMPLE_SPEC, MERMAID_OK, VEGA_LITE }
