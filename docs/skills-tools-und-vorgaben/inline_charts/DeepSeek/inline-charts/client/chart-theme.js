/**
 * inline-charts — one chart palette and theme config for BOTH chart kinds.
 *
 * WHY A SHARED MODULE: the card chrome, the Mermaid diagrams and the Vega charts
 * must read as one visual family. Before this module they relied on the library
 * defaults, which are recognisably stock: Mermaid drew pale lavender boxes with
 * hairline borders, Vega drew small default-black axes with a purple/blue scheme
 * that clashed with the orange accent in the card chrome, and the bars had square
 * corners. The result was technically correct and visually raw.
 *
 * WHAT IT DOES
 *   - `readChartPalette(dark)` returns concrete colour values (not CSS
 *     variables): Mermaid's `themeVariables` cannot resolve `var(...)`, so the
 *     palette has to be real values while the card chrome keeps using the page's
 *     tokens.
 *   - `chartThemeCssVariables(palette, dark)` projects the SAME palette into the
 *     CSS custom properties of `client/chart.css` (`--chart-c1` … `--chart-c8`,
 *     ink, grid, accent tints), so chrome and canvas cannot drift apart.
 *   - `mermaidInitializeOptions(palette, themeName)` builds the full
 *     `mermaid.initialize` object: `theme: 'base'` (the only theme that honours
 *     `themeVariables`), `look: 'neo'` (soft, flat nodes), rounded geometry and
 *     the `themeCSS` that Mermaid appends to its own stylesheet.
 *   - `vegaEmbedOptions(palette, dark)` builds the vega-embed options with a Vega
 *     `config` that matches the palette, a quiet plot frame, rounded marks and a
 *     readable typographic scale.
 *
 * The palette is deliberately opinionated (the design brief asks for a deliberate
 * choice, not a default): a cool canvas with one amber accent that carries the
 * point, and an eight-step categorical range derived from Okabe-Ito — the six
 * hues plus two neutrals that stay distinguishable for the common forms of
 * colour vision deficiency.
 */

/** The one type stack both renderers and the card use. */
const CHART_FONT_STACK = 'Inter, "Inter var", ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif'

/** Motion at a glance; `chart-motion.js` enforces both numbers. */
const CHART_MOTION = Object.freeze({
  /** Above this many marks the entrance animation is skipped entirely. */
  markLimit: 260,
  /** Delay between two neighbouring marks. */
  staggerMs: 26,
  /** The stagger never runs past this many steps, or a big chart crawls. */
  maxSteps: 24,
  /** Duration of one mark's entrance, in milliseconds. */
  durationMs: 460,
})

/**
 * The two palettes. `dark` follows the DSH dark UI; `light` is a cool paper
 * palette. Every key is a concrete colour value.
 *
 * The categorical range is ordered so that neighbouring series differ in hue
 * first and lightness second; `accent` is `series[0]` by construction, which is
 * what keeps the card badge, the first series and the Mermaid node border the
 * same colour.
 */
const CHART_PALETTES = Object.freeze({
  dark: Object.freeze({
    /** Canvas behind the diagram (used for the separating ring on points). */
    background: '#0f1320',
    /** Node and panel fill. */
    surface: '#1b2233',
    /** Secondary surface for clusters, notes, sequence actors. */
    surfaceAlt: '#232c40',
    /** Hairline for axes and dividers. */
    border: '#333e56',
    /** Node outline: brighter than the fill so shapes stay legible. */
    borderStrong: '#465471',
    /** Primary text. */
    text: '#e8edf7',
    /** Secondary text: axis labels, edge labels. */
    textDim: '#a9b4c9',
    /** Tertiary text: notes, captions. */
    textFaint: '#7d889e',
    /** The one accent that carries the point. */
    accent: '#f2a33c',
    /** Accent, darker, for gradients and hover. */
    accentDark: '#d9862a',
    /** Informational blue, used for structure rather than emphasis. */
    info: '#5aa9e6',
    /** Error state. */
    error: '#f2555a',
    /** Grid lines inside the plot area. */
    grid: '#232c40',
    /** Eight categorical steps, Okabe-Ito derived, lifted for a dark canvas. */
    series: Object.freeze(['#f2a33c', '#5aa9e6', '#3fbf9b', '#d98bb4', '#e8773f', '#d9be4a', '#8aa8ef', '#a7b2c4']),
    /** Sequential ramp: canvas -> accent. */
    ramp: Object.freeze(['#232c40', '#54452a', '#8a6524', '#c98a2c', '#f2a33c', '#ffd08a']),
    /** Diverging ramp: cool -> neutral -> warm. */
    diverging: Object.freeze(['#5aa9e6', '#2b3548', '#232c40', '#7a4a2c', '#e8773f']),
  }),
  light: Object.freeze({
    background: '#ffffff',
    surface: '#f5f7fc',
    surfaceAlt: '#e9edf6',
    border: '#c9d2e0',
    borderStrong: '#9aa8bf',
    text: '#1a2130',
    textDim: '#55617a',
    textFaint: '#78849a',
    accent: '#c97a12',
    accentDark: '#a8620c',
    info: '#2477c4',
    error: '#bf3a30',
    grid: '#e6ebf3',
    series: Object.freeze(['#c97a12', '#1f7fb8', '#00896b', '#a85c86', '#c4551b', '#a88600', '#2c4b8f', '#4a5568']),
    ramp: Object.freeze(['#f4e6cd', '#e6c894', '#d6a659', '#c98a2c', '#c97a12', '#8e5406']),
    diverging: Object.freeze(['#1f7fb8', '#dde5f0', '#f0e3e0', '#d8a79f', '#c4551b']),
  }),
})

