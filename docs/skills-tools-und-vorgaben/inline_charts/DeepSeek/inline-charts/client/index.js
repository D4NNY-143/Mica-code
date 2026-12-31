/**
 * inline-charts — client plugin entry (browser half).
 *
 * The bundle is materialized as Lazy-CJS: `lib/client.js` is a classic script
 * that calls `window.__ModuleLoader__.load({ id, factory })`, and the factory
 * exports exactly two members — `inject` and `apply` — which the module system
 * invokes like any other Cordis client plugin.
 *
 * It requires one service:
 *   - `slots`: the Web Client's React composition registry. This bundle only
 *     CONTRIBUTES two keyed cells to the existing `tool.call.toolview` slot; it
 *     declares no slot of its own and renders no second React tree.
 *
 * There is deliberately no `locale` option on either registration: this package
 * registers no locale namespace (it ships `locale/*.json` for the bundle's
 * catalog entry, not for `ctx.locale`), so all card strings are plain English.
 */

/** Client services this plugin needs before `apply` runs. */
export const inject = ['slots']

/**
 * Register the two keyed atomic Tool views.
 * @param ctx - the client root context.
 * @returns nothing.
 */
export function apply(ctx) {
  if (ctx === null || ctx === undefined) return
  const slots = ctx.slots
  if (slots === null || slots === undefined || typeof slots.inject !== 'function') return
  // The slot is declared by `dsh-client-ui-tool`; a registration is only legal
  // while that declaration is mounted, which is exactly what `inject` awaits.
  // A typo in the key would never render (the owner dispatches by wire name).
  const registerToolview = (key, component) => {
    // `guardCard` keeps a crash inside the card: without it the shell's Tool
    // view slot abdicates the entry on a crash and replaces the card with the
    // generic Tool row (`scoped-slots.tsx` -> `deadCell()`/`fallback`).
    slots.inject('tool.call.toolview', () => slots.register({ name: 'tool.call.toolview', key }, guardCard(component)))
  }
  registerToolview('inline_mermaid', MermaidCard)
  registerToolview('inline_vega', VegaCard)

  // Chart IN the answer: a `mermaid` / `vega` / `vega-lite` Markdown fence is
  // replaced by the same card. The Tool row folds with the completed Turn, a
  // fence in the answer text does not.
  registerFenceLayers(ctx)
}

/**
 * Expose the colour/theme helpers for the client test.
 *
 * The card components are React functions and need a real renderer, but the
 * palette decision is a pure function over computed styles — and that decision
 * is exactly where a live defect appeared (a light chart painted onto a dark
 * card). Publishing it here lets a test pin the behaviour against concrete
 * colours instead of trusting it. The design-system entries are here for the
 * same reason: the stylesheet must carry the tokens the palette promises, and
 * the motion layer must stay measurable without a browser. Nothing else uses
 * these exports.
 */
export const __internals = {
  parseCssColor,
  colorLuminance,
  classifySurface,
  readChartPalette,
  chartSeriesRange,
  chartThemeCssVariables,
  mermaidInitializeOptions,
  vegaEmbedOptions,
  CHART_MOTION,
  CHART_STYLESHEET,
  chartMarkPaths,
  chartGrowAxis,
  annotateChartSvg,
}
