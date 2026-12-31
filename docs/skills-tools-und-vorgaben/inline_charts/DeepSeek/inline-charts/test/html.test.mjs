/**
 * HTML generation, offline proof, and "no process, no port" proof.
 *
 * The offline proof distinguishes the plugin-authored document from the opaque
 * vendor bundle: the markup and the bootstrap scripts written by this package
 * must reference nothing, while the inlined vendor bundle is third-party text
 * that may legitimately contain URLs in comments (asserted only for absence of
 * `<script src`).
 *
 * Run with the bundled Node:
 *   node --test test/
 *
 * @module test/html.test
 */
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, describe, it } from 'node:test'
import { buildMermaidPage, buildVegaPage, escapeForInlineScript, inlineScriptText, SVG_NAMESPACE } from '../lib/chart-html.js'
import { collectTools, makeExec, readFixture, vendorPath } from './helpers/harness.mjs'

const require = createRequire(import.meta.url)
const vendors = {
  mermaid: readVendorText('mermaid.iife.js'),
  vega: readVendorText('vega.iife.js'),
}
const vendorSkip = vendors.mermaid === null || vendors.vega === null
  ? 'vendor bundles not built yet'
  : false

/**
 * Read a vendor bundle, or null when it does not exist yet.
 * @param fileName - bundle file name.
 * @returns bundle text or null.
 */
function readVendorText(fileName) {
  try {
    return readFileSync(vendorPath(fileName), 'utf8')
  } catch {
    return null
  }
}

/** Marker substituted for the vendor bundle in template-only assertions. */
const VENDOR_MARKER = '/* vendor-bundle-placeholder */'

const temporaryDirectories = []
after(() => {
  for (const directory of temporaryDirectories) rmSync(directory, { recursive: true, force: true })
})

/**
 * Create a throwaway directory that is removed after the suite.
 * @returns absolute directory path.
 */
function makeTemporaryDirectory() {
  const directory = mkdtempSync(path.join(tmpdir(), 'inline-charts-html-'))
  temporaryDirectories.push(directory)
  return directory
}

/**
 * Split a document into markup and inline script bodies.
 * @param html - complete document.
 * @returns `{ markup, scripts }`.
 */
function splitDocument(html) {
  const scripts = []
  let markup = ''
  let cursor = 0
  while (cursor < html.length) {
    const open = html.indexOf('<script>', cursor)
    if (open === -1) {
      markup += html.slice(cursor)
      break
    }
    markup += html.slice(cursor, open)
    const close = html.indexOf('</script>', open)
    assert.notEqual(close, -1, 'every inline script must be closed')
    scripts.push(html.slice(open + '<script>'.length, close))
    markup += '<script></script>'
    cursor = close + '</script>'.length
  }
  return { markup, scripts }
}

/**
 * Assert that plugin-authored text references nothing.
 * @param text - markup or bootstrap source written by this package.
 * @param label - assertion label.
 */
