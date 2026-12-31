/**
 * vega-entry.js — esbuild entry for the offline Vega / Vega-Lite / vega-embed vendor bundle.
 *
 * Built by `build/build-vendor.mjs` into `vendor/vega.iife.js`:
 *   platform 'browser', format 'iife', bundle true, splitting false, minify true, target 'es2022'.
 *
 * Contract (specs.md §4.1): the bundle publishes exactly one global:
 *   globalThis.__DSH_INLINE_CHARTS__.vega = { vega, vegaLite, vegaEmbed, version }
 *     vega      -> vega namespace       (vega.parse, vega.View, ...)
 *     vegaLite  -> vega-lite namespace  (vegaLite.compile, ...)
 *     vegaEmbed -> the callable embed function (vegaEmbed.default is a self-reference so that both
 *                  `vegaEmbed(node, spec, opts)` and CJS-style `vegaEmbed.default(...)` work)
 *     version   -> { vega, vegaLite, vegaEmbed } exact pinned version strings
 *
 * vega, vega-lite and vega-embed are resolved from ONE node_modules tree (pnpm links the
 * vega-embed peer dependencies to the versions pinned in package.json), so the compiled Vega spec
 * produced by `vegaLite.compile()` is understood by the same `vega` instance that vega-embed uses.
 * build/build-vendor.mjs verifies that the resolved versions match the pins before bundling.
 *
 * Network note: vega's data loader contains `fetch`/XHR code paths, but they execute only when a
 * spec loads external data (`data.url`, `url` marks). The host half rejects those, and for inline
 * `data.values` no loader call is ever made — see vendor/README.md "Offline proof".
 */
import * as vega from 'vega'
import * as vegaLite from 'vega-lite'
import * as vegaEmbedNamespace from 'vega-embed'

// Version strings, replaced at build time by esbuild `define` with the exact installed versions.
// eslint-disable-next-line no-undef
const VEGA_VERSION = __DSH_VENDOR_VEGA_VERSION__
// eslint-disable-next-line no-undef
const VEGA_LITE_VERSION = __DSH_VENDOR_VEGA_LITE_VERSION__
// eslint-disable-next-line no-undef
const VEGA_EMBED_VERSION = __DSH_VENDOR_VEGA_EMBED_VERSION__

// vega-embed's package `exports` maps "." to the ESM build `build/embed.js`, whose ONLY export on the
// ESM side is the default (verified: no named `embed` export exists, so no fallback is attempted
// here — esbuild would warn about a permanently-undefined named import).
const vegaEmbed = vegaEmbedNamespace.default ?? vegaEmbedNamespace

if (typeof vegaEmbed !== 'function') {
  throw new Error('vega-embed did not expose a callable default export')
}

// Self-reference: some consumers (and the task's contract assertions) read `vegaEmbed.default`.
if (typeof vegaEmbed === 'function' && typeof vegaEmbed.default !== 'function') {
  Object.defineProperty(vegaEmbed, 'default', {
    value: vegaEmbed,
    enumerable: false,
    writable: false,
    configurable: true,
  })
}

const namespace = (globalThis.__DSH_INLINE_CHARTS__ ||= {})
namespace.vega = {
  vega,
  vegaLite,
  vegaEmbed,
  version: {
    vega: VEGA_VERSION,
    vegaLite: VEGA_LITE_VERSION,
    vegaEmbed: VEGA_EMBED_VERSION,
  },
}

export { vega, vegaLite, vegaEmbed }