/**
 * Read the palette for one theme.
 * @param dark - whether the UI is dark.
 * @returns the palette object (frozen).
 */
function readChartPalette(dark) {
  return dark === true ? CHART_PALETTES.dark : CHART_PALETTES.light
}

/**
 * The categorical range used for both kinds: amber leads, then the supporting
 * hues. Eight steps stay distinguishable in both themes and under the common
 * colour-vision deficiencies, and keep a legend readable.
 * @param palette - the active palette.
 * @returns the frozen array of colour values.
 */
function chartSeriesRange(palette) {
  return palette.series
}

/**
 * Turn `#rrggbb` into `rgba(r, g, b, alpha)`.
 *
 * WHY: the CSS tokens need the same accent at three strengths (fill, border,
 * text) without `color-mix()`, which a host page on an older engine may not
 * support. A value that is not a six-digit hex is returned unchanged, so an
 * unexpected palette entry degrades to a plain colour instead of `NaN`.
 * @param color - a `#rrggbb` string.
 * @param alpha - 0…1.
 * @returns the rgba() string, or the input when it is not a hex colour.
 */
function withAlpha(color, alpha) {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/iu.exec(String(color))
  if (match === null) return color
  const red = Number.parseInt(match[1], 16)
  const green = Number.parseInt(match[2], 16)
  const blue = Number.parseInt(match[3], 16)
  return 'rgba(' + red + ', ' + green + ', ' + blue + ', ' + alpha + ')'
}

/**
 * Project one palette into the CSS custom properties of `client/chart.css`.
 *
 * The card writes these onto its own root element, so the stylesheet and the
 * two renderers read the SAME numbers: a token that only existed in CSS would
 * drift away from the Vega/Mermaid palette the moment one of them changed.
 * @param palette - the active palette.
 * @param dark - whether the UI is dark (only the translucent surfaces need it).
 * @returns a plain object of custom properties, ready for a React style prop.
 */
function chartThemeCssVariables(palette, dark) {
  const series = chartSeriesRange(palette)
  const variables = {
    '--chart-font': CHART_FONT_STACK,
    '--chart-ink': palette.text,
    '--chart-ink-dim': palette.textDim,
    '--chart-ink-faint': palette.textFaint,
    '--chart-grid': palette.grid,
    '--chart-accent': palette.accent,
    '--chart-accent-soft': withAlpha(palette.accent, dark === true ? 0.16 : 0.12),
    '--chart-accent-line': withAlpha(palette.accent, dark === true ? 0.45 : 0.4),
    '--chart-error': palette.error,
    '--chart-error-soft': withAlpha(palette.error, dark === true ? 0.14 : 0.08),
    '--chart-error-line': withAlpha(palette.error, dark === true ? 0.34 : 0.28),
    '--chart-surface-2': dark === true ? 'rgba(255, 255, 255, 0.05)' : 'rgba(15, 23, 42, 0.045)',
    '--chart-surface-3': dark === true ? 'rgba(255, 255, 255, 0.085)' : 'rgba(15, 23, 42, 0.075)',
  }
  for (let index = 0; index < 8; index += 1) {
    variables['--chart-c' + String(index + 1)] = series[index]
  }
  return variables
}

