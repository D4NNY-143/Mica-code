#!/usr/bin/env node
/**
 * build/build-client.mjs — assemble `lib/client.js` (the browser half).
 *
 * There is no bundler here on purpose. The client sources are plain ESM
 * fragments with no JSX and no cross-file module statements; the shipped
 * browser module table is Lazy-CJS, so the whole client half only has to become
 * ONE factory body inside a single function scope plus the two vendor payloads
 * as base64 constants.
 *
 *   node build/build-client.mjs
 *
 * Steps
 *   1. read the client sources (dependency order, see SOURCE_FILES);
 *   2. strip the leading `export ` from top-level declarations and refuse any
 *      surviving module statement (`import`, `export default`, re-export),
 *      naming the offending file and line;
 *   3. read `client/chart.css` and splice it into the css marker of
 *      `client/chart-style.js` as one JSON string literal, so the design system
 *      is authored as CSS and shipped as a single injectable string;
 *   4. read `vendor/mermaid.iife.js` and `vendor/vega.iife.js`, JSON-encode
 *      them and splice them into the two markers of `client/vendor.js`;
 *      a missing payload fails the build loudly WITHOUT writing a broken
 *      `lib/client.js`;
 *   5. emit the exact Lazy-CJS registration wrapper the shipped bundles use,
 *      re-validate the final text (offline and single-file guarantees of
 *      specs.md sections 1.4/5), and write `lib/client.js`.
 */

import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const HERE = dirname(fileURLToPath(import.meta.url))
const PACKAGE_ROOT = resolve(HERE, '..')

/** Module id the loader registers; it must equal `dsh.client`'s package name. */
const MODULE_ID = '@local/inline-charts'

/**
 * Client sources in dependency order: shared helpers first, the entry last so
 * the final `apply`/`inject` declarations are the ones exported. The build
 * order is also the line order inside the factory body.
 */
const SOURCE_FILES = [
  'client/storage.js',
  'client/vendor.js',
  'client/chart-theme.js',
  'client/chart-style.js',
  'client/ui.js',
  'client/chart-motion.js',
  'client/mermaid-card.js',
  'client/vega-card.js',
  'client/fence.js',
  'client/index.js',
]

/** Vendor payloads spliced into `client/vendor.js`. */
const VENDOR_PARTS = [
  { marker: 'mermaid-src', file: 'vendor/mermaid.iife.js', constant: 'MERMAID_SRC' },
  { marker: 'vega-src', file: 'vendor/vega.iife.js', constant: 'VEGA_SRC' },
]

/** The design-system stylesheet, spliced into `client/chart-style.js`. */
const CSS_PART = { marker: 'css', file: 'client/chart.css', constant: 'CHART_STYLESHEET' }

/**
 * Abort the build with an actionable message.
 * @param {string} message - what went wrong and what to do.
 * @returns {never}
 */
function fail(message) {
  console.error('\n[build-client] BUILD FAILED\n')
  console.error(message)
  console.error('\nlib/client.js was NOT written. Nothing to retry: fix the cause above.\n')
  process.exit(1)
}

/**
 * Read one package-relative text file.
 * @param {string} relativePath - path inside the package.
 * @returns {string} file text.
 */
function readSource(relativePath) {
  const absolute = join(PACKAGE_ROOT, relativePath)
  if (!existsSync(absolute)) {
    fail(`Missing client source: ${relativePath}\nExpected at ${absolute}`)
  }
  return readFileSync(absolute, 'utf8')
}

/**
 * Strip top-level `export ` keywords and reject every other module statement.
 * @param {string} text - the ESM fragment.
 * @param {string} relativePath - file name used in diagnostics.
 * @returns {string} the fragment with no module syntax.
 */
function stripModuleSyntax(text, relativePath) {
  const lines = text.split(/\r?\n/)
  const out = []
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index]
    const trimmed = line.trimStart()
    const where = `${relativePath}:${index + 1}`
    if (/^import\b/.test(trimmed) || /^import\s*\(/.test(trimmed)) {
      fail(`${where}: module statement found: "${trimmed}"\nClient sources must not contain module statements; everything shares one factory scope.`)
    }
    if (/^export\s+default\b/.test(trimmed)) {
      fail(`${where}: "export default" found: "${trimmed}"\nUse a named export; the wrapper exports apply/inject only.`)
    }
    if (/^export\s*\{/.test(trimmed) || /^export\s*\*/.test(trimmed)) {
      fail(`${where}: re-export found: "${trimmed}"\nClient sources must not re-export anything.`)
    }
    if (/^export\s+/.test(trimmed)) {
      const indent = line.slice(0, line.length - trimmed.length)
      out.push(indent + trimmed.slice('export '.length))
      continue
    }
    out.push(line)
  }
  return out.join('\n')
}

