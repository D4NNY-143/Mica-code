import type { JSX } from "solid-js"
import { createEffect, createSignal, onCleanup } from "solid-js"
import { usePlugin } from "@opencode/plugin/gui"
import { kindFromLanguage, type ChartKind } from "../detect.js"
import { readOptions } from "../options.js"
import { animateChart } from "./animate.js"
import { moveBindings } from "./controls.js"
import type { definition } from "./definition.js"
import { INTERACTIVE_CLASS, clampZoom, nextZoom, zoomStyles } from "./interaction.js"
import { insideReasoning } from "./placement.js"
import { chartKey, forgetChart, lookupChart, rememberChart } from "./registry.js"
import { ChartRenderError, mountVega, renderMermaid } from "./render.js"
import { completePending } from "./store.js"

/**
 * One inline chart in the timeline.
 *
 * The block is only rendered by the host once its closing fence arrived, so this component never
 * sees half a source. Everything below is asynchronous: the wrapper reserves a minimum height while
 * the chart is built, so the timeline does not jump when it arrives, and a failure is shown where
 * the chart would have been, together with the source.
 *
 * Interactivity belongs to the chart libraries wherever they offer it (see `interaction.ts`). What
 * this component adds is the zoom for Mermaid, which has none: `Ctrl`/`Cmd` + wheel scales the drawn
 * diagram, a double click resets it, and the scroller around it reserves the zoomed size so the
 * whole diagram stays reachable.
 */

type BlockStatus = "pending" | "ready" | "failed" | "reasoning"

interface BlockState {
  readonly status: BlockStatus
  readonly unsafe?: boolean
  readonly message?: string
}

/** The appearance a render belongs to, so a cached drawing is never reused across themes. */
function appearanceKey(mermaidTheme: string, dark: boolean): string {
  return `${mermaidTheme}:${dark ? "dark" : "light"}`
}

/**
 * The block's classes. The card, the error card and the motion live in `chart.css`; the block only
 * says which state it is in, so the design system stays in one file.
 */
function frameClass(status: BlockStatus): string {
  if (status === "failed") return "inline-charts-surface inline-chart-error"
  if (status === "reasoning") return "inline-charts-surface"
  return "inline-charts-surface inline-chart-card"
}

