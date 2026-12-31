/**
 * inline-charts — offline vendor payload loading (browser half).
 *
 * FORMAT DECISION (documented; approved by the lead, recorded in specs.md by
 * the lead): the two vendor bundles are embedded as PLAIN JAVASCRIPT STRING
 * LITERALS produced by `JSON.stringify(payload)` in `build/build-client.mjs`.
 *
 *   var MERMAID_SRC = "<json-escaped vendor source>";
 *   var VEGA_SRC = "<json-escaped vendor source>";
 *
 * Rationale: a JSON string literal is a valid JavaScript string literal
 * (JSON strings are a subset of JS string literals) and `JSON.stringify`
 * escapes quotes, backslashes, control characters and newlines losslessly,
 * so the embedded text is byte-exact and needs no decode step at runtime.
 * Base64 was the earlier format and cost ~1/3 more bytes for nothing
 * (6 239 421 B of payloads became ~8 320 000 B of base64); the escaped
 * literal form costs only ~2.5%. The build additionally escapes U+2028 and
 * U+2029, which `JSON.stringify` leaves raw (they are legal in modern string
 * literals, but escaping them keeps the literal safe for any parser).
 *
 * The two `*_SRC` variables are EMPTY here: `build/build-client.mjs` replaces
 * the marker comment plus the empty literal with the real JSON string and
 * fails loudly when `vendor/mermaid.iife.js` or `vendor/vega.iife.js` is
 * missing.
 *
 * EXECUTION MODEL
 *   Execution happens ONCE per payload and only on the first card render that
 *   needs it — never when the plugin module is materialized, so the plugin
 *   costs nothing until a chart appears.
 *   The payload is executed with
 *       new Function('globalThis', 'self', 'window', 'document', source)
 *   called with the REAL page objects, which is what the vendor bundles and
 *   the page's own module loader expect. Both artifacts are IIFE-format with
 *   no `document.currentScript` dependence, so a function scope is equivalent
 *   to a classic `<script>` load. Every failure is returned as a value
 *   (`{ ok: false, error }`); nothing here throws into a React render.
 *
 * VEGA-LITE
 *   `inline_vega` receives the raw, already Host-validated spec and hands it to
 *   `vegaEmbed`, which compiles Vega-Lite itself. The `vegaLite` member of the
 *   namespace is therefore not needed for rendering; it is only exposed so the
 *   card can report a version and so a future caller may compile explicitly.
 *
 * This file is a plain ESM fragment with no JSX and no imports; the build
 * concatenates it into one factory scope (see `build/build-client.mjs`).
 */

/** Global namespace the two vendor entries publish their exports on. */
const VENDOR_NAMESPACE = '__DSH_INLINE_CHARTS__'

/** Memoized result per payload: null until the first request, then a verdict. */
const vendorVerdicts = { mermaid: null, vega: null }

/** Mermaid bundle source, spliced in as a JSON string literal by the build. */
var MERMAID_SRC =
  /* @inline-charts:vendor:mermaid-src */ '';

/** Vega / Vega-Lite / vega-embed bundle source, spliced in by the build. */
var VEGA_SRC =
  /* @inline-charts:vendor:vega-src */ '';

/**
 * The real page global object (`window` in a browser frame).
 * @returns the global object, or null when none exists.
 */
function pageGlobalObject() {
  if (typeof globalThis !== 'undefined' && globalThis !== null) return globalThis
  if (typeof window !== 'undefined' && window !== null) return window
  return null
}

/**
 * Normalize anything thrown or rejected into an Error instance.
 * @param cause - thrown value.
 * @param context - short label used when the cause carries no message.
 * @returns an Error instance.
 */
function vendorError(cause, context) {
  if (cause instanceof Error) return cause
  const text = typeof cause === 'string' && cause.length > 0 ? cause : context
  return new Error(text)
}

/**
 * Read the shared vendor namespace off the page.
 * @param page - page global object.
 * @returns the namespace object, or null when no bundle published one.
 */
function readVendorNamespace(page) {
  const namespace = page[VENDOR_NAMESPACE]
  if (namespace === null || typeof namespace !== 'object') return null
  return namespace
}

/**
 * `vega-embed` ships as an ESM namespace in some builds; accept both shapes.
 * @param candidate - value read from the namespace.
 * @returns a callable embed function, or undefined.
 */
