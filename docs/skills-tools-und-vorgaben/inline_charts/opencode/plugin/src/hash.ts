/**
 * A stable, non-cryptographic content id for a chart source.
 *
 * The server part and the GUI bundle both import this module, so a chart keeps the same id on
 * both sides and the desktop can match a rendered chart to the tool call that asked for it.
 * Only integer arithmetic over UTF-16 code units is used, so the result does not depend on the
 * platform, the locale or the JavaScript engine.
 */
const FNV_OFFSET = 0x811c9dc5
const FNV_PRIME = 0x01000193

function fnv1a(text: string, seed: number): number {
  let hash = seed >>> 0
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index)
    hash = Math.imul(hash, FNV_PRIME) >>> 0
  }
  return hash >>> 0
}

/** 16 hex characters, derived from two independent FNV-1a passes. */
export function contentId(text: string): string {
  const first = fnv1a(text, FNV_OFFSET)
  const second = fnv1a(text, (first ^ 0x9e3779b9) >>> 0)
  return first.toString(16).padStart(8, "0") + second.toString(16).padStart(8, "0")
}

/** A shorter form of {@link contentId}, for file names. Between 4 and 16 characters long. */
export function shortContentId(text: string, length = 8): string {
  return contentId(text).slice(0, Math.max(4, Math.min(16, length)))
}
