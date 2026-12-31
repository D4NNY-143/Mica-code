/**
 * Self-contained HTML documents for `serve_mermaid` and `serve_vega`.
 *
 * Every document is ONE file written to disk and opened offline: the vendor
 * browser bundle is inlined as text, the diagram source or Vega spec is inlined
 * as an escaped JSON string literal, and all interaction (zoom/pan, theme
 * switch, SVG/PNG export, vega-embed actions) is implemented here. No `src=`,
 * no `href=`, no CDN, no network at runtime.
 *
 * This module is pure string building. It reads nothing from disk and touches no
 * process state; `index.js` reads `vendor/mermaid.iife.js` / `vendor/vega.iife.js`
 * as opaque text and passes the text in.
 *
 * @module inline-charts/chart-html
 */

/**
 * SVG XML namespace identifier. It is a stable identifier, never dereferenced by
 * a browser, and it is the only absolute URL that appears in the generated page.
 * It is required to save a standalone `.svg` file that opens outside the page.
 */
export const SVG_NAMESPACE = 'http://www.w3.org/2000/svg'

/** Characters that must never survive verbatim inside an inline `<script>`. */
const SCRIPT_UNSAFE = /<\/script/gi

/**
 * Serialize one JSON value for an inline `<script>` block.
 *
 * `<`, `>`, `&` and the JavaScript line separators U+2028/U+2029 are escaped as
 * `\uXXXX`, so the produced text is valid JavaScript inside a string literal and
 * can never terminate the surrounding `<script>` element or start new markup.
 * @param value - lossless JSON value to embed.
 * @returns a JavaScript expression evaluating to the same value.
 */
export function escapeForInlineScript(value) {
  return JSON.stringify(value)
    .replace(/</g, '\\u003c')
    .replace(/>/g, '\\u003e')
    .replace(/&/g, '\\u0026')
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029')
}

/**
 * Make opaque vendor JavaScript safe to inline.
 *
 * Only the `</script` sequence can end the element early. Replacing it with
 * `<\/script` keeps the same string/regex value in JavaScript source (`\/` is an
 * escaped solidus) while the HTML parser no longer sees a closing tag.
 * @param source - vendor bundle text (read from `vendor/*.iife.js`).
 * @returns text safe to place inside an inline `<script>` element.
 */
export function inlineScriptText(source) {
  return String(source).replace(SCRIPT_UNSAFE, '<\\/script')
}

/**
 * Escape text for an HTML text node or a double-quoted attribute value.
 * @param text - arbitrary text.
 * @returns HTML-escaped text.
 */
