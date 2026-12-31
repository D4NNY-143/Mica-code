/**
 * One import surface for `scripts/selfcheck.mjs`.
 *
 * This file exists only for the self-check: it re-exports the parts of the plugin whose behaviour is
 * measurable, so the check can bundle them with esbuild and run them in plain Node.
 */
export { default as plugin, PLUGIN_ID, TOOL_IDS } from "../src/index.js"
export { validateMermaid, MERMAID_SELF_TEST_DIAGRAM, resetMermaidProbe, type MermaidValidation } from "../src/validate/mermaid.js"
export { collectRemoteUrls, parseSpecText, validateVegaSpec, type VegaValidation } from "../src/validate/vega.js"
export { assertSafeMermaidSource, offlineVegaLoader, withAutoTooltip } from "../src/gui/render.js"
export {
  INTERACTIVE_CLASS,
  MAX_ZOOM,
  MERMAID_INTERACTION_CSS,
  MIN_ZOOM,
  clampZoom,
  nextZoom,
  zoomStyles,
} from "../src/gui/interaction.js"
export { CHART_LANGUAGE_MERMAID, CHART_LANGUAGE_VEGA, detectGrammar, declaredDiagramKeyword } from "../src/detect.js"
export { contentId, shortContentId } from "../src/hash.js"
export { defaultBaseName } from "../src/naming.js"
export { readOptions } from "../src/options.js"
export { fence, formatBytes } from "../src/text.js"
export { listChartFiles, resolveExportDir, sanitizeBaseName } from "../src/export.js"
export { VERSIONS, VERSIONS_CHECKED_AT } from "../src/versions.js"
export { Chart } from "../src/rpc.js"
