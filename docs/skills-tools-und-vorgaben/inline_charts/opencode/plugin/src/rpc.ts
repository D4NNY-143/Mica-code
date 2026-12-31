import { Rpc } from "@opencode/plugin/rpc"

/**
 * The typed contract between the server part and the desktop windows.
 *
 * The server writes the chart source and asks the desktop for the rendered output it cannot produce
 * itself (there is no headless renderer in this plugin); the desktop calls `persist` with the SVG or
 * PNG it rendered from the live DOM, and subscribes to `saved` to know when a chart needs attention.
 *
 * Everything is declared as plain JSON Schema, the dependency-free format the RPC API documents, and
 * every value is narrowed again in the handler, so a caller cannot smuggle an unexpected shape in.
 */

const fileSchema = {
  type: "object",
  properties: {
    name: { type: "string" },
    path: { type: "string" },
    mime: { type: "string" },
    bytes: { type: "number" },
  },
  required: ["name", "path", "mime", "bytes"],
  additionalProperties: false,
} as const

export const Chart = Rpc.define({
  id: "inline_charts",
  methods: {
    /**
     * Store rendered chart output next to its source.
     *
     * `format: "svg"` expects the SVG markup in `data`; `format: "png"` expects base64 without a
     * data-URL prefix. The target directory is resolved again on the server, never taken from the
     * caller's filesystem view.
     */
    persist: {
      input: {
        type: "object",
        properties: {
          /** Content id of the source, as `inline_mermaid`/`inline_vega`/`serve_*` reported it. */
          id: { type: "string" },
          /** `mermaid`, `vega` or `vega-lite`. Only used for reporting and for a new file name. */
          kind: { type: "string" },
          /** The chart source; the id is checked against it. */
          source: { type: "string" },
          /** `svg` or `png`. */
          format: { type: "string" },
          /** SVG markup, or base64 PNG data. */
          data: { type: "string" },
          /** Optional base file name; defaults to the base name the server already used. */
          filename: { type: "string" },
          /** Optional export directory, relative to the workspace or absolute. */
          exportDir: { type: "string" },
        },
        required: ["id", "kind", "source", "format", "data"],
        additionalProperties: false,
      },
      output: {
        type: "object",
        properties: {
          directory: { type: "string" },
          files: { type: "array", items: fileSchema },
        },
        required: ["directory", "files"],
        additionalProperties: false,
      },
      errors: {
        write_failed: {
          type: "object",
          properties: { message: { type: "string" } },
          required: ["message"],
          additionalProperties: false,
        },
      },
    },
    /** List the chart files currently in the export directory, so a window can offer them again. */
    describe: {
      input: {
        type: "object",
        properties: { exportDir: { type: "string" } },
        additionalProperties: false,
      },
      output: {
        type: "object",
        properties: {
          directory: { type: "string" },
          files: { type: "array", items: fileSchema },
        },
        required: ["directory", "files"],
        additionalProperties: false,
      },
    },
  },
  events: {
    /**
     * A `serve_*` tool wrote chart files. The desktop uses this to offer the native save dialog,
     * to reveal the directory, and to render the SVG/PNG the server cannot render itself.
     */
    saved: {
      schema: {
        type: "object",
        properties: {
          /** Content id of the source. */
          id: { type: "string" },
          /** `mermaid`, `vega` or `vega-lite`. */
          kind: { type: "string" },
          /** The complete chart source, so a window can render it without the timeline block. */
          source: { type: "string" },
          directory: { type: "string" },
          files: { type: "array", items: fileSchema },
          /** Empty, `svg` or `png`: the rendered artifact the caller still wants. */
          wanted: { type: "string" },
          /** The caller asked for the native save dialog. */
          download: { type: "boolean" },
          /** The caller asked for the file or its directory to be revealed. */
          reveal: { type: "boolean" },
          /** Display title of the chart, when the caller passed one. */
          title: { type: "string" },
        },
        required: ["id", "kind", "source", "directory", "files", "wanted", "download", "reveal"],
        additionalProperties: false,
      },
    },
  },
})
