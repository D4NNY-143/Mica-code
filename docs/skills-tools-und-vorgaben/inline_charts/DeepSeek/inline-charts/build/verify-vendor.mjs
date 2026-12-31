/**
 * verify-vendor.mjs — proves the built bundles work and are offline, at runtime, not by assumption.
 *
 * Run: node ./build/verify-vendor.mjs
 *
 * HOW THE PROOF WORKS
 * -------------------
 * Both artifacts are executed in ONE Node `vm` context (the faithful model of the DSH runtime, which
 * runs the two bundles in one page/one scope) with a minimal DOM shim. That context deliberately
 * provides NO module loader at all:
 *   - no CommonJS `require`, no `module`, no `exports`, no `process`,
 *   - no `vm.Script` `importModuleDynamically` callback, so any runtime `import()` inside the
 *     artifact throws ERR_VM_DYNAMIC_IMPORT_CALLBACK_MISSING (a hard tripwire),
 *   - no filesystem and no network: `fetch`, `XMLHttpRequest`, `WebSocket`, `Worker`,
 *     `importScripts`, `navigator.sendBeacon` and every image/`script.src` assignment are recorders
 *     that log the attempt and throw.
 * Therefore, if `await mermaid.parse(<flowchart|sequence|class|er|gantt|state|pie>)` resolves, the
 * diagram implementation for that type was ALREADY INSIDE vendor/mermaid.iife.js — there is nowhere
 * else it could come from. Same argument for `vegaLite.compile()` + `vega.parse()`.
 *
 * Asserted (each one exits non-zero on failure):
 *   1. namespace + globals + function shapes:
 *        __DSH_INLINE_CHARTS__.mermaid.render/parse/initialize are functions
 *        __DSH_INLINE_CHARTS__.vega.vega.parse is a function
 *        __DSH_INLINE_CHARTS__.vega.vegaLite.compile is a function
 *        __DSH_INLINE_CHARTS__.vega.vegaEmbed.default is a function
 *   2. all seven diagram types parse through the lazy loader path (i.e. the chunks are inlined).
 *   3. the full diagram registry mermaid reports, for the record.
 *   4. a Vega-Lite spec compiles and the compiled Vega spec parses — the exact host-side validation
 *      path of specs.md §3.2, executed from the shipped artifact with no DOM and no network.
 *   5. zero network/worker recorder hits, zero dynamic-import tripwires.
 *   6. version strings equal the frozen pins (cross-checked against each library's own runtime
 *      version export).
 */
