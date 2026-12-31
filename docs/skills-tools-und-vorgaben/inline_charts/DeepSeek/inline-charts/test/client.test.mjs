/**
 * test/client.test.mjs — contract tests for the generated browser bundle.
 *
 * These tests read `lib/client.js` (the build product), so they also fail when
 * the bundle is stale relative to `client/**`; run `node build/build-client.mjs`
 * when they do.
 *
 * Covered:
 *   1. the Lazy-CJS registration shape the module table requires;
 *   2. the factory's exports (`apply`, `inject`) and the two keyed cells that
 *      `apply()` registers on `tool.call.toolview`;
 *   3. the offline / single-file guarantees of specs.md sections 1.4 and 5;
 *   4. the React hook order is identical for `preparing`, `start` and `result`
 *      (the components must not return before their last hook);
 *   5. a vendor smoke test: the embedded base64 payloads decode byte-identically
 *      to `vendor/*.iife.js` and, executed in a vm, publish
 *      `globalThis.__DSH_INLINE_CHARTS__` with `mermaid` and `vega`.
 */

import assert from 'node:assert/strict'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import test from 'node:test'
import vm from 'node:vm'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const PACKAGE_ROOT = resolve(HERE, '..')
const BUNDLE_PATH = join(PACKAGE_ROOT, 'lib', 'client.js')
const MODULE_ID = '@local/inline-charts'
const SOURCE_URL_TRAILER = '//# sourceURL=inline-charts-client.js'

if (!existsSync(BUNDLE_PATH)) {
  throw new Error(
    `lib/client.js is missing at ${BUNDLE_PATH}\n` +
    'Build it first:  node build/build-client.mjs  (after node build/build-vendor.mjs)',
  )
}

const bundleSource = readFileSync(BUNDLE_PATH, 'utf8')
const bundleBytes = statSync(BUNDLE_PATH).size

/* ------------------------------------------------------------------ *
 * 1. Bundle shape and offline guarantees
 * ------------------------------------------------------------------ */

/* ------------------------------------------------------------------ *
 * 2. Factory materialization and plugin registration
 * ------------------------------------------------------------------ */

/**
 * A React stand-in that satisfies the four hooks the cards use and remembers
 * how many hooks each render consumed, which is what the hook-order test needs.
 * `Component` is the smallest class a card-local error boundary can extend; the
 * real bundle uses `React.Component` for that boundary, so a stub without it
 * would fail at factory evaluation instead of exercising the bundle.
 */
function createReactStub() {
  const renders = []
  let current = null
  class Component {
    constructor(props) {
      this.props = props === null || props === undefined ? {} : props
      this.state = {}
    }
  }
  const React = {
    Component,
    createElement(type, props, ...children) {
      return { type, props: props === null || props === undefined ? {} : props, children }
    },
    useState(initial) {
      const index = current.cursor++
      if (!current.hooks.has(index)) current.hooks.set(index, typeof initial === 'function' ? initial() : initial)
      const setter = (next) => {
        current.hooks.set(index, typeof next === 'function' ? next(current.hooks.get(index)) : next)
      }
      return [current.hooks.get(index), setter]
    },
    useEffect() {
      current.cursor += 1
    },
    useRef(initial) {
      const index = current.cursor++
      if (!current.hooks.has(index)) current.hooks.set(index, { current: initial })
      return current.hooks.get(index)
    },
  }
  return {
    React,
    beginRender() {
      current = { cursor: 0, hooks: new Map() }
      renders.push(current)
    },
    endRender() {
      const hooks = current.cursor
      current = null
      return hooks
    },
  }
}

/**
 * Materialize lib/client.js the way the browser module table does.
 * @returns {{ exports: object, id: string, factory: Function, source: string }} the load result.
 */
function loadBundle() {
  let captured = null
  const sandbox = {
    console,
    window: {
      __ModuleLoader__: {
        load(entry) {
          captured = entry
        },
      },
    },
  }
  const context = vm.createContext(sandbox)
  vm.runInContext(bundleSource, context, { filename: 'inline-charts-client.js' })
  assert.ok(captured !== null, 'the bundle never called window.__ModuleLoader__.load')
  return captured
}

/**
 * A fake Cordis client context that records slot work.
 * @returns {{ ctx: object, injected: string[], registrations: object[] }} the fixture.
 */
