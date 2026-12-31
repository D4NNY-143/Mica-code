/**
 * Lifting Vega's own control form into the chart's panel.
 *
 * Vega creates `<form class="vega-bindings">` inside the chart container when a specification binds a
 * `param`. Left there it sits under the drawing as an unstyled form; the panel is where a reader looks
 * for a slider, and it can be folded away. Moving the node keeps Vega's listeners, because the form
 * and its inputs are moved, not copied.
 *
 * The stylesheet lives in `chart.css`.
 */

/**
 * @returns true when the chart has controls, so the caller can show the panel.
 */
export function moveBindings(host: HTMLElement | undefined, target: HTMLElement | undefined): boolean {
  if (!host || !target) return false
  const form = host.querySelector("form.vega-bindings")
  if (!form) return false
  target.append(form)
  return true
}