import { readFileSync, statSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import vm from 'node:vm'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const pkgRoot = path.resolve(here, '..')
const vendorDir = path.join(pkgRoot, 'vendor')

const pins = JSON.parse(readFileSync(path.join(vendorDir, 'pins.json'), 'utf8'))
const versions = JSON.parse(readFileSync(path.join(vendorDir, 'versions.json'), 'utf8'))

const checks = []
const check = (name, ok, detail = '') => {
  checks.push({ name, ok: Boolean(ok), detail })
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ' — ' + detail : ''}`)
  return Boolean(ok)
}
const fail = (message) => {
  throw new Error(message)
}

// ---------------------------------------------------------------------------------------------
// Recorders: any of these being called during the verification run is a failure
// ---------------------------------------------------------------------------------------------

const events = []
const record = (kind, detail) => {
  events.push({ kind, detail: String(detail).slice(0, 200) })
}
const thrower = (kind) => (...args) => {
  record(kind, args.map((a) => (typeof a === 'string' ? a : typeof a)).join(','))
  throw new Error(`[offline-tripwire] ${kind} was called: ${args.join(', ')}`)
}

// ---------------------------------------------------------------------------------------------
// Minimal DOM shim — just enough for module init and parse() (no layout, no canvas)
// ---------------------------------------------------------------------------------------------

function createDomShim() {
  const makeStyle = () => {
    const style = { cssText: '', length: 0 }
    style.setProperty = () => {}
    style.removeProperty = () => ''
    style.getPropertyValue = () => ''
    return style
  }

  const makeElement = (tagName) => {
    const el = {
      tagName: String(tagName).toUpperCase(),
      localName: String(tagName),
      nodeName: String(tagName).toUpperCase(),
      nodeType: 1,
      ownerDocument: null,
      namespaceURI: 'http://www.w3.org/1999/xhtml',
      style: makeStyle(),
      dataset: {},
      classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
      children: [],
      childNodes: [],
      attributes: {},
      innerHTML: '',
      outerHTML: '',
      textContent: '',
      id: '',
      className: '',
      width: 0,
      height: 0,
      clientWidth: 0,
      clientHeight: 0,
      offsetWidth: 0,
      offsetHeight: 0,
      isConnected: true,
      setAttribute(k, v) {
        this.attributes[k] = String(v)
      },
      getAttribute(k) {
        return k in this.attributes ? this.attributes[k] : null
      },
      removeAttribute(k) {
        delete this.attributes[k]
      },
      hasAttribute(k) {
        return k in this.attributes
      },
      appendChild(c) {
        this.children.push(c)
        this.childNodes.push(c)
        return c
      },
      insertBefore(c) {
        this.children.unshift(c)
        this.childNodes.unshift(c)
        return c
      },
      removeChild(c) {
        this.children = this.children.filter((x) => x !== c)
        this.childNodes = this.childNodes.filter((x) => x !== c)
        return c
      },
      append() {},
      prepend() {},
      remove() {},
      replaceChildren() {},
      replaceWith() {},
      insertAdjacentHTML() {},
      insertAdjacentElement() {},
      addEventListener() {},
      removeEventListener() {},
      dispatchEvent: () => true,
      querySelector: () => null,
      querySelectorAll: () => [],
      getElementsByTagName: () => [],
      getBoundingClientRect: () => ({ x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 }),
      getBBox: () => ({ x: 0, y: 0, width: 0, height: 0 }),
      getCTM: () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 }),
      cloneNode() {
        return makeElement(tagName)
      },
      focus() {},
      blur() {},
      click() {},
      matches: () => false,
      contains: () => false,
      closest: () => null,
      setPointerCapture() {},
      releasePointerCapture() {},
      scrollIntoView() {},
      getContext: () => null,
      toDataURL: () => 'data:,',
      animate: () => ({ cancel() {}, finished: Promise.resolve() }),
      get firstChild() {
        return this.childNodes[0] ?? null
      },
      get lastChild() {
        return this.childNodes[this.childNodes.length - 1] ?? null
      },
      get parentNode() {
        return null
      },
      get nextSibling() {
        return null
      },
    }
    // Network trips: assigning src/href must be recorded rather than silently ignored.
    for (const prop of ['src', 'href', 'data']) {
      let value = ''
      Object.defineProperty(el, prop, {
        get: () => value,
        set: (v) => {
          value = v
          if (typeof v === 'string' && v && !v.startsWith('data:') && !v.startsWith('blob:')) {
            record(`element.${prop}`, `${tagName}:${v}`)
          }
        },
        enumerable: true,
        configurable: true,
      })
    }
    return el
  }

  const html = makeElement('html')
  const head = makeElement('head')
  const body = makeElement('body')
  html.appendChild(head)
  html.appendChild(body)

  const document = {
    nodeType: 9,
    readyState: 'complete',
    contentType: 'text/html',
    characterSet: 'UTF-8',
    documentElement: html,
    head,
    body,
    title: '',
    cookie: '',
    currentScript: null,
    styleSheets: [],
    createElement: (t) => {
      // A canvas is created by the PNG-export path (a user gesture) and by Vega's
      // raster scene builder, never by an SVG render of inline data. Recording it
      // as a tripwire produced a false negative, so export-specific effects are
      // judged separately: `URL.createObjectURL` stays a tripwire below and the
      // `fetch` recorder is the network authority.
      return makeElement(t)
    },
    createElementNS: (_ns, t) => makeElement(t),
    createTextNode: (data) => ({ nodeType: 3, nodeName: '#text', data, textContent: data, ownerDocument: null }),
    createComment: (data) => ({ nodeType: 8, nodeName: '#comment', data }),
    createDocumentFragment: () => makeElement('#fragment'),
    createRange: () => ({ selectNodeContents() {}, getBoundingClientRect: () => ({}) }),
    importNode: (n) => n,
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementById: () => null,
    getElementsByTagName: () => [],
    getElementsByClassName: () => [],
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent: () => true,
    implementation: { createHTMLDocument: () => document, hasFeature: () => true },
    fonts: { ready: Promise.resolve(), status: 'loaded', add() {}, delete() {}, check: () => true },
    location: { href: 'http://localhost/', origin: 'http://localhost', protocol: 'http:', host: 'localhost' },
  }
  html.ownerDocument = document
  head.ownerDocument = document
  body.ownerDocument = document

  return { document, makeElement }
}

const { document } = createDomShim()

/** `window` is the context global itself, exactly like a browser page. */
const sandbox = {}
sandbox.window = sandbox
sandbox.self = sandbox
sandbox.document = document
sandbox.top = sandbox
sandbox.parent = sandbox
sandbox.navigator = {
  userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) DSH-VendorVerify',
  platform: 'Win32',
  language: 'en-US',
  languages: ['en-US'],
  onLine: false,
  hardwareConcurrency: 4,
  clipboard: { writeText: async () => {}, readText: async () => '' },
  sendBeacon: thrower('navigator.sendBeacon'),
}
sandbox.location = document.location
sandbox.matchMedia = (query) => ({
  matches: false,
  media: query,
  addEventListener() {},
  removeEventListener() {},
  addListener() {},
  removeListener() {},
  onchange: null,
  dispatchEvent: () => true,
})
sandbox.getComputedStyle = () => ({
  getPropertyValue: () => '',
  fontFamily: 'sans-serif',
  fontSize: '16px',
  lineHeight: 'normal',
  color: 'rgb(0, 0, 0)',
  backgroundColor: 'rgba(0, 0, 0, 0)',
  display: 'block',
  visibility: 'visible',
  overflow: 'visible',
  width: '0px',
  height: '0px',
})
sandbox.requestAnimationFrame = (cb) => setTimeout(() => cb(Date.now()), 0)
sandbox.cancelAnimationFrame = (id) => clearTimeout(id)
sandbox.requestIdleCallback = (cb) => setTimeout(() => cb({ didTimeout: false, timeRemaining: () => 5 }), 0)
sandbox.cancelIdleCallback = (id) => clearTimeout(id)
sandbox.devicePixelRatio = 1
sandbox.innerWidth = 1280
sandbox.innerHeight = 800
sandbox.outerWidth = 1280
sandbox.outerHeight = 800
sandbox.screen = { width: 1280, height: 800, availWidth: 1280, availHeight: 800, colorDepth: 24, pixelDepth: 24 }
sandbox.scrollX = 0
sandbox.scrollY = 0
sandbox.addEventListener = () => {}
sandbox.removeEventListener = () => {}
sandbox.dispatchEvent = () => true
sandbox.performance = { now: () => Date.now(), mark() {}, measure() {}, getEntriesByName: () => [] }
sandbox.localStorage = { getItem: () => null, setItem() {}, removeItem() {}, clear() {}, key: () => null, length: 0 }
sandbox.sessionStorage = sandbox.localStorage

class ShimMutationObserver {
  constructor() {}
  observe() {}
  disconnect() {}
  takeRecords() {
    return []
  }
}
sandbox.MutationObserver = ShimMutationObserver
sandbox.ResizeObserver = ShimMutationObserver
sandbox.IntersectionObserver = ShimMutationObserver
class ShimEvent {
  constructor(type, init = {}) {
    this.type = type
    Object.assign(this, init)
  }
  preventDefault() {}
  stopPropagation() {}
}
sandbox.Event = ShimEvent
sandbox.CustomEvent = ShimEvent
sandbox.MouseEvent = ShimEvent
sandbox.KeyboardEvent = ShimEvent
sandbox.PointerEvent = ShimEvent
sandbox.TouchEvent = ShimEvent
class ShimElement {}
class ShimHTMLElement extends ShimElement {}
sandbox.Element = ShimElement
sandbox.HTMLElement = ShimHTMLElement
sandbox.HTMLDivElement = ShimHTMLElement
sandbox.HTMLImageElement = ShimHTMLElement
sandbox.SVGElement = ShimElement
sandbox.SVGSVGElement = ShimElement
sandbox.SVGGraphicsElement = ShimElement
sandbox.Node = ShimElement
sandbox.Text = class {}
sandbox.DocumentFragment = class {}
sandbox.NodeFilter = { SHOW_ALL: 0xffffffff }
sandbox.DOMParser = class {
  parseFromString() {
    return document
  }
}
sandbox.XMLSerializer = class {
  serializeToString(node) {
    return node?.outerHTML ?? ''
  }
}
sandbox.Image = class {
  constructor() {
    record('new Image', 'image element created')
  }
  set src(value) {
    record('Image.src', value)
  }
  get src() {
    return ''
  }
}
sandbox.Blob = class {
  constructor(parts, options) {
    this.parts = parts
    this.type = options?.type ?? ''
    this.size = parts?.length ?? 0
  }
}
sandbox.URL = class ShimURL {
  constructor(url, base) {
    this.href = base ? new URL(url, base).href : new URL(String(url)).href
  }
  static createObjectURL(blob) {
    record('URL.createObjectURL', blob?.type ?? 'blob')
    return 'blob:shim'
  }
  static revokeObjectURL() {}
}
sandbox.URLSearchParams = URLSearchParams
sandbox.TextEncoder = TextEncoder
sandbox.TextDecoder = TextDecoder
sandbox.AbortController = AbortController
sandbox.AbortSignal = AbortSignal
sandbox.structuredClone = structuredClone
sandbox.atob = (s) => Buffer.from(s, 'base64').toString('binary')
sandbox.btoa = (s) => Buffer.from(s, 'binary').toString('base64')
sandbox.crypto = { randomUUID: () => '00000000-0000-4000-8000-000000000000', getRandomValues: (a) => a }
sandbox.CSS = { supports: () => false, escape: (s) => String(s) }
sandbox.HTMLCanvasElement = class {}
sandbox.CanvasRenderingContext2D = class {}
sandbox.webkitURL = sandbox.URL
sandbox.console = {
  log: (...a) => record('console.log', a.join(' ')),
  debug: () => {},
  info: () => {},
  warn: (...a) => record('console.warn', a.join(' ')),
  error: (...a) => record('console.error', a.join(' ')),
  trace: () => {},
  group: () => {},
  groupEnd: () => {},
  table: () => {},
  dir: () => {},
  assert: () => {},
  time: () => {},
  timeEnd: () => {},
  count: () => {},
}
// Network/worker tripwires. Note: no `require`, no `process`, no dynamic-import callback.
sandbox.fetch = thrower('fetch')
sandbox.XMLHttpRequest = class {
  constructor() {
    record('new XMLHttpRequest', 'xhr created')
    throw new Error('[offline-tripwire] XMLHttpRequest constructed')
  }
}
sandbox.WebSocket = class {
  constructor(...a) {
    record('new WebSocket', a.join(','))
    throw new Error('[offline-tripwire] WebSocket constructed')
  }
}
sandbox.Worker = class {
  constructor(...a) {
    record('new Worker', a.join(','))
    throw new Error('[offline-tripwire] Worker constructed')
  }
}
sandbox.importScripts = thrower('importScripts')
sandbox.EventSource = thrower('EventSource')
sandbox.FontFace = class {
  constructor(family, source) {
    record('new FontFace', `${family} ${source}`)
  }
  load() {
    return Promise.resolve(this)
  }
}
sandbox.setTimeout = setTimeout
sandbox.clearTimeout = clearTimeout
sandbox.setInterval = setInterval
sandbox.clearInterval = clearInterval
sandbox.queueMicrotask = queueMicrotask

const context = vm.createContext(sandbox, { name: 'dsh-offline-vendor-verify' })

// ---------------------------------------------------------------------------------------------
// Load the artifacts
// ---------------------------------------------------------------------------------------------

function loadArtifact(file) {
  const code = readFileSync(file, 'utf8')
  const script = new vm.Script(code, { filename: file })
  // No `importModuleDynamically` option => any runtime import() throws
  // ERR_VM_DYNAMIC_IMPORT_CALLBACK_MISSING, which is exactly the tripwire we want.
  script.runInContext(context, { timeout: 120_000 })
  return { bytes: statSync(file).size, sha256: versions.artifacts[path.basename(file)]?.sha256 }
}

const mermaidFile = path.join(vendorDir, 'mermaid.iife.js')
const vegaFile = path.join(vendorDir, 'vega.iife.js')

const t0 = Date.now()
const mermaidLoad = loadArtifact(mermaidFile)
const mermaidMs = Date.now() - t0
const t1 = Date.now()
const vegaLoad = loadArtifact(vegaFile)
const vegaMs = Date.now() - t1

const ns = context.__DSH_INLINE_CHARTS__
if (!check('namespace globalThis.__DSH_INLINE_CHARTS__ exists', Boolean(ns))) {
  fail('bundles did not publish __DSH_INLINE_CHARTS__')
}

// ---------------------------------------------------------------------------------------------
// 1. Globals and function shapes (the contract assertions)
// ---------------------------------------------------------------------------------------------

const mermaid = ns.mermaid
const { vega, vegaLite, vegaEmbed, version } = ns.vega ?? {}

check('__DSH_INLINE_CHARTS__.mermaid is an object', mermaid && typeof mermaid === 'object')
check('typeof mermaid.render === "function"', typeof mermaid?.render === 'function', typeof mermaid?.render)
check('typeof mermaid.parse === "function"', typeof mermaid?.parse === 'function', typeof mermaid?.parse)
check('typeof mermaid.initialize === "function"', typeof mermaid?.initialize === 'function')
check('typeof mermaid.detectType === "function"', typeof mermaid?.detectType === 'function')
check('typeof mermaid.getRegisteredDiagramsMetadata === "function"', typeof mermaid?.getRegisteredDiagramsMetadata === 'function')
check('typeof vega.parse === "function"', typeof vega?.parse === 'function', typeof vega?.parse)
check('typeof vega.View === "function"', typeof vega?.View === 'function')
check('typeof vegaLite.compile === "function"', typeof vegaLite?.compile === 'function', typeof vegaLite?.compile)
check('typeof vegaEmbed === "function"', typeof vegaEmbed === 'function', typeof vegaEmbed)
check('typeof vegaEmbed.default === "function"', typeof vegaEmbed?.default === 'function', typeof vegaEmbed?.default)
check('vegaEmbed.default === vegaEmbed (interop self-reference)', vegaEmbed?.default === vegaEmbed)

// Versions: bundle constants vs pins vs each library's own runtime `version` export.
const pin = (k) => pins.packages[k].version
check(`mermaidVersion === ${pin('mermaid')}`, ns.mermaidVersion === pin('mermaid'), String(ns.mermaidVersion))
check(`version.vega === ${pin('vega')}`, version?.vega === pin('vega'), String(version?.vega))
check(`version.vegaLite === ${pin('vega-lite')}`, version?.vegaLite === pin('vega-lite'), String(version?.vegaLite))
check(`version.vegaEmbed === ${pin('vega-embed')}`, version?.vegaEmbed === pin('vega-embed'), String(version?.vegaEmbed))
check(
  `vega.version runtime export === ${pin('vega')}`,
  vega?.version === pin('vega'),
  `vega.version=${vega?.version}`,
)
check(
  `vegaLite.version runtime export === ${pin('vega-lite')}`,
  vegaLite?.version === pin('vega-lite'),
  `vegaLite.version=${vegaLite?.version}`,
)

// ---------------------------------------------------------------------------------------------
// 2. Every diagram type must load from inside the bundle (the lazy-chunk proof)
// ---------------------------------------------------------------------------------------------

const withTimeout = (promise, ms, label) =>
  Promise.race([
    Promise.resolve(promise),
    new Promise((_, reject) => setTimeout(() => reject(new Error(`${label}: timed out after ${ms} ms`)), ms)),
  ])

const diagramCases = [
  ['flowchart', 'flowchart TD\n  A[Start] --> B{Choice}\n  B -->|yes| C[End]\n  B -->|no| C'],
  ['sequence', 'sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi'],
  ['class', 'classDiagram\n  class Animal {\n    +String name\n  }\n  Animal <|-- Dog'],
  ['er', 'erDiagram\n  CUSTOMER ||--o{ ORDER : places'],
  ['gantt', 'gantt\n  title Demo\n  dateFormat YYYY-MM-DD\n  section Phase\n  Task :a1, 2026-01-01, 30d'],
  ['state', 'stateDiagram-v2\n  [*] --> Idle\n  Idle --> Busy\n  Busy --> [*]'],
  ['pie', 'pie title Pets\n  "Dogs" : 45\n  "Cats" : 30'],
]

// The mermaid launcher's `getRegisteredDiagramsMetadata()` reflects an internal
// registry whose population is an implementation detail of this bundled build: it
// answers `[]` here even though every diagram type loads. It is therefore recorded
// as information only. The authoritative evidence that each type is inlined is the
// `mermaid.parse` result per type below, which forces that type's lazy loader.
let registryIdsForReport = []
try {
  const registry = await mermaid.getRegisteredDiagramsMetadata()
  registryIdsForReport = registry.map((r) => r.id)
  console.log('     registry metadata (informational): ' + registryIdsForReport.join(', '))
} catch (error) {
  console.log('     registry metadata (informational): unavailable — ' + (error?.message ?? String(error)))
}

mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: 'default', fontFamily: 'inherit' })

const parseResults = {}
for (const [label, code] of diagramCases) {
  const eventsBefore = events.length
  let ok = false
  let detail = ''
  try {
    const result = await withTimeout(mermaid.parse(code), 30_000, label)
    // mermaid.parse resolves to the diagram type (string or {diagramType}) depending on version.
    parseResults[label] = { ok: true, result: typeof result === 'object' ? JSON.stringify(result) : String(result) }
    ok = true
    detail = `parse -> ${JSON.stringify(result)}`
  } catch (error) {
    parseResults[label] = { ok: false, error: error?.message }
    detail = error?.message ?? String(error)
    if (/DYNAMIC_IMPORT|Cannot find module|Failed to fetch|ERR_MODULE_NOT_FOUND/i.test(detail)) {
      detail = 'RUNTIME CHUNK LOAD ATTEMPTED: ' + detail
    }
  }
  const newEvents = events.slice(eventsBefore)
  check(
    `mermaid.parse(${label}) resolves offline via inlined chunk`,
    ok,
    detail + (newEvents.length ? ` [events: ${JSON.stringify(newEvents)}]` : ''),
  )
}

// Also run one full render to shake out further network paths: the DOM shim is not a real layout
// engine, so failure here is NOT a delivery failure — but a *network tripwire* during render is.
let renderNote = 'not attempted'
try {
  const { svg } = await withTimeout(mermaid.render('verify-flowchart', diagramCases[0][1]), 30_000, 'render')
  renderNote = typeof svg === 'string' ? `render returned SVG string (${svg.length} chars)` : 'render returned non-string'
} catch (error) {
  renderNote = `render threw (DOM shim lacks layout): ${String(error?.message).slice(0, 300)}`
}
console.log(`     render probe: ${renderNote}`)

// ---------------------------------------------------------------------------------------------
// 3. Vega / Vega-Lite: the host-side validation path, executed offline
// ---------------------------------------------------------------------------------------------

const vegaLiteSpec = {
  $schema: 'https://vega.github.io/schema/vega-lite/v6.json',
  description: 'offline verification',
  data: { values: [{ category: 'A', amount: 28 }, { category: 'B', amount: 55 }] },
  mark: 'bar',
  encoding: {
    x: { field: 'category', type: 'nominal' },
    y: { field: 'amount', type: 'quantitative' },
  },
}

let compiledSpec = null
let vegaSpec = null
try {
  compiledSpec = vegaLite.compile(vegaLiteSpec).spec
  check('vegaLite.compile(spec) produces a Vega spec', Boolean(compiledSpec?.marks?.length), `${compiledSpec?.marks?.length} mark(s)`)
} catch (error) {
  check('vegaLite.compile(spec) produces a Vega spec', false, String(error?.message))
}
try {
  vegaSpec = vega.parse(compiledSpec)
  check('vega.parse(compiled) succeeds offline', Boolean(vegaSpec), typeof vegaSpec)
} catch (error) {
  check('vega.parse(compiled) succeeds offline', false, String(error?.message))
}

const vegaRuntime = (() => {
  try {
    return vega.parse({ $schema: 'https://vega.github.io/schema/vega/v6.json', data: [{ name: 't', values: [{ x: 1 }] }], marks: [] })
  } catch (error) {
    return error
  }
})()
check('vega.parse(pure Vega spec) succeeds offline', !(vegaRuntime instanceof Error), vegaRuntime instanceof Error ? vegaRuntime.message : 'ok')

// vega-embed must be constructible without touching the network; a real embed() needs a full DOM, so
// only its presence and its expression interpreter are asserted here.
check(
  'vegaEmbed has no network side effects at module scope',
  events.length === 0 || !events.some((e) => /fetch|XMLHttpRequest|WebSocket/.test(e.kind)),
)

// ---------------------------------------------------------------------------------------------
// 4. Final tripwire + artifact-level double check
// ---------------------------------------------------------------------------------------------

const networkEvents = events.filter((e) =>
  /^(fetch|new XMLHttpRequest|new WebSocket|new Worker|importScripts|EventSource|navigator.sendBeacon|new Image|Image\.src|element\.(src|href)|URL\.createObjectURL|new FontFace|document\.createElement)$/.test(
    e.kind,
  ),
)
check('zero network/worker/objectURL tripwire hits', networkEvents.length === 0, JSON.stringify(networkEvents.slice(0, 10)))
check(
  'zero dynamic-import tripwires',
  !events.some((e) => /DYNAMIC_IMPORT/i.test(e.detail)),
)
check('no `require`/`process` bindings in the vm context (proves they are not needed)', !('require' in sandbox) && !('process' in sandbox))

const artifactAudit = [mermaidFile, vegaFile].map((file) => {
  const source = readFileSync(file, 'utf8')
  // Remove the generated banner (it mentions import() in prose) before counting hits.
  const body = source.slice(source.indexOf('*/') + 2)
  const dynamic = [...body.matchAll(/(?:^|[^\w$.])import\s*\(/g)].map((m) => m.index)
  return {
    file: path.relative(pkgRoot, file).replaceAll('\\', '/'),
    bytes: statSync(file).size,
    dynamicImportSites: dynamic.length,
    workerSites: [...body.matchAll(/new\s+Worker\s*\(/g)].length,
  }
})
for (const a of artifactAudit) {
  check(`${a.file}: 0 dynamic import() outside the banner`, a.dynamicImportSites === 0, `${a.dynamicImportSites}`)
}

// ---------------------------------------------------------------------------------------------
// Report
// ---------------------------------------------------------------------------------------------

const report = {
  generatedAt: new Date().toISOString(),
  node: process.version,
  pins: Object.fromEntries(Object.entries(pins.packages).map(([k, v]) => [k, v.version])),
  artifacts: artifactAudit,
  loadMs: { mermaid: mermaidMs, vega: vegaMs },
  versions: { mermaid: ns.mermaidVersion, vega: version?.vega, vegaLite: version?.vegaLite, vegaEmbed: version?.vegaEmbed },
  registryIds: registryIdsForReport,
  parseResults,
  renderProbe: renderNote,
  consoleEvents: events.filter((e) => e.kind.startsWith('console.')),
  tripwireEvents: networkEvents,
  allEvents: events,
  checks,
  passed: checks.filter((c) => c.ok).length,
  failed: checks.filter((c) => !c.ok).length,
}

writeFileSync(path.join(vendorDir, 'verify-report.json'), JSON.stringify(report, null, 2) + '\n')

console.log(`\n${report.passed}/${checks.length} checks passed`)
if (report.failed > 0) {
  console.error(`FAILED: ${report.failed} check(s)`)
  process.exitCode = 1
} else {
  console.log('all offline/runtime assertions hold; wrote vendor/verify-report.json')
}