/**
 * Turn one payload into a JavaScript string literal that is byte-exact.
 * `JSON.stringify` escapes quotes, backslashes, control characters and
 * newlines; U+2028/U+2029 are left raw by `JSON.stringify`, so they are escaped
 * explicitly (legal unescaped in modern string literals, but escaping them
 * keeps the literal safe for every parser and every transport).
 * @param {string} payload - the vendor source text.
 * @param {string} file - vendor file name, for diagnostics.
 * @returns {string} the string literal, including its quotes.
 */
function jsonStringLiteral(payload, file) {
  const literal = JSON.stringify(payload)
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029')
  // Round-trip proof: the literal must decode back to the exact payload text.
  if (JSON.parse(literal) !== payload) {
    fail(`${file}: JSON.stringify could not reproduce the payload losslessly.`)
  }
  if (!/^"[\s\S]*"$/.test(literal) || literal.length < 2) {
    fail(`${file}: the produced literal is not a JSON string.`)
  }
  return literal
}

/**
 * Splice one vendor payload into the marker of `client/vendor.js`.
 * @param {string} source - the vendor.js text.
 * @param {{ marker: string, file: string, constant: string }} part - payload descriptor.
 * @returns {{ source: string, bytes: number, literalBytes: number, path: string, literal: string }} updated text and sizes.
 */
function embedVendorPayload(source, part) {
  const absolute = join(PACKAGE_ROOT, part.file)
  const command = 'node build/build-vendor.mjs'
  if (!existsSync(absolute)) {
    fail(
      `Missing vendor payload: ${part.file}\n` +
      `Expected at ${absolute}\n\n` +
      'The two pinned, offline vendor bundles are built by the vendor step. Run it first:\n\n' +
      `    ${command}\n\n` +
      'If that step is already running, wait for it and run this command again. lib/client.js is only\n' +
      'written once BOTH vendor/mermaid.iife.js and vendor/vega.iife.js exist, so the browser half can\n' +
      'never be emitted with an empty chart engine.',
    )
  }
  const size = statSync(absolute).size
  if (size === 0) {
    fail(`Vendor payload ${part.file} is empty (0 bytes). Re-run ${command}.`)
  }
  const payload = readFileSync(absolute, 'utf8')
  const literal = jsonStringLiteral(payload, part.file)
  const marker = new RegExp(`(\\/\\* @inline-charts:vendor:${part.marker} \\*\\/) ''`)
  if (!marker.test(source)) {
    fail(
      `client/vendor.js no longer contains the marker for ${part.constant}.\n` +
      `Restore the line:  /* @inline-charts:vendor:${part.marker} */ ''`,
    )
  }
  return {
    // A replacement FUNCTION, not a string: the payload is minified JavaScript
    // and contains `$&`, `$'`, `` $` `` and `$1` sequences that a string
    // replacement would interpret as substitution patterns and corrupt.
    source: source.replace(marker, (_match, markerText) => `${markerText} ${literal}`),
    bytes: size,
    literalBytes: Buffer.byteLength(literal, 'utf8'),
    path: part.file,
    literal,
  }
}

/**
 * Refuse a stylesheet that would break the offline guarantee.
 *
 * The CSS is client-owned code (it is NOT part of the blanked-out vendor
 * region), so it has to satisfy the same "no network" rule as the JavaScript —
 * and it must not pull in a font or an image from anywhere.
 * @param css - the `client/chart.css` text.
 * @param file - file name for diagnostics.
 * @returns {void}
 */
function assertCssGuarantees(css, file) {
  const needles = [
    ['an @import rule', '@import'],
    ['an external reference (url())', 'url('],
    ['an absolute https URL', 'https://'],
    ['an absolute http URL', 'http://'],
  ]
  for (const [what, needle] of needles) {
    if (css.includes(needle)) {
      fail(`${file} contains ${what} (${JSON.stringify(needle)}).\nThe design system must stay offline: no external font, image or stylesheet.`)
    }
  }
}

