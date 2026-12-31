/**
 * Chart kind and grammar detection, shared by the server part and the GUI bundle.
 *
 * Nothing here guesses: the fence language names the chart system, and the Vega grammar comes from
 * the specification itself (`$schema` first, then the fields each grammar defines). When the fields
 * are ambiguous the caller is told so with `confident: false`, so it can report the uncertainty
 * instead of silently rendering the wrong grammar.
 */

/** Fence language of an inline Mermaid chart. Matches `[a-z0-9_#+.-]`, so the CodeBlock registry accepts it. */
export const CHART_LANGUAGE_MERMAID = "mermaid-chart"
/** Fence language of an inline Vega or Vega-Lite chart. */
export const CHART_LANGUAGE_VEGA = "vega-chart"

export const CHART_LANGUAGES: readonly string[] = [CHART_LANGUAGE_MERMAID, CHART_LANGUAGE_VEGA]

export type Grammar = "vega" | "vega-lite"
export type ChartKind = "mermaid" | Grammar

/** Fields that only the Vega grammar defines at the top level. */
const VEGA_FIELDS = ["marks", "signals", "scales", "projections", "axes", "legends", "title"] as const
/** Fields that only the Vega-Lite grammar defines at the top level. */
const VEGA_LITE_FIELDS = ["mark", "encoding", "layer", "facet", "repeat", "concat", "hconcat", "vconcat", "spec"] as const

export interface GrammarDetection {
  readonly grammar: Grammar
  /** False when nothing in the specification named the grammar and the caller has to stay honest about it. */
  readonly confident: boolean
  /** A short, human-readable reason for the result, used in tool metadata and diagnostics. */
  readonly reason: string
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

/** The chart kind a fence language stands for, or `undefined` for a language this plugin does not own. */
export function kindFromLanguage(language: string): "mermaid" | "vega" | undefined {
  if (language === CHART_LANGUAGE_MERMAID) return "mermaid"
  if (language === CHART_LANGUAGE_VEGA) return "vega"
  return undefined
}

/** The language a chart kind is rendered under. */
export function languageFromKind(kind: ChartKind): string {
  return kind === "mermaid" ? CHART_LANGUAGE_MERMAID : CHART_LANGUAGE_VEGA
}

/**
 * Detect the grammar of a parsed Vega/Vega-Lite specification.
 *
 * @param spec - The parsed JSON value.
 * @throws Error when the value is not a JSON object.
 */
export function detectGrammar(spec: unknown): GrammarDetection {
  if (!isRecord(spec)) {
    throw new Error("A Vega or Vega-Lite specification must be a JSON object at the top level.")
  }

  const schema = typeof spec.$schema === "string" ? spec.$schema.toLowerCase() : ""
  if (schema.includes("vega-lite")) {
    return { grammar: "vega-lite", confident: true, reason: "$schema names the Vega-Lite grammar" }
  }
  if (schema.includes("vega/v") || schema.includes("/schema/vega/")) {
    return { grammar: "vega", confident: true, reason: "$schema names the Vega grammar" }
  }

  const vegaField = VEGA_FIELDS.find((field) => field in spec)
  const liteField = VEGA_LITE_FIELDS.find((field) => field in spec)

  if (vegaField && !liteField) {
    return { grammar: "vega", confident: true, reason: `top-level "${vegaField}" is a Vega field` }
  }
  if (liteField && !vegaField) {
    return { grammar: "vega-lite", confident: true, reason: `top-level "${liteField}" is a Vega-Lite field` }
  }
  if (vegaField && liteField) {
    return {
      grammar: "vega-lite",
      confident: false,
      reason: `both "vega.${vegaField}" and "vega-lite.${liteField}" are present, so the grammar was guessed`,
    }
  }

  return {
    grammar: "vega-lite",
    confident: false,
    reason: "no $schema and no grammar-specific top-level field, so the grammar was guessed",
  }
}

/**
 * The diagram keyword a Mermaid source declares, for reporting only.
 *
 * This is deliberately *not* a validation: Mermaid's own parser decides what a source means, and
 * `validateMermaid` uses it. This function only tells a human what the source claims to be.
 */
export function declaredDiagramKeyword(code: string): string | undefined {
  let body = code.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n")

  // Optional YAML front matter opens and closes with a line that starts with "---".
  if (body.startsWith("---")) {
    const end = body.indexOf("\n---", 3)
    body = end === -1 ? "" : body.slice(end + 4)
  }

  for (const rawLine of body.split("\n")) {
    const line = rawLine.trim()
    if (line.length === 0 || line.startsWith("%%")) continue
    return /^([A-Za-z][A-Za-z0-9-]*)/.exec(line)?.[1]
  }

  return undefined
}
