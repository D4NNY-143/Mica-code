import { Plugin } from "@opencode/plugin/gui"
import { definition } from "./gui/definition.js"
import { main } from "./gui/main.js"
import { setup } from "./gui/window.js"

/**
 * The `./gui-experimental` entry.
 *
 * One file is evaluated in both desktop processes: `setup` runs in every window, `main` runs once in
 * the app's main process. The Vite preset bundles this with the pinned Mermaid, Vega, Vega-Lite and
 * vega-embed versions into the single CommonJS file the export points to.
 */
export default Plugin.define({ ...definition, setup, main })