/**
 * Splice `client/chart.css` into the css marker of `client/chart-style.js`.
 *
 * The stylesheet ships as a JSON string literal for the same reason the vendors
 * do: one escaping rule for every payload, and a round-trip check that proves the
 * literal decodes back to the exact CSS text.
 * @returns {{ source: string, bytes: number, literalBytes: number, path: string, literal: string }} the updated source and sizes.
 */
function embedCssPayload() {
  const absolute = join(PACKAGE_ROOT, CSS_PART.file)
  if (!existsSync(absolute)) {
    fail(`Missing stylesheet: ${CSS_PART.file}\nExpected at ${absolute}`)
  }
  const css = readFileSync(absolute, 'utf8')
  if (css.trim().length === 0) fail(`${CSS_PART.file} is empty.`)
  assertCssGuarantees(css, CSS_PART.file)
  const literal = jsonStringLiteral(css, CSS_PART.file)
  const source = readSource('client/chart-style.js')
  const marker = new RegExp(`(\\/\\* @inline-charts:${CSS_PART.marker} \\*\\/) ''`)
  if (!marker.test(source)) {
    fail(
      `client/chart-style.js no longer contains the marker for ${CSS_PART.constant}.\n` +
      `Restore the line:  /* @inline-charts:${CSS_PART.marker} */ ''`,
    )
  }
  return {
    // A replacement FUNCTION, not a string: the CSS contains `$` sequences in
    // its `content:` and `var(--x, $...)`-like text that a string replacement
    // would read as substitution patterns.
    source: source.replace(marker, (_match, markerText) => `${markerText} ${literal}`),
    bytes: Buffer.byteLength(css, 'utf8'),
    literalBytes: Buffer.byteLength(literal, 'utf8'),
    path: CSS_PART.file,
    literal,
  }
}

/**
 * Refuse output that would break the offline or single-file guarantees.
 * The same needles are asserted by `test/client.test.mjs`, so a bundle the
 * tests would reject never reaches the disk.
 *
 * IMPORTANT: the vendor payload literals legitimately CONTAIN these
 * substrings — the mermaid artifact alone has 57 `http://`, 61 `https://`,
 * 14 `src=`, 2 `import ` and one `new Worker` (the optional ELK layout
 * worker) inside its own code. They are data inside a string literal that is
 * executed as the pinned engine, not references the client half follows, so
 * this check runs on the bundle with both payload literals blanked out, and
 * the payload region gets its own narrower check below.
 * @param {string} text - the assembled bundle with the payload literals removed.
 * @returns {void}
 */