function createFakeContext() {
  const injected = []
  const registrations = []
  const ctx = {
    slots: {
      inject(key, callback) {
        injected.push(key)
        const dispose = callback()
        return typeof dispose === 'function' ? dispose : () => {}
      },
      register(options, component) {
        registrations.push({ options, component })
        return () => {}
      },
    },
  }
  return { ctx, injected, registrations }
}

test('the registered module id, exports and injected services match the contract', () => {
  const loaded = loadBundle()
  assert.equal(loaded.id, MODULE_ID)

  const react = createReactStub()
  const plugin = loaded.factory((specifier) => {
    if (specifier === 'react') return react.React
    throw new Error(`unexpected require(${JSON.stringify(specifier)})`)
  })
  assert.equal(typeof plugin.apply, 'function', 'exports.apply must be a function')
  // `Array.from` because the bundle ran in another vm realm: a cross-realm array
  // has a different Array.prototype and strict deep equality checks prototypes.
  assert.deepEqual(Array.from(plugin.inject), ['slots'])

  const { ctx, injected, registrations } = createFakeContext()
  plugin.apply(ctx)

  // Two slots are served now: the Tool view rows and the Markdown fence layers
  // that put a chart into the answer text.
  assert.deepEqual(
    injected,
    ['tool.call.toolview', 'tool.call.toolview', 'conversation.chat.markdown.fence', 'conversation.chat.markdown.fence', 'conversation.chat.markdown.fence', 'conversation.chat.markdown.fence'],
  )
  const toolviews = registrations.filter((entry) => entry.options.name === 'tool.call.toolview')
  const fences = registrations.filter((entry) => entry.options.name === 'conversation.chat.markdown.fence')
  assert.deepEqual(toolviews.map((entry) => entry.options.key), ['inline_mermaid', 'inline_vega'])
  assert.deepEqual(fences.map((entry) => entry.options.key), ['mermaid', 'vega', 'vega-lite', 'vegalite'])
  for (const entry of registrations) {
    assert.equal(typeof entry.component, 'function', `component for ${entry.options.key} must be a component`)
  }
  for (const entry of fences) {
    assert.equal(typeof entry.options.id, 'string', 'a fence layer must carry a literal id')
    assert.ok(entry.options.id.startsWith('@local/inline-charts/fence/'), 'the fence id names this package')
  }
  assert.deepEqual(
    Object.keys(toolviews[0].options).sort(),
    ['key', 'name'],
    'a toolview registration must carry name and key only (no locale namespace is registered)',
  )
})

test('apply() ignores a context without the slots service instead of throwing', () => {
  const loaded = loadBundle()
  const plugin = loaded.factory(() => ({}))
  assert.doesNotThrow(() => plugin.apply({}))
  assert.doesNotThrow(() => plugin.apply(undefined))
})

/* ------------------------------------------------------------------ *
 * 3. Hook order across the three Tool stages
 * ------------------------------------------------------------------ */

/**
 * Build a block whose argument reader behaves like `PartialArguments`
 * (`value()` answers non-strings only; `text()` answers strings).
 * @param args - the argument object.
 * @param options - `{ kind, content, isError, phase }`.
 * @returns a Tool block for the requested stage.
 */
function fakeBlock(args, options = {}) {
  const reader = {
    text: (key) => (typeof args[key] === 'string' ? args[key] : undefined),
    value: (key) => (args[key] !== null && typeof args[key] === 'object' ? args[key] : undefined),
    has: (key) => Object.prototype.hasOwnProperty.call(args, key),
    keys: () => Object.keys(args),
    complete: () => true,
    closed: () => true,
  }
  if (options.phase === 'preparing') {
    return { phase: 'preparing', callId: 'call-1', name: 'inline_mermaid', args: reader, subCalls: [] }
  }
  if (options.phase === 'start') {
    return {
      phase: 'start', callId: 'call-1', name: 'inline_mermaid', args: reader, argsRaw: JSON.stringify(args), subCalls: [],
    }
  }
  return {
    kind: 'tool-result',
    callId: 'call-1',
    name: 'inline_mermaid',
    args: reader,
    call: { name: 'inline_mermaid', argsRaw: JSON.stringify(args) },
    content: options.content ?? [],
    isError: options.isError === true,
    subCalls: [],
  }
}

