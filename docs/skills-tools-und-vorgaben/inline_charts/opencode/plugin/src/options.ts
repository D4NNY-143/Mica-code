/**
 * Plugin options, shared by the server part and the GUI bundle.
 *
 * Both sides read the same `options` object from `opencode.jsonc`, so the GUI can honour the
 * directory, the file-name length and the Mermaid theme without asking the server. Only plain values
 * are used here, so the module can be bundled into the desktop GUI as well.
 */

export type MermaidTheme = "auto" | "default" | "dark" | "neutral" | "forest" | "base"

export const MERMAID_THEMES: readonly MermaidTheme[] = ["auto", "default", "dark", "neutral", "forest", "base"]

export interface ChartOptions {
  /** Directory for written charts, relative to the workspace or absolute. Defaults to `.opencode/charts`. */
  readonly exportDir?: string
  /** Characters of the content id used in file names. 4 to 16, default 8. */
  readonly baseNameLength: number
  /** Whether `serve_*` opens the native save dialog unless the call says otherwise. Default true. */
  readonly defaultDownload: boolean
  /** Mermaid theme. `auto` follows the desktop's light/dark mode. */
  readonly mermaidTheme: MermaidTheme
  /** Hover, tooltips, selection and zoom on the drawn charts. Default true. */
  readonly interactive: boolean
}

export const DEFAULT_BASE_NAME_LENGTH = 8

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

/** Read the plugin options. Unknown or invalid values fall back to the documented default. */
export function readOptions(raw: unknown): ChartOptions {
  const options = asRecord(raw)
  const exportDir = readString(options, "exportDir")
  const requestedLength = options.baseNameLength
  const baseNameLength =
    typeof requestedLength === "number" && Number.isFinite(requestedLength)
      ? Math.max(4, Math.min(16, Math.trunc(requestedLength)))
      : DEFAULT_BASE_NAME_LENGTH
  const requestedTheme = readString(options, "mermaidTheme")

  return {
    ...(exportDir === undefined ? {} : { exportDir }),
    baseNameLength,
    defaultDownload: readBoolean(options, "defaultDownload", true),
    mermaidTheme: MERMAID_THEMES.find((theme) => theme === requestedTheme) ?? "auto",
    interactive: readBoolean(options, "interactive", true),
  }
}