function embedFunctionOf(candidate) {
  if (typeof candidate === 'function') return candidate
  if (candidate !== null && typeof candidate === 'object' && typeof candidate.default === 'function') {
    return candidate.default
  }
  return undefined
}

/**
 * Execute one vendor payload once, then collect its exports.
 * @param part - `'mermaid'` or `'vega'`.
 * @returns `{ ok: true, value }` or `{ ok: false, error }`; memoized per page.
 */
function executeVendorPart(part) {
  const cached = vendorVerdicts[part]
  if (cached !== null) return cached
  const page = pageGlobalObject()
  if (page === null) {
    const verdict = { ok: false, error: new Error('inline-charts: no page global object is reachable') }
    vendorVerdicts[part] = verdict
    return verdict
  }
  const source = part === 'mermaid' ? MERMAID_SRC : VEGA_SRC
  let verdict
  try {
    if (typeof source !== 'string' || source.length === 0) {
      throw new Error('inline-charts: the embedded ' + part + ' source is empty; rebuild with build/build-client.mjs')
    }
    // The real page objects are injected under the names the bundles expect.
    // The payload text is executed as-is: no decode step, no eval of a string
    // that came from the network, and the source is already in the bundle.
    const pageDocument = page.document === undefined ? null : page.document
    const run = new Function('globalThis', 'self', 'window', 'document', source)
    run.call(page, page, page, page, pageDocument)
    const namespace = readVendorNamespace(page)
    if (namespace === null) {
      throw new Error('inline-charts: the ' + part + ' bundle did not publish ' + VENDOR_NAMESPACE)
    }
    if (part === 'mermaid') {
      const mermaid = namespace.mermaid
      if (mermaid === null || (typeof mermaid !== 'object' && typeof mermaid !== 'function')) {
        throw new Error('inline-charts: ' + VENDOR_NAMESPACE + '.mermaid is missing after execution')
      }
      if (typeof mermaid.initialize !== 'function' || typeof mermaid.render !== 'function') {
        throw new Error('inline-charts: the mermaid bundle exposes no initialize()/render()')
      }
      verdict = { ok: true, value: mermaid }
    } else {
      const group = namespace.vega
      if (group === null || typeof group !== 'object') {
        throw new Error('inline-charts: ' + VENDOR_NAMESPACE + '.vega is missing after execution')
      }
      const vegaEmbed = embedFunctionOf(group.vegaEmbed)
      if (vegaEmbed === undefined) {
        throw new Error('inline-charts: the vega bundle exposes no vega-embed function')
      }
      const versions = group.versions !== null && typeof group.versions === 'object' ? group.versions : {}
      verdict = {
        ok: true,
        value: {
          vega: group.vega === undefined ? null : group.vega,
          vegaLite: group.vegaLite === undefined ? null : group.vegaLite,
          vegaEmbed,
          versions,
        },
      }
    }
  } catch (cause) {
    verdict = { ok: false, error: vendorError(cause, 'inline-charts: executing the ' + part + ' bundle failed') }
  }
  vendorVerdicts[part] = verdict
  return verdict
}

/**
 * Load (decode once, execute once, memoize) the Mermaid bundle.
 * @returns `{ ok: true, value: mermaid }` or `{ ok: false, error }`.
 */
export function loadMermaid() {
  return executeVendorPart('mermaid')
}

/**
 * Load the Vega / Vega-Lite / vega-embed bundle.
 * @returns `{ ok: true, value: { vega, vegaLite, vegaEmbed, versions } }` or `{ ok: false, error }`.
 */
export function loadVega() {
  return executeVendorPart('vega')
}

/**
 * Report the pinned vendor versions collected from the namespace, if any.
 * @returns a short human-readable version summary.
 */
export function vendorVersionSummary() {
  const page = pageGlobalObject()
  const namespace = page === null ? null : readVendorNamespace(page)
  const group = namespace === null ? null : namespace.vega
  const versions = group !== null && typeof group === 'object' && group.versions !== null && typeof group.versions === 'object'
    ? group.versions
    : {}
  const parts = []
  if (typeof versions.vega === 'string') parts.push('vega ' + versions.vega)
  if (typeof versions.vegaLite === 'string') parts.push('vega-lite ' + versions.vegaLite)
  if (typeof versions.vegaEmbed === 'string') parts.push('vega-embed ' + versions.vegaEmbed)
  return parts.join(', ')
}
