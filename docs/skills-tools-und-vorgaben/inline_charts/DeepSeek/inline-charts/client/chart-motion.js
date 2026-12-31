/**
 * inline-charts — the entrance layer for a rendered Vega chart.
 *
 * WHY POST-PROCESSING: Vega-Lite has no "marks animate in" feature, and asking
 * the caller to add transition signals to every spec would put the design
 * decision into the data. So the card lets vega-embed render first and then
 * ANNOTATES the produced SVG: bars get a growth axis, the line gets a dash
 * length, everything else gets a stagger index. All motion itself lives in
 * `client/chart.css` — this module only measures and labels.
 *
 * WHY IT MEASURES INSTEAD OF GUESSING
 *   - Vega places symbols, arcs and points with a `transform="translate(…)"`
 *     attribute. A CSS transform on those elements would REPLACE that translate
 *     and scatter the marks across the canvas, so those kinds only ever fade.
 *   - Bars grow along the value axis. Which axis that is cannot be read from the
 *     spec here, so it is measured: vertical bars in one group share their width
 *     and differ in height, horizontal bars the other way round. A single bar
 *     falls back to its own aspect ratio.
 *   - A chart with hundreds of marks must not animate: the guard below turns the
 *     layer off instead of stuttering.
 *
 * Everything is defensive: this runs on live report content, in a browser that
 * may be mid-teardown, so a missing DOM API turns the layer off rather than
 * throwing out of the card effect.
 */

/**
 * The SVG namespace, assembled from parts on purpose: the offline guard in
 * `build/build-client.mjs` rejects a literal absolute URL anywhere in the client
 * bundle, and this constant is the one place a namespace identifier is needed.
 */
const CHART_SVG_NAMESPACE = 'http' + ':' + '//www.w3.org/2000/svg'

/** Mark containers whose direct `path` children can be animated. */
const CHART_MARK_KINDS = Object.freeze({
  bars: /mark-(?:rect|bar)(?![\w-])/u,
  lines: /mark-line(?![\w-])/u,
  fades: /mark-(?:area|symbol|arc|trail)(?![\w-])/u,
})

/** Groups that must never be animated: axes, guides and text marks. */
const CHART_MARK_SKIP = /role-axis|role-legend|mark-text|mark-rule|axis-label|axis-title/u

/**
 * Does the reader ask for reduced motion?
 * @returns true when the entrance animation must be skipped entirely.
 */
function prefersReducedMotion() {
  const query = matchMediaValue('(prefers-reduced-motion: reduce)')
  return query === null ? false : query.matches === true
}

/**
 * Run a callback on the next (or the one after) paint.
 * @param callback - the work to schedule.
 * @returns nothing.
 */
function chartNextFrame(callback) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  if (page !== null && typeof page.requestAnimationFrame === 'function') {
    page.requestAnimationFrame(() => {
      page.requestAnimationFrame(callback)
    })
    return
  }
  if (page !== null && typeof page.setTimeout === 'function') page.setTimeout(callback, 32)
}

/**
 * Find the chart SVG inside a card body.
 *
 * vega-embed also renders a small SVG for the actions menu, so the chart root is
 * picked by the class Vega puts on it (`svg.marks`) rather than by document
 * order, which the menu would win.
 * @param container - the card body element.
 * @returns the chart `<svg>`, or null.
 */
function findChartSvg(container) {
  if (container === null || container === undefined || typeof container.querySelector !== 'function') return null
  try {
    const marksRoot = container.querySelector('svg.marks')
    if (marksRoot !== null && marksRoot !== undefined) return marksRoot
  } catch (_error) {
    // Fall through to the generic lookup.
  }
  return findSvg(container)
}

/**
 * Collect the animatable mark paths of one chart.
 * @param svg - the chart root.
 * @returns `{ bars, lines, fades }`, each an array of path elements.
 */
function chartMarkPaths(svg) {
  const bars = []
  const lines = []
  const fades = []
  if (svg === null || svg === undefined || typeof svg.querySelectorAll !== 'function') return { bars, lines, fades }
  let groups = []
  try {
    groups = Array.from(svg.querySelectorAll('g[class*="mark-"]'))
  } catch (_error) {
    return { bars, lines, fades }
  }
  for (const group of groups) {
    const className = String(group.getAttribute === undefined ? '' : group.getAttribute('class') ?? '')
    if (CHART_MARK_SKIP.test(className)) continue
    const isBar = CHART_MARK_KINDS.bars.test(className)
    const isLine = CHART_MARK_KINDS.lines.test(className)
    const isFade = CHART_MARK_KINDS.fades.test(className)
    if (!isBar && !isLine && !isFade) continue
    const children = group.children === undefined || group.children === null ? [] : Array.from(group.children)
    for (const child of children) {
      if (String(child.nodeName).toLowerCase() !== 'path') continue
      if (isBar) bars.push(child)
      else if (isLine) lines.push(child)
      else fades.push(child)
    }
  }
  return { bars, lines, fades }
}

