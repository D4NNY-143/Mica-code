/**
 * inspect-mermaid-source.mjs — pre-build source inspection of the installed `mermaid` package.
 *
 * WHY THIS EXISTS
 * ---------------
 * Mermaid 11+ ships a *code-split* ESM build: `dist/mermaid.core.mjs` is a small core that
 * registers diagram types whose implementations live in `dist/chunks/mermaid.core/*.mjs` and are
 * pulled in with **dynamic `import()`** at (or near) render time. A DSH vendor bundle must be one
 * self-contained offline file with zero runtime chunk fetches, so before choosing a bundling
 * strategy we must know the *shape* of those dynamic imports:
 *
 *   - literal specifier, e.g. import('./chunks/mermaid.core/flowchart-v2-abc123.mjs')
 *       -> esbuild (bundle: true, format: 'iife', splitting: false) resolves and INLINES it,
 *          so the chunk never exists at runtime and no fetch is possible.
 *   - computed specifier, e.g. import(`./chunks/mermaid.core/${name}-${hash}.mjs`)
 *       -> esbuild CANNOT resolve it; it stays in the output as a real runtime `import()`,
 *          which in an IIFE/inline-script context is a network fetch (and would 404 offline).
 *          That case forces the pre-bundled `dist/mermaid.min.js` fallback.
 *
 * This script records the evidence both ways and writes it to vendor/mermaid-source-analysis.json
 * so the decision is reproducible rather than asserted.
 *
 * Run: node ./build/inspect-mermaid-source.mjs
 */
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync, statSync, writeFileSync, mkdirSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const require = createRequire(import.meta.url)
const here = path.dirname(fileURLToPath(import.meta.url))
const pkgRoot = path.resolve(here, '..')
const vendorDir = path.join(pkgRoot, 'vendor')

/** Every `import(` / `import (` occurrence that is a *dynamic* import (not `import.meta`). */
function findDynamicImports(source) {
  const hits = []
  const re = /(^|[^\w$.])import\s*\(/g
  let m
  while ((m = re.exec(source)) !== null) {
    const at = m.index + m[1].length
    hits.push({ offset: at, context: source.slice(at, at + 160).replace(/\s+/g, ' ') })
  }
  return hits
}

/** Static `from '<specifier>'` / bare `import '<specifier>'` specifiers. */
function findStaticSpecifiers(source) {
  const out = new Set()
  for (const m of source.matchAll(/(?:from|import)\s*['"]([^'"]+)['"]/g)) out.add(m[1])
  return [...out]
}

function fileInfo(file) {
  const source = readFileSync(file, 'utf8')
  const bytes = Buffer.byteLength(source)
  const dyn = findDynamicImports(source)
  const literal = dyn.filter((h) => /^import\s*\(\s*['"]/.test(h.context))
  const computed = dyn.filter((h) => !/^import\s*\(\s*['"]/.test(h.context))
  return {
    file: path.relative(pkgRoot, file).replaceAll('\\', '/'),
    bytes,
    sha256: createHash('sha256').update(source).digest('hex'),
    dynamicImports: dyn.length,
    literalDynamicImports: literal.length,
    computedDynamicImports: computed.length,
    dynamicImportSamples: dyn.slice(0, 12),
    staticSpecifiers: findStaticSpecifiers(source),
  }
}

const mermaidDir = path.join(pkgRoot, 'node_modules', 'mermaid')
const mermaidPkg = require(path.join(mermaidDir, 'package.json'))
const distDir = path.join(mermaidDir, 'dist')

// Count and size the lazy chunk payloads each dist entry would need at runtime.
function chunkStats(dir, prefix) {
  const out = {}
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name)
      if (e.isDirectory()) walk(p)
      else if (e.name.endsWith('.mjs')) {
        out[prefix + '/' + path.relative(dir, p).replaceAll('\\', '/')] = statSync(p).size
      }
    }
  }
  if (statSync(dir, { throwIfNoEntry: false })?.isDirectory()) walk(dir)
  return out
}

const chunks = {
  ...chunkStats(path.join(distDir, 'chunks', 'mermaid.core'), 'chunks/mermaid.core'),
  ...chunkStats(path.join(distDir, 'chunks', 'mermaid.esm'), 'chunks/mermaid.esm'),
}

const report = {
  generatedAt: new Date().toISOString(),
  mermaidVersion: mermaidPkg.version,
  mermaidExports: mermaidPkg.exports,
  entries: {},
  chunkFileCount: Object.keys(chunks).length,
  chunkTotalBytes: Object.values(chunks).reduce((a, b) => a + b, 0),
  chunkLargest: Object.entries(chunks)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
    .map(([name, bytes]) => ({ name, bytes })),
}

for (const name of ['mermaid.core.mjs', 'mermaid.esm.mjs', 'mermaid.min.js']) {
  const f = path.join(distDir, name)
  if (!statSync(f, { throwIfNoEntry: false })?.isFile()) continue
  const info = name.endsWith('.min.js') ? minimalUmdInfo(f) : fileInfo(f)
  report.entries[name] = info
}

/** The pre-bundled UMD file is 5 MB; do not read it as UTF-8 text twice. */
function minimalUmdInfo(file) {
  const buf = readFileSync(file)
  const text = buf.toString('utf8') // keep it simple: one pass, 5.5 MB is fine
  const dyn = findDynamicImports(text)
  return {
    file: path.relative(pkgRoot, file).replaceAll('\\', '/'),
    bytes: buf.byteLength,
    sha256: createHash('sha256').update(buf).digest('hex'),
    dynamicImports: dyn.length,
    literalDynamicImports: dyn.filter((h) => /^import\s*\(\s*['"]/.test(h.context)).length,
    computedDynamicImports: dyn.filter((h) => !/^import\s*\(\s*['"]/.test(h.context)).length,
    dynamicImportSamples: dyn.slice(0, 12),
    setsGlobal: /globalThis\.mermaid|global\.mermaid\s*=/.test(text),
    hasSourceMappingURL: /sourceMappingURL/.test(text.slice(-400)),
  }
}

mkdirSync(vendorDir, { recursive: true })
const outFile = path.join(vendorDir, 'mermaid-source-analysis.json')
writeFileSync(outFile, JSON.stringify(report, null, 2) + '\n')

console.log(`mermaid@${report.mermaidVersion}`)
console.log(`lazy chunk files: ${report.chunkFileCount} (${report.chunkTotalBytes} bytes total)`)
for (const [name, info] of Object.entries(report.entries)) {
  console.log(
    `  ${name.padEnd(22)} ${String(info.bytes).padStart(9)} B  dynamic import(): ` +
      `${info.dynamicImports} (literal ${info.literalDynamicImports}, computed ${info.computedDynamicImports})`,
  )
}
console.log(`wrote ${path.relative(pkgRoot, outFile)}`)
