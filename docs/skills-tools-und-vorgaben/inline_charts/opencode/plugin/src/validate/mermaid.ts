import { declaredDiagramKeyword } from "../detect.js"
import type { ChartDiagnostic } from "../diagnostic.js"

/**
 * Server-side Mermaid validation.
 *
 * Mermaid's official API is a browser API: it sanitises with DOMPurify and renders into a DOM. There
 * is no headless renderer in this plugin (no Puppeteer, no mermaid-cli, no worker), so the server
 * uses the one part of Mermaid's own parser that runs without a DOM:
 *
 *   1. A probe parses a known-good diagram once, at plugin load.
 *   2. If that works, the parser is fully usable and every later `mermaid.parse` call is a real check.
 *   3. If the probe throws an *environment* error instead (DOMPurify or the DOM is missing), the
 *      parser still reports real syntax errors — it only fails after the parse, when it tries to
 *      sanitize. In that case the probe's error is kept as the "syntax accepted" sentinel: a later
 *      call that throws exactly that kind of environment error means "the syntax parsed", and every
 *      other error is reported as a syntax error.
 *   4. If the probe fails in any other way, Mermaid cannot be imported here at all and the tool says
 *      so instead of pretending the syntax was checked.
 *
 * `scripts/selfcheck.mjs` re-runs this classification against the pinned Mermaid version, so the
 * assumption above cannot silently rot.
 */

export type MermaidChecker = "mermaid.parse" | "mermaid.parse (syntax only)" | "unavailable"

export interface MermaidValidation {
  readonly ok: boolean
  readonly checker: MermaidChecker
  /** The keyword the source starts with, for reporting only. */
  readonly declaredKeyword?: string
  readonly errors: readonly ChartDiagnostic[]
  readonly warnings: readonly ChartDiagnostic[]
}

interface MermaidModule {
  parse(text: string, options?: { suppressErrors?: boolean }): Promise<unknown>
}

interface MermaidProbe {
  readonly module?: MermaidModule
  readonly mode: "full" | "syntax-only" | "unavailable"
  /** The environment error a valid diagram throws in `syntax-only` mode. */
  readonly sentinel?: string
}

const SELF_TEST_DIAGRAM = "graph TD\n  A[Start] --> B[Ende]\n"
const MAX_MESSAGE_LENGTH = 800

function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message
  return typeof error === "string" ? error : String(error)
}

function truncate(message: string): string {
  return message.length > MAX_MESSAGE_LENGTH ? `${message.slice(0, MAX_MESSAGE_LENGTH)}…` : message
}

/**
 * Errors that mean "this environment cannot finish the call", not "this source is wrong".
 * The patterns are narrow on purpose: a real syntax error must never look like an environment error.
 */
function isEnvironmentError(message: string): boolean {
  return (
    /DOMPurify/i.test(message) ||
    /document is not defined/i.test(message) ||
    /window is not defined/i.test(message) ||
    /navigator is not defined/i.test(message) ||
    (/is not a function/i.test(message) && /\b(sanitize|addHook|createElement|hook)\b/i.test(message))
  )
}

/** The Mermaid error for an unknown diagram keyword, which is a real syntax problem. */
function isDiagramTypeError(message: string): boolean {
  return /no diagram type detected/i.test(message)
}

/** Mermaid reports `Parse error on line 4:` for syntax problems; turn that into a line number. */
function lineOf(message: string): number | undefined {
  const match = /Parse error on line (\d+)/i.exec(message)
  return match ? Number(match[1]) : undefined
}

/**
 * The one mistake almost every model makes in a label: `(`, `)`, `[`, `]` or a colon inside
 * `A[…]` unquoted. Mermaid's parser stops with `got 'PS'`/`'PE'`/`'SQS'`/`'STR'`, which says nothing
 * a reader can act on, so the hint names the fix instead.
 */
function labelHint(message: string): string | undefined {
  if (!/got '(PS|PE|SQS|SQB|STR)'/.test(message)) return undefined
  return 'Quote label text that contains punctuation: A["Text (example)"] — <br/> and commas are fine inside quotes.'
}

let probePromise: Promise<MermaidProbe> | undefined

async function probe(): Promise<MermaidProbe> {
  let module: MermaidModule
  try {
    const imported = (await import("mermaid")) as unknown as { default?: MermaidModule }
    const candidate = imported.default ?? (imported as unknown as MermaidModule)
    if (typeof candidate?.parse !== "function") return { mode: "unavailable" }
    module = candidate
  } catch {
    return { mode: "unavailable" }
  }

  try {
    await module.parse(SELF_TEST_DIAGRAM)
    return { module, mode: "full" }
  } catch (error) {
    const message = messageOf(error)
    if (isEnvironmentError(message)) return { module, mode: "syntax-only", sentinel: message }
    // A valid diagram failed for a reason we do not understand: do not claim we can validate.
    return { mode: "unavailable" }
  }
}

function currentProbe(): Promise<MermaidProbe> {
  probePromise ??= probe()
  return probePromise
}

/**
 * Validate Mermaid source with Mermaid's own parser where the environment allows it.
 *
 * Never throws: an unavailable checker is reported as `checker: "unavailable"` with a warning, so the
 * tool can still hand the chart to the desktop, which renders it with the same pinned Mermaid version
 * and shows a real error inline.
 */
export async function validateMermaid(code: string): Promise<MermaidValidation> {
  const declaredKeyword = declaredDiagramKeyword(code)

  if (code.trim().length === 0) {
    return {
      ok: false,
      checker: "unavailable",
      declaredKeyword,
      errors: [{ message: "The Mermaid source is empty." }],
      warnings: [],
    }
  }

  const state = await currentProbe()

  if (state.mode === "unavailable" || !state.module) {
    return {
      ok: true,
      checker: "unavailable",
      declaredKeyword,
      errors: [],
      warnings: [
        {
          message:
            "Mermaid could not be loaded in the OpenCode server, so only the desktop checked the syntax when it rendered the diagram.",
        },
      ],
    }
  }

  try {
    await state.module.parse(code)
    return { ok: true, checker: "mermaid.parse", declaredKeyword, errors: [], warnings: [] }
  } catch (error) {
    const message = messageOf(error)
    const environmentBound = state.mode === "syntax-only" && isEnvironmentError(message)

    if (environmentBound || (state.mode === "syntax-only" && state.sentinel !== undefined && message === state.sentinel)) {
      return {
        ok: true,
        checker: "mermaid.parse (syntax only)",
        declaredKeyword,
        errors: [],
        warnings: [
          {
            message: "Syntax checked without a DOM; the desktop checks the diagram again before drawing it.",
          },
        ],
      }
    }

    const hint = isDiagramTypeError(message)
      ? "A Mermaid diagram must start with a diagram keyword such as flowchart, sequenceDiagram or gantt."
      : labelHint(message)

    return {
      ok: false,
      checker: "mermaid.parse",
      declaredKeyword,
      errors: [
        {
          message: truncate(message),
          line: lineOf(message),
        },
      ],
      warnings: hint === undefined ? [] : [{ message: hint }],
    }
  }
}

/** Test seam for `scripts/selfcheck.mjs`: forget the probe so the next call re-detects the parser. */
export function resetMermaidProbe(): void {
  probePromise = undefined
}

export const MERMAID_SELF_TEST_DIAGRAM = SELF_TEST_DIAGRAM