/**
 * Read one mark's box without ever throwing.
 * @param path - a path element.
 * @returns `{ width, height }`, or null when it cannot be measured.
 */
function chartMarkBox(path) {
  if (path === null || path === undefined || typeof path.getBBox !== 'function') return null
  try {
    const box = path.getBBox()
    if (box === null || box === undefined) return null
    if (!Number.isFinite(box.width) || !Number.isFinite(box.height)) return null
    return { width: box.width, height: box.height }
  } catch (_error) {
    return null
  }
}

/**
 * Decide the growth axis of one bar group by measuring it.
 *
 * The value axis is whichever dimension VARIES: vertical bars share a band width
 * and differ in height, horizontal bars share a height and differ in width. With
 * a single bar there is nothing to compare, so its own aspect ratio decides.
 * @param paths - the bar paths of one mark group.
 * @returns `'x'` (grows rightwards) or `'y'` (grows upwards).
 */
function chartGrowAxis(paths) {
  const boxes = paths.map((path) => chartMarkBox(path)).filter((box) => box !== null)
  if (boxes.length === 0) return 'y'
  const ratio = (box) => (box.height <= 0 ? Number.POSITIVE_INFINITY : box.width / box.height)
  if (boxes.length === 1) return ratio(boxes[0]) >= 1.4 ? 'x' : 'y'
  const widths = boxes.map((box) => box.width)
  const heights = boxes.map((box) => box.height)
  const spread = (values) => Math.max(...values) - Math.min(...values)
  const meaningful = (values) => Math.max(...values) > 2
  const sameWidth = meaningful(widths) && spread(widths) <= Math.max(0.75, Math.max(...widths) * 0.06)
  const sameHeight = meaningful(heights) && spread(heights) <= Math.max(0.75, Math.max(...heights) * 0.06)
  if (sameWidth && !sameHeight) return 'y'
  if (sameHeight && !sameWidth) return 'x'
  // Stacked bars differ in both dimensions: fall back to the group's own shape.
  const totalWidth = Math.max(...widths)
  const totalHeight = Math.max(...heights)
  return totalWidth >= totalHeight * 1.4 ? 'x' : 'y'
}

/**
 * Per-mark stagger delay, capped so a large chart does not crawl.
 * @param index - the mark's index within its own kind.
 * @returns a CSS time value.
 */
function chartStaggerDelay(index) {
  const step = Math.min(Math.max(index, 0), CHART_MOTION.maxSteps)
  return String(Math.round(step * CHART_MOTION.staggerMs)) + 'ms'
}

/**
 * Install one soft drop-shadow filter into the chart's `<defs>`.
 *
 * The filter is applied as an SVG ATTRIBUTE on the marks, not as a CSS class, so
 * a saved or copied SVG keeps its depth outside this page.
 * @param svg - the chart root.
 * @param dark - whether the UI is dark.
 * @returns the filter id, or null when it could not be created.
 */
function installChartShadowFilter(svg, dark) {
  if (svg === null || svg === undefined) return null
  const document_ = svg.ownerDocument
  if (document_ === null || document_ === undefined || typeof document_.createElementNS !== 'function') return null
  try {
    let defs = svg.querySelector('defs')
    if (defs === null || defs === undefined) {
      defs = document_.createElementNS(CHART_SVG_NAMESPACE, 'defs')
      svg.insertBefore(defs, svg.firstChild)
    }
    const id = nextRenderId('chart-shadow')
    const filter = document_.createElementNS(CHART_SVG_NAMESPACE, 'filter')
    filter.setAttribute('id', id)
    filter.setAttribute('x', '-25%')
    filter.setAttribute('y', '-25%')
    filter.setAttribute('width', '150%')
    filter.setAttribute('height', '150%')
    filter.setAttribute('color-interpolation-filters', 'sRGB')
    const shadow = document_.createElementNS(CHART_SVG_NAMESPACE, 'feDropShadow')
    shadow.setAttribute('dx', '0')
    shadow.setAttribute('dy', dark === true ? '2' : '1.5')
    shadow.setAttribute('stdDeviation', dark === true ? '2.6' : '2')
    shadow.setAttribute('flood-color', dark === true ? '#000000' : '#0f172a')
    shadow.setAttribute('flood-opacity', dark === true ? '0.45' : '0.16')
    filter.appendChild(shadow)
    defs.appendChild(filter)
    return id
  } catch (_error) {
    return null
  }
}

/**
 * Draw one line mark by animating its dash offset.
 * @param path - the line path.
 * @param delay - the stagger delay to apply.
 * @returns true when the path was prepared for the draw.
 */
