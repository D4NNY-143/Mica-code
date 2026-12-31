import { Ipc } from "@opencode/plugin/gui"
import { Schema } from "effect"

/**
 * The one thing a window cannot do itself: write a binary file where the user chooses.
 *
 * `ctx.system.save` takes text, so an SVG is saved through it. A PNG is binary, and the only
 * documented way to a native save dialog with binary content is the app's main process, which has
 * Node built-ins. The window rasterizes the chart it already rendered and hands the base64 over.
 *
 * Effect `Schema` validates both directions of the bridge.
 */
export const ChartFiles = Ipc.define({
  id: "inline_charts.files",
  methods: {
    saveBinary: {
      input: Schema.Struct({
        /** Suggested file name, including its extension. */
        name: Schema.String,
        /** The file's MIME type, for the dialog's filter. */
        mime: Schema.String,
        /** The file's bytes, base64 encoded without a data-URL prefix. */
        base64: Schema.String,
      }),
      output: Schema.Struct({
        /** False when the user cancelled the dialog. */
        saved: Schema.Boolean,
        /** The chosen path, or an empty string when nothing was written. */
        path: Schema.String,
      }),
    },
  },
})