/**
 * Build the `themeCSS` Mermaid appends to its own stylesheet.
 *
 * WHY THIS EXISTS: `themeVariables` colours the diagram but cannot round a
 * corner or soften an edge. Mermaid parses this text with `CSSStyleSheet`, so it
 * must be valid CSS and every declaration that has to beat Mermaid's own
 * generated rules carries `!important` — Mermaid prepends `themeCSS` before its
 * theme rules, so equal specificity would otherwise lose.
 * @param palette - the active palette.
 * @param dark - whether the UI is dark.
 * @returns CSS text, or an empty string when there is nothing to say.
 */
function mermaidThemeCss(palette, dark) {
  const shadowSoft = dark === true ? 'rgba(0, 0, 0, 0.35)' : 'rgba(15, 23, 42, 0.1)'
  return [
    // Node shapes: soft rectangles, hairline-free outlines, one soft shadow.
    'g.nodes g.node rect, g.nodes g.node polygon, .actor, .note, .classGroup rect, .entityBox, .stateGroup rect {',
    '  rx: 10px !important; ry: 10px !important;',
    '}',
    'g.nodes g.node rect, g.nodes g.node polygon, .actor, .note {',
    '  filter: drop-shadow(0 2px 3px ' + shadowSoft + ') !important;',
    '}',
    // Edges: rounded joins, so a curve never ends in a spike.
    '.edgePath path, .flowchart-link, .messageLine0, .messageLine1, .relation, .transition {',
    '  stroke-linecap: round !important; stroke-linejoin: round !important;',
    '}',
    // Edge labels sit on a pill instead of a hard rectangle.
    '.edgeLabel rect, .edgeLabel .labelBkg, .labelBkg {',
    '  rx: 7px !important; ry: 7px !important;',
    '}',
    // Clusters: a soft, dashed container that never competes with the nodes.
    '.cluster rect {',
    '  rx: 14px !important; ry: 14px !important; filter: none !important;',
    '}',
    // Gantt bars and sequence activations follow the same radius.
    '.task, .activation0, .activation1, .activation2 { rx: 5px !important; ry: 5px !important; }',
    // The marching-dash edge animation is slowed down: present, never urgent.
    '.edge-animation-fast { animation-duration: 28s !important; }',
    '.edge-animation-slow { animation-duration: 60s !important; }',
    'text, tspan, .label, .nodeLabel, .edgeLabel { font-family: ' + CHART_FONT_STACK + ' !important; }',
    '@media (prefers-reduced-motion: reduce) {',
    '  .edge-animation-fast, .edge-animation-slow { animation: none !important; }',
    '}',
    '@media (prefers-reduced-motion: no-preference) {',
    '  g.nodes g.node { animation: ic-chart-node-in 420ms cubic-bezier(0.22, 0.61, 0.36, 1) both; }',
    '  @keyframes ic-chart-node-in { from { opacity: 0; } to { opacity: 1; } }',
    '}',
  ].join('\n')
}

/**
 * Build the `mermaid.initialize` options for one palette.
 *
 * `theme: 'base'` is what makes `themeVariables` authoritative; naming a built-in
 * theme (`default`/`dark`) would override most of them. The caller's `theme`
 * argument is therefore a hint only, honoured as `dark`/`light` for the few
 * variables that depend on the luminance.
 *
 * `look: 'neo'` is the flat, soft node look; `look: 'handDrawn'` stays off
 * deliberately (it is a sketch style, not a family style, and it would clash
 * with the crisp Vega charts next to it).
 * @param palette - the active palette.
 * @param themeHint - the requested Mermaid theme name (`default`, `dark`, `neutral`, `forest`).
 * @returns the initialize options object.
 */