function escapeHtml(text) {
  return String(text)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

/**
 * Page styling: light by default, dark via `prefers-color-scheme` and via the
 * explicit `data-theme` attribute set by the theme toggle.
 * No `url(...)`, no web font, no external stylesheet.
 */
const STYLE = `
:root {
  color-scheme: light dark;
  --ic-bg: #ffffff;
  --ic-fg: #1f2328;
  --ic-muted: #57606a;
  --ic-border: #d0d7de;
  --ic-panel: #f6f8fa;
  --ic-accent: #0969da;
}
[data-theme="dark"] {
  --ic-bg: #0d1117;
  --ic-fg: #e6edf3;
  --ic-muted: #9198a1;
  --ic-border: #30363d;
  --ic-panel: #161b22;
  --ic-accent: #4493f8;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --ic-bg: #0d1117;
    --ic-fg: #e6edf3;
    --ic-muted: #9198a1;
    --ic-border: #30363d;
    --ic-panel: #161b22;
    --ic-accent: #4493f8;
  }
}
* { box-sizing: border-box; }
html, body { height: 100%; }
body {
  margin: 0;
  display: flex;
  flex-direction: column;
  background: var(--ic-bg);
  color: var(--ic-fg);
  font: 14px/1.5 ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
}
.ic-toolbar {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  align-items: center;
  justify-content: space-between;
  padding: 10px 14px;
  border-bottom: 1px solid var(--ic-border);
  background: var(--ic-panel);
}
.ic-title { margin: 0; font-size: 15px; font-weight: 600; }
.ic-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.ic-btn {
  font: inherit;
  color: var(--ic-fg);
  background: var(--ic-bg);
  border: 1px solid var(--ic-border);
  border-radius: 6px;
  padding: 4px 10px;
  cursor: pointer;
}
.ic-btn:hover { border-color: var(--ic-accent); color: var(--ic-accent); }
.ic-stage {
  position: relative;
  flex: 1 1 auto;
  min-height: 320px;
  overflow: hidden;
  cursor: grab;
  touch-action: none;
}
.ic-stage[data-dragging="true"] { cursor: grabbing; }
.ic-canvas {
  position: absolute;
  top: 0;
  left: 0;
  transform-origin: 0 0;
  padding: 24px;
}
.ic-canvas svg { max-width: none; height: auto; }
.ic-status { padding: 8px 14px; color: var(--ic-muted); font-size: 12px; }
.ic-error {
  margin: 0 14px 12px;
  padding: 10px 12px;
  border: 1px solid #cf222e;
  border-radius: 6px;
  background: color-mix(in srgb, #cf222e 10%, transparent);
  color: inherit;
  white-space: pre-wrap;
}
.ic-error pre { margin: 8px 0 0; overflow: auto; max-height: 40vh; }
`

/**
 * Body markup shared by both pages: toolbar with theme/reset/export buttons, a
 * pannable stage, and a status line. The diagram itself is injected into
 * `#ic-canvas` by the bootstrap script.
 * @param title - already escaped page title.
 * @returns body markup.
 */
function bodyMarkup(title) {
  return [
    '<header class="ic-toolbar">',
    `<h1 class="ic-title">${title}</h1>`,
    '<div class="ic-actions">',
    '<button type="button" class="ic-btn" id="ic-theme" aria-pressed="false">Toggle theme</button>',
    '<button type="button" class="ic-btn" id="ic-reset">Reset view</button>',
    '<button type="button" class="ic-btn" id="ic-svg">Save SVG</button>',
    '<button type="button" class="ic-btn" id="ic-png">Save PNG</button>',
    '</div>',
    '</header>',
    '<main class="ic-stage" id="ic-stage"><div class="ic-canvas" id="ic-canvas"></div></main>',
    '<div class="ic-status" id="ic-status" role="status"></div>',
  ].join('')
}

/**
 * Shared bootstrap: theme state, zoom/pan, and SVG/PNG export.
 *
 * Deliberately dependency-free (no `//` line comments, no `url(...)`, no
 * network API) so the generated page stays provably offline.
 * @returns JavaScript source for the interaction layer.
 */
function interactionScript() {
  return `
(function () {
  'use strict'
  var SVG_NS = ${JSON.stringify(SVG_NAMESPACE)}
  var stage = document.getElementById('ic-stage')
  var canvas = document.getElementById('ic-canvas')
  var status = document.getElementById('ic-status')
  var view = { scale: 1, x: 0, y: 0 }

  function applyView() {
    canvas.style.transform = 'translate(' + view.x + 'px,' + view.y + 'px) scale(' + view.scale + ')'
  }
  function setStatus(text) { status.textContent = text }
  function uiTheme() { return document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light' }
  function setTheme(theme) {
    document.documentElement.setAttribute('data-theme', theme)
    var button = document.getElementById('ic-theme')
    button.setAttribute('aria-pressed', theme === 'dark' ? 'true' : 'false')
  }
  setTheme(uiTheme())

  document.getElementById('ic-theme').addEventListener('click', function () {
    setTheme(uiTheme() === 'dark' ? 'light' : 'dark')
    if (typeof window.__DSH_INLINE_CHARTS_RERENDER__ === 'function') window.__DSH_INLINE_CHARTS_RERENDER__()
  })
  document.getElementById('ic-reset').addEventListener('click', function () {
    view = { scale: 1, x: 0, y: 0 }
    applyView()
    setStatus('View reset.')
  })

  stage.addEventListener('wheel', function (event) {
    event.preventDefault()
    var factor = event.deltaY < 0 ? 1.1 : 1 / 1.1
    var next = Math.min(12, Math.max(0.1, view.scale * factor))
    var rect = stage.getBoundingClientRect()
    var px = event.clientX - rect.left
    var py = event.clientY - rect.top
    view.x = px - (px - view.x) * (next / view.scale)
    view.y = py - (py - view.y) * (next / view.scale)
    view.scale = next
    applyView()
  }, { passive: false })

  var dragging = null
  stage.addEventListener('pointerdown', function (event) {
    dragging = { x: event.clientX, y: event.clientY, vx: view.x, vy: view.y }
    stage.setAttribute('data-dragging', 'true')
    stage.setPointerCapture(event.pointerId)
  })
  stage.addEventListener('pointermove', function (event) {
    if (dragging === null) return
    view.x = dragging.vx + (event.clientX - dragging.x)
    view.y = dragging.vy + (event.clientY - dragging.y)
    applyView()
  })
  function endDrag(event) {
    if (dragging === null) return
    dragging = null
    stage.setAttribute('data-dragging', 'false')
    if (stage.hasPointerCapture(event.pointerId)) stage.releasePointerCapture(event.pointerId)
  }
  stage.addEventListener('pointerup', endDrag)
  stage.addEventListener('pointercancel', endDrag)

  function currentSvg() { return canvas.querySelector('svg') }
  function svgText() {
    var svg = currentSvg()
    if (svg === null) return null
    var clone = svg.cloneNode(true)
    if (!clone.getAttribute('xmlns')) clone.setAttribute('xmlns', SVG_NS)
    if (!clone.getAttribute('width') && clone.viewBox && clone.viewBox.baseVal.width > 0) {
      clone.setAttribute('width', String(clone.viewBox.baseVal.width))
      clone.setAttribute('height', String(clone.viewBox.baseVal.height))
    }
    return new XMLSerializer().serializeToString(clone)
  }
  function download(blob, name) {
    var link = document.createElement('a')
    link.download = name
    link.rel = 'noopener'
    link.href = URL.createObjectURL(blob)
    link.click()
    setTimeout(function () { URL.revokeObjectURL(link.href) }, 10000)
  }
  function downloadSvg() {
    var text = svgText()
    if (text === null) { setStatus('Nothing to export yet.'); return }
    download(new Blob([text], { type: 'image/svg+xml;charset=utf-8' }), 'chart.svg')
  }
  function downloadPng() {
    var text = svgText()
    if (text === null) { setStatus('Nothing to export yet.'); return }
    var svg = currentSvg()
    var box = svg.viewBox && svg.viewBox.baseVal.width > 0
      ? { width: svg.viewBox.baseVal.width, height: svg.viewBox.baseVal.height }
      : { width: svg.clientWidth || 800, height: svg.clientHeight || 600 }
    var scale = 2
    var image = new Image()
    image.onload = function () {
      var surface = document.createElement('canvas')
      surface.width = Math.max(1, Math.round(box.width * scale))
      surface.height = Math.max(1, Math.round(box.height * scale))
      var context = surface.getContext('2d')
      context.fillStyle = uiTheme() === 'dark' ? '#0d1117' : '#ffffff'
      context.fillRect(0, 0, surface.width, surface.height)
      context.drawImage(image, 0, 0, surface.width, surface.height)
      surface.toBlob(function (blob) {
        if (blob === null) { setStatus('PNG export failed.'); return }
        download(blob, 'chart.png')
      }, 'image/png')
    }
    image.onerror = function () { setStatus('PNG export failed: the SVG could not be rasterized.') }
    image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(text)
  }
  document.getElementById('ic-svg').addEventListener('click', downloadSvg)
  document.getElementById('ic-png').addEventListener('click', downloadPng)

  window.__DSH_INLINE_CHARTS_UI__ = {
    canvas: canvas,
    setStatus: setStatus,
    uiTheme: uiTheme,
    applyView: applyView
  }
  setStatus('Ready. Scroll to zoom, drag to pan.')
})()
`
}

/**
 * Bootstrap for a Mermaid page: render the embedded source, re-render on theme
 * switch, and show a readable error panel (message plus source) when
 * `mermaid.parse` rejects the diagram.
 * @param code - validated Mermaid source.
 * @param theme - initial Mermaid theme (`default` follows the UI theme).
 * @returns JavaScript source.
 */
function mermaidBootstrap(code, theme) {
  return `
(function () {
  'use strict'
  var code = ${escapeForInlineScript(code)}
  var initialTheme = ${escapeForInlineScript(theme)}
  var vendor = globalThis.__DSH_INLINE_CHARTS__ || {}
  var mermaid = vendor.mermaid
  var ui = window.__DSH_INLINE_CHARTS_UI__
  var nonce = 0

  function currentTheme() {
    if (initialTheme !== 'default') return initialTheme
    return ui.uiTheme() === 'dark' ? 'dark' : 'default'
  }
  function showError(error) {
    var box = document.createElement('div')
    box.className = 'ic-error'
    box.textContent = 'Mermaid could not render this diagram: ' + (error && error.message ? error.message : String(error))
    var pre = document.createElement('pre')
    pre.textContent = code
    box.appendChild(pre)
    ui.canvas.innerHTML = ''
    ui.canvas.appendChild(box)
    ui.setStatus('Render failed.')
  }
  async function render() {
    if (!mermaid) { showError(new Error('the inlined Mermaid bundle did not expose globalThis.__DSH_INLINE_CHARTS__.mermaid')); return }
    try {
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: 'strict',
        htmlLabels: false,
        theme: currentTheme(),
        fontFamily: 'inherit'
      })
      await mermaid.parse(code)
      nonce += 1
      var result = await mermaid.render('ic-diagram-' + nonce, code)
      ui.canvas.innerHTML = result.svg
      ui.applyView()
      ui.setStatus('Rendered with Mermaid ' + (vendor.mermaidVersion ? vendor.mermaidVersion : mermaid.version ? mermaid.version : 'unknown') + '.')
    } catch (error) {
      showError(error)
    }
  }
  window.__DSH_INLINE_CHARTS_RERENDER__ = render
  render()
})()
`
}

/**
 * Bootstrap for a Vega/Vega-Lite page: embed through `vega-embed` (tooltips,
 * interaction, actions menu) and fall back to a plain `vega.View` when the
 * inlined bundle does not expose vega-embed.
 * @param spec - validated Vega or Vega-Lite spec (normalized object).
 * @param specFormat - `vega` or `vega-lite`.
 * @returns JavaScript source.
 */
function vegaBootstrap(spec, specFormat) {
  return `
(function () {
  'use strict'
  var spec = ${escapeForInlineScript(spec)}
  var specFormat = ${escapeForInlineScript(specFormat)}
  var vendor = globalThis.__DSH_INLINE_CHARTS__ || {}
  var bundle = vendor.vega || {}
  var ui = window.__DSH_INLINE_CHARTS_UI__

  function darkConfig() {
    return {
      background: 'transparent',
      axis: { labelColor: '#e6edf3', titleColor: '#e6edf3', domainColor: '#30363d', gridColor: '#30363d', tickColor: '#30363d' },
      legend: { labelColor: '#e6edf3', titleColor: '#e6edf3' },
      title: { color: '#e6edf3' },
      style: { 'guide-label': { fill: '#e6edf3' }, 'guide-title': { fill: '#e6edf3' } }
    }
  }
  function lightConfig() {
    return { background: 'transparent' }
  }
  function showError(error) {
    var box = document.createElement('div')
    box.className = 'ic-error'
    box.textContent = 'Vega could not render this chart: ' + (error && error.message ? error.message : String(error))
    var pre = document.createElement('pre')
    pre.textContent = JSON.stringify(spec, null, 2)
    box.appendChild(pre)
    ui.canvas.innerHTML = ''
    ui.canvas.appendChild(box)
    ui.setStatus('Render failed.')
  }
  async function render() {
    var config = ui.uiTheme() === 'dark' ? darkConfig() : lightConfig()
    ui.canvas.innerHTML = ''
    try {
      if (typeof bundle.vegaEmbed === 'function') {
        var result = await bundle.vegaEmbed(ui.canvas, spec, {
          renderer: 'svg',
          actions: true,
          tooltip: true,
          hover: true,
          ast: false,
          config: config
        })
        ui.applyView()
        var embedVersion = bundle.version && bundle.version.vegaEmbed ? bundle.version.vegaEmbed : 'unknown'
        ui.setStatus('Rendered with vega-embed ' + embedVersion + '.')
        return
      }
      if (!bundle.vega || !bundle.vegaLite) throw new Error('the inlined Vega bundle did not expose vega and vegaLite')
      var compiled = specFormat === 'vega-lite' ? bundle.vegaLite.compile(spec).spec : spec
      var runtime = bundle.vega.parse(compiled)
      var view = new bundle.vega.View(runtime, { renderer: 'svg', hover: true, config: config })
      view.initialize(ui.canvas)
      await view.runAsync()
      ui.applyView()
      var vegaVersion = bundle.version && bundle.version.vega ? bundle.version.vega : bundle.vega.version ? bundle.vega.version : 'unknown'
      ui.setStatus('Rendered with Vega ' + vegaVersion + '.')
    } catch (error) {
      showError(error)
    }
  }
  window.__DSH_INLINE_CHARTS_RERENDER__ = render
  render()
})()
`
}

/**
 * Assemble one complete document.
 * @param options.title - page title (escaped here).
 * @param options.banner - provenance comment placed after `<head>` (escaped here).
 * @param options.vendorScript - opaque vendor bundle text, inlined verbatim (modulo `</script`).
 * @param options.bootstrap - page bootstrap JavaScript source.
 * @returns complete HTML document text.
 */
function buildDocument(options) {
  const title = escapeHtml(options.title)
  return [
    '<!doctype html>',
    '<html lang="en" data-theme="light">',
    '<head>',
    '<!-- inline-charts: ' + escapeHtml(options.banner) + ' (offline, self-contained) -->',
    '<meta charset="utf-8">',
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<meta name="generator" content="inline-charts">',
    `<title>${title}</title>`,
    `<style>${STYLE}</style>`,
    '</head>',
    '<body>',
    bodyMarkup(title),
    `<script>${inlineScriptText(options.vendorScript)}</script>`,
    `<script>${interactionScript()}</script>`,
    `<script>${options.bootstrap}</script>`,
    '</body>',
    '</html>',
    '',
  ].join('\n')
}

/**
 * Build the self-contained Mermaid page.
 * @param options.title - page title and file basename basis.
 * @param options.code - validated Mermaid source.
 * @param options.theme - initial Mermaid theme.
 * @param options.mermaidVersion - version recorded in the provenance comment.
 * @param options.vendorScript - text of `vendor/mermaid.iife.js`.
 * @returns complete HTML document.
 */
export function buildMermaidPage(options) {
  return buildDocument({
    title: options.title,
    banner: `mermaid ${options.mermaidVersion}`,
    vendorScript: options.vendorScript,
    bootstrap: mermaidBootstrap(options.code, options.theme),
  })
}

/**
 * Build the self-contained Vega/Vega-Lite page.
 * @param options.title - page title and file basename basis.
 * @param options.spec - validated, normalized Vega or Vega-Lite spec.
 * @param options.specFormat - `vega` or `vega-lite`.
 * @param options.versions - `{ vega, vegaLite, vegaEmbed }` version strings for the banner.
 * @param options.vendorScript - text of `vendor/vega.iife.js`.
 * @returns complete HTML document.
 */
export function buildVegaPage(options) {
  return buildDocument({
    title: options.title,
    banner: `vega ${options.versions.vega}, vega-lite ${options.versions.vegaLite}, vega-embed ${options.versions.vegaEmbed}`,
    vendorScript: options.vendorScript,
    bootstrap: vegaBootstrap(options.spec, options.specFormat),
  })
}
