#!/usr/bin/env node
/**
 * build/verify-design-system.mjs — prove the design system survives real charts.
 *
 *   node build/verify-design-system.mjs
 *
 * WHAT IT CHECKS, AND WHY HEADLESS
 *   There is no browser in this environment, so the check runs where the truth
 *   is still observable: `chart-theme.js` is imported as the real module and its
 *   config is pushed through the PINNED vega-lite/vega pair for a set of ordinary
 *   specs. That catches the two failure modes a hand-written config has:
 *
 *     1. a config key vega-lite does not know (it warns and drops it, which is
 *        invisible in the chat but means the design silently does not apply);
 *     2. a config key that compiles but does not reach the rendered SVG
 *        (round caps, rounded bar ends, the arc gap, the dashed grid).
 *
 *   The stylesheet is checked structurally instead: every `--chart-*` token a
 *   rule uses must be defined in the same file, or a typo would render as an
 *   invisible fallback.
 *
 * Exit code 0 = every check passed.
 */

import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const PACKAGE_ROOT = resolve(HERE, '..')
const require = createRequire(join(PACKAGE_ROOT, 'package.json'))

const problems = []
const notes = []

/**
 * Load one engine: CJS when possible, ESM otherwise (vega-lite has top-level await).
 * @param name - package name.
 * @returns the module namespace.
 */
async function loadEngine(name) {
  try {
    return require(name)
  } catch {
    return await import(pathToFileURL(require.resolve(name)).href)
  }
}

const vegaLite = await loadEngine('vega-lite')
const vega = await loadEngine('vega')

// `client/chart-theme.js` is an ESM FRAGMENT: the browser build concatenates the
// client sources into one factory scope, so the file declares no imports and no
// exports. It is loaded here the same way the build treats it — as source that
// shares one scope — and asked for the members this check needs.
const themeSource = readFileSync(join(PACKAGE_ROOT, 'client', 'chart-theme.js'), 'utf8')
const theme = new Function(
  themeSource + '\nreturn { readChartPalette, chartSeriesRange, chartThemeCssVariables, mermaidInitializeOptions, vegaEmbedOptions, CHART_MOTION };\n',
)()

/** The ordinary specs a chat answer actually contains. */
const SPECS = {
  bar: {
    data: { values: [{ k: 'A', v: 12 }, { k: 'B', v: 19 }, { k: 'C', v: 7 }] },
    mark: 'bar',
    encoding: { x: { field: 'k', type: 'nominal' }, y: { field: 'v', type: 'quantitative' } },
  },
  barGrouped: {
    data: { values: [{ k: 'A', s: 'x', v: 12 }, { k: 'A', s: 'y', v: 8 }, { k: 'B', s: 'x', v: 19 }, { k: 'B', s: 'y', v: 11 }] },
    mark: 'bar',
    encoding: { x: { field: 'k', type: 'nominal' }, y: { field: 'v', type: 'quantitative' }, xOffset: { field: 's' }, color: { field: 's', type: 'nominal' } },
  },
  barHorizontal: {
    data: { values: [{ k: 'A', v: 12 }, { k: 'B', v: 19 }] },
    mark: 'bar',
    encoding: { y: { field: 'k', type: 'nominal' }, x: { field: 'v', type: 'quantitative' } },
  },
  linePoint: {
    data: { values: [{ t: 1, v: 3 }, { t: 2, v: 8 }, { t: 3, v: 5 }, { t: 4, v: 9 }] },
    mark: { type: 'line', point: true },
    encoding: { x: { field: 't', type: 'quantitative' }, y: { field: 'v', type: 'quantitative' } },
  },
  area: {
    data: { values: [{ t: 1, v: 3 }, { t: 2, v: 8 }, { t: 3, v: 5 }] },
    mark: { type: 'area', line: true },
    encoding: { x: { field: 't', type: 'quantitative' }, y: { field: 'v', type: 'quantitative' } },
  },
  arc: {
    data: { values: [{ k: 'A', v: 12 }, { k: 'B', v: 7 }, { k: 'C', v: 4 }, { k: 'D', v: 3 }] },
    mark: { type: 'arc', innerRadius: 40 },
    encoding: { theta: { field: 'v', type: 'quantitative' }, color: { field: 'k', type: 'nominal' } },
  },
  heatmap: {
    data: { values: [{ x: 'A', y: 'p', v: 1 }, { x: 'B', y: 'p', v: 4 }, { x: 'A', y: 'q', v: 3 }, { x: 'B', y: 'q', v: 2 }] },
    mark: 'rect',
    encoding: {
      x: { field: 'x', type: 'nominal' },
      y: { field: 'y', type: 'nominal' },
      color: { field: 'v', type: 'quantitative' },
    },
  },
  tick: {
    data: { values: [{ g: 'A', v: 3 }, { g: 'A', v: 6 }, { g: 'B', v: 4 }] },
    mark: 'tick',
    encoding: { x: { field: 'v', type: 'quantitative' }, y: { field: 'g', type: 'nominal' } },
  },
}

/**
 * Render one spec through the real config and collect what the SVG shows.
 * @param spec - the Vega-Lite spec.
 * @param options - the vega-embed options built by `chart-theme.js`.
 * @returns `{ svg, compiled, warnings }`.
 */
async function renderCase(spec, options) {
  const warnings = []
  const originalWarn = console.warn
  console.warn = (...args) => warnings.push(args.join(' '))
  let compiled
  try {
    compiled = vegaLite.compile({ ...spec, config: options.config }).spec
  } finally {
    console.warn = originalWarn
  }
  const view = new vega.View(vega.parse(compiled), { renderer: 'none' })
  await view.runAsync()
  const svg = await view.toSVG()
  view.finalize()
  return { svg, compiled, warnings }
}

