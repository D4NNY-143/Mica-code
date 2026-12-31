import { detectGrammar, type Grammar, type GrammarDetection } from "../detect.js"
import type { ChartDiagnostic } from "../diagnostic.js"

/**
 * Server-side Vega and Vega-Lite validation, with the official parsers.
 *
 * Both grammars ship a parser that runs without a DOM, so the server checks the specification for
 * real instead of pattern matching it:
 *
 *   - A Vega-Lite specification is compiled with `vega-lite`'s `compile`, and the compiled Vega
 *     specification is then parsed by `vega`'s `parse`. That pair catches missing or mistyped
 *     encodings, unknown marks and transforms and broken expressions.
 *   - A Vega specification is parsed by `vega`'s `parse`, which catches structure errors, unknown
 *     transforms, broken expressions and non-object input.
 *
 * `vega.parse` does **not** resolve mark types, so an unknown `mark` type passes here and only fails
 * when the desktop really renders it. Nothing in this module executes the specification, loads data
 * or opens a socket. `scripts/selfcheck.mjs` re-runs every case named here against the pinned
 * versions, so the documented coverage stays true.
 */

export interface VegaValidation {
  readonly ok: boolean
  readonly grammar: Grammar
  readonly grammarConfident: boolean
  readonly grammarReason: string
  readonly checker: "vega-lite compile + vega parse" | "vega parse" | "unavailable"
  readonly errors: readonly ChartDiagnostic[]
  readonly warnings: readonly ChartDiagnostic[]
}

interface VegaModule {
  parse(spec: unknown): unknown
}

interface VegaLiteModule {
  compile(spec: unknown): { spec: unknown }
}

function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message
  return typeof error === "string" ? error : String(error)
}

function diagnosticOf(error: unknown): ChartDiagnostic {
  const message = messageOf(error)
  // V8 reports JSON problems as: ... in JSON at position 12 (line 3 column 4)
  const match = /\(line (\d+) column (\d+)\)/.exec(message)
  return match ? { message, line: Number(match[1]) } : { message }
}

/** Parse the JSON text and report a usable diagnostic when it is not valid JSON. */
export function parseSpecText(text: string): { ok: true; value: unknown } | { ok: false; error: ChartDiagnostic } {
  if (text.trim().length === 0) {
    return { ok: false, error: { message: "The specification is empty." } }
  }
  try {
    return { ok: true, value: JSON.parse(text) as unknown }
  } catch (error) {
    return { ok: false, error: diagnosticOf(error) }
  }
}

/**
 * Find data URLs in a specification. They matter because the desktop bundle disables Vega's HTTP
 * loader (`loader: { http: false }`), so a remote URL cannot load and would fail at render time.
 */
export function collectRemoteUrls(spec: unknown, found: string[] = [], depth = 0): string[] {
  if (depth > 32 || spec === null || typeof spec !== "object") return found
  if (Array.isArray(spec)) {
    for (const item of spec) collectRemoteUrls(item, found, depth + 1)
    return found
  }
  for (const [key, value] of Object.entries(spec as Record<string, unknown>)) {
    if (key === "url" && typeof value === "string" && /^(https?|ftp):\/\//i.test(value)) {
      if (!found.includes(value)) found.push(value)
      continue
    }
    collectRemoteUrls(value, found, depth + 1)
  }
  return found
}

async function loadVega(): Promise<VegaModule | undefined> {
  try {
    const imported = (await import("vega")) as unknown as Partial<VegaModule>
    return typeof imported.parse === "function" ? (imported as VegaModule) : undefined
  } catch {
    return undefined
  }
}

async function loadVegaLite(): Promise<VegaLiteModule | undefined> {
  try {
    const imported = (await import("vega-lite")) as unknown as Partial<VegaLiteModule>
    return typeof imported.compile === "function" ? (imported as VegaLiteModule) : undefined
  } catch {
    return undefined
  }
}

export interface VegaValidationInput {
  readonly spec: unknown
  /** Force a grammar instead of detecting it. */
  readonly grammar?: Grammar
}

/**
 * Validate a parsed Vega or Vega-Lite specification.
 *
 * @param input - The parsed specification and an optional explicit grammar.
 * @throws Error when `grammar` is neither `vega` nor `vega-lite`.
 */
export async function validateVegaSpec(input: VegaValidationInput): Promise<VegaValidation> {
  const detection: GrammarDetection = input.grammar
    ? { grammar: input.grammar, confident: true, reason: `the caller asked for the ${input.grammar} grammar` }
    : detectGrammar(input.spec)

  const remoteUrls = collectRemoteUrls(input.spec)
  const warnings: ChartDiagnostic[] = remoteUrls.map((url) => ({
    message: `The chart loads data from ${url}. This plugin is offline: Vega's HTTP loader is disabled, so the desktop cannot load it. Inline the values in "data.values" instead.`,
  }))

  if (!detection.confident) {
    warnings.push({
      message: `The Vega grammar was guessed (${detection.reason}). Pass the grammar explicitly or add "$schema" to be exact.`,
    })
  }

  const vega = await loadVega()
  if (!vega) {
    return {
      ok: true,
      grammar: detection.grammar,
      grammarConfident: detection.confident,
      grammarReason: detection.reason,
      checker: "unavailable",
      errors: [],
      warnings: [
        ...warnings,
        { message: "Vega could not be loaded in the OpenCode server, so the specification was not checked here." },
      ],
    }
  }

  if (detection.grammar === "vega-lite") {
    const vegaLite = await loadVegaLite()
    if (!vegaLite) {
      return {
        ok: true,
        grammar: detection.grammar,
        grammarConfident: detection.confident,
        grammarReason: detection.reason,
        checker: "unavailable",
        errors: [],
        warnings: [
          ...warnings,
          { message: "Vega-Lite could not be loaded in the OpenCode server, so the specification was not checked here." },
        ],
      }
    }

    let compiled: { spec: unknown }
    try {
      compiled = vegaLite.compile(input.spec)
    } catch (error) {
      return {
        ok: false,
        grammar: "vega-lite",
        grammarConfident: detection.confident,
        grammarReason: detection.reason,
        checker: "vega-lite compile + vega parse",
        errors: [diagnosticOf(error)],
        warnings,
      }
    }

    try {
      vega.parse(compiled.spec)
    } catch (error) {
      return {
        ok: false,
        grammar: "vega-lite",
        grammarConfident: detection.confident,
        grammarReason: detection.reason,
        checker: "vega-lite compile + vega parse",
        errors: [diagnosticOf(error)],
        warnings,
      }
    }

    return {
      ok: true,
      grammar: "vega-lite",
      grammarConfident: detection.confident,
      grammarReason: detection.reason,
      checker: "vega-lite compile + vega parse",
      errors: [],
      warnings,
    }
  }

  try {
    vega.parse(input.spec)
  } catch (error) {
    return {
      ok: false,
      grammar: "vega",
      grammarConfident: detection.confident,
      grammarReason: detection.reason,
      checker: "vega parse",
      errors: [diagnosticOf(error)],
      warnings,
    }
  }

  return {
    ok: true,
    grammar: "vega",
    grammarConfident: detection.confident,
    grammarReason: detection.reason,
    checker: "vega parse",
    errors: [],
    warnings,
  }
}