/**
 * The registered component is `guardCard(card)`: a thin wrapper that renders the
 * card-local error boundary (`CardBoundary`) around the card. That extra element
 * adds no hooks, but a test that counts the CARD's hooks must reach the card
 * itself. The wrapper is recognized by the symbol it carries, not by a name —
 * the shipped bundle is minified, so `Function.name` is not stable.
 */
const CARD_GUARD_MARK = Symbol.for('inline-charts.card-guard')

/**
 * @param component - the registered slot component.
 * @param props - props to render with.
 * @returns the card element the wrapper would render.
 */
function renderCard(component, props) {
  const card = component[CARD_GUARD_MARK]
  if (typeof card === 'function') return card(props)
  return component(props)
}

test('both cards keep one hook order across preparing, start and result', () => {
  const loaded = loadBundle()
  const react = createReactStub()
  const plugin = loaded.factory((specifier) => {
    if (specifier === 'react') return react.React
    throw new Error(`unexpected require(${JSON.stringify(specifier)})`)
  })
  const { ctx, injected, registrations } = createFakeContext()
  plugin.apply(ctx)
  // Only the Tool view rows; the fence layers are covered by their own test.
  const toolviews = registrations.filter((entry) => entry.options.name === 'tool.call.toolview')
  const [mermaidEntry, vegaEntry] = toolviews
  const owner = { callId: 'call-1', toolName: 'inline_mermaid', openFile: () => {}, loadImage: () => {} }

  const stages = [
    { phase: 'preparing', block: fakeBlock({}, { phase: 'preparing' }) },
    { phase: 'start', block: fakeBlock({ code: 'flowchart TD\n  A-->B' }, { phase: 'start' }) },
    {
      phase: 'result',
      block: fakeBlock({ code: 'flowchart TD\n  A-->B' }, {
        content: [{ type: 'text', text: JSON.stringify({ kind: 'inline_mermaid', code: 'flowchart TD\n  A-->B', theme: 'default', diagramType: 'flowchart', bytes: 20 }) }],
      }),
    },
  ]

  for (const entry of [mermaidEntry, vegaEntry]) {
    const counts = []
    for (const stage of stages) {
      react.beginRender()
      renderCard(entry.component, { ...owner, ...stage })
      counts.push(react.endRender())
    }
    assert.equal(
      counts[0],
      counts[1],
      `${entry.options.key}: preparing and start must call the same number of hooks (got ${counts.join(', ')})`,
    )
    assert.equal(
      counts[1],
      counts[2],
      `${entry.options.key}: start and result must call the same number of hooks (got ${counts.join(', ')})`,
    )
  }
})

test('every card is registered through the card-local error boundary', () => {
  const loaded = loadBundle()
  const react = createReactStub()
  const plugin = loaded.factory((specifier) => {
    if (specifier === 'react') return react.React
    throw new Error(`unexpected require(${JSON.stringify(specifier)})`)
  })
  const { ctx, registrations } = createFakeContext()
  plugin.apply(ctx)
  const toolviews = registrations.filter((entry) => entry.options.name === 'tool.call.toolview')
  assert.equal(toolviews.length, 2, 'both cards must register')
  for (const entry of toolviews) {
    // The shell's own Tool-view boundary ABDICATES a crashing entry and replaces
    // the card with the generic row; this inner boundary must intercept first,
    // and its wrapper must carry the real card as the wrapped component.
    assert.equal(
      typeof entry.component[CARD_GUARD_MARK],
      'function',
      `${entry.options.key} must be wrapped in the card-local error boundary`,
    )
    const element = entry.component({ callId: 'call-1', toolName: entry.options.key, phase: 'preparing', block: fakeBlock({}, { phase: 'preparing' }) })
    // The React stub keeps element children on `element.children`; real React
    // also mirrors them on `props.children`, so accept either.
    const wrapped = element.children[0] ?? element.props.children
    assert.equal(wrapped.type, entry.component[CARD_GUARD_MARK], 'the boundary must wrap the card itself')
  }
})