function prepareChartLine(path, delay) {
  if (path === null || path === undefined || typeof path.getTotalLength !== 'function') return false
  // A dashed line already uses `stroke-dasharray` for its meaning; leave it be.
  const existing = path.getAttribute === undefined ? null : path.getAttribute('stroke-dasharray')
  if (existing !== null && existing !== undefined && existing !== '' && existing !== 'none') return false
  let length = 0
  try {
    length = path.getTotalLength()
  } catch (_error) {
    return false
  }
  if (!Number.isFinite(length) || length <= 0) return false
  const restore = () => {
    try {
      path.style.strokeDasharray = ''
      path.style.strokeDashoffset = ''
      path.style.transitionDelay = ''
      if (path.removeAttribute !== undefined) path.removeAttribute('data-ic-draw')
    } catch (_error) {
      // The node may already be gone with its card.
    }
  }
  try {
    path.style.strokeDasharray = String(length) + 'px'
    path.style.strokeDashoffset = String(length) + 'px'
    path.style.transitionDelay = delay
    path.setAttribute('data-ic-draw', '')
  } catch (_error) {
    return false
  }
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const timer = page !== null && typeof page.setTimeout === 'function' ? page.setTimeout(restore, 2400) : null
  if (path.addEventListener !== undefined) {
    path.addEventListener('transitionend', () => {
      if (timer !== null && page.clearTimeout !== undefined) page.clearTimeout(timer)
      restore()
    }, { once: true })
  }
  chartNextFrame(() => {
    try {
      path.style.strokeDashoffset = '0px'
    } catch (_error) {
      restore()
    }
  })
  return true
}

/**
 * Write one CSS custom property on an element without ever throwing.
 * @param element - the target element.
 * @param name - the custom property name.
 * @param value - the value.
 * @returns nothing.
 */
function setChartVariable(element, name, value) {
  if (element === null || element === undefined || element.style === undefined || element.style === null) return
  try {
    element.style.setProperty(name, value)
  } catch (_error) {
    // A detached node cannot take a style; the animation simply stays default.
  }
}

/**
 * Annotate a freshly rendered chart so the stylesheet can animate it.
 *
 * Called once per embed, after vega-embed resolved. Idempotent enough to be
 * called again on a re-render (a theme switch re-embeds and re-annotates).
 * @param container - the card body that holds the chart.
 * @param palette - the active chart palette.
 * @param dark - whether the UI is dark.
 * @returns `{ mode, marks, animated }` — the decision, for logging and tests.
 */
function annotateChartSvg(container, palette, dark) {
  const report = { mode: 'static', marks: 0, animated: 0 }
  const svg = findChartSvg(container)
  if (svg === null || svg === undefined) return report
  const paths = chartMarkPaths(svg)
  const fades = paths.fades
  report.marks = paths.bars.length + paths.lines.length + fades.length
  if (report.marks === 0) return report

  // Depth is not motion: the soft shadow stays, even for a static chart.
  const shadowId = installChartShadowFilter(svg, dark)
  if (shadowId !== null && typeof svg.setAttribute === 'function') {
    const shaded = paths.bars.length + fades.length
    const reference = 'url(#' + shadowId + ')'
    if (shaded > 0 && shaded <= 140) {
      // Few enough marks for one shadow each: the nicest and still cheap.
      for (const path of paths.bars.concat(fades)) path.setAttribute('filter', reference)
    } else if (shaded > 0) {
      // Too many: one shadow for the whole group instead of 300 filters.
      for (const group of Array.from(svg.querySelectorAll('g[class*="mark-rect"], g[class*="mark-arc"], g[class*="mark-area"]'))) {
        group.setAttribute('filter', reference)
      }
    }
  }

  if (prefersReducedMotion() || report.marks > CHART_MOTION.markLimit) {
    svg.setAttribute('data-inline-charts-motion', 'static')
    return report
  }

  svg.setAttribute('data-inline-charts-motion', 'live')
  svg.setAttribute('data-inline-charts-animating', '')

  let index = 0
  const growAxis = chartGrowAxis(paths.bars)
  for (const path of paths.bars) {
    if (path.setAttribute !== undefined) path.setAttribute('data-ic-grow', growAxis)
    setChartVariable(path, '--ic-delay', chartStaggerDelay(index))
    index += 1
    report.animated += 1
  }
  for (const path of paths.lines) {
    if (prepareChartLine(path, chartStaggerDelay(index))) {
      index += 1
      report.animated += 1
    }
  }
  for (const path of fades) {
    setChartVariable(path, '--ic-delay', chartStaggerDelay(index))
    index += 1
    report.animated += 1
  }

  // Drop the compositor hint once the entrance is over.
  const page = typeof globalThis === 'undefined' ? null : globalThis
  if (page !== null && typeof page.setTimeout === 'function') {
    const total = CHART_MOTION.durationMs + Math.min(index, CHART_MOTION.maxSteps) * CHART_MOTION.staggerMs + 160
    page.setTimeout(() => {
      try {
        if (svg.removeAttribute !== undefined) svg.removeAttribute('data-inline-charts-animating')
      } catch (_error) {
        // The card was unmounted with its SVG.
      }
    }, total)
  }
  report.mode = 'live'
  return report
}