function mermaidInitializeOptions(palette, themeHint) {
  const dark = themeHint === 'dark'
  const series = chartSeriesRange(palette)
  return {
    startOnLoad: false,
    securityLevel: 'strict',
    htmlLabels: false,
    suppressErrorRendering: true,
    // Base + explicit variables: a named theme would ignore the overrides.
    theme: 'base',
    fontFamily: CHART_FONT_STACK,
    fontSize: 14,
    // Parsed by Mermaid with CSSStyleSheet: geometry and motion that
    // themeVariables cannot express (see mermaidThemeCss).
    themeCSS: mermaidThemeCss(palette, dark),
    themeVariables: {
      darkMode: dark,
      background: palette.background,
      // The canvas stays transparent so the card's own surface shows through.
      mainBkg: palette.surface,
      primaryColor: palette.surface,
      primaryTextColor: palette.text,
      primaryBorderColor: palette.accent,
      secondaryColor: palette.surfaceAlt,
      secondaryTextColor: palette.text,
      secondaryBorderColor: palette.border,
      tertiaryColor: palette.surfaceAlt,
      tertiaryTextColor: palette.textDim,
      tertiaryBorderColor: palette.border,
      textColor: palette.text,
      titleColor: palette.text,
      lineColor: palette.textDim,
      edgeLabelBackground: palette.surfaceAlt,
      fontFamily: CHART_FONT_STACK,
      // Nodes and edges: rounded, slightly thicker, so shapes read as designed.
      nodeBorder: palette.accent,
      nodeTextColor: palette.text,
      clusterBkg: palette.surfaceAlt,
      clusterBorder: palette.border,
      defaultLinkColor: palette.textDim,
      // Sequence diagrams.
      actorBkg: palette.surface,
      actorBorder: palette.accent,
      actorTextColor: palette.text,
      actorLineColor: palette.border,
      signalColor: palette.text,
      signalTextColor: palette.text,
      labelBoxBkgColor: palette.surfaceAlt,
      labelBoxBorderColor: palette.border,
      labelTextColor: palette.text,
      loopTextColor: palette.text,
      noteBkgColor: palette.accent,
      noteBorderColor: palette.accentDark,
      noteTextColor: '#1a2130',
      activationBkgColor: palette.surfaceAlt,
      activationBorderColor: palette.accent,
      sequenceNumberColor: palette.background,
      // State and class diagrams.
      labelBackgroundColor: palette.surfaceAlt,
      altBackground: palette.surface,
      compositeBackground: palette.surfaceAlt,
      compositeTitleBackground: palette.surfaceAlt,
      compositeBorder: palette.borderStrong,
      // Pie and quadrant-style fills, in the series order.
      pie1: series[0],
      pie2: series[1],
      pie3: series[2],
      pie4: series[3],
      pie5: series[4],
      pie6: series[5],
      pie7: series[6],
      pie8: series[7],
      pieTitleTextColor: palette.text,
      pieSectionTextColor: palette.background,
      pieLegendTextColor: palette.text,
      pieStrokeColor: palette.border,
      pieOuterStrokeColor: palette.border,
      // Gantt.
      sectionBkgColor: palette.surface,
      sectionBkgColor2: palette.surfaceAlt,
      altSectionBkgColor: palette.surfaceAlt,
      taskBkgColor: palette.info,
      taskBorderColor: palette.info,
      taskTextColor: '#0f1320',
      taskTextLightColor: '#0f1320',
      taskTextOutsideColor: palette.text,
      taskTextDarkColor: '#0f1320',
      activeTaskBkgColor: palette.accent,
      activeTaskBorderColor: palette.accentDark,
      doneTaskBkgColor: palette.border,
      doneTaskBorderColor: palette.borderStrong,
      gridColor: palette.grid,
      todayLineColor: palette.error,
      // ER diagram attribute rows.
      attributeBackgroundColorOdd: palette.surface,
      attributeBackgroundColorEven: palette.surfaceAlt,
    },
    // Geometry: rounded nodes, breathing room, no hairline clutter.
    flowchart: {
      curve: 'basis',
      nodeSpacing: 48,
      rankSpacing: 58,
      padding: 12,
      useMaxWidth: true,
      look: 'neo',
      // Marching dashes on the edges; the themeCSS slows them down and the
      // reduced-motion query turns them off.
      animate: true,
    },
    sequence: { useMaxWidth: true, actorMargin: 56, boxMargin: 12, messageMargin: 38, mirrorActors: false },
    gantt: { useMaxWidth: true, barHeight: 22, barGap: 6, topPadding: 48, gridLineStartPadding: 12 },
    state: { useMaxWidth: true },
    class: { useMaxWidth: true },
    er: { useMaxWidth: true, minEntityWidth: 100, entityPadding: 18 },
    pie: { useMaxWidth: true },
  }
}

/**
 * Build the vega-embed options for one palette.
 *
 * `theme` is intentionally not set to vega's built-in `'dark'`/`'excel'`: those
 * replace the config below with their own palettes. One explicit config keeps
 * Mermaid and Vega visibly the same family.
 *
 * The tooltip runs with `disableDefaultStyle: true`: its stock three-pixel box
 * cannot be themed, so `client/chart.css` owns every one of its rules instead.
 * @param palette - the active palette.
 * @param dark - whether the UI is dark.
 * @returns the vega-embed options object.
 */