test('the preparing stage renders the compact row and nothing else', () => {
  const loaded = loadBundle()
  const react = createReactStub()
  const plugin = loaded.factory((specifier) => {
    if (specifier === 'react') return react.React
    throw new Error(`unexpected require(${JSON.stringify(specifier)})`)
  })
  const { ctx, registrations } = createFakeContext()
  plugin.apply(ctx)
  const toolviews = registrations.filter((entry) => entry.options.name === 'tool.call.toolview')
  for (const entry of toolviews) {
    react.beginRender()
    const element = renderCard(entry.component, {
      callId: 'call-1',
      toolName: entry.options.key,
      phase: 'preparing',
      block: fakeBlock({}, { phase: 'preparing' }),
      openFile: () => {},
      loadImage: () => {},
    })
    react.endRender()
    assert.equal(element.type.name, 'PreparingRow', `${entry.options.key} must render the preparing row`)
  }
})

/* ------------------------------------------------------------------ *
 * 4. Vendor payload smoke test
 * ------------------------------------------------------------------ */

/**
 * Locate and read one embedded vendor payload.
 * The build writes `var MERMAID_SRC = /* marker *â€‹/ "<JSON string>";` — the
 * literal is a JSON string, so it is scanned the way a parser would (a quote
 * ends it only when it is not backslash-escaped) and then decoded with
 * `JSON.parse`, exactly what the runtime needs.
 * @param marker - `mermaid-src` or `vega-src`.
 * @returns {{ literal: string, value: string, start: number, end: number }} the literal and its payload.
 */
function extractEmbeddedSource(marker) {
  const markerAt = bundleSource.indexOf(`/* @inline-charts:vendor:${marker} */`)
  assert.ok(markerAt > 0, `marker for ${marker} is missing from lib/client.js`)
  const quoteAt = bundleSource.indexOf('"', markerAt)
  assert.ok(quoteAt > markerAt, `payload for ${marker} is not a string literal`)
  let index = quoteAt + 1
  let escaped = false
  for (; index < bundleSource.length; index += 1) {
    const character = bundleSource[index]
    if (escaped) {
      escaped = false
      continue
    }
    if (character === '\\') {
      escaped = true
      continue
    }
    if (character === '"') break
  }
  assert.ok(index < bundleSource.length, `payload literal for ${marker} is unterminated`)
  const literal = bundleSource.slice(quoteAt, index + 1)
  let value
  try {
    value = JSON.parse(literal)
  } catch (error) {
    assert.fail(`payload literal for ${marker} is not a JSON string: ${String(error)}`)
  }
  assert.equal(typeof value, 'string', `payload for ${marker} did not decode to text`)
  return { literal, value, start: quoteAt, end: index + 1 }
}

const VENDOR_FILES = {
  'mermaid-src': join(PACKAGE_ROOT, 'vendor', 'mermaid.iife.js'),
  'vega-src': join(PACKAGE_ROOT, 'vendor', 'vega.iife.js'),
}

const embedded = {}
for (const marker of Object.keys(VENDOR_FILES)) embedded[marker] = extractEmbeddedSource(marker)

/**
 * The bundle with both payload literals blanked out.
 * The vendor engines legitimately contain `http://`, `src=`, `import ` and even
 * `new Worker` inside their own code; those are data inside the pinned engine,
 * not references the client half follows. Every offline / single-file needle is
 * therefore asserted on this client-only text, and the payload region gets its
 * own narrower check in the tests below.
 */
const clientOnlySource = Object.values(embedded).reduce(
  (text, payload) => text.split(payload.literal).join("''"),
  bundleSource,
)

/* ------------------------------------------------------------------ *
 * 1. Bundle shape and offline guarantees
 * ------------------------------------------------------------------ */

