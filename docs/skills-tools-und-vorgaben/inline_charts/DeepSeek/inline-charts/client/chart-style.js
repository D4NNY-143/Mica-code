/**
 * inline-charts — the design system's stylesheet as one text constant.
 *
 * WHY A SEPARATE FILE: the rules that make the cards and the charts look
 * deliberate (tokens, radii, shadows, tooltip, motion keyframes) are CSS, not
 * JavaScript. Keeping them in `client/chart.css` means they can be read, linted
 * and diffed as CSS — and the build splices that file into the marker below, so
 * the browser still receives ONE string it can inject as a single `<style>`.
 *
 * DO NOT EDIT THE VALUE BY HAND. Edit `client/chart.css` and run
 * `node build/build-client.mjs`; the build refuses to write the bundle when the
 * marker is missing and re-checks the offline guarantees of the CSS text.
 */

/** The full design-system stylesheet (light + dark tokens, card, tooltip, motion). */
const CHART_STYLESHEET = /* @inline-charts:css */ ''
