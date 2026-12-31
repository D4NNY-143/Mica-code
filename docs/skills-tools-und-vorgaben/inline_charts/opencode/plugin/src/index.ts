import { Plugin } from "@opencode/plugin"
import { CHART_LANGUAGE_MERMAID, CHART_LANGUAGE_VEGA, detectGrammar, type ChartKind, type Grammar } from "./detect.js"
import { findByContentId, listChartFiles, resolveExportDir, sanitizeBaseName, writeChartFile, type SavedFile } from "./export.js"
import { contentId, shortContentId } from "./hash.js"
import { defaultBaseName } from "./naming.js"
import { readOptions, type ChartOptions } from "./options.js"
import { Chart } from "./rpc.js"
import { diagnosticLines, fence, fileListing } from "./text.js"
import { VERSIONS, VERSIONS_CHECKED_AT } from "./versions.js"
import { validateMermaid } from "./validate/mermaid.js"
import { parseSpecText, validateVegaSpec } from "./validate/vega.js"

/**
 * The server part: four tools and one RPC.
 *
 * `inline_mermaid` and `inline_vega` validate a source and answer with a fenced block that the
 * desktop draws inline. `serve_mermaid` and `serve_vega` write the source (and, on request, the
 * rendered artifact) into the workspace and tell the desktop to offer it.
 *
 * Everything runs inside the tool's `execute` on the OpenCode server: no daemon, no port, no child
 * process, no headless browser. The only asynchronous work is running the pinned chart parsers and
 * reading or writing files, and it always finishes before `execute` resolves.
 */

export const PLUGIN_ID = "inline_charts"

/**
 * Tool ids.
 *
 * OpenCode folds every character outside `[a-z0-9_]` to `_`, so these ids are already in their
 * normalized form and stay exactly as written. A `chart` namespace would rename them to
 * `chart_inline_mermaid` and so on, which the task allowed as an alternative; the plain ids are the
 * shorter option and are what the tool list shows.
 */
export const TOOL_IDS = {
  inlineMermaid: "inline_mermaid",
  inlineVega: "inline_vega",
  serveMermaid: "serve_mermaid",
  serveVega: "serve_vega",
} as const

const MIME = {
  mmd: "text/plain",
  svg: "image/svg+xml",
  png: "image/png",
  json: "application/json",
} as const

type ServedFormat = "source" | "svg" | "png" | "both"
const SERVED_FORMATS: readonly ServedFormat[] = ["source", "svg", "png", "both"]

/** What the desktop still has to render and store, as carried by the `saved` event. */
type Wanted = "" | "svg" | "png" | "svg+png"

type ChartContent = ReadonlyArray<
  | { readonly type: "text"; readonly text: string }
  | { readonly type: "file"; readonly uri: string; readonly mime: string; readonly name: string }
>

/** Where a chart's files live, so the desktop can store rendered output beside its source later. */
interface ChartIndexEntry {
  readonly base: string
  readonly kind: ChartKind
  readonly directory: string
}

interface ChartRuntime {
  readonly workspace: string
  readonly options: ChartOptions
  /** Content id → the file base name last used for it. Process-local cache; `findByContentId` is the durable fallback. */
  readonly index: Map<string, ChartIndexEntry>
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {}
}

function readString(record: Record<string, unknown>, key: string): string | undefined {
  const value = record[key]
  return typeof value === "string" && value.trim().length > 0 ? value : undefined
}

function readBoolean(record: Record<string, unknown>, key: string, fallback: boolean): boolean {
  const value = record[key]
  return typeof value === "boolean" ? value : fallback
}

function readGrammar(value: unknown): Grammar | undefined {
  return value === "vega" || value === "vega-lite" ? value : undefined
}

function readFormat(value: unknown): ServedFormat | undefined {
  if (value === undefined) return "source"
  return SERVED_FORMATS.find((format) => format === value)
}