function vegaEmbedOptions(palette, dark) {
  const series = chartSeriesRange(palette)
  // One quiet guide: no axis line, a dashed grid, small ticks, tabular numbers.
  const axis = {
    labelColor: palette.textDim,
    labelFontSize: 11,
    labelPadding: 6,
    labelLimit: 160,
    titleColor: palette.text,
    titleFontSize: 12,
    titleFontWeight: 600,
    titlePadding: 12,
    domain: false,
    ticks: true,
    tickColor: palette.border,
    tickSize: 3,
    tickWidth: 1,
    grid: true,
    gridColor: palette.grid,
    gridWidth: 1,
    gridDash: [3, 3],
    gridOpacity: 1,
  }
  return {
    renderer: 'svg',
    actions: { export: true, source: true, compiled: false, editor: false },
    // The stylesheet styles the tooltip; the theme class only picks light/dark.
    tooltip: { theme: dark === true ? 'dark' : 'light', disableDefaultStyle: true },
    hover: true,
    ast: false,
    config: {
      background: 'transparent',
      font: CHART_FONT_STACK,
      // Typography scale: readable at card width instead of the 10px default.
      axis,
      // Vertical grid lines are noise on a bar or line chart: kept off.
      axisX: { ...axis, grid: false, tickSize: 4 },
      axisY: { ...axis, titleAngle: 270, titleAnchor: 'middle' },
      legend: {
        labelColor: palette.textDim,
        labelFontSize: 11,
        labelLimit: 160,
        titleColor: palette.text,
        titleFontSize: 12,
        titleFontWeight: 600,
        titlePadding: 6,
        symbolType: 'circle',
        symbolSize: 80,
        symbolStrokeWidth: 0,
        padding: 8,
        rowPadding: 2,
        offset: 8,
      },
      title: {
        color: palette.text,
        fontSize: 15,
        fontWeight: 600,
        anchor: 'start',
        offset: 14,
        subtitleColor: palette.textDim,
        subtitleFontSize: 12,
        subtitlePadding: 4,
      },
      header: { labelColor: palette.text, titleColor: palette.textDim, labelFontSize: 12 },
      range: {
        category: series,
        ordinal: series,
        heatmap: palette.ramp,
        ramp: palette.ramp,
        diverging: palette.diverging,
      },
      mark: { color: palette.accent, tooltip: true },
      // Rounded bars. NOTE ON THE MECHANISM: Vega-Lite 6.5.0 applies
      // `cornerRadiusEnd` by CLIPPING the bar group to a rounded rectangle, so
      // the rounding is real but lives in a `<clipPath>`, not in the bar's own
      // path data. Do not "fix" a square-looking `d` here — check the SVG's
      // clip paths (build/verify-design-system.mjs does exactly that).
      bar: { fill: palette.accent, stroke: null, cornerRadiusEnd: 4 },
      point: { filled: true, size: 90, fillOpacity: 0.9, stroke: palette.background, strokeWidth: 1.5 },
      line: { strokeWidth: 2.5, stroke: palette.accent, strokeCap: 'round', strokeJoin: 'round', interpolate: 'monotone' },
      area: {
        fill: palette.accent,
        fillOpacity: 0.18,
        line: { stroke: palette.accent, strokeWidth: 2.5, strokeCap: 'round', strokeJoin: 'round', interpolate: 'monotone' },
      },
      // Arcs: Vega-Lite forwards these into the compiled Vega `config.style.arc`,
      // which the arc mark picks up through its `style: ['arc']` name — the
      // corner radius and the gap are baked into the rendered path from there.
      arc: { stroke: palette.background, strokeWidth: 1.5, cornerRadius: 4, padAngle: 0.02 },
      rule: { color: palette.textFaint, strokeWidth: 1, strokeCap: 'round' },
      text: { color: palette.text, fontSize: 11 },
      trail: { strokeCap: 'round', strokeJoin: 'round' },
      view: { stroke: 'transparent' },
      // A quiet plot frame: one hairline, no inner clutter.
      style: {
        'guide-label': { fill: palette.textDim },
        'guide-title': { fill: palette.text },
        'group-title': { fill: palette.text },
      },
    },
  }
}