test('bundle is a single classic script that registers the Lazy-CJS module', () => {
  assert.match(
    bundleSource,
    /window\.__ModuleLoader__\.load\(\{id:`@local\/inline-charts`,factory:require=>\{var module=\{exports:\{\}\};var exports=module\.exports;/,
    'the exact loader registration the shipped bundles use is missing',
  )
  assert.ok(bundleSource.includes(SOURCE_URL_TRAILER), 'the sourceURL trailer is missing')
  assert.ok(bundleSource.trimEnd().endsWith(SOURCE_URL_TRAILER), 'the sourceURL trailer must be the last line')
  assert.ok(bundleBytes > 512000, `bundle is only ${bundleBytes} B; the vendor payloads are missing`)
  assert.ok(
    bundleBytes > 6000000,
    `bundle is only ${bundleBytes} B; both pinned vendor engines should be embedded`,
  )
})

test('client code (outside the vendor payload literals) has no network, module or worker reference', () => {
  const forbidden = [
    ['module statement', 'import '],
    ['absolute https URL', 'https://'],
    ['absolute http URL', 'http://'],
    ['worker construction', 'new Worker'],
    ['dynamic module call', 'import('],
    ['external resource reference', 'src='],
    ['es module declaration', 'export '],
  ]
  for (const [what, needle] of forbidden) {
    assert.equal(
      clientOnlySource.includes(needle),
      false,
      `client code contains ${what} (${JSON.stringify(needle)})`,
    )
  }
})

test('bundle is one file: no sibling chunk is referenced by the client code', () => {
  const references = clientOnlySource.match(/\.\/[A-Za-z0-9_./-]+\.js/g)
  assert.equal(references, null, `client code refers to sibling files: ${String(references)}`)
})

test('vendor payload region contains no dynamic module call', () => {
  for (const [marker, payload] of Object.entries(embedded)) {
    for (const needle of ['import(', 'import (', 'import.meta']) {
      assert.equal(payload.value.includes(needle), false, `${marker} payload contains ${JSON.stringify(needle)}`)
    }
  }
})

/**
 * A minimal DOM so the vendor bundles can execute outside a browser.
 * @returns the sandbox document object.
 */
function createDocumentStub() {
  const makeElement = (tagName) => {
    const element = {
      tagName: String(tagName).toUpperCase(),
      nodeName: String(tagName).toUpperCase(),
      nodeType: 1,
      namespaceURI: 'urn:inline-charts:test',
      style: {},
      dataset: {},
      attributes: {},
      children: [],
      childNodes: [],
      innerHTML: '',
      textContent: '',
      classList: { add() {}, remove() {}, contains() { return false }, toggle() {} },
      setAttribute(name, value) { this.attributes[name] = String(value) },
      getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null
      },
      removeAttribute(name) { delete this.attributes[name] },
      appendChild(child) { this.children.push(child); this.childNodes.push(child); return child },
      removeChild(child) {
        this.children = this.children.filter((item) => item !== child)
        this.childNodes = this.childNodes.filter((item) => item !== child)
        return child
      },
      insertBefore(child) { this.children.push(child); this.childNodes.push(child); return child },
      addEventListener() {},
      removeEventListener() {},
      dispatchEvent() { return true },
      getBoundingClientRect() { return { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 } },
      querySelector() { return null },
      querySelectorAll() { return [] },
      getContext() { return null },
      cloneNode() { return makeElement(tagName) },
      focus() {},
      blur() {},
      remove() {},
      contains() { return false },
    }
    return element
  }
  const document = {
    documentElement: makeElement('html'),
    body: makeElement('body'),
    head: makeElement('head'),
    createElement: makeElement,
    createElementNS: (_namespace, tagName) => makeElement(tagName),
    createTextNode: (text) => ({ nodeType: 3, textContent: String(text) }),
    createDocumentFragment: () => makeElement('fragment'),
    addEventListener() {},
    removeEventListener() {},
    querySelector() { return null },
    querySelectorAll() { return [] },
    getElementById() { return null },
  }
  return document
}

test('embedded vendor source is byte-identical to vendor/*.iife.js', (t) => {
  const missing = Object.entries(VENDOR_FILES).filter(([, path]) => !existsSync(path))
  if (missing.length > 0) {
    t.skip(`vendor payloads absent (${missing.map(([, path]) => path).join(', ')}); run node build/build-vendor.mjs`)
    return
  }
  for (const [marker, path] of Object.entries(VENDOR_FILES)) {
    const onDisk = readFileSync(path)
    const payload = embedded[marker].value
    assert.ok(onDisk.length > 0, `${path} is empty`)
    // Exact byte length, exactly as required by the approved format change...
    assert.equal(Buffer.byteLength(payload, 'utf8'), statSync(path).size, `${marker}: byte length differs from ${path}`)
    // ...plus the stronger proof: identical bytes and identical text.
    assert.ok(Buffer.from(payload, 'utf8').equals(onDisk), `${marker}: embedded bytes differ from ${path}`)
    assert.equal(payload, onDisk.toString('utf8'), `${marker}: embedded text differs from ${path}`)
    assert.equal(payload.length, onDisk.toString('utf8').length, `${marker}: embedded text length differs from ${path}`)
  }
})

/**
 * Execute one embedded payload exactly the way `client/vendor.js` does — with
 * `new Function('globalThis','self','window','document', source)` created INSIDE
 * the vm context, so the payload sees the sandbox global scope — and return the
 * published namespace.
 * @param context - the vm context.
 * @param markers - payload markers, in load order.
 * @returns the published `__DSH_INLINE_CHARTS__` namespace.
 */
function executePayloadsInVm(context, markers) {
  const makeRunner = vm.runInContext(
    '(function () { return function (code) {'
    + ' var fn = new Function("globalThis", "self", "window", "document", code);'
    + ' return fn.call(globalThis, globalThis, self, window, document) } })()',
    context,
  )
  for (const marker of markers) {
    makeRunner(embedded[marker].value)
  }
  return vm.runInContext('globalThis.__DSH_INLINE_CHARTS__', context)
}

test('executing the embedded vendor source publishes __DSH_INLINE_CHARTS__', (t) => {
  const missing = Object.entries(VENDOR_FILES).filter(([, path]) => !existsSync(path))
  if (missing.length > 0) {
    t.skip(`vendor payloads absent (${missing.map(([, path]) => path).join(', ')}); run node build/build-vendor.mjs`)
    return
  }
  const document = createDocumentStub()
  const sandbox = {
    console,
    document,
    TextDecoder,
    TextEncoder,
    Uint8Array,
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
    queueMicrotask,
    structuredClone,
    URL,
    performance: { now: () => 0 },
    navigator: { userAgent: 'node', platform: 'node', language: 'en' },
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() { return true },
    getComputedStyle: () => ({ getPropertyValue: () => '' }),
    matchMedia: () => ({
      matches: false,
      media: '(prefers-color-scheme: dark)',
      addEventListener() {},
      removeEventListener() {},
      addListener() {},
      removeListener() {},
    }),
  }
  sandbox.window = sandbox
  sandbox.self = sandbox
  sandbox.globalThis = sandbox
  const context = vm.createContext(sandbox)

  const namespace = executePayloadsInVm(context, Object.keys(VENDOR_FILES))
  assert.ok(namespace !== null && typeof namespace === 'object', 'the vendor payloads published no namespace')
  assert.ok(namespace.mermaid !== null && typeof namespace.mermaid === 'object', 'namespace.mermaid is missing')
  assert.equal(typeof namespace.mermaid.initialize, 'function', 'mermaid.initialize is missing')
  assert.equal(typeof namespace.mermaid.render, 'function', 'mermaid.render is missing')
  assert.equal(typeof namespace.mermaid.parse, 'function', 'mermaid.parse is missing')
  assert.ok(namespace.vega !== null && typeof namespace.vega === 'object', 'namespace.vega is missing')
  assert.equal(typeof namespace.vega.vegaEmbed, 'function', 'namespace.vega.vegaEmbed is missing')
  assert.ok(namespace.vega.vega !== null && typeof namespace.vega.vega === 'object', 'namespace.vega.vega is missing')
  assert.ok(namespace.vega.vegaLite !== null && typeof namespace.vega.vegaLite === 'object', 'namespace.vega.vegaLite is missing')
})

/* ------------------------------------------------------------------ *
 * 5. Chart palette: the light-on-dark defect is pinned by test
 * ------------------------------------------------------------------ */

/**
 * The client bundle publishes its colour helpers, so the palette decision — the
 * exact place a live defect appeared (a light Vega chart painted onto a dark
 * card) — is verified against concrete colours instead of trusted.
 */
function loadInternals() {
  const loaded = loadBundle()
  const react = createReactStub()
  const plugin = loaded.factory((specifier) => {
    if (specifier === 'react') return react.React
    throw new Error(`unexpected require(${JSON.stringify(specifier)})`)
  })
  return plugin.__internals
}

test('a light surface under the card can never be classified as dark', () => {
  const internals = loadInternals()
  assert.equal(internals.parseCssColor('rgba(0, 0, 0, 0)')[3], 0, 'transparent parses with alpha 0')
  assert.equal(internals.parseCssColor('transparent'), null, 'the keyword is not a colour')
  // The real DSH dark card fill and the light page fill.
  assert.equal(internals.classifySurface(internals.parseCssColor('rgb(20, 24, 34)'), null), true)
  assert.equal(internals.classifySurface(internals.parseCssColor('rgb(250, 250, 250)'), null), false)
  // A translucent surface is inconclusive, so the text colour decides.
  assert.equal(internals.classifySurface(internals.parseCssColor('rgba(20, 24, 34, 0.06)'), internals.parseCssColor('rgb(232, 237, 247)')), true)
  assert.equal(internals.classifySurface(internals.parseCssColor('rgba(20, 24, 34, 0.06)'), internals.parseCssColor('rgb(26, 33, 48)')), false)
  // Nothing usable means "unknown", never a guess.
  assert.equal(internals.classifySurface(null, null), null)
})

test('both chart kinds are configured from one palette', () => {
  const internals = loadInternals()
  const dark = internals.readChartPalette(true)
  const light = internals.readChartPalette(false)
  assert.notEqual(dark.surface, light.surface, 'the two themes must differ')

  const mermaid = internals.mermaidInitializeOptions(dark, 'default')
  assert.equal(mermaid.theme, 'base', 'a named theme would override every variable')
  assert.equal(mermaid.securityLevel, 'strict')
  assert.equal(mermaid.themeVariables.mainBkg, dark.surface)
  assert.equal(mermaid.themeVariables.primaryTextColor, dark.text)
  assert.equal(mermaid.themeVariables.darkMode, false)

  const vega = internals.vegaEmbedOptions(dark, true)
  assert.equal(vega.config.background, 'transparent', 'a painted background would cover the card surface')
  assert.equal(vega.config.axis.labelColor, dark.textDim)
  assert.equal(vega.config.range.category[0], dark.accent)
  // The same accent leads the series in both renderers.
  assert.equal(internals.chartSeriesRange(dark)[0], dark.accent)
  assert.deepEqual(internals.chartSeriesRange(dark), vega.config.range.category)
})

/* ------------------------------------------------------------------ *
 * 6. Design system: tokens, geometry, motion
 * ------------------------------------------------------------------ */

test('the stylesheet ships the tokens both chart kinds read', () => {
  const internals = loadInternals()
  const css = internals.CHART_STYLESHEET
  assert.equal(typeof css, 'string')
  assert.ok(css.length > 4000, 'the design system must arrive as text, not as a stub')
  for (const token of ['--chart-radius', '--chart-shadow', '--chart-font', '--chart-duration', '--chart-ease', '--chart-c1', '--chart-c8']) {
    assert.ok(css.includes(token + ':'), `the token ${token} is missing from the stylesheet`)
  }
  // Light, dark, the automatic branch and the reader's motion preference.
  assert.ok(css.includes("[data-inline-charts-theme='dark']"), 'the dark token set is missing')
  assert.ok(css.includes('prefers-color-scheme'), 'the automatic theme branch is missing')
  assert.ok(css.includes('prefers-reduced-motion'), 'motion must respect the reader')
  // The motion contract the annotator relies on.
  assert.ok(css.includes('@keyframes ic-grow-y') && css.includes('@keyframes ic-grow-x'), 'bar growth keyframes are missing')
  assert.ok(css.includes('transform-box: fill-box'), 'bars must grow from their own baseline')
  assert.ok(css.includes("[data-inline-charts-motion='live']"), 'motion must be opt-in per chart')
  // The tooltip and the card are part of the same system.
  assert.ok(css.includes('#vg-tooltip-element'), 'the styled tooltip is missing')
  assert.ok(css.includes('.ic-skeleton'), 'the anti-jump skeleton is missing')
  assert.ok(!css.includes('url('), 'the stylesheet must stay offline')
})

test('one palette reaches CSS, Mermaid and Vega unchanged', () => {
  const internals = loadInternals()
  const dark = internals.readChartPalette(true)
  const light = internals.readChartPalette(false)
  const variables = internals.chartThemeCssVariables(dark, true)
  const series = internals.chartSeriesRange(dark)
  assert.equal(variables['--chart-accent'], dark.accent)
  assert.equal(variables['--chart-ink'], dark.text)
  for (let index = 0; index < 8; index += 1) {
    assert.equal(variables['--chart-c' + String(index + 1)], series[index], `step ${index + 1} must match the range`)
  }
  // Eight steps, all distinct, in both themes: the range is the palette.
  assert.equal(series.length, 8)
  assert.equal(new Set(series).size, 8, 'no categorical step may repeat')
  assert.equal(new Set(internals.chartSeriesRange(light)).size, 8)
  const vega = internals.vegaEmbedOptions(light, false)
  // Same palette, two consumers: the CSS token and the Vega range must agree.
  const lightVariables = internals.chartThemeCssVariables(light, false)
  assert.equal(lightVariables['--chart-c3'], vega.config.range.category[2], 'CSS and Vega must not drift apart')
  // A sequential scale gets a real ramp instead of cycling the categories.
  assert.ok(vega.config.range.heatmap.length >= 4)
  assert.notEqual(vega.config.range.heatmap[0], series[0])
})

test('the Mermaid config rounds nodes and calms the edge animation', () => {
  const internals = loadInternals()
  const dark = internals.readChartPalette(true)
  const options = internals.mermaidInitializeOptions(dark, 'dark')
  assert.equal(options.theme, 'base', 'only the base theme honours themeVariables')
  assert.equal(options.flowchart.look, 'neo', 'the flat, soft node look is the family style')
  assert.equal(options.flowchart.animate, true, 'edges march, slowly')
  assert.equal(options.themeVariables.fontFamily, options.fontFamily, 'one type stack for both')
  assert.equal(options.themeVariables.pie8, internals.chartSeriesRange(dark)[7], 'eight steps reach the pie theme')
  assert.ok(options.themeCSS.includes('rx:'), 'themeCSS must round the node shapes')
  assert.ok(options.themeCSS.includes('!important'), 'themeCSS is prepended, so geometry needs weight')
  assert.ok(options.themeCSS.includes('prefers-reduced-motion'), 'the dash animation must respect the reader')
  assert.ok(options.themeCSS.includes('animation-duration: 28s !important'), 'the march must be slowed down')
})

test('the Vega config is soft, quiet and owns its tooltip', () => {
  const internals = loadInternals()
  const dark = internals.readChartPalette(true)
  const vega = internals.vegaEmbedOptions(dark, true)
  assert.equal(vega.config.background, 'transparent')
  assert.equal(vega.config.view.stroke, 'transparent')
  assert.equal(vega.config.axis.domain, false, 'no heavy axis line')
  assert.equal(vega.config.axisX.grid, false, 'no vertical grid lines')
  // `Array.from` because the bundle ran in another vm realm (see the palette test).
  assert.deepEqual(Array.from(vega.config.axis.gridDash), [3, 3], 'the grid is a quiet dashed guide')
  assert.equal(vega.config.bar.cornerRadiusEnd, 4, 'bars are rounded')
  assert.equal(vega.config.arc.cornerRadius, 4)
  assert.ok(vega.config.arc.padAngle > 0, 'arcs need a hairline gap')
  assert.equal(vega.config.line.strokeCap, 'round')
  assert.equal(vega.config.line.strokeJoin, 'round')
  assert.equal(vega.config.line.interpolate, 'monotone')
  assert.equal(vega.config.point.filled, true)
  assert.equal(vega.tooltip.disableDefaultStyle, true, 'the card stylesheet owns the tooltip')
  assert.equal(vega.tooltip.theme, 'dark')
  assert.equal(vega.actions.export, true, 'the save menu stays available')
})

test('the motion layer measures instead of guessing and never throws', () => {
  const internals = loadInternals()
  const palette = internals.readChartPalette(false)
  // No DOM at all: the layer answers instead of throwing out of the card effect.
  const report = internals.annotateChartSvg(null, palette, false)
  assert.equal(report.mode, 'static')
  assert.equal(report.marks, 0)
  assert.equal(report.animated, 0)
  // Vertical bars in one group share their width; horizontal bars their height.
  const box = (width, height) => ({ getBBox: () => ({ width, height }) })
  assert.equal(internals.chartGrowAxis([box(18, 120), box(18, 60)]), 'y')
  assert.equal(internals.chartGrowAxis([box(120, 18), box(60, 18)]), 'x')
  // One bar has nothing to compare, so its own shape decides.
  assert.equal(internals.chartGrowAxis([box(200, 12)]), 'x')
  assert.equal(internals.chartGrowAxis([box(12, 200)]), 'y')
  assert.equal(internals.chartGrowAxis([]), 'y')
  // A big chart is refused by the guard rather than animated.
  assert.ok(internals.CHART_MOTION.markLimit > 0)
  assert.ok(internals.CHART_MOTION.staggerMs > 0)
  assert.ok(internals.CHART_MOTION.durationMs >= 200 && internals.CHART_MOTION.durationMs <= 600)
})