/** The grammar of a parsed specification, without throwing on a value that is not an object. */
function safeGrammar(spec: unknown): Grammar {
  try {
    return detectGrammar(spec).grammar
  } catch {
    return "vega-lite"
  }
}

function sourceFileName(kind: ChartKind, base: string): string {
  if (kind === "mermaid") return `${base}.mmd`
  return kind === "vega" ? `${base}.vg.json` : `${base}.vl.json`
}

function sourceMime(kind: ChartKind): string {
  return kind === "mermaid" ? MIME.mmd : MIME.json
}

function defaultBase(kind: ChartKind, source: string, options: ChartOptions): string {
  return defaultBaseName(kind, source, options.baseNameLength)
}

/**
 * Where the chart is drawn, and why the tool result does not carry it.
 *
 * A tool result renders inside `[data-component="tool-output"]`, which the desktop caps at 240 px
 * with a hidden scrollbar (`out/renderer/assets/main-*.css`). A chart is taller than that, so the
 * tool result is the one place a chart must *not* be: it would be silently cut off. The answer has
 * no such cap. The tool therefore checks the source and hands the model one sentence: draw the block
 * in the answer, once, with exactly this language tag.
 */
function drawInAnswer(language: string, title?: string): string {
  const label = title === undefined ? "" : ` Optional info string: \`${language} title=${JSON.stringify(title)}\`.`
  return `Draw it in your answer as exactly one fenced block whose language tag is \`${language}\` — that tag only, otherwise the desktop shows source instead of a chart. Not in the reasoning, and only once.${label}`
}

/**
 * Read the specification from either `spec` or `specObject`.
 *
 * Both accept an object, because callers that already hold a parsed specification (Code Mode does)
 * should not have to stringify it first. `spec` also accepts JSON text. An object is written out
 * compactly on purpose: the block is drawn, not read, and every indent level is a token the caller
 * pays for twice (once in the call, once in the result).
 */
function readSpecSource(input: Record<string, unknown>): { source: string; error?: string } {
  const specText = input.spec
  if (typeof specText === "string" && specText.trim().length > 0) return { source: specText }

  const candidate = typeof specText === "object" && specText !== null ? specText : input.specObject
  if (typeof candidate === "object" && candidate !== null) {
    try {
      return { source: JSON.stringify(candidate) }
    } catch (error) {
      return { source: "", error: error instanceof Error ? error.message : String(error) }
    }
  }

  return { source: "", error: "Pass the specification as an object in `spec` (or `specObject`), or as JSON text in `spec`." }
}

