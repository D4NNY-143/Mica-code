import type { SavedFile } from "./export.js"

/**
 * Text helpers for tool output.
 *
 * The fenced chart blocks are the actual product of this plugin: the desktop replaces a fence whose
 * language is `mermaid-chart` or `vega-chart` with a drawn chart. The fence is therefore built
 * defensively — long enough to survive backticks inside the source, and never containing a trailing
 * line that would end the block early.
 */

/** The longest run of backticks in `text`, so a fence can always be longer than the content. */
function longestBacktickRun(text: string): number {
  let longest = 0
  let run = 0
  for (const character of text) {
    if (character === "`") {
      run += 1
      if (run > longest) longest = run
    } else {
      run = 0
    }
  }
  return longest
}

/**
 * A fenced code block.
 *
 * @param language - The fence info string's language. The desktop matches only this first word.
 * @param source - The block body.
 * @param title - Optional label, written as `title="…"` after the language.
 */
export function fence(language: string, source: string, title?: string): string {
  const ticks = "`".repeat(Math.max(3, longestBacktickRun(source) + 1))
  const info = title && title.trim().length > 0 ? `${language} title=${JSON.stringify(title.trim())}` : language
  const body = source.endsWith("\n") ? source.slice(0, -1) : source
  return `${ticks}${info}\n${body}\n${ticks}`
}

/** `1.2 kB`, `64 B`, … */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} kB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

/** A bullet list of written files, as a tool result reads best. */
export function fileListing(directory: string, files: readonly SavedFile[]): string {
  const lines = files.map((file) => `- ${file.name} (${formatBytes(file.bytes)})`)
  return [`Files in ${directory}:`, ...lines].join("\n")
}

/** One line per diagnostic, used for both errors and warnings. */
export function diagnosticLines(prefix: string, diagnostics: readonly { message: string; line?: number }[]): string[] {
  return diagnostics.map((diagnostic) => `${prefix} ${diagnostic.line === undefined ? "" : `(line ${diagnostic.line}) `}${diagnostic.message}`)
}
