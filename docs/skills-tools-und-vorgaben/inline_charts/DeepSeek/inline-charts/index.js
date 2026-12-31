/**
 * inline-charts — Host half.
 *
 * Registers four model-facing tools and nothing else:
 *
 * - `inline_mermaid` / `inline_vega` validate a diagram source or chart spec and
 *   return the canonical facts a client card renders inside the conversation.
 *   Nothing is written to disk and nothing is started.
 * - `serve_mermaid` / `serve_vega` build ONE self-contained, offline HTML file
 *   (inlined vendor bundle, zoom/pan, theme switch, SVG/PNG export) inside the
 *   session working directory and return its absolute path.
 *
 * Hard invariants (see `specs.md` §3 and §5):
 * - no server, no port, no daemon, no timer, no listener that outlives the call;
 * - Vega/Vega-Lite are compiled and parsed synchronously in-process, without a
 *   DOM, without a child process and without network access;
 * - external data (`data.url`, `file://`, `http(s)://`, protocol-relative `//`)
 *   is rejected unless the exact origin is listed in `allowExternalData`;
 * - Mermaid is only checked structurally here, `mermaid.parse()` runs in the
 *   browser because Mermaid needs a DOM;
 * - every file write stays inside the session working directory.
 *
 * @module inline-charts
 */
import { lstatSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { buildMermaidPage, buildVegaPage } from './lib/chart-html.js'
import { defineTool, ToolArgsError } from './lib/tool-contract.js'

/** Stable Loader identity. */
export const name = 'inline-charts'

/** Services this plugin needs: the tool registry, and nothing else. */
export const inject = ['tools']

/** Absolute package root, used to resolve the vendor bundles. */
const PLUGIN_ROOT = path.dirname(fileURLToPath(import.meta.url))

/**
 * Resolver anchored at this module. Used to locate `vega` and `vega-lite` in the
 * plugin's own `node_modules` (the chart libraries are plugin dependencies) and
 * to reach `node:child_process` through a spy-able access path.
 *
 * The Harness tool API (`@deepseek-ai/dsh-tools`) is deliberately NOT imported:
 * a profile installs the bundle as a pnpm `link:`, so the Harness packages are
 * not on the plugin's resolution path. The two helpers this plugin needs live in
 * `./lib/tool-contract.js` instead.
 */
const require = createRequire(import.meta.url)

/** Default configuration; every key is documented in `README.md`. */
export const DEFAULT_CONFIG = Object.freeze({
  maxInputBytes: 262144,
  outputDir: 'inline-charts',
  openInBrowser: false,
  allowExternalData: Object.freeze([]),
})

/** Configuration keys accepted by `apply`; anything else is a typo and is rejected. */
const CONFIG_KEYS = Object.freeze(['maxInputBytes', 'outputDir', 'openInBrowser', 'allowExternalData'])

/** Lower bound of `maxInputBytes` (1 KiB) — below that no real diagram fits. */
const MIN_INPUT_BYTES = 1024
/** Upper bound of `maxInputBytes` (16 MiB) — the host parses the input synchronously. */
const MAX_INPUT_BYTES = 16777216
/** Maximum length of a card/page title. */
const MAX_TITLE_CHARS = 200
/** Maximum length of the file basename (without extension). */
const MAX_BASENAME_CHARS = 80

/** Supported Mermaid diagram keywords in the order they are offered to the model. */
const MERMAID_TYPES = Object.freeze([
  'flowchart',
  'graph',
  'sequenceDiagram',
  'classDiagram',
  'erDiagram',
  'gantt',
  'stateDiagram-v2',
  'stateDiagram',
  'pie',
  'journey',
  'mindmap',
  'timeline',
  'quadrantChart',
  'xychart-beta',
  'block-beta',
  'gitGraph',
])

/** Mermaid themes accepted by the DSL enum. */
const MERMAID_THEMES = Object.freeze(['default', 'dark', 'neutral', 'forest'])

/**
 * Hosts whose `$schema` URL is treated as a namespace identifier rather than a
 * fetch target. Vega and Vega-Lite always name their JSON Schema here, and a
 * browser never dereferences it; any other `$schema` host needs `allowExternalData`.
 */
const SCHEMA_HOSTS = new Set(['vega.github.io'])

/**
 * Shared design briefing, derived from the `frontend-design` skill that this
 * plugin carries as `design-guidelines.md` (installed as the `chart-design`
 * skill) and as `docs/CHART_REFERENCE.md`.
 *
 * WHY IT IS MODEL-FACING: a chart here IS visual design, and the skill's own
 * point is that a designer makes deliberate, subject-specific choices instead of
 * reaching for defaults. Without this text the model reliably produces the three
 * looks the skill names as tells (warm cream + serif + terracotta, near-black +
 * one acid accent, and hairline broadsheet). The rules are deliberately
 * concrete and checkable so they survive contact with a small model.
 */
const DESIGN_GUIDANCE = 'Design guidance: design for the subject, not '
  + 'generically. Name the subject and its audience before choosing anything, and derive every choice from that '
  + 'subject\'s own world. Pick 4-6 named hex colours and a type treatment deliberately; do not default to a warm '
  + 'cream background with a serif and a terracotta accent, to a near-black background with one acid accent, or to '
  + 'a hairline broadsheet layout — those are the current templated looks, not decisions. Give the chart one '
  + 'signature element that carries the point and keep everything around it quiet: one accent colour, one bold '
  + 'treatment, restrained elsewhere. Structure must encode something true: only number things when the content is '
  + 'genuinely a sequence, and label axes and legends in the reader\'s language rather than the system\'s. Write '
  + 'labels from the reader\'s side: name what they recognise, active voice, sentence case, no filler. Spend '
  + 'boldness in one place and remove one accessory before shipping.'

/** Shared trailing paragraph: the model-behaviour rules from `specs.md` §7. */
const MODEL_GUIDANCE = 'Usage guidance: a `mermaid`, `vega` or `vega-lite` fenced code block in your answer is '
  + 'rendered as a live chart IN the answer text — use that whenever the user should see the chart as part of your '
  + 'reply, because a Tool call folds away when the Turn completes. Use the inline_* tools when you want the Host '
  + 'to validate the source or spec before it is drawn, and serve_* for large or interactive diagrams the user '
  + 'should open as a file. Use Mermaid for flows, sequence, class, ER, Gantt and state diagrams, and Vega or '
  + 'Vega-Lite for data-driven charts. Always pass a complete, valid source or spec; on an error read the message, '
  + 'correct the input and retry exactly once. Keep data inline in data.values, because data.url is blocked. After '
  + 'a successful render explain briefly what the diagram shows and do not repeat the source. serve_* only writes '
  + 'the file, so recommend it with the present tool to make it visible to the user as a deliverable.'

/** The one trailing block every tool description carries: design briefing plus behaviour rules. */
const BASE_GUIDANCE = DESIGN_GUIDANCE + '\n\n' + MODEL_GUIDANCE

/** Model-facing description of `inline_mermaid` (verbatim from `specs.md` §3.1) plus the shared guidance. */
const DESCRIPTION_INLINE_MERMAID = 'Render a Mermaid diagram inline in the chat. Use for flowcharts, sequence, '
  + 'class, ER, Gantt, state and pie diagrams that the user should read directly in the conversation. The diagram '
  + 'is drawn in the browser from the code you pass; nothing is written to disk and no file is produced. Pass '
  + 'complete, valid Mermaid source: a syntax error returns the failing line and message so you can correct it. '
  + 'After a successful render, explain briefly what the diagram shows; do not repeat the source.'
  + '\n\n' + BASE_GUIDANCE

/** Model-facing description of `inline_vega` (verbatim from `specs.md` §3.2) plus the shared guidance. */
const DESCRIPTION_INLINE_VEGA = 'Render a Vega or Vega-Lite chart inline in the chat. Use for data-driven charts '
  + '(bar, line, scatter, area, layered composites) that the user should read directly in the conversation. The '
  + 'card is interactive: tooltips are always on, and Vega-Lite `params` give the reader click/legend filtering '
  + 'and drag-to-zoom (`{"select": {"type": "interval"}, "bind": "scales"}`). Pass the spec as a JSON object or '
  + 'JSON string; Vega-Lite is detected from $schema and compiled with vega-lite before parsing. Data must be '
  + 'inline in `data.values`; `data.url` and file:// sources are rejected. Keep a parameterised spec to a single '
  + 'mark: Vega-Lite in this pin cannot compile selection parameters inside a `layer` spec (Duplicate signal '
  + 'name), so layer the static parts and keep the interaction on one mark. After a successful render, explain '
  + 'briefly what the chart shows and which interactions it offers; do not repeat the spec.'
  + '\n\n' + BASE_GUIDANCE

/** Model-facing description of `serve_mermaid` (verbatim from `specs.md` §3.3) plus the shared guidance. */
const DESCRIPTION_SERVE_MERMAID = 'Write a self-contained, offline Mermaid HTML file into the workspace and return '
  + 'its absolute path. Use for large or interactive diagrams the user should open as a file: the page has '
  + 'zoom/pan, a theme switch and SVG/PNG export, and it embeds Mermaid inline — it needs no network. No server is '
  + 'started; the file is written synchronously and the tool returns. Recommend the file to the user with the '
  + '`present` tool so it appears as a deliverable.'
  + '\n\n' + BASE_GUIDANCE

/** Model-facing description of `serve_vega` (verbatim from `specs.md` §3.4) plus the shared guidance. */
const DESCRIPTION_SERVE_VEGA = 'Write a self-contained, offline Vega/Vega-Lite HTML file into the workspace and '
  + 'return its absolute path. Use for large or interactive charts the user should open as a file: the page embeds '
  + 'vega-embed with tooltips, interaction and an actions menu (export, view spec), and needs no network. '
  + '`data.url` and file:// sources are rejected. No server is started. Recommend the file with the `present` tool.'
  + '\n\n' + BASE_GUIDANCE

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/**
 * Validate one plugin configuration object by hand (no schemastery dependency).
 *
 * Unknown keys, wrong types and out-of-range values throw at apply time so a
 * broken `cordis.patch.yml` fails loudly during activation instead of at the
 * first tool call.
 * @param raw - configuration as delivered by the Loader, or undefined.
 * @returns the complete, frozen, normalized configuration.
 */
export function resolveConfig(raw) {
  if (raw === undefined || raw === null) return Object.freeze({ ...DEFAULT_CONFIG })
  if (typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error(`inline-charts: config must be an object, received ${Array.isArray(raw) ? 'array' : typeof raw}`)
  }
  const unknown = Object.keys(raw).filter(key => !CONFIG_KEYS.includes(key))
  if (unknown.length > 0) {
    throw new Error(`inline-charts: unknown config key${unknown.length > 1 ? 's' : ''} ${unknown.map(k => JSON.stringify(k)).join(', ')}; supported keys: ${CONFIG_KEYS.join(', ')}`)
  }

  let maxInputBytes = DEFAULT_CONFIG.maxInputBytes
  if (raw.maxInputBytes !== undefined) {
    if (!Number.isInteger(raw.maxInputBytes)) {
      throw new Error(`inline-charts: maxInputBytes must be an integer, received ${JSON.stringify(raw.maxInputBytes)}`)
    }
    if (raw.maxInputBytes < MIN_INPUT_BYTES || raw.maxInputBytes > MAX_INPUT_BYTES) {
      throw new Error(`inline-charts: maxInputBytes must be between ${MIN_INPUT_BYTES} and ${MAX_INPUT_BYTES}, received ${raw.maxInputBytes}`)
    }
    maxInputBytes = raw.maxInputBytes
  }

  let outputDir = DEFAULT_CONFIG.outputDir
  if (raw.outputDir !== undefined) {
    if (typeof raw.outputDir !== 'string') {
      throw new Error(`inline-charts: outputDir must be a string, received ${JSON.stringify(raw.outputDir)}`)
    }
    outputDir = raw.outputDir.trim()
    if (outputDir.length === 0) throw new Error('inline-charts: outputDir must not be empty')
    if (path.isAbsolute(outputDir) || /^[A-Za-z]:/.test(outputDir) || /^[\\/]/.test(outputDir)) {
      throw new Error(`inline-charts: outputDir must be relative to the session working directory, received ${JSON.stringify(raw.outputDir)}`)
    }
    if (outputDir.split(/[\\/]+/).includes('..')) {
      throw new Error(`inline-charts: outputDir must not contain ".." segments, received ${JSON.stringify(raw.outputDir)}`)
    }
  }

  let openInBrowser = DEFAULT_CONFIG.openInBrowser
  if (raw.openInBrowser !== undefined) {
    if (typeof raw.openInBrowser !== 'boolean') {
      throw new Error(`inline-charts: openInBrowser must be a boolean, received ${JSON.stringify(raw.openInBrowser)}`)
    }
    openInBrowser = raw.openInBrowser
  }

  let allowExternalData = DEFAULT_CONFIG.allowExternalData
  if (raw.allowExternalData !== undefined) {
    if (!Array.isArray(raw.allowExternalData)) {
      throw new Error(`inline-charts: allowExternalData must be an array of origin strings, received ${JSON.stringify(raw.allowExternalData)}`)
    }
    const seen = new Set()
    for (const entry of raw.allowExternalData) {
      if (typeof entry !== 'string') {
        throw new Error(`inline-charts: allowExternalData entries must be strings, received ${JSON.stringify(entry)}`)
      }
      let parsed
      try {
        parsed = new URL(entry)
      } catch {
        throw new Error(`inline-charts: allowExternalData entry ${JSON.stringify(entry)} is not an absolute origin such as "https://example.com"`)
      }
      if ((parsed.protocol !== 'https:' && parsed.protocol !== 'http:') || parsed.origin !== entry) {
        throw new Error(`inline-charts: allowExternalData entry ${JSON.stringify(entry)} must be exactly an origin ("https://example.com", no path, no trailing slash)`)
      }
      if (seen.has(entry)) throw new Error(`inline-charts: allowExternalData lists ${JSON.stringify(entry)} twice`)
      seen.add(entry)
    }
    allowExternalData = Object.freeze([...seen])
  }

  return Object.freeze({ maxInputBytes, outputDir, openInBrowser, allowExternalData })
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

/**
 * Throw the canonical cancellation error when the caller already aborted.
 * @param signal - the execution's cancellation signal, when present.
 * @param stage - where the check happened, for the message.
 */
function throwIfAborted(signal, stage) {
  if (signal !== undefined && signal.aborted) {
    const error = new Error(`inline-charts: call aborted ${stage}`)
    error.name = 'AbortError'
    throw error
  }
}

/**
 * UTF-8 byte length of a string, without allocating a full buffer copy.
 * @param text - text to measure.
 * @returns byte length.
 */
function utf8Bytes(text) {
  return Buffer.byteLength(text, 'utf8')
}

/**
 * Enforce the configured input budget.
 * @param text - measured text.
 * @param label - argument name used in the message.
 * @param config - normalized configuration.
 */
function assertInputSize(text, label, config) {
  const bytes = utf8Bytes(text)
  if (bytes > config.maxInputBytes) {
    throw new ToolArgsError([`${label} is ${bytes} bytes; limit is ${config.maxInputBytes} bytes (inlineCharts.maxInputBytes)`])
  }
}

/**
 * Reject NUL bytes: they are never valid in a diagram source and can confuse
 * downstream parsers and file writers.
 * @param text - measured text.
 * @param label - argument name used in the message.
 */
function assertNoNullBytes(text, label) {
  if (text.includes('\u0000')) throw new ToolArgsError([`${label} must not contain NUL bytes`])
}

/**
 * Validate a title and normalize it to a string.
 * @param title - model-supplied title, possibly undefined.
 * @returns the trimmed title (possibly empty).
 */
function normalizeTitle(title) {
  if (title === undefined) return ''
  const trimmed = title.trim()
  if (trimmed.length > MAX_TITLE_CHARS) {
    throw new ToolArgsError([`title is ${trimmed.length} characters; limit is ${MAX_TITLE_CHARS}`])
  }
  return trimmed
}

// ---------------------------------------------------------------------------
// Mermaid validation
// ---------------------------------------------------------------------------

/**
 * Reject the Mermaid features the host refuses to embed (§5 plus the vendor
 * audit): interactive `click` directives, `%%{init}%%` overrides, and every
 * construct that makes the rendered SVG load a resource by URL —
 * `A@{ img: "..." }`, KaTeX `\includegraphics`, and any `http://`, `https://`,
 * `file://` or protocol-relative `//` URL literal. A URL whose exact origin is
 * listed in `inlineCharts.allowExternalData` is accepted.
 * @param code - Mermaid source.
 * @param allowExternalData - configured origin allowlist.
 */
function assertMermaidSafe(code, allowExternalData) {
  const click = /(?<=^|[\s;])click\s/imu.exec(code)
  if (click !== null) {
    throw new ToolArgsError([`Mermaid \`click\` directives are rejected (${describePosition(code, click.index)}): interactive links are not allowed in an inline diagram; remove the click directive`])
  }
  const init = /%%\{\s*init/iu.exec(code)
  if (init !== null) {
    throw new ToolArgsError([`Mermaid \`%%{init}%%\` directives are rejected (${describePosition(code, init.index)}): renderer configuration comes from the \`theme\` parameter only; remove the directive`])
  }
  const includegraphics = /\\includegraphics/iu.exec(code)
  if (includegraphics !== null) {
    throw new ToolArgsError([`Mermaid \\includegraphics is rejected (${describePosition(code, includegraphics.index)}): it loads an image from the diagram source; use a plain node label instead`])
  }
  assertNoImageShape(code, allowExternalData)
  assertNoUrlLiteral(code, allowExternalData)
}

/** Matches a URL literal that could make the rendered page load a resource. */
const MERMAID_URL_PATTERN = /(?:https?:\/\/|file:\/\/|\/\/)[^\s"'`<>()[\]{}|]+/giu

/**
 * Report a 1-based line/column position for an offset.
 * @param text - scanned text.
 * @param index - zero-based offset.
 * @returns a human-readable position such as `line 3, column 7`.
 */
function describePosition(text, index) {
  let line = 1
  let lineStart = 0
  for (let cursor = 0; cursor < index; cursor++) {
    if (text.charCodeAt(cursor) === 10) {
      line += 1
      lineStart = cursor + 1
    }
  }
  return `line ${line}, column ${index - lineStart + 1}`
}

/**
 * Reject mermaid's image shape `A@{ img: "..." }`, which creates an `Image` and
 * loads the referenced resource.
 * @param code - Mermaid source.
 * @param allowExternalData - configured origin allowlist.
 */
function assertNoImageShape(code, allowExternalData) {
  const shapePattern = /@\{/gu
  let match
  while ((match = shapePattern.exec(code)) !== null) {
    const end = code.indexOf('}', match.index)
    const body = code.slice(match.index, end === -1 ? code.length : end + 1)
    const img = /\bimg\s*:\s*("([^"]*)"|'([^']*)'|[^\s,}]+)/iu.exec(body)
    if (img === null) continue
    const url = img[2] ?? img[3] ?? img[1]
    const allowed = typeof url === 'string' && /^(?:https?:)?\/\//iu.test(url) && isAllowedOrigin(url.startsWith('//') ? `https:${url}` : url, allowExternalData)
    if (!allowed) {
      throw new ToolArgsError([`Mermaid image shape \`@{ img: ... }\` is rejected (${describePosition(code, match.index)}): it loads an image from the diagram source; use a plain node label instead${allowExternalData.length > 0 ? ` or list the origin in inlineCharts.allowExternalData` : ''}`])
    }
  }
}

/**
 * Reject URL literals in a Mermaid source unless their origin is allowlisted.
 * @param code - Mermaid source.
 * @param allowExternalData - configured origin allowlist.
 */
function assertNoUrlLiteral(code, allowExternalData) {
  const pattern = new RegExp(MERMAID_URL_PATTERN.source, MERMAID_URL_PATTERN.flags)
  let match
  while ((match = pattern.exec(code)) !== null) {
    const raw = match[0]
    const candidate = raw.startsWith('//') ? `https:${raw}` : raw
    if (isAllowedOrigin(candidate, allowExternalData)) continue
    throw new ToolArgsError([`Mermaid source contains the URL ${JSON.stringify(raw)} (${describePosition(code, match.index)}); external resources are blocked, so remove it or list its origin in inlineCharts.allowExternalData`])
  }
}

/**
 * Strip comments and YAML frontmatter and return the meaningful lines.
 * @param code - Mermaid source.
 * @returns array of trimmed, comment-free lines (empty ones removed).
 */
function mermaidMeaningfulLines(code) {
  const lines = code.replace(/\r\n?/g, '\n').split('\n')
  let start = 0
  if (lines[0] !== undefined && lines[0].trim() === '---') {
    const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---')
    if (end > 0) start = end + 1
  }
  const result = []
  for (let index = start; index < lines.length; index++) {
    const raw = lines[index]
    if (raw === undefined) continue
    const withoutComment = raw.replace(/%%.*$/u, '')
    const trimmed = withoutComment.trim()
    if (trimmed.length > 0) result.push(trimmed)
  }
  return result
}

/**
 * Detect the Mermaid diagram keyword of a source.
 * @param code - Mermaid source.
 * @returns the matched keyword, or undefined when the source is not recognized.
 */
function detectMermaidType(code) {
  const lines = mermaidMeaningfulLines(code)
  const header = lines[0]
  if (header === undefined) return undefined
  const token = (header.split(/\s+/u)[0] ?? '').replace(/[:;]+$/u, '')
  return MERMAID_TYPES.find(type => type.toLowerCase() === token.toLowerCase())
}

/**
 * Cheap structural sanity check (§3.1 step 3): no full grammar, just enough to
 * let the model correct obviously broken input before it reaches the browser.
 *
 * Mermaid's own notation is tolerated where it is not bracket syntax:
 * crow's-foot cardinality (`o{`, `}o`, `|{`, `}|`) in ER diagrams and
 * asymmetric node shapes such as `id>text]`.
 * @param code - Mermaid source.
 * @param diagramType - detected keyword.
 */
function assertMermaidStructure(code, diagramType) {
  const stack = []
  let quotes = 0
  for (const line of mermaidMeaningfulLines(code)) {
    const text = line.replace(/(?<=[o|])\{|\}(?=[o|])/gu, '')
    for (const char of text) {
      if (char === '"') {
        quotes++
      } else if (char === '(' || char === '[' || char === '{') {
        stack.push(char)
      } else if (char === ')') {
        if (stack.pop() !== '(') {
          throw new ToolArgsError([`Mermaid ${diagramType} source has unbalanced brackets: unexpected ")"`])
        }
      } else if (char === '}') {
        if (stack.pop() !== '{') {
          throw new ToolArgsError([`Mermaid ${diagramType} source has unbalanced brackets: unexpected "}"`])
        }
      } else if (char === ']' && stack[stack.length - 1] === '[') {
        stack.pop()
      }
    }
  }
  if (stack.length > 0) {
    throw new ToolArgsError([`Mermaid ${diagramType} source has unbalanced brackets: "${stack[stack.length - 1]}" is never closed`])
  }
  if (quotes % 2 !== 0) {
    throw new ToolArgsError([`Mermaid ${diagramType} source has an unbalanced quote (")`])
  }

  const lines = mermaidMeaningfulLines(code)
  const header = lines[0] ?? ''
  const keyword = header.split(/\s+/u)[0] ?? ''
  const restOfHeader = header
    .slice(keyword.length)
    .replace(/^[\s:;]+/u, '')
    .replace(/^(?:TB|TD|BT|LR|RL)\b/iu, '')
    .trim()
  if (restOfHeader.length === 0 && lines.length < 2) {
    throw new ToolArgsError([`Mermaid ${diagramType} source has no body after its header; add the diagram body or an edge`])
  }
}

/**
 * Run the complete host-side Mermaid pipeline.
 * @param code - Mermaid source.
 * @param config - normalized configuration.
 * @returns `{ diagramType, bytes }`.
 */
function validateMermaid(code, config) {
  if (code.trim().length === 0) throw new ToolArgsError(['code must not be empty'])
  assertNoNullBytes(code, 'code')
  assertInputSize(code, 'code', config)
  assertMermaidSafe(code, config.allowExternalData)
  const diagramType = detectMermaidType(code)
  if (diagramType === undefined) {
    const header = (mermaidMeaningfulLines(code)[0] ?? '').slice(0, 80)
    throw new ToolArgsError([
      `unrecognized Mermaid diagram type in first line ${JSON.stringify(header)}; supported types: ${MERMAID_TYPES.join(', ')}`,
    ])
  }
  assertMermaidStructure(code, diagramType)
  return { diagramType, bytes: utf8Bytes(code) }
}

// ---------------------------------------------------------------------------
// Vega / Vega-Lite validation
// ---------------------------------------------------------------------------

/** Cache of lazily loaded vega/vega-lite modules; cleared again on failure. */
let vegaModulesPromise

/**
 * Load `vega` and `vega-lite` from the plugin's own dependencies.
 *
 * `createRequire` resolves the package entry (the plugin decides which copy is
 * used) and the dynamic import evaluates the pure-ESM entry point: vega 6 ships
 * `type: module` with top-level await in its graph, so `require()` would fail
 * with `ERR_REQUIRE_ASYNC_MODULE`. The promise is cached, so the pipeline itself
 * stays synchronous after the first call.
 * @returns `{ vega, vegaLite }`.
 */
function loadVegaModules() {
  if (vegaModulesPromise === undefined) {
    vegaModulesPromise = (async () => {
      const vega = await import(pathToFileURL(require.resolve('vega')).href)
      const vegaLite = await import(pathToFileURL(require.resolve('vega-lite')).href)
      return { vega, vegaLite }
    })().catch((error) => {
      vegaModulesPromise = undefined
      throw new Error(`inline-charts: vega and vega-lite must be installed in the plugin's node_modules (${error instanceof Error ? error.message : String(error)})`)
    })
  }
  return vegaModulesPromise
}

/** Cache of the vendor build's runtime version facts. */
let vendorVersionsCache

/**
 * Read the shipped vendor versions from `vendor/versions.json` (generated by the
 * vendor build) instead of hard-coding them.
 *
 * A missing file or field yields `"unknown"` so a partially built vendor tree
 * degrades instead of failing; a successful read is cached for the process.
 * @returns `{ mermaid, vega, vegaLite, vegaEmbed }` version strings.
 */
function readVendorVersions() {
  if (vendorVersionsCache !== undefined) return vendorVersionsCache
  const fallback = { mermaid: 'unknown', vega: 'unknown', vegaLite: 'unknown', vegaEmbed: 'unknown' }
  try {
    const parsed = JSON.parse(readFileSync(path.join(PLUGIN_ROOT, 'vendor', 'versions.json'), 'utf8'))
    const packages = parsed !== null && typeof parsed === 'object' ? parsed.packages ?? {} : {}
    const versionOf = name => {
      const entry = packages[name]
      return entry !== null && typeof entry === 'object' && typeof entry.version === 'string' ? entry.version : 'unknown'
    }
    vendorVersionsCache = {
      mermaid: versionOf('mermaid'),
      vega: versionOf('vega'),
      vegaLite: versionOf('vegaLite'),
      vegaEmbed: versionOf('vegaEmbed'),
    }
    return vendorVersionsCache
  } catch {
    return fallback
  }
}

/**
 * Normalize `spec` from an object or a JSON string.
 * @param spec - model-supplied spec.
 * @returns the normalized plain object.
 */
function normalizeVegaSpec(spec) {
  if (typeof spec === 'string') {
    if (spec.trim().length === 0) throw new ToolArgsError(['spec must not be empty'])
    let parsed
    try {
      parsed = JSON.parse(spec)
    } catch (error) {
      throw new ToolArgsError([`spec is not valid JSON: ${error instanceof Error ? error.message : String(error)}`])
    }
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      throw new ToolArgsError(['spec must be a JSON object or a JSON string containing an object'])
    }
    return parsed
  }
  if (typeof spec !== 'object' || spec === null || Array.isArray(spec)) {
    throw new ToolArgsError(['spec must be a JSON object or a JSON string containing an object'])
  }
  return spec
}

/**
 * Detect whether a spec is Vega-Lite or Vega.
 * @param spec - normalized spec.
 * @returns `"vega-lite"` or `"vega"`.
 */
function detectSpecFormat(spec) {
  const schema = typeof spec.$schema === 'string' ? spec.$schema : ''
  if (/vega-lite/iu.test(schema)) return 'vega-lite'
  if (/vega/iu.test(schema)) return 'vega'
  if (spec.mark !== undefined || spec.encoding !== undefined) return 'vega-lite'
  if (spec.marks !== undefined) return 'vega'
  throw new ToolArgsError([
    'cannot detect the spec format: set $schema (Vega-Lite or Vega) or provide `mark`/`encoding` (Vega-Lite) or `marks` (Vega)',
  ])
}

/**
 * Decide whether one raw URL may be kept in a spec.
 * @param raw - the URL string found in the spec.
 * @param allowExternalData - configured origin allowlist.
 * @returns whether the URL is allowed.
 */
function isAllowedOrigin(raw, allowExternalData) {
  try {
    return allowExternalData.includes(new URL(raw).origin)
  } catch {
    return false
  }
}

/** Keys whose string value is an expression that could reach data or the network. */
const EXPRESSION_KEYS = new Set(['update', 'signal', 'expr', 'on', 'test'])

/**
 * Recursively scan a Vega/Vega-Lite spec for external references and
 * expression-level I/O (§5).
 *
 * Violations are reported with their JSON path so the model can fix the spec.
 * @param spec - normalized spec.
 * @param allowExternalData - configured origin allowlist.
 */
function assertVegaSafe(spec, allowExternalData) {
  const stack = [{ value: spec, at: '', key: undefined }]
  while (stack.length > 0) {
    const { value, at, key } = stack.pop()
    if (Array.isArray(value)) {
      for (let index = 0; index < value.length; index++) stack.push({ value: value[index], at: `${at}/${index}`, key })
      continue
    }
    if (typeof value !== 'object' || value === null) {
      if (typeof value === 'string' && key !== undefined) assertSafeString(key, value, at, allowExternalData)
      continue
    }
    if (key === 'loader') {
      throw new ToolArgsError([`${at} is rejected: a custom loader could read local files or the network`])
    }
    if (key === 'data') assertInlineData(value, at)
    for (const [childKey, child] of Object.entries(value)) {
      stack.push({ value: child, at: `${at}/${childKey}`, key: childKey })
    }
  }
}

/**
 * Apply the per-key string rules of §5.
 * @param key - the object key the string belongs to.
 * @param text - the string value.
 * @param at - JSON path of the value.
 * @param allowExternalData - configured origin allowlist.
 */
function assertSafeString(key, text, at, allowExternalData) {
  if (key === 'loader') {
    throw new ToolArgsError([`${at} is rejected: a custom loader could read local files or the network`])
  }
  if (key === '$schema') {
    if (/^file:/iu.test(text)) throw new ToolArgsError([`${at} must not reference a file: URL`])
    let host
    try {
      host = new URL(text).host
    } catch {
      return
    }
    if (!SCHEMA_HOSTS.has(host) && !isAllowedOrigin(text, allowExternalData)) {
      throw new ToolArgsError([`${at} points at an untrusted schema host ${JSON.stringify(host)}; allowed: ${[...SCHEMA_HOSTS].join(', ')} or an origin from inlineCharts.allowExternalData`])
    }
    return
  }
  if (EXPRESSION_KEYS.has(key) && /(?:load|read)\s*\(|https?:/iu.test(text)) {
    throw new ToolArgsError([`${at} uses an expression that can reach data or the network (${JSON.stringify(text.slice(0, 80))})`])
  }
  if (key === 'url') {
    if (!isAllowedOrigin(text, allowExternalData)) {
      throw new ToolArgsError([`${at} is rejected: external data sources are blocked (${JSON.stringify(text.slice(0, 120))}); pass the data inline in data.values`])
    }
    return
  }
  if (key === 'source') {
    if (/^[a-z][a-z0-9+.-]*:/iu.test(text) || text.startsWith('//') || text.includes('/')) {
      throw new ToolArgsError([`${at} must name another inline data set, not a URL (${JSON.stringify(text.slice(0, 120))})`])
    }
    return
  }
  if (/^file:/iu.test(text) || /^\/\//u.test(text) || /[a-z][a-z0-9+.-]*:\/\//iu.test(text)) {
    if (!isAllowedOrigin(text, allowExternalData)) {
      throw new ToolArgsError([`${at} references an external URL (${JSON.stringify(text.slice(0, 120))}); external data is blocked unless its origin is listed in inlineCharts.allowExternalData`])
    }
  }
}

/** Keys that make a Vega/Vega-Lite data definition self-contained or explicitly external. */
const INLINE_DATA_KEYS = new Set(['values', 'name', 'source', 'sequence', 'graticule', 'sphere', 'datasets', 'format', 'parse', 'on', 'transform', 'url'])

/**
 * Require a data definition to carry inline values (or to be a reference).
 * @param node - the `data` value (object or array of objects).
 * @param at - JSON path for diagnostics.
 */
function assertInlineData(node, at) {
  const entries = Array.isArray(node) ? node : [node]
  for (let index = 0; index < entries.length; index++) {
    const entry = entries[index]
    if (typeof entry === 'string' || entry === undefined || entry === null) continue
    if (typeof entry !== 'object' || Array.isArray(entry)) continue
    const where = Array.isArray(node) ? `${at}/${index}` : at
    const keys = Object.keys(entry)
    if (keys.length === 0) continue
    if (keys.some(key => INLINE_DATA_KEYS.has(key))) continue
    throw new ToolArgsError([`${where} needs inline data: add "values" (external data.url sources are blocked)`])
  }
}

/**
 * Run the complete host-side Vega pipeline: normalize, detect, scan, compile
 * and parse. Everything happens synchronously in-process.
 * @param rawSpec - `spec` argument (object or JSON string).
 * @param config - normalized configuration.
 * @returns `{ spec, specFormat, bytes }`.
 */
async function validateVega(rawSpec, config) {
  if (typeof rawSpec === 'string') {
    assertNoNullBytes(rawSpec, 'spec')
    assertInputSize(rawSpec, 'spec', config)
  }
  const spec = normalizeVegaSpec(rawSpec)
  const serialized = JSON.stringify(spec)
  if (serialized === undefined) throw new ToolArgsError(['spec must be a JSON object or a JSON string containing an object'])
  assertNoNullBytes(serialized, 'spec')
  assertInputSize(serialized, 'spec', config)
  const specFormat = detectSpecFormat(spec)
  assertVegaSafe(spec, config.allowExternalData)

  const { vega, vegaLite } = await loadVegaModules()
  let compiled = spec
  if (specFormat === 'vega-lite') {
    try {
      compiled = vegaLite.compile(spec).spec
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      throw new ToolArgsError([`vega-lite could not compile the spec: ${message}`])
    }
  }
  try {
    vega.parse(compiled)
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    throw new ToolArgsError([`vega could not parse the ${specFormat === 'vega-lite' ? 'compiled ' : ''}spec: ${message}`])
  }
  return { spec, specFormat, bytes: utf8Bytes(serialized) }
}

// ---------------------------------------------------------------------------
// serve_* : filename sanitizing, output path, browser launch
// ---------------------------------------------------------------------------

/**
 * Derive a safe file basename from `filename`, `title` or a kind+timestamp
 * fallback (§3.5 steps 1–3).
 * @param options.filename - model-supplied filename.
 * @param options.title - model-supplied title.
 * @param options.kind - tool name used for the fallback.
 * @param options.now - timestamp used for the fallback (injectable for tests).
 * @returns the sanitized basename including the `.html` extension.
 */
export function sanitizeFileName(options) {
  const stamp = new Date(options.now ?? Date.now()).toISOString().replace(/[:.]/gu, '-')
  const candidates = [options.filename, options.title]
  let base = ''
  for (const candidate of candidates) {
    if (typeof candidate === 'string' && candidate.trim().length > 0) {
      base = candidate.trim()
      break
    }
  }
  if (base.length === 0) base = `${options.kind}-${stamp}`

  base = base.replace(/\.[Hh][Tt][Mm][Ll]$/u, '')
  base = base.replace(/[^A-Za-z0-9._-]/gu, '-')
  base = base.replace(/^[.-]+/u, '')
  base = base.replace(/[.]+$/u, '')
  if (base.length > MAX_BASENAME_CHARS) base = base.slice(0, MAX_BASENAME_CHARS)
  base = base.replace(/^[.-]+/u, '')
  if (base.length === 0) base = `${options.kind}-${stamp}`

  if (/^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/iu.test(base)) base = `-${base}`
  return `${base}.html`
}

/**
 * Resolve the output directory and make sure it stays inside the session
 * working directory (§3.5 step 4, §5).
 * @param options.cwd - session working directory (absolute).
 * @param options.outputDir - configured relative directory.
 * @returns the absolute target directory.
 */
export function resolveOutputDirectory(options) {
  const cwd = path.resolve(options.cwd)
  if (!path.isAbsolute(cwd)) throw new Error(`inline-charts: session working directory must be absolute, received ${JSON.stringify(options.cwd)}`)
  const outputDir = options.outputDir
  if (path.isAbsolute(outputDir) || /^[A-Za-z]:/u.test(outputDir) || /^[\\/]/u.test(outputDir)) {
    throw new ToolArgsError([`inlineCharts.outputDir must be relative to the session working directory, received ${JSON.stringify(outputDir)}`])
  }
  if (outputDir.split(/[\\/]+/u).includes('..')) {
    throw new ToolArgsError([`inlineCharts.outputDir must not contain ".." segments, received ${JSON.stringify(outputDir)}`])
  }
  const target = path.resolve(cwd, outputDir)
  const relative = path.relative(cwd, target)
  if (relative.startsWith('..') || path.isAbsolute(relative)) {
    throw new ToolArgsError([`inlineCharts.outputDir resolves outside the session working directory: ${target}`])
  }
  return target
}

/**
 * Pick a free file name inside the target directory, adding `-2`, `-3`, … before
 * the extension so an existing file is never overwritten (§3.5 step 5).
 * @param options.directory - absolute target directory.
 * @param options.fileName - sanitized file name including `.html`.
 * @returns the absolute path to write.
 */
export function resolveFreeTarget(options) {
  const extension = path.extname(options.fileName)
  const stem = options.fileName.slice(0, options.fileName.length - extension.length)
  for (let attempt = 1; attempt < 1000; attempt++) {
    const candidate = path.join(options.directory, attempt === 1 ? options.fileName : `${stem}-${attempt}${extension}`)
    let entry
    try {
      entry = lstatSync(candidate)
    } catch {
      return candidate
    }
    if (entry.isSymbolicLink()) {
      throw new ToolArgsError([`refusing to write through the symbolic link ${candidate}`])
    }
  }
  throw new ToolArgsError([`could not find a free file name for ${options.fileName} in ${options.directory}`])
}

/**
 * Read one vendor bundle as opaque text (never imported, never parsed here).
 * @param fileName - bundle file name inside `vendor/`.
 * @returns the bundle text.
 */
function readVendorBundle(fileName) {
  const file = path.join(PLUGIN_ROOT, 'vendor', fileName)
  try {
    const text = readFileSync(file, 'utf8')
    if (text.trim().length === 0) throw new Error('the file is empty')
    return text
  } catch (error) {
    throw new Error(`inline-charts: cannot read vendor/${fileName} (${error instanceof Error ? error.message : String(error)}); build the vendor bundles first (see vendor/README.md)`)
  }
}

/**
 * Read the session working directory from the tool-run context.
 *
 * The desktop Harness hands the tool a `ToolRunContext` whose documented keys
 * are `token, callId, rootCallId, name, signal, arguments, deferContext,
 * concludeTurn` plus optional `agent`, `toolSet`, `parent` and `schema` — there
 * is no `cwd` key (observed at runtime through the shipped execution pipeline).
 * The working directory lives on the calling Agent's Session
 * (`session.header.cwd`, the field the `working-directory` service consults as
 * its fallback) or, once the session changed directory, in that service itself.
 *
 * Probes are attempted in order of authority; every one is optional and guarded,
 * and the process working directory is the last resort. See README
 * "Configuration" for the consequence of that fallback.
 * @param exec - tool-run context.
 * @param ctx - plugin context, used only for the optional `workingDirectory` service.
 * @returns an absolute working directory.
 */
function sessionCwd(exec, ctx) {
  const probes = [
    () => exec?.cwd,
    () => exec?.workingDirectory,
    () => exec?.agent?.cwd,
    () => optionalServiceDirectory(ctx, exec),
    () => exec?.agent?.session?.header?.cwd,
  ]
  for (const probe of probes) {
    let value
    try {
      value = probe()
    } catch {
      continue
    }
    if (typeof value === 'string' && value.trim().length > 0 && path.isAbsolute(value)) return path.resolve(value)
  }
  return process.cwd()
}

/**
 * Read the session's effective directory from the optional `workingDirectory`
 * service.
 *
 * The service is deliberately NOT declared in `inject`: it is an optional
 * accelerator, and a plugin that required it would fail to activate in a
 * composition without it. `ctx.get()` and `workingDirectory.get(session)` are
 * both synchronous; any missing step or throw leaves the decision to the next
 * probe (`session.header.cwd`).
 * @param ctx - plugin context, when it exposes `get`.
 * @param exec - tool-run context.
 * @returns the effective absolute directory, or undefined when unavailable.
 */
function optionalServiceDirectory(ctx, exec) {
  const session = exec?.agent?.session
  if (session === undefined || session === null) return undefined
  if (ctx === undefined || ctx === null || typeof ctx.get !== 'function') return undefined
  const service = ctx.get('workingDirectory')
  if (service === undefined || service === null || typeof service.get !== 'function') return undefined
  return service.get(session)
}

/**
 * Start the system's default browser for one file, fully detached (§3.5 step 6).
 *
 * `node:child_process` is resolved at call time so the launch stays spy-able in
 * tests without module mocking; the argument vector never contains a shell
 * string, and `shell: false` keeps the path inert.
 * @param filePath - validated absolute path of the written file.
 */
function launchInBrowser(filePath) {
  const { spawn } = require('node:child_process')
  const isWindows = process.platform === 'win32'
  const command = isWindows ? 'cmd' : 'xdg-open'
  const args = isWindows ? ['/c', 'start', '', filePath] : [filePath]
  const child = spawn(command, args, { detached: true, stdio: 'ignore', windowsHide: true, shell: false })
  child.unref()
}

/**
 * Write one HTML document into the session workspace and report the facts.
 * @param options.exec - tool-run context (for the working directory and signal).
 * @param options.ctx - plugin context, for the optional `workingDirectory` service.
 * @param options.config - normalized configuration.
 * @param options.kind - tool name (`serve_mermaid` / `serve_vega`).
 * @param options.title - page title / filename basis.
 * @param options.filename - explicit filename, when given.
 * @param options.html - the complete document.
 * @param options.extra - kind-specific result fields.
 * @returns the canonical result value.
 */
function writeHtmlDeliverable(options) {
  const cwd = sessionCwd(options.exec, options.ctx)
  const directory = resolveOutputDirectory({ cwd, outputDir: options.config.outputDir })
  const fileName = sanitizeFileName({ filename: options.filename, title: options.title, kind: options.kind })
  const target = resolveFreeTarget({ directory, fileName })
  throwIfAborted(options.exec?.signal, 'before writing the file')
  mkdirSync(directory, { recursive: true })
  writeFileSync(target, options.html, { encoding: 'utf8', flag: 'wx' })
  const bytes = statSync(target).size
  if (options.config.openInBrowser) launchInBrowser(target)
  return { ...options.extra, path: target, filename: path.basename(target), bytes }
}

// ---------------------------------------------------------------------------
// Tool registration
// ---------------------------------------------------------------------------

/**
 * Presentation metadata shared by all four tools: bounded, replayable facts for
 * the client card. Pure — it reads only arguments and the canonical value.
 *
 * Every field is a lossless JSON value: `path` and `chartKind` fall back to
 * `null`. An `undefined` field would make the whole projector non-lossless and
 * fail the call with `output.presentationMeta returned non-lossless JSON`
 * (`serve_mermaid`/`serve_vega` carry neither `diagramType` nor `specFormat`),
 * so the fallback is mandatory, not cosmetic.
 *
 * @param _args - validated arguments (unused).
 * @param value - validated canonical value.
 * @returns the presentation payload.
 */
function presentationMeta(_args, value) {
  const chartKind = value.diagramType ?? value.specFormat ?? value.theme
  return {
    kind: value.kind,
    title: value.title,
    chartKind: chartKind ?? null,
    bytes: value.bytes,
    path: value.path ?? null,
  }
}

/** Parameter schema fragment repeated by both Mermaid tools. */
const MERMAID_THEME_PARAMETER = {
  type: 'string',
  description: 'Mermaid theme.',
  enum: MERMAID_THEMES,
}

/**
 * Register the four model-facing tools.
 * @param ctx - plugin context with the `tools` service.
 * @param config - plugin configuration from `cordis.patch.yml`.
 */
export function apply(ctx, config) {
  const settings = resolveConfig(config)

  ctx.tools.register(defineTool({
    name: 'inline_mermaid',
    description: DESCRIPTION_INLINE_MERMAID,
    parameters: {
      code: { type: 'string', required: true, description: 'Complete Mermaid source without the ``` fence.' },
      theme: { ...MERMAID_THEME_PARAMETER },
      title: { type: 'string', description: `Card heading (max ${MAX_TITLE_CHARS} characters).` },
    },
    output: {
      schema: {
        type: 'object',
        additionalProperties: false,
        properties: {
          kind: { type: 'string', required: true, enum: ['inline_mermaid'] },
          title: { type: 'string', required: true },
          code: { type: 'string', required: true },
          theme: { type: 'string', required: true, enum: MERMAID_THEMES },
          diagramType: { type: 'string', required: true },
          bytes: { type: 'number', required: true },
        },
      },
      render: (_args, value) => [{ type: 'text', text: `Mermaid diagram shown inline (${value.diagramType}, ${value.bytes} B).` }],
      presentationMeta,
    },
    async execute(args, exec) {
      throwIfAborted(exec?.signal, 'before validation')
      const title = normalizeTitle(args.title)
      const { diagramType, bytes } = validateMermaid(args.code, settings)
      throwIfAborted(exec?.signal, 'after validation')
      return { kind: 'inline_mermaid', title, code: args.code, theme: args.theme ?? 'default', diagramType, bytes }
    },
  }))

  ctx.tools.register(defineTool({
    name: 'inline_vega',
    description: DESCRIPTION_INLINE_VEGA,
    parameters: {
      spec: {
        required: true,
        description: 'Vega-Lite or Vega spec, as an object or as a JSON string.',
        oneOf: [
          { type: 'object', additionalProperties: true, properties: {} },
          { type: 'string' },
        ],
      },
      title: { type: 'string', description: 'Card heading.' },
    },
    output: {
      schema: {
        type: 'object',
        additionalProperties: false,
        properties: {
          kind: { type: 'string', required: true, enum: ['inline_vega'] },
          title: { type: 'string', required: true },
          spec: { type: 'object', required: true, additionalProperties: true, properties: {} },
          specFormat: { type: 'string', required: true, enum: ['vega', 'vega-lite'] },
          bytes: { type: 'number', required: true },
        },
      },
      render: (_args, value) => {
        const label = value.specFormat === 'vega-lite' ? 'Vega-Lite' : 'Vega'
        const mark = typeof value.spec.mark === 'string' ? value.spec.mark : value.specFormat
        return [{ type: 'text', text: `${label} chart shown inline (${mark}, ${value.bytes} B).` }]
      },
      presentationMeta,
    },
    async execute(args, exec) {
      throwIfAborted(exec?.signal, 'before validation')
      const title = normalizeTitle(args.title)
      const { spec, specFormat, bytes } = await validateVega(args.spec, settings)
      throwIfAborted(exec?.signal, 'after validation')
      return { kind: 'inline_vega', title, spec, specFormat, bytes }
    },
  }))

  ctx.tools.register(defineTool({
    name: 'serve_mermaid',
    description: DESCRIPTION_SERVE_MERMAID,
    parameters: {
      code: { type: 'string', required: true, description: 'Complete Mermaid source without the ``` fence.' },
      theme: { ...MERMAID_THEME_PARAMETER },
      title: { type: 'string', description: 'Page heading and file name basis.' },
      filename: { type: 'string', description: 'File name; unsafe characters are replaced and `.html` is enforced.' },
    },
    output: {
      schema: {
        type: 'object',
        additionalProperties: false,
        properties: {
          kind: { type: 'string', required: true, enum: ['serve_mermaid'] },
          path: { type: 'string', required: true },
          filename: { type: 'string', required: true },
          bytes: { type: 'number', required: true },
          mermaidVersion: { type: 'string', required: true },
          theme: { type: 'string', required: true, enum: MERMAID_THEMES },
          title: { type: 'string', required: true },
        },
      },
      render: (_args, value) => [{
        type: 'text',
        text: `Wrote ${value.path} (${value.bytes} B, self-contained, offline). Use present to hand it to the user.`,
      }],
      presentationMeta,
    },
    async execute(args, exec) {
      throwIfAborted(exec?.signal, 'before validation')
      const theme = args.theme ?? 'default'
      validateMermaid(args.code, settings)
      const { mermaid: mermaidVersion } = readVendorVersions()
      const vendorScript = readVendorBundle('mermaid.iife.js')
      throwIfAborted(exec?.signal, 'before building the page')
      const fileName = sanitizeFileName({ filename: args.filename, title: args.title, kind: 'serve_mermaid' })
      const pageTitle = normalizeTitle(args.title) || path.basename(fileName, '.html')
      const html = buildMermaidPage({ title: pageTitle, code: args.code, theme, mermaidVersion, vendorScript })
      const result = writeHtmlDeliverable({
        exec,
        ctx,
        config: settings,
        kind: 'serve_mermaid',
        title: args.title,
        filename: fileName,
        html,
        extra: { kind: 'serve_mermaid', mermaidVersion, theme, title: pageTitle },
      })
      throwIfAborted(exec?.signal, 'after writing the file')
      return result
    },
  }))

  ctx.tools.register(defineTool({
    name: 'serve_vega',
    description: DESCRIPTION_SERVE_VEGA,
    parameters: {
      spec: {
        required: true,
        description: 'Vega-Lite or Vega spec, as an object or as a JSON string.',
        oneOf: [
          { type: 'object', additionalProperties: true, properties: {} },
          { type: 'string' },
        ],
      },
      title: { type: 'string', description: 'Page heading and file name basis.' },
      filename: { type: 'string', description: 'File name; unsafe characters are replaced and `.html` is enforced.' },
    },
    output: {
      schema: {
        type: 'object',
        additionalProperties: false,
        properties: {
          kind: { type: 'string', required: true, enum: ['serve_vega'] },
          path: { type: 'string', required: true },
          filename: { type: 'string', required: true },
          bytes: { type: 'number', required: true },
          specFormat: { type: 'string', required: true, enum: ['vega', 'vega-lite'] },
          vegaVersion: { type: 'string', required: true },
          vegaLiteVersion: { type: 'string', required: true },
          vegaEmbedVersion: { type: 'string', required: true },
          title: { type: 'string', required: true },
        },
      },
      render: (_args, value) => [{
        type: 'text',
        text: `Wrote ${value.path} (${value.bytes} B, self-contained, offline). Use present to hand it to the user.`,
      }],
      presentationMeta,
    },
    async execute(args, exec) {
      throwIfAborted(exec?.signal, 'before validation')
      const { spec, specFormat } = await validateVega(args.spec, settings)
      const { vega: vegaVersion, vegaLite: vegaLiteVersion, vegaEmbed: vegaEmbedVersion } = readVendorVersions()
      const versions = { vega: vegaVersion, vegaLite: vegaLiteVersion, vegaEmbed: vegaEmbedVersion }
      const vendorScript = readVendorBundle('vega.iife.js')
      throwIfAborted(exec?.signal, 'before building the page')
      const fileName = sanitizeFileName({ filename: args.filename, title: args.title, kind: 'serve_vega' })
      const pageTitle = normalizeTitle(args.title) || path.basename(fileName, '.html')
      const html = buildVegaPage({ title: pageTitle, spec, specFormat, versions, vendorScript })
      const result = writeHtmlDeliverable({
        exec,
        ctx,
        config: settings,
        kind: 'serve_vega',
        title: args.title,
        filename: fileName,
        html,
        extra: {
          kind: 'serve_vega',
          specFormat,
          vegaVersion: versions.vega,
          vegaLiteVersion: versions.vegaLite,
          vegaEmbedVersion: versions.vegaEmbed,
          title: pageTitle,
        },
      })
      throwIfAborted(exec?.signal, 'after writing the file')
      return result
    },
  }))
}