export default Plugin.define({
  id: PLUGIN_ID,
  async setup(ctx) {
    const runtime: ChartRuntime = {
      workspace: ctx.location.directory,
      options: readOptions(ctx.options),
      index: new Map(),
    }

    // ------------------------------------------------------------ RPC: work the desktop does for the server
    const rpcRegistration = await ctx.rpc.register(Chart, {
      persist: async (rawInput, rpcContext) => {
        const input = asRecord(rawInput)
        const kind = readString(input, "kind")
        const source = readString(input, "source")
        const format = readString(input, "format")
        const data = input.data
        const id = readString(input, "id")

        if (!id || !kind || !source || (format !== "svg" && format !== "png") || typeof data !== "string") {
          const message = "persist needs id, kind, source, format (`svg` or `png`) and data."
          return rpcContext.error("write_failed", message, { message })
        }

        // The id is derived from the source, so checking it keeps two different charts from sharing
        // one file name even when a caller sends a stale id.
        if (contentId(source) !== id) {
          const message = "The content id does not match the source."
          return rpcContext.error("write_failed", message, { message })
        }

        if (format === "png" && !/^[A-Za-z0-9+/=\s]+$/.test(data)) {
          const message = "PNG data must be base64 without a data-URL prefix."
          return rpcContext.error("write_failed", message, { message })
        }

        try {
          const exportDirOverride = readString(input, "exportDir")
          const directory = resolveExportDir(runtime.workspace, exportDirOverride ?? runtime.options.exportDir)
          const base =
            sanitizeBaseName(input.filename, "") ||
            runtime.index.get(id)?.base ||
            (await findByContentId(directory, shortContentId(source, runtime.options.baseNameLength))) ||
            defaultBase(kind as ChartKind, source, runtime.options)

          const file =
            format === "svg"
              ? await writeChartFile(directory, `${base}.svg`, data, MIME.svg)
              : await writeChartFile(directory, `${base}.png`, Buffer.from(data, "base64"), MIME.png)

          runtime.index.set(id, { base, kind: kind as ChartKind, directory })
          return { directory, files: [{ ...file }] }
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error)
          return rpcContext.error("write_failed", message, { message })
        }
      },

      describe: async (rawInput) => {
        const input = asRecord(rawInput)
        const exportDirOverride = readString(input, "exportDir")
        const directory = resolveExportDir(runtime.workspace, exportDirOverride ?? runtime.options.exportDir)
        return { directory, files: await listChartFiles(directory) }
      },
    })

    // ------------------------------------------------------------ shared work of `serve_mermaid` and `serve_vega`
    async function serve(input: {
      readonly kind: ChartKind
      readonly source: string
      readonly title?: string
      readonly filename?: string
      readonly exportDir?: string
      readonly format: ServedFormat
      readonly download: boolean
      readonly reveal: boolean
    }): Promise<{ readonly content: ChartContent; readonly metadata: Record<string, unknown> }> {
      const id = contentId(input.source)
      const directory = resolveExportDir(runtime.workspace, input.exportDir ?? runtime.options.exportDir)
      const base =
        sanitizeBaseName(input.filename, "") || runtime.index.get(id)?.base || defaultBase(input.kind, input.source, runtime.options)
      const sourceFile = sourceFileName(input.kind, base)

      const files: SavedFile[] = [await writeChartFile(directory, sourceFile, input.source, sourceMime(input.kind))]
      files.push(
        await writeChartFile(
          directory,
          `${base}.meta.json`,
          `${JSON.stringify(
            {
              plugin: PLUGIN_ID,
              id,
              kind: input.kind,
              base,
              sourceFile,
              title: input.title ?? null,
              requestedFormat: input.format,
              createdAt: new Date().toISOString(),
              pinned: { ...VERSIONS, versionsCheckedAt: VERSIONS_CHECKED_AT },
            },
            null,
            2,
          )}\n`,
          MIME.json,
        ),
      )

      runtime.index.set(id, { base, kind: input.kind, directory })

      const wanted: Wanted = input.format === "svg" ? "svg" : input.format === "png" ? "png" : input.format === "both" ? "svg+png" : ""

      await rpcRegistration.events.emit("saved", {
        id,
        kind: input.kind,
        source: input.source,
        directory,
        files,
        wanted,
        download: input.download,
        reveal: input.reveal,
        title: input.title ?? "",
      })

      const text = [
        `${input.kind === "mermaid" ? "Mermaid" : "Vega"} chart written to the workspace.`,
        fileListing(directory, files),
        wanted === ""
          ? "OpenCode Desktop offers this file for saving; the chart actions on the inline block below can also write it."
          : `OpenCode Desktop renders the ${wanted} from the same source and stores it beside it.`,
        "",
        fence(input.kind === "mermaid" ? CHART_LANGUAGE_MERMAID : CHART_LANGUAGE_VEGA, input.source, input.title),
      ].join("\n")

      return {
        content: [
          { type: "text", text },
          {
            type: "file",
            uri: `file://${`${directory}/${sourceFile}`.replace(/\\/g, "/")}`,
            mime: sourceMime(input.kind),
            name: sourceFile,
          },
        ],
        metadata: {
          ok: true,
          kind: input.kind,
          contentId: id,
          directory,
          files: files.map((file) => ({ name: file.name, bytes: file.bytes })),
          wanted,
          download: input.download,
          reveal: input.reveal,
          versions: VERSIONS,
        },
      }
    }

    // ------------------------------------------------------------ tools
    const toolRegistration = await ctx.tool.transform((editor) => {
      editor.add({
        name: TOOL_IDS.inlineMermaid,
        description:
          "Check Mermaid source for an inline diagram and tell the caller how to draw it. The server checks the syntax with Mermaid's own parser; the desktop then draws a ```mermaid-chart block in the assistant's answer with the same pinned version. The tool result does not carry the block itself, because a tool result is capped at 240 px in the desktop and would cut the chart off: draw the block once in your answer, never in the reasoning. In the desktop the nodes highlight on hover and Ctrl/Cmd + wheel zooms the diagram (double click resets); Mermaid's `click` links stay disabled because the renderer keeps securityLevel on strict. Quote label text that contains parentheses or a colon: A[\"Text (example)\"] — unquoted parentheses are the most common parse error.",
        input: {
          type: "object",
          properties: {
            code: {
              type: "string",
              description: "Mermaid source, starting with a diagram keyword such as graph, flowchart, sequenceDiagram or gantt.",
            },
            title: { type: "string", description: "Optional label, shown in the block's info string." },
            validate: { type: "boolean", description: "Set false to skip the server-side syntax check. Defaults to true." },
          },
          required: ["code"],
          additionalProperties: false,
        },
        options: { codemode: true },
        execute: async (rawInput) => {
          const input = asRecord(rawInput)
          const code = readString(input, "code") ?? ""
          const title = readString(input, "title")
          const shouldValidate = readBoolean(input, "validate", true)

          if (code.trim().length === 0) {
            return {
              content: [{ type: "text", text: "`code` must contain the Mermaid source." }],
              metadata: { ok: false, kind: "mermaid", error: "empty source" },
            }
          }

          const id = contentId(code)
          const validation = await validateMermaid(code)

          if (shouldValidate && !validation.ok) {
            return {
              content: [
                {
                  type: "text",
                  text: [
                    "Mermaid rejected this source, so it was not handed to the desktop renderer.",
                    ...diagnosticLines("Error:", validation.errors),
                    ...diagnosticLines("Hint:", validation.warnings),
                    "",
                    fence("text", code, title),
                  ].join("\n"),
                },
              ],
              metadata: {
                ok: false,
                kind: "mermaid",
                checker: validation.checker,
                contentId: id,
                declaredKeyword: validation.declaredKeyword ?? null,
                errors: validation.errors,
                warnings: validation.warnings,
                versions: VERSIONS,
              },
            }
          }

          const warnings = shouldValidate
            ? [...validation.warnings]
            : [{ message: "The server-side syntax check was skipped at the caller's request." }]

          const text = [
            `Mermaid chart checked${shouldValidate ? ` with ${validation.checker}` : ""}.`,
            ...diagnosticLines("Warning:", warnings),
            "",
            drawInAnswer(CHART_LANGUAGE_MERMAID, title),
          ].join("\n")

          return {
            content: [{ type: "text", text }],
            metadata: {
              ok: true,
              kind: "mermaid",
              checker: shouldValidate ? validation.checker : "skipped",
              contentId: id,
              declaredKeyword: validation.declaredKeyword ?? null,
              warnings,
              versions: VERSIONS,
            },
          }
        },
      })

      editor.add({
        name: TOOL_IDS.inlineVega,
        description:
          "Check a Vega or Vega-Lite JSON specification for an inline chart and tell the caller how to draw it. The server compiles Vega-Lite with the official compiler and parses the result with Vega's parser; remote data URLs are reported because the renderer is offline and reads inline data only. The tool result does not carry the chart block, because a tool result is capped at 240 px in the desktop and would cut the chart off: draw the ```vega-chart block once in your answer, never in the reasoning. Pass the specification as an object in `spec` (or `specObject`); JSON text is accepted too. The chart is interactive: hovering shows the encoded values (a simple Vega-Lite chart gets that automatically), and a specification can add its own interaction with `params` selections, `params: [{ select: \"interval\", bind: \"scales\" }]` for pan and zoom, or hover encodings.",
        input: {
          type: "object",
          properties: {
            spec: {
              description: "The Vega or Vega-Lite specification: a JSON object, or JSON text. Prefer the object.",
              anyOf: [{ type: "object" }, { type: "string" }],
            },
            specObject: { type: "object", description: "The specification as a JSON object (same as passing an object in `spec`)." },
            grammar: {
              type: "string",
              description: "`auto` (default), `vega` or `vega-lite`. `auto` reads $schema and the specification's own fields.",
            },
            title: { type: "string", description: "Optional label, shown in the block's info string." },
            validate: { type: "boolean", description: "Set false to skip the server-side check. Defaults to true." },
          },
          additionalProperties: false,
        },
        options: { codemode: true },
        execute: async (rawInput) => {
          const input = asRecord(rawInput)
          const title = readString(input, "title")
          const shouldValidate = readBoolean(input, "validate", true)
          const grammarOption = readString(input, "grammar")
          const grammar = readGrammar(grammarOption)
          const { source, error } = readSpecSource(input)

          if (error !== undefined) {
            return {
              content: [{ type: "text", text: `The Vega specification could not be read.\nError: ${error}` }],
              metadata: { ok: false, kind: "vega", error },
            }
          }
          if (grammarOption !== undefined && grammar === undefined) {
            return {
              content: [{ type: "text", text: "`grammar` must be `auto`, `vega` or `vega-lite`." }],
              metadata: { ok: false, kind: "vega", error: "invalid grammar" },
            }
          }

          const id = contentId(source)
          const parsed = parseSpecText(source)
          if (!parsed.ok) {
            return {
              content: [
                {
                  type: "text",
                  text: [
                    "The specification is not valid JSON, so it was not handed to the desktop renderer.",
                    ...diagnosticLines("Error:", [parsed.error]),
                    "",
                    fence("text", source, title),
                  ].join("\n"),
                },
              ],
              metadata: { ok: false, kind: "vega", checker: "json.parse", contentId: id, errors: [parsed.error], versions: VERSIONS },
            }
          }

          const detected = grammar ?? safeGrammar(parsed.value)
          const validation = await validateVegaSpec({ spec: parsed.value, grammar: detected })

          if (shouldValidate && !validation.ok) {
            return {
              content: [
                {
                  type: "text",
                  text: [
                    `The ${detected} specification was rejected by ${validation.checker}, so it was not handed to the desktop renderer.`,
                    ...diagnosticLines("Error:", validation.errors),
                    ...diagnosticLines("Hint:", validation.warnings),
                    "",
                    fence("text", source, title),
                  ].join("\n"),
                },
              ],
              metadata: {
                ok: false,
                kind: detected,
                checker: validation.checker,
                contentId: id,
                errors: validation.errors,
                warnings: validation.warnings,
                versions: VERSIONS,
              },
            }
          }

          const warnings = shouldValidate
            ? [...validation.warnings]
            : [...validation.warnings, { message: "The server-side check was skipped at the caller's request." }]

          const text = [
            `${detected === "vega-lite" ? "Vega-Lite" : "Vega"} chart checked${shouldValidate ? ` with ${validation.checker}` : ""}.`,
            ...diagnosticLines("Warning:", warnings),
            "",
            drawInAnswer(CHART_LANGUAGE_VEGA, title),
          ].join("\n")

          return {
            content: [{ type: "text", text }],
            metadata: {
              ok: true,
              kind: detected,
              checker: shouldValidate ? validation.checker : "skipped",
              grammarConfident: validation.grammarConfident,
              grammarReason: validation.grammarReason,
              contentId: id,
              warnings,
              versions: VERSIONS,
            },
          }
        },
      })

      editor.add({
        name: TOOL_IDS.serveMermaid,
        description:
          "Write a Mermaid diagram into the workspace as a .mmd file plus a .meta.json sidecar and let OpenCode Desktop offer it: the native save dialog (or a browser download) opens for the file, the desktop renders the SVG or PNG from the same source when asked, and the directory can be revealed. Use `inline_mermaid` when the chart only needs to be visible in the chat.",
        input: {
          type: "object",
          properties: {
            code: { type: "string", description: "Mermaid source, starting with a diagram keyword." },
            filename: { type: "string", description: "Base file name, without a directory. Defaults to mermaid-<contentId>." },
            exportDir: {
              type: "string",
              description: "Directory for the files, relative to the workspace or absolute. Defaults to the plugin's exportDir option.",
            },
            format: {
              type: "string",
              description: "`source` (default), `svg`, `png` or `both`: the rendered artifact the desktop additionally stores beside the source.",
            },
            title: { type: "string", description: "Optional label, used in the sidecar and the inline block." },
            validate: { type: "boolean", description: "Set false to skip the server-side syntax check. Defaults to true." },
            download: {
              type: "boolean",
              description: "Open the native save dialog for the file in the desktop. Defaults to the plugin's defaultDownload option.",
            },
            reveal: { type: "boolean", description: "Reveal the file or its directory in the desktop. Defaults to false." },
          },
          required: ["code"],
          additionalProperties: false,
        },
        options: { codemode: true },
        execute: async (rawInput, context) => {
          const input = asRecord(rawInput)
          const code = readString(input, "code") ?? ""
          const format = readFormat(input.format)

          if (code.trim().length === 0) {
            return {
              content: [{ type: "text", text: "`code` must contain the Mermaid source." }],
              metadata: { ok: false, kind: "mermaid", error: "empty source" },
            }
          }
          if (format === undefined) {
            return {
              content: [{ type: "text", text: "`format` must be `source`, `svg`, `png` or `both`." }],
              metadata: { ok: false, error: "invalid format" },
            }
          }

          if (readBoolean(input, "validate", true)) {
            const validation = await validateMermaid(code)
            if (!validation.ok) {
              return {
                content: [
                  {
                    type: "text",
                    text: [
                      "Mermaid rejected this source, so no file was written.",
                      ...diagnosticLines("Error:", validation.errors),
                      ...diagnosticLines("Hint:", validation.warnings),
                      "",
                      fence("text", code),
                    ].join("\n"),
                  },
                ],
                metadata: {
                  ok: false,
                  kind: "mermaid",
                  checker: validation.checker,
                  errors: validation.errors,
                  versions: VERSIONS,
                },
              }
            }
          }

          await context.progress({ status: "writing mermaid chart" })

          const result = await serve({
            kind: "mermaid",
            source: code,
            title: readString(input, "title"),
            filename: readString(input, "filename"),
            exportDir: readString(input, "exportDir"),
            format,
            download: readBoolean(input, "download", runtime.options.defaultDownload),
            reveal: readBoolean(input, "reveal", false),
          })

          return { content: result.content, metadata: result.metadata }
        },
      })

      editor.add({
        name: TOOL_IDS.serveVega,
        description:
          "Write a Vega or Vega-Lite specification into the workspace as a .vl.json (Vega-Lite) or .vg.json (Vega) file plus a .meta.json sidecar and let OpenCode Desktop offer it: the native save dialog (or a browser download) opens for the file, the desktop renders the SVG or PNG from the same specification when asked, and the directory can be revealed. Use `inline_vega` when the chart only needs to be visible in the chat.",
        input: {
          type: "object",
          properties: {
            spec: {
              description: "The Vega or Vega-Lite specification: a JSON object, or JSON text. Prefer the object.",
              anyOf: [{ type: "object" }, { type: "string" }],
            },
            specObject: { type: "object", description: "The specification as a JSON object (same as passing an object in `spec`)." },
            grammar: { type: "string", description: "`auto` (default), `vega` or `vega-lite`." },
            filename: {
              type: "string",
              description: "Base file name, without a directory. Defaults to vega-<contentId> or vega-lite-<contentId>.",
            },
            exportDir: {
              type: "string",
              description: "Directory for the files, relative to the workspace or absolute. Defaults to the plugin's exportDir option.",
            },
            format: { type: "string", description: "`source` (default), `svg`, `png` or `both`." },
            title: { type: "string", description: "Optional label, used in the sidecar and the inline block." },
            validate: { type: "boolean", description: "Set false to skip the server-side check. Defaults to true." },
            download: {
              type: "boolean",
              description: "Open the native save dialog for the file in the desktop. Defaults to the plugin's defaultDownload option.",
            },
            reveal: { type: "boolean", description: "Reveal the file or its directory in the desktop. Defaults to false." },
          },
          additionalProperties: false,
        },
        options: { codemode: true },
        execute: async (rawInput, context) => {
          const input = asRecord(rawInput)
          const format = readFormat(input.format)
          const grammarOption = readString(input, "grammar")
          const grammar = readGrammar(grammarOption)
          const { source, error } = readSpecSource(input)

          if (format === undefined) {
            return {
              content: [{ type: "text", text: "`format` must be `source`, `svg`, `png` or `both`." }],
              metadata: { ok: false, error: "invalid format" },
            }
          }
          if (error !== undefined) {
            return {
              content: [{ type: "text", text: `The Vega specification could not be read.\nError: ${error}` }],
              metadata: { ok: false, kind: "vega", error },
            }
          }
          if (grammarOption !== undefined && grammar === undefined) {
            return {
              content: [{ type: "text", text: "`grammar` must be `auto`, `vega` or `vega-lite`." }],
              metadata: { ok: false, kind: "vega", error: "invalid grammar" },
            }
          }

          const parsed = parseSpecText(source)
          if (!parsed.ok) {
            return {
              content: [
                {
                  type: "text",
                  text: [
                    "The specification is not valid JSON, so no file was written.",
                    ...diagnosticLines("Error:", [parsed.error]),
                    "",
                    fence("text", source),
                  ].join("\n"),
                },
              ],
              metadata: { ok: false, kind: "vega", checker: "json.parse", errors: [parsed.error], versions: VERSIONS },
            }
          }

          const detected = grammar ?? safeGrammar(parsed.value)

          if (readBoolean(input, "validate", true)) {
            const validation = await validateVegaSpec({ spec: parsed.value, grammar: detected })
            if (!validation.ok) {
              return {
                content: [
                  {
                    type: "text",
                    text: [
                      `The ${detected} specification was rejected by ${validation.checker}, so no file was written.`,
                      ...diagnosticLines("Error:", validation.errors),
                      ...diagnosticLines("Hint:", validation.warnings),
                      "",
                      fence("text", source),
                    ].join("\n"),
                  },
                ],
                metadata: {
                  ok: false,
                  kind: detected,
                  checker: validation.checker,
                  errors: validation.errors,
                  warnings: validation.warnings,
                  versions: VERSIONS,
                },
              }
            }
          }

          await context.progress({ status: "writing vega chart" })

          const result = await serve({
            kind: detected,
            source,
            title: readString(input, "title"),
            filename: readString(input, "filename"),
            exportDir: readString(input, "exportDir"),
            format,
            download: readBoolean(input, "download", runtime.options.defaultDownload),
            reveal: readBoolean(input, "reveal", false),
          })

          return { content: result.content, metadata: result.metadata }
        },
      })
    })

    return async () => {
      await toolRegistration.dispose()
      await rpcRegistration.dispose()
    }
  },
})