for (const dark of [false, true]) {
  const palette = theme.readChartPalette(dark)
  const options = theme.vegaEmbedOptions(palette, dark)
  const label = dark ? 'dark' : 'light'

  for (const [name, spec] of Object.entries(SPECS)) {
    let rendered
    try {
      rendered = await renderCase(spec, options)
    } catch (error) {
      problems.push(`${label}/${name}: render threw: ${error.message}`)
      continue
    }
    if (rendered.warnings.length > 0) {
      // A dropped config key is a silent design regression: fail on it.
      problems.push(`${label}/${name}: vega-lite warned: ${rendered.warnings.join(' | ')}`)
    }
    if (name.startsWith('bar')) {
      // Vega-Lite 6.5.0 rounds a bar by CLIPPING its group to a rounded
      // rectangle: the bar's own `d` stays square and the rounding lives in a
      // `<clipPath>`. Checking the bar path for arcs would therefore always
      // fail; the rounded clip is the observable truth.
      const clips = [...rendered.svg.matchAll(/<clipPath[\s\S]*?<\/clipPath>/gu)].map((match) => match[0])
      if (!clips.some((clip) => /d="[^"]*[CQ]/u.test(clip))) {
        problems.push(`${label}/${name}: no rounded clip path — the bar corners are still square`)
      }
    }
    if (name === 'linePoint') {
      if (!rendered.svg.includes('stroke-linecap="round"')) problems.push(`${label}/${name}: line cap is not round`)
      if (!/d="[^"]*C/u.test(rendered.svg)) problems.push(`${label}/${name}: the line is not interpolated (no curve commands)`)
    }
    if (name === 'arc') {
      // The arc gap and corner radius travel through the compiled Vega
      // `config.style.arc` (Vega-Lite gives arc marks that style name), and land
      // in the geometry: every slice gains rounded corners of that radius.
      const compiledArcStyle = rendered.compiled.config?.style?.arc
      const radius = compiledArcStyle?.cornerRadius
      if (!(typeof radius === 'number' && radius > 0)) {
        problems.push(`${label}/${name}: the arc corner radius never reached the compiled style config`)
      } else if (!rendered.svg.includes('A' + String(radius) + ',' + String(radius))) {
        problems.push(`${label}/${name}: no rounded arc corner of radius ${radius} in the SVG`)
      }
      if (!(typeof compiledArcStyle?.padAngle === 'number' && compiledArcStyle.padAngle > 0)) {
        problems.push(`${label}/${name}: the arc gap (padAngle) never reached the compiled style config`)
      }
    }
    if (name === 'bar' || name === 'linePoint' || name === 'tick') {
      // The first categorical colour must be the palette accent, not a default.
      if (!rendered.svg.includes(palette.accent)) problems.push(`${label}/${name}: the accent ${palette.accent} never reached the SVG`)
    }
  }

  // The quiet plot frame: a dashed grid and no domain line.
  const { svg } = await renderCase(SPECS.bar, options)
  if (!svg.includes('stroke-dasharray="3,3"')) problems.push(`${label}: the grid dash [3,3] did not reach the SVG`)
  if (/stroke="[^"]*"\s+stroke-width="1"\s+d="M0\.5,0V/u.test(svg)) problems.push(`${label}: an axis domain line is still drawn`)
  if (/<rect[^>]*fill="#ffffff"/u.test(svg)) problems.push(`${label}: a painted white background reached the SVG`)
}

/* ---------------------------------------------------------------- *
 * The stylesheet, structurally
 * ---------------------------------------------------------------- */

const cssPath = join(PACKAGE_ROOT, 'client', 'chart.css')
const css = readFileSync(cssPath, 'utf8')

const braces = (text, open, close) => {
  let depth = 0
  for (const character of text) {
    if (character === open) depth += 1
    if (character === close) depth -= 1
    if (depth < 0) return depth
  }
  return depth
}
if (braces(css, '{', '}') !== 0) problems.push('chart.css: unbalanced braces')
if (braces(css, '(', ')') !== 0) problems.push('chart.css: unbalanced parentheses')
if (/@inline-charts:css/u.test(css)) problems.push('chart.css: it still carries the build marker text')

const defined = new Set([...css.matchAll(/(--chart-[\w-]+)\s*:/gu)].map((match) => match[1]))
const used = new Set([...css.matchAll(/var\((--chart-[\w-]+)/gu)].map((match) => match[1]))
const undefinedTokens = [...used].filter((token) => !defined.has(token))
if (undefinedTokens.length > 0) problems.push(`chart.css: used but never defined: ${undefinedTokens.join(', ')}`)
notes.push(`chart.css: ${defined.size} tokens defined, ${used.size} used, ${css.split('\n').length} lines`)

const themeCss = theme.mermaidInitializeOptions(theme.readChartPalette(true), 'dark').themeCSS
if (braces(themeCss, '{', '}') !== 0) problems.push('themeCSS: unbalanced braces')
for (const needle of ['rx:', 'stroke-linecap: round', 'drop-shadow(', 'prefers-reduced-motion']) {
  if (!themeCss.includes(needle)) problems.push(`themeCSS: ${needle} is missing`)
}
notes.push('themeCSS: ' + String(themeCss.split('\n').length) + ' lines for the Mermaid engine')

/* ---------------------------------------------------------------- *
 * Report
 * ---------------------------------------------------------------- */

for (const note of notes) console.log(`note  ${note}`)
console.log(`checked ${Object.keys(SPECS).length} specs x 2 themes, chart.css and themeCSS`)
if (problems.length > 0) {
  console.error('\nFAILED:')
  for (const problem of problems) console.error(` - ${problem}`)
  process.exit(1)
}
console.log('design system verified.')
