import { defineConfig, type Plugin } from "vite"

/**
 * Builds the browser harness: one self-contained IIFE plus a page that runs it.
 *
 * This configuration is only for checking the rendering code in a real browser; it is not part of
 * the plugin. Run `npm run harness` and open `.harness/index.html`.
 */

const page = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>opencode-inline-charts: rendering harness</title>
    <style>
      body { font: 13px/1.5 ui-monospace, monospace; margin: 0; padding: 16px; }
      pre { white-space: pre-wrap; }
    </style>
  </head>
  <body>
    <pre id="out">running…</pre>
    <p>
      <button id="save-mermaid">save mermaid example</button>
      <button id="save-vega">save vega-lite example</button>
    </p>
    <script src="./harness.js"></script>
    <script>
      const out = document.getElementById("out")

      // The examples in docs/ are produced from this very code path, then downloaded and copied out
      // of the desktop app with browser.files.get.
      const EXAMPLE_MERMAID = "flowchart TD\\n    A[Anfrage] --> B{Zuletzt gesehen?}\\n    B -->|ja| C[Aus Cache]\\n    B -->|nein| D[Datenbank]\\n    C --> E[Ausliefern]\\n    D --> E"

      document.getElementById("save-mermaid").addEventListener("click", async () => {
        const svg = await window.chartHarnessRender("mermaid", EXAMPLE_MERMAID, false)
        window.chartHarnessDownload("example-mermaid.svg", svg)
      })
      document.getElementById("save-vega").addEventListener("click", async () => {
        const svg = await window.chartHarnessRender("vega", JSON.stringify(window.chartHarnessExampleSpec()), true)
        window.chartHarnessDownload("example-vega-lite.svg", svg)
      })

      window.chartHarnessRun()
        .then((results) => {
          window.__harnessResults = results
          const failed = results.filter((result) => !result.ok)
          out.textContent =
            (failed.length === 0 ? "ALL PASSED" : "FAILED") +
            "\\n" +
            results.map((result) => (result.ok ? "ok   " : "FAIL ") + result.name + " :: " + result.detail).join("\\n")
        })
        .catch((error) => {
          window.__harnessResults = [{ name: "harness", ok: false, detail: String((error && error.stack) || error) }]
          out.textContent = "THREW " + String((error && error.stack) || error)
        })
    </script>
  </body>
</html>
`

function harnessPage(): Plugin {
  return {
    name: "inline-charts-harness-page",
    generateBundle() {
      this.emitFile({ type: "asset", fileName: "index.html", source: page })
    },
  }
}

export default defineConfig({
  plugins: [harnessPage()],
  build: {
    outDir: ".harness",
    emptyOutDir: true,
    minify: false,
    target: "chrome126",
    lib: {
      entry: "scripts/browser-harness.ts",
      formats: ["iife"],
      name: "inlineChartsHarness",
      fileName: () => "harness.js",
    },
    rollupOptions: {
      output: { inlineDynamicImports: true },
    },
  },
})
