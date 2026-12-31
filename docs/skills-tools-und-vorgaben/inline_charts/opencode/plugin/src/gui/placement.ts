/**
 * Where an inline block sits in the timeline.
 *
 * A chart fence is drawn wherever the host renders Markdown — the assistant's text, a tool result,
 * and the model's reasoning. Only the first two are places where a reader wants to see a drawing:
 * reasoning is a collapsed, streaming scratchpad, and drawing there costs a full Mermaid/Vega render
 * per thinking block and makes the answer feel slow. The desktop marks a reasoning part with
 * `data-component="reasoning-part"` (measured in the renderer's stylesheet, `specs.md` §4.10), so a
 * block can tell its own neighbourhood apart.
 *
 * The check is deliberately tolerant: an element that is not in a document (a test, a detached
 * node) is treated as "not a reasoning part", because a false positive would hide a normal chart.
 */

export const REASONING_SELECTOR = '[data-component="reasoning-part"]'

/** True when the block is rendered inside the model's reasoning instead of an answer or tool result. */
export function insideReasoning(element: unknown): boolean {
  const node = element as { closest?: (selector: string) => unknown } | null | undefined
  if (!node || typeof node.closest !== "function") return false
  try {
    return node.closest(REASONING_SELECTOR) !== null
  } catch {
    return false
  }
}