export function ChartBlock(props: { readonly code: string; readonly language: string }): JSX.Element {
  const ctx = usePlugin<typeof definition>()
  const [state, setState] = createSignal<BlockState>({ status: "pending" })
  const [zoom, setZoom] = createSignal(1)
  /** Whether this chart has anything to put in the collapsible control panel. */
  const [controls, setControls] = createSignal(false)

  /** The rendered chart. */
  let host: HTMLDivElement | undefined
  /** The block itself, so the neighbourhood (a reasoning part) can be read from the DOM. */
  let frame: HTMLDivElement | undefined
  /** Where Vega's own bindings form is moved to, once it exists. */
  let panelBody: HTMLDivElement | undefined
  /** The layer that carries the zoom transform, at the chart's natural size. */
  let inner: HTMLDivElement | undefined
  /** The scroller that reserves the zoomed size. */
  let stage: HTMLDivElement | undefined
  /** Releases the Vega view, when the chart is a Vega chart. */
  let release: (() => void) | undefined
  /** The chart's size before zooming, measured once it is on screen. */
  let natural = { width: 0, height: 0 }

  const kind = (): ChartKind | undefined => kindFromLanguage(props.language)
  const interactive = (): boolean => readOptions(ctx.options).interactive
  /** The font of the conversation, so the chart's own text does not look like a different app. */
  const fontFamily = (): string | undefined => {
    if (frame === undefined) return undefined
    const family = getComputedStyle(frame).fontFamily
    return family.trim().length > 0 ? family : undefined
  }
  /** Only Mermaid is zoomed here; Vega zooms through its own `params` (see `interaction.ts`). */
  const zoomable = (): boolean => interactive() && kind() === "mermaid" && state().status === "ready"

  const measure = (): void => {
    const rect = host?.getBoundingClientRect()
    if (rect && rect.width > 0 && rect.height > 0) natural = { width: rect.width, height: rect.height }
  }

  const applyZoom = (value: number): void => {
    const next = clampZoom(value)
    setZoom(next)
    const styles = zoomStyles(natural, next)
    if (inner) {
      inner.style.width = styles.innerWidth
      inner.style.height = styles.innerHeight
      inner.style.transform = styles.innerTransform
      inner.style.transformOrigin = "0 0"
    }
    if (stage) {
      stage.style.width = styles.stageWidth
      stage.style.height = styles.stageHeight
    }
  }

  const onWheel = (event: WheelEvent): void => {
    if (!zoomable() || (!event.ctrlKey && !event.metaKey)) return
    event.preventDefault()
    applyZoom(nextZoom(zoom(), event.deltaY))
  }

  const onDoubleClick = (): void => {
    if (zoomable()) applyZoom(1)
  }

  createEffect(() => {
    const code = props.code
    const language = props.language
    const key = chartKey(code)
    const chartKind = kindFromLanguage(language)
    const dark = ctx.appearance.mode() === "dark"
    const settings = readOptions(ctx.options)

    if (chartKind === undefined) {
      setState({ status: "failed", message: `Unsupported chart language "${language}".` })
      return
    }

    let cancelled = false
    let remembered = false

    onCleanup(() => {
      cancelled = true
      release?.()
      release = undefined
      if (remembered) forgetChart(key)
    })

    // The host builds the block in its own tree; the reasoning ancestor is only guaranteed to be
    // above this element once the current render task is done. One microtask is enough, and it keeps
    // a streamed reasoning block from starting a render it would have to throw away.
    queueMicrotask(() => {
      if (cancelled) return

      // Reasoning is a scratchpad: drawing there costs a full render per thinking block and puts a
      // chart in a place the reader does not want one. The answer and the tool result still draw it.
      if (frame !== undefined && insideReasoning(frame)) {
        setState({ status: "reasoning" })
        return
      }

      // A chart this window already drew with the same appearance: put the markup back instead of
      // asking Mermaid for it again (a session switch remounts every block).
      const cached = lookupChart(key)
      if (
        chartKind === "mermaid" &&
        cached?.kind === "mermaid" &&
        cached.appearance === appearanceKey(settings.mermaidTheme, dark)
      ) {
        if (host) host.innerHTML = cached.svg
        measure()
        setState({ status: "ready" })
        void completePending(ctx, key, false)
        return
      }

      void (async () => {
        try {
          if (chartKind === "mermaid") {
            const rendered = await renderMermaid(code, { theme: settings.mermaidTheme, dark, fontFamily: fontFamily() })
            if (cancelled) return
            if (host) {
              host.innerHTML = rendered.svg
              // Mermaid's own binding step: it wires what Mermaid put into the diagram, after the
              // markup is in the document. With securityLevel "strict" it does not enable link clicks.
              if (settings.interactive) rendered.bind(host)
              animateChart(host.querySelector("svg"), "mermaid")
            }
            rememberChart(key, { svg: rendered.svg, kind: "mermaid", appearance: appearanceKey(settings.mermaidTheme, dark) })
            remembered = true
            // Mermaid has no inputs; the panel offers zoom steps instead (×1 / ×2 / ×5).
            setControls(settings.interactive)
          } else {
            const element = host
            if (!element) return
            const render = await mountVega(element, code, {
              dark,
              interactive: settings.interactive,
              fontFamily: fontFamily(),
            })
            if (cancelled) {
              render.finalize()
              return
            }
            release = render.finalize
            rememberChart(key, {
              svg: render.svg,
              kind: render.grammar,
              grammar: render.grammar,
              appearance: appearanceKey(settings.mermaidTheme, dark),
            })
            remembered = true
            // A specification that binds a `param` gets Vega's own form; it belongs in the panel,
            // not as an unstyled form under the drawing.
            setControls(moveBindings(element, panelBody))
          }

          if (cancelled) return
          measure()
          setState({ status: "ready" })

          // A `serve_*` call may be waiting for exactly this chart's SVG or PNG.
          await completePending(ctx, key, false)
        } catch (error) {
          if (cancelled) return
          setState({
            status: "failed",
            unsafe: error instanceof ChartRenderError && error.code === "unsafe-config",
            message: error instanceof Error ? error.message : String(error),
          })
        }
      })()
    })
  })

  const failureText = (): string => {
    const current = state()
    if (current.unsafe) return ctx.t("chart.unsafeConfig")
    return current.message ?? ""
  }

  return (
    <div
      ref={(element) => {
        frame = element
      }}
      class={frameClass(state().status)}
      data-chart-status={state().status}
      data-chart-theme={ctx.appearance.mode()}
      data-chart-interactive={String(interactive())}
      data-chart-zoom={zoom()}
    >
      {state().status === "reasoning" ? (
        <div style={{ color: "var(--chart-muted)", "font-size": "12px" }}>{ctx.t("chart.reasoning")}</div>
      ) : null}

      <div
        ref={(element) => {
          stage = element
        }}
        class="inline-chart-stage"
        on:wheel={onWheel}
        on:dblclick={onDoubleClick}
        title={zoomable() ? ctx.t("chart.zoomHint") : undefined}
      >
        <div
          ref={(element) => {
            inner = element
          }}
        >
          <div
            ref={(element) => {
              host = element
            }}
            class={interactive() && kind() === "mermaid" ? INTERACTIVE_CLASS : undefined}
            // A Mermaid diagram is drawn at its natural width, which is usually narrower than the
            // column; centring it reads as a deliberate figure instead of a diagram stuck to the left.
            style={kind() === "mermaid" ? { display: "flex", "justify-content": "center" } : undefined}
          />
        </div>
      </div>

      {state().status === "ready" && controls() ? (
        <details class="inline-charts-controls">
          <summary>{ctx.t("chart.controls")}</summary>
          <div class="inline-charts-controls-body">
            <div
              ref={(element) => {
                panelBody = element
              }}
              style={{ display: "contents" }}
            />
            {kind() === "mermaid" ? (
              <div class="inline-charts-zoom">
                <span>Zoom</span>
                {[1, 2, 5].map((step) => (
                  <button type="button" data-active={String(zoom() === step)} onClick={() => applyZoom(step)}>
                    ×{step}
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        </details>
      ) : null}

      {state().status === "pending" ? (
        <div class="inline-chart-note">{ctx.t("chart.rendering")}</div>
      ) : null}



      {state().status === "ready" && zoom() !== 1 ? (
        <button type="button" class="inline-charts-zoom-reset" onClick={() => applyZoom(1)}>
          {ctx.t("chart.zoomReset", { percent: Math.round(zoom() * 100) })}
        </button>
      ) : null}

      {state().status === "failed" ? (
        <>
          <div class="inline-chart-error-title">{ctx.t("chart.failed")}</div>
          <div class="inline-chart-error-detail">{failureText()}</div>
          <details>
            <summary>{ctx.t("chart.showSource")}</summary>
            <pre style={{ "font-family": ctx.appearance.font("mono") }}>{props.code}</pre>
          </details>
        </>
      ) : null}
    </div>
  )
}