function assertOffline(text, label) {
  assert.doesNotMatch(text, /https:\/\//u, `${label} must not contain an https URL`)
  const httpMatches = text.match(/http:\/\//gu) ?? []
  assert.ok(httpMatches.length <= 1, `${label} may only contain the SVG namespace identifier, found ${httpMatches.length} http references`)
  if (httpMatches.length === 1) {
    assert.ok(text.includes(SVG_NAMESPACE), `${label} must contain the SVG namespace identifier where it mentions http`)
  }
  assert.doesNotMatch(text, /(^|\s)(href|src)\s*=/iu, `${label} must not set an href/src attribute`)
  assert.doesNotMatch(text, /<\s*(link|img|iframe|object|embed|video|audio|source)\b/iu, `${label} must not contain an external media element`)
  assert.doesNotMatch(text, /<script\s+[^>]*src/iu, `${label} must not load a script by URL`)
  assert.doesNotMatch(text, /(?<![A-Za-z0-9_])url\s*\(|@import/iu, `${label} must not use CSS imports or url()`)
  assert.doesNotMatch(text, /fetch\s*\(|XMLHttpRequest|navigator\.sendBeacon|WebSocket|import\s*\(/u, `${label} must not use a network API`)
}

// ---------------------------------------------------------------------------
// escaping
// ---------------------------------------------------------------------------

describe('inline script escaping', () => {
  it('escapes every character that could break out of an inline script', () => {
    const value = { text: '</script><script>alert(1)</script>', amp: 'a&b', line: '\u2028\u2029' }
    const encoded = escapeForInlineScript(value)
    assert.doesNotMatch(encoded, /<\/script|<script|&/u)
    assert.ok(encoded.includes('\\u003c'))
    assert.ok(encoded.includes('\\u003e'))
    assert.ok(encoded.includes('\\u0026'))
    assert.ok(encoded.includes('\\u2028'))
    assert.ok(encoded.includes('\\u2029'))
    assert.deepEqual(JSON.parse(encoded), value)
  })

  it('neutralizes a closing script tag inside opaque vendor text', () => {
    const source = 'var a = "</script>"; /* </script */'
    const safe = inlineScriptText(source)
    assert.doesNotMatch(safe, /<\/script/u)
    assert.ok(safe.includes('<\\/script'))
    const html = `<!doctype html><html><body><script>${safe}</script></body></html>`
    assert.equal((html.match(/<\/script>/gu) ?? []).length, 1)
  })
})

// ---------------------------------------------------------------------------
// template (vendor bundle excluded)
// ---------------------------------------------------------------------------

describe('generated documents', () => {
  const hostileCode = 'flowchart TD\n  A["</script><script>alert(1)</script> & more"] --> B\n'
  const mermaidTemplate = buildMermaidPage({ title: 'Template', code: hostileCode, theme: 'dark', mermaidVersion: '12.3.0', vendorScript: VENDOR_MARKER })
  const vegaTemplate = buildVegaPage({
    title: 'Template',
    spec: JSON.parse(readFixture('vega/bar.json')),
    specFormat: 'vega-lite',
    versions: { vega: '6.4.0', vegaLite: '6.5.0', vegaEmbed: '7.3.0' },
    vendorScript: VENDOR_MARKER,
  })

  it('builds a complete document with one inline placeholder script', () => {
    for (const html of [mermaidTemplate, vegaTemplate]) {
      assert.match(html, /^<!doctype html>/u)
      assert.ok(html.trimEnd().endsWith('</html>'))
      assert.ok(html.includes('<meta charset="utf-8">'))
      assert.ok(html.includes(VENDOR_MARKER))
      assert.equal(splitDocument(html).scripts.length, 3)
    }
  })

  it('keeps the plugin-authored template free of any external reference', () => {
    const { markup, scripts } = splitDocument(mermaidTemplate)
    const pluginScripts = scripts.filter(script => !script.includes(VENDOR_MARKER))
    assert.equal(pluginScripts.length, 2)
    assertOffline(markup, 'markup')
    for (const script of pluginScripts) assertOffline(script, 'bootstrap')
    const namespaceUses = (markup + pluginScripts.join('')).match(/http:\/\/www\.w3\.org\/2000\/svg/gu) ?? []
    assert.equal(namespaceUses.length, 1)
    assert.equal((markup + pluginScripts.join('')).includes('http://'), true)
  })

  it('embeds the diagram source as an escaped JSON literal, never as markup', () => {
    const { scripts } = splitDocument(mermaidTemplate)
    const bootstrap = scripts.find(script => script.includes('initialTheme'))
    assert.ok(bootstrap)
    assert.ok(bootstrap.includes('\\u003c/script\\u003e'))
    assert.doesNotMatch(bootstrap, /<\/script><script>/u)
    assert.ok(bootstrap.includes('\\u0026 more'))
    assert.deepEqual(JSON.parse(bootstrap.match(/var code = (.*)/u)[1]), hostileCode)
  })

  it('embeds the Vega spec as an escaped JSON literal', () => {
    const { scripts } = splitDocument(vegaTemplate)
    const bootstrap = scripts.find(script => script.includes('specFormat'))
    assert.ok(bootstrap)
    const spec = JSON.parse(bootstrap.match(/var spec = (.*)/u)[1])
    assert.equal(spec.mark, 'bar')
    assert.equal(spec.data.values.length, 4)
  })

  it('includes zoom/pan, theme switch, export and embed actions', () => {
    for (const html of [mermaidTemplate, vegaTemplate]) {
      assert.ok(html.includes('ic-theme'))
      assert.ok(html.includes('ic-reset'))
      assert.ok(html.includes('ic-svg'))
      assert.ok(html.includes('ic-png'))
      assert.ok(html.includes('addEventListener(\'wheel\''))
      assert.ok(html.includes('pointerdown'))
      assert.ok(html.includes('URL.createObjectURL'))
      assert.ok(html.includes('prefers-color-scheme'))
    }
    assert.ok(mermaidTemplate.includes("securityLevel: 'strict'"))
    assert.ok(mermaidTemplate.includes('htmlLabels: false'))
    assert.ok(vegaTemplate.includes('actions: true'))
    assert.ok(vegaTemplate.includes('tooltip: true'))
  })

  it('escapes an HTML-hostile title', () => {
    const html = buildMermaidPage({ title: '<img src=x onerror=alert(1)>', code: 'flowchart TD\nA-->B', theme: 'default', mermaidVersion: '1', vendorScript: VENDOR_MARKER })
    assert.doesNotMatch(html, /<img/iu)
    assert.ok(html.includes('&lt;img src=x onerror=alert(1)&gt;'))
  })
})

// ---------------------------------------------------------------------------
// real vendor bundles
// ---------------------------------------------------------------------------

describe('offline proof with the shipped vendor bundles', () => {
  it('inlines both bundles verbatim and keeps the markup reference-free', { skip: vendorSkip }, () => {
    const code = readFixture('mermaid/flowchart.mmd')
    const html = buildMermaidPage({ title: 'Offline', code, theme: 'default', mermaidVersion: '12.3.0', vendorScript: vendors.mermaid })
    const { markup, scripts } = splitDocument(html)
    assert.equal(scripts.length, 3)
    assert.equal(scripts[0], inlineScriptText(vendors.mermaid))
    assert.ok(scripts[0].includes('__DSH_INLINE_CHARTS__'))
    assertOffline(markup, 'markup')
    const pluginScripts = scripts.slice(1)
    for (const script of pluginScripts) assertOffline(script, 'bootstrap')
    assert.equal((html.match(/<\/script>/gu) ?? []).length, 3)
  })

  it('inlines the Vega bundle and stays free of script URL loading', { skip: vendorSkip }, () => {
    const html = buildVegaPage({
      title: 'Offline',
      spec: JSON.parse(readFixture('vega/scatter.json')),
      specFormat: 'vega-lite',
      versions: { vega: '6.4.0', vegaLite: '6.5.0', vegaEmbed: '7.3.0' },
      vendorScript: vendors.vega,
    })
    const { markup, scripts } = splitDocument(html)
    assert.equal(scripts.length, 3)
    assert.equal(scripts[0], inlineScriptText(vendors.vega))
    assert.doesNotMatch(html, /<script[^>]*\ssrc=/iu)
    assert.doesNotMatch(markup, /<link|<iframe/iu)
    assertOffline(markup, 'markup')
  })

  it('writes the same bytes that the tool writes to disk', { skip: vendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const tools = await collectTools()
    const code = readFixture('mermaid/pie.mmd')
    const value = await tools.get('serve_mermaid').execute({ code, title: 'bytes' }, makeExec({ cwd }))
    const html = readFileSync(value.path, 'utf8')
    const expected = buildMermaidPage({ title: 'bytes', code, theme: 'default', mermaidVersion: value.mermaidVersion, vendorScript: vendors.mermaid })
    assert.equal(html, expected)
    assert.equal(value.bytes, Buffer.byteLength(expected, 'utf8'))
  })
})

// ---------------------------------------------------------------------------
// no process, no port, at most one detached browser launch
// ---------------------------------------------------------------------------

describe('no background process or port', () => {
  /**
   * Count active handles and listening sockets in this process.
   * @returns `{ handles, listening }`.
   */
  function handleSnapshot() {
    const handles = process._getActiveHandles()
    return {
      handles: handles.length,
      listening: handles.filter(handle => handle !== null && typeof handle === 'object' && handle.listening === true).length,
    }
  }

  it('starts no handle, timer, socket or child process without openInBrowser', { skip: vendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const tools = await collectTools()
    const childProcess = require('node:child_process')
    const originalSpawn = childProcess.spawn
    let spawnCalls = 0
    childProcess.spawn = (...args) => {
      spawnCalls += 1
      throw new Error(`unexpected spawn(${args.join(', ')})`)
    }
    const before = handleSnapshot()
    try {
      await tools.get('serve_mermaid').execute({ code: readFixture('mermaid/flowchart.mmd'), title: 'handles' }, makeExec({ cwd }))
      await tools.get('serve_vega').execute({ spec: JSON.parse(readFixture('vega/bar.json')), title: 'handles' }, makeExec({ cwd }))
    } finally {
      childProcess.spawn = originalSpawn
    }
    const afterSnapshot = handleSnapshot()
    assert.equal(spawnCalls, 0, 'child_process.spawn must not be called')
    assert.ok(afterSnapshot.handles <= before.handles, `active handles grew from ${before.handles} to ${afterSnapshot.handles}`)
    assert.equal(afterSnapshot.listening, 0, 'no listening socket may be created')
  })

  it('launches exactly one detached, unref-ed browser command with openInBrowser', { skip: vendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const tools = await collectTools({ openInBrowser: true })
    const childProcess = require('node:child_process')
    const originalSpawn = childProcess.spawn
    const calls = []
    let unrefCalls = 0
    childProcess.spawn = (command, args, options) => {
      calls.push({ command, args, options })
      return { unref() { unrefCalls += 1 } }
    }
    let value
    try {
      value = await tools.get('serve_vega').execute({ spec: JSON.parse(readFixture('vega/bar.json')), title: 'launch' }, makeExec({ cwd }))
    } finally {
      childProcess.spawn = originalSpawn
    }
    assert.equal(calls.length, 1)
    assert.equal(unrefCalls, 1)
    const [call] = calls
    assert.equal(call.options.detached, true)
    assert.equal(call.options.stdio, 'ignore')
    assert.equal(call.options.windowsHide, true)
    assert.equal(call.options.shell, false)
    assert.ok(call.args.includes(value.path), 'the validated absolute path must be the only path argument')
    assert.equal(typeof call.command, 'string')
    if (process.platform === 'win32') {
      assert.equal(call.command, 'cmd')
      assert.deepEqual(call.args, ['/c', 'start', '', value.path])
    } else {
      assert.equal(call.command, 'xdg-open')
      assert.deepEqual(call.args, [value.path])
    }
  })
})
