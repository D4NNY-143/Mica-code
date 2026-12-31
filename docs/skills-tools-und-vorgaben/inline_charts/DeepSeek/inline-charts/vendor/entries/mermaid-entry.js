/**
 * mermaid-entry.js — esbuild entry for the offline mermaid vendor bundle.
 *
 * Built by `build/build-vendor.mjs` into `vendor/mermaid.iife.js`:
 *   platform 'browser', format 'iife', bundle true, splitting false, minify true, target 'es2022'.
 *
 * Contract (specs.md §4.1): the bundle publishes exactly one global:
 *   globalThis.__DSH_INLINE_CHARTS__.mermaid        -> the mermaid API object
 *   globalThis.__DSH_INLINE_CHARTS__.mermaidVersion -> the bundled mermaid version string
 *
 * WHY the ESM entry (`mermaid` -> dist/mermaid.core.mjs) and not the pre-bundled UMD:
 *   mermaid.core.mjs registers diagram types lazily: each type is a plugin
 *   `{ id, detector, loader }` whose loader is `() => import('./chunks/mermaid.core/<name>-<hash>.mjs')`
 *   with a *literal* specifier (37 sites, 0 computed — see vendor/mermaid-source-analysis.json).
 *   esbuild with `bundle: true` and `splitting: false` resolves every one of those literal dynamic
 *   imports and inlines the chunk into the same IIFE, turning `import()` into a
 *   `Promise.resolve().then(() => init_chunk())` call. The produced artifact therefore contains no
 *   `import()` at all and cannot fetch a chunk at render time. `build/build-vendor.mjs` asserts that
 *   (zero dynamic-import sites in the artifact); if mermaid ever ships a computed specifier the build
 *   fails and the documented fallback (`mermaid/dist/mermaid.min.js`, the pre-bundled UMD with 0
 *   dynamic imports) is used instead.
 *
 * The entry is side-effect only: with `format: 'iife'` esbuild discards entry exports, so the global
 * assignment below IS the interface.
 */
import mermaid from 'mermaid'

// Version string, replaced at build time by esbuild `define` with the exact installed version.
// eslint-disable-next-line no-undef
const MERMAID_VERSION = __DSH_VENDOR_MERMAID_VERSION__

const namespace = (globalThis.__DSH_INLINE_CHARTS__ ||= {})
namespace.mermaid = mermaid
namespace.mermaidVersion = MERMAID_VERSION

export default mermaid