function assertBundleGuarantees(text) {
  const needles = [
    ['a module statement remains', 'import '],
    ['a dynamic module call remains', 'import('],
    ['an absolute https URL is present', 'https://'],
    ['an absolute http URL is present', 'http://'],
    ['a Worker is constructed', 'new Worker'],
    ['an external resource reference (src=) is present', 'src='],
    ['a surviving ES module declaration is present', 'export '],
  ]
  for (const [what, needle] of needles) {
    if (text.includes(needle)) fail(`Final bundle rejected (client code): ${what} (${JSON.stringify(needle)}).`)
  }
  if (/^\s*import\b/m.test(text)) fail('Final bundle rejected: an import statement remains.')
  if (/^\s*export\b/m.test(text)) fail('Final bundle rejected: an export statement remains.')
  if (!/function\s+apply\s*\(/.test(text)) fail('Final bundle rejected: no apply() function found.')
  if (!/const\s+inject\s*=/.test(text)) fail('Final bundle rejected: no inject declaration found.')
}

/**
 * Check the vendor payload region: it may contain URLs and worker code, but it
 * must not contain a dynamic module call, which would be a way out of the
 * single-file bundle.
 * @param {{ literal: string, path: string }[]} reports - the embedded payloads.
 * @returns {void}
 */
function assertVendorPayloads(reports) {
  for (const report of reports) {
    for (const needle of ['import(', 'import (', 'import.meta']) {
      if (report.literal.includes(needle)) {
        fail(
          `Vendor payload ${report.path} contains ${JSON.stringify(needle)}.\n` +
          'The embedded engine must be a self-contained IIFE with no dynamic module loading; ' +
          'rebuild the payload with build/build-vendor.mjs in IIFE format.',
        )
      }
    }
  }
}

/**
 * Build the bundle.
 * @returns {void}
 */
function main() {
  const vendorSource = readSource('client/vendor.js')
  let withVendors = vendorSource
  const embedReport = []
  for (const part of VENDOR_PARTS) {
    const embedded = embedVendorPayload(withVendors, part)
    withVendors = embedded.source
    embedReport.push(embedded)
  }

  // The stylesheet travels the same way as the engines: as one literal.
  const cssEmbedded = embedCssPayload()

  const parts = []
  const lineReport = []
  for (const relativePath of SOURCE_FILES) {
    let text = readSource(relativePath)
    if (relativePath === 'client/vendor.js') text = withVendors
    if (relativePath === 'client/chart-style.js') text = cssEmbedded.source
    const stripped = stripModuleSyntax(text, relativePath)
    lineReport.push({ file: relativePath, lines: stripped.split('\n').length, bytes: Buffer.byteLength(stripped, 'utf8') })
    parts.push(
      `/* ==== ${relativePath} ${'='.repeat(Math.max(1, 60 - relativePath.length))} */\n` +
      stripped.replace(/\s*$/, '') + '\n',
    )
  }
  const body = parts.join('\n')

  // Compile-only check. The client sources share ONE function scope, so a name
  // declared twice across two files is a hard SyntaxError in the browser; this
  // catches that (and any other syntax error) here instead, without running
  // anything. A parse-only factory wrapper keeps `return` legal at its top level.
  try {
    // eslint-disable-next-line no-new-func -- build-time compile probe
    new Function('require', 'exports', body)
  } catch (error) {
    fail(
      'The concatenated factory body does not compile; two client sources probably share a name.\n' +
      `Parser said: ${error instanceof Error ? error.message : String(error)}\n\n` +
      lineReport.map((row) => `  ${row.file}: ${row.lines} lines`).join('\n'),
    )
  }

  const banner = [
    '/*',
    ' * @local/inline-charts - generated browser bundle. DO NOT EDIT.',
    ' *',
    ' * Built from client/** and the two pinned vendor payloads by',
    ' *   node build/build-client.mjs',
    ' * Sources: ' + SOURCE_FILES.join(', ') + '.',
    ' * The vendor engines travel as JSON-escaped string literals inside this file',
    ' * and are executed once per page on the first chart render (client/vendor.js).',
    ' */',
  ].join('\n')

  const output = [
    banner,
    'window.__ModuleLoader__.load({id:`' + MODULE_ID + '`,factory:require=>{var module={exports:{}};var exports=module.exports;',
    'var React=require("react");',
    body,
    'exports.apply=apply;exports.inject=inject;',
    // The client test drives the pure colour/palette helpers, which the card
    // components cannot expose through props. Appended only when declared, so a
    // build without them stays valid.
    'if (typeof __internals !== "undefined") exports.__internals=__internals;',
    'return module.exports}});',
    '//# sourceURL=inline-charts-client.js',
    '',
  ].join('\n')

  // The client-owned text is the bundle with both payload literals blanked:
  // only that region must satisfy the offline / single-file needles.
  const clientOnly = embedReport.reduce(
    (text, report) => text.split(report.literal).join("''"),
    output,
  )
  assertBundleGuarantees(clientOnly)
  assertVendorPayloads(embedReport)

  const target = join(PACKAGE_ROOT, 'lib', 'client.js')
  mkdirSync(dirname(target), { recursive: true })
  writeFileSync(target, output, 'utf8')

  const bytes = Buffer.byteLength(output, 'utf8')
  const payloadBytes = embedReport.reduce((sum, report) => sum + report.bytes, 0)
  const literalBytes = embedReport.reduce((sum, report) => sum + report.literalBytes, 0)
  console.log('[build-client] wrote lib/client.js')
  console.log(`[build-client] total size: ${bytes} B (${(bytes / 1024).toFixed(1)} KiB)`)
  console.log(
    `[build-client] stylesheet ${cssEmbedded.path}: ${cssEmbedded.bytes} B -> ${cssEmbedded.literalBytes} B literal`,
  )
  for (const part of embedReport) {
    console.log(
      `[build-client] vendor ${part.path}: ${part.bytes} B payload -> ${part.literalBytes} B literal ` +
      `(+${(100 * (part.literalBytes / part.bytes - 1)).toFixed(1)}% escaping)`,
    )
  }
  console.log(
    `[build-client] payloads ${payloadBytes} B as JSON literals ${literalBytes} B ` +
    `(base64 would have been ${Math.round(payloadBytes * 4 / 3)} B)`,
  )
  for (const row of lineReport) {
    console.log(`[build-client]   ${row.file.padEnd(26)} ${String(row.lines).padStart(5)} lines  ${String(row.bytes).padStart(8)} B`)
  }
}

main()
