// Self-check for every measurable claim this plugin makes.
//
// Run it with `npm run selfcheck` from the plugin directory. It
//   1. compares the pinned versions in package.json, src/versions.ts and node_modules,
//   2. bundles the plugin with esbuild and runs the four tools against a stub plugin context,
//   3. re-measures the behaviour the code comments and specs.md describe, and
//   4. inspects the built GUI bundle for the single-file and offline rules.
//
// It writes only into a temporary directory and removes it again.

import { build } from "esbuild"
import { existsSync } from "node:fs"
import { mkdir, mkdtemp, readFile, readdir, rm, stat } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"

const root = resolve(import.meta.dirname, "..")
const results = []

function check(name, ok, detail = "") {
  results.push({ name, ok: Boolean(ok), detail: String(detail) })
}

function equal(name, actual, expected) {
  check(name, Object.is(actual, expected), `expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`)
}

function includes(name, haystack, needle) {
  check(name, String(haystack).includes(needle), `looked for ${JSON.stringify(needle)}`)
}

async function step(name, run) {
  try {
    await run()
  } catch (error) {
    check(name, false, `threw: ${error?.stack ?? error}`)
  }
}

// ----------------------------------------------------------------- 1. pinned versions

const packageJson = JSON.parse(await readFile(join(root, "package.json"), "utf8"))
const versionsSource = await readFile(join(root, "src", "versions.ts"), "utf8")
const pinned = Object.fromEntries([...versionsSource.matchAll(/(\w+):\s*"([^"]+)"/g)].map((match) => [match[1], match[2]]))

const expectedPins = {
  mermaid: packageJson.dependencies.mermaid,
  vega: packageJson.dependencies.vega,
  vegaLite: packageJson.dependencies["vega-lite"],
  vegaEmbed: packageJson.devDependencies["vega-embed"],
  opencodePlugin: packageJson.dependencies["@opencode/plugin"],
}

for (const [key, value] of Object.entries(expectedPins)) {
  equal(`src/versions.ts ${key} matches package.json`, pinned[key], value)
  check(`package.json pins ${key} exactly`, typeof value === "string" && !/[~^*]/.test(value), String(value))
}

for (const [name, expected] of [
  ["mermaid", pinned.mermaid],
  ["vega", pinned.vega],
  ["vega-lite", pinned.vegaLite],
  ["vega-embed", pinned.vegaEmbed],
]) {
  const installed = JSON.parse(await readFile(join(root, "node_modules", name, "package.json"), "utf8")).version
  equal(`installed ${name} is the pinned version`, installed, expected)
}

// ----------------------------------------------------------------- 2. bundle the plugin

const workspace = process.env.SELFCHECK_DIR ?? (await mkdtemp(join(tmpdir(), "opencode-inline-charts-")))

// The bundle lives inside the project so that its external imports (vega, mermaid, @opencode/plugin)
// resolve through the project's node_modules, and it is removed again at the end.
const bundleDir = join(root, ".selfcheck")
const bundlePath = join(bundleDir, "selfcheck-bundle.mjs")
await mkdir(bundleDir, { recursive: true })
await build({
  entryPoints: [join(root, "scripts", "selfcheck-entry.ts")],
  outfile: bundlePath,
  bundle: true,
  platform: "node",
  format: "esm",
  target: "node22",
  logLevel: "error",
  external: ["@opencode/plugin", "@opencode/plugin/rpc", "effect", "solid-js", "vega", "vega-lite", "vega-embed", "mermaid"],
})

const api = await import(`file://${bundlePath.replace(/\\/g, "/")}`)

// ----------------------------------------------------------------- 3. run the tools

function makeToolContext() {
  return {
    sessionID: "ses_selfcheck",
    agent: "build",
    messageID: "msg_selfcheck",
    id: "call_selfcheck",
    signal: new AbortController().signal,
    progress: async () => {},
  }
}

function makeStubContext(directory, options, events) {
  const tools = new Map()
  let disposed = 0
  let rpcHandlers
  let rpcSpec

  const context = {
    app: { name: "opencode", version: "0.0.0-selfcheck", channel: "local", platform: "desktop", packaged: false },
    location: { directory, project: { id: "selfcheck", directory, canonical: directory } },
    options,
    tool: {
      transform: async (callback) => {
        callback({
          namespace: () => {},
          add: (tool) => tools.set(tool.name, tool),
          list: () => [...tools.values()],
          get: (id) => tools.get(id),
          update: () => {},
          remove: (id) => tools.delete(id),
        })
        return { dispose: async () => { disposed += 1 } }
      },
      list: async () => [...tools.values()],
      reload: async () => {},
      hook: async () => ({ dispose: async () => {} }),
    },
    rpc: {
      register: async (definition, handlers) => {
        rpcSpec = definition
        rpcHandlers = handlers
        return {
          events: { emit: async (name, payload) => events.push({ name, payload }) },
          dispose: async () => { disposed += 1 },
        }
      },
    },
    storage: { get: async () => undefined, set: async () => {}, remove: async () => {}, scan: async () => ({ entries: [] }) },
  }

  return {
    context,
    tools,
    events,
    rpc: () => ({ spec: rpcSpec, handlers: rpcHandlers }),
    disposeCount: () => disposed,
  }
}

const MERMAID_OK = "flowchart TD\n  A[Start] --> B{Ende}\n  B -->|ja| C[Fertig]\n"
const MERMAID_BROKEN = "flowchart TD\n  A[Start --> B\n"
const VEGA_LITE_OK = JSON.stringify({
  $schema: "https://vega.github.io/schema/vega-lite/v6.json",
  data: { values: [{ a: "x", b: 3 }] },
  mark: "bar",
  encoding: { x: { field: "a", type: "nominal" }, y: { field: "b", type: "quantitative" } },
})
const VEGA_LITE_BROKEN = JSON.stringify({ data: { values: [] }, mark: "point", encoding: { x: { field: "a", type: "not-a-type" } } })

const events = []
const stub = makeStubContext(join(workspace, "project"), { exportDir: ".opencode/charts" }, events)
const cleanup = await api.plugin.setup(stub.context)

check("plugin id is the documented one", api.PLUGIN_ID === "inline_charts", api.PLUGIN_ID)
for (const id of ["inline_mermaid", "inline_vega", "serve_mermaid", "serve_vega"]) {
  check(`tool ${id} is registered`, stub.tools.has(id))
}

const inlineMermaid = stub.tools.get("inline_mermaid")
const inlineVega = stub.tools.get("inline_vega")
const serveMermaid = stub.tools.get("serve_mermaid")
const serveVega = stub.tools.get("serve_vega")

const mermaidOk = await inlineMermaid.execute({ code: MERMAID_OK, title: "Test" }, makeToolContext())
includes("inline_mermaid names the exact fence language", mermaidOk.content[0].text, "`mermaid-chart`")
includes("inline_mermaid passes the title on", mermaidOk.content[0].text, 'mermaid-chart title="Test"')
check(
  "inline_mermaid does not put the block in the tool result",
  !mermaidOk.content[0].text.includes("```mermaid-chart"),
  "the tool result stays short; the answer carries the chart",
)
check("inline_mermaid reports ok", mermaidOk.metadata.ok === true, JSON.stringify(mermaidOk.metadata.checker))
check(
  "inline_mermaid names the checker it used",
  ["mermaid.parse", "mermaid.parse (syntax only)", "unavailable"].includes(mermaidOk.metadata.checker),
  mermaidOk.metadata.checker,
)

const mermaidBad = await inlineMermaid.execute({ code: MERMAID_BROKEN }, makeToolContext())
check("inline_mermaid refuses a broken diagram", mermaidBad.metadata.ok === false, mermaidBad.content[0].text.slice(0, 120))
includes("a refused diagram is not fenced as a chart", mermaidBad.content[0].text, "```text")

const unquotedLabel = await inlineMermaid.execute({ code: 'flowchart TD\n  A[Text (example)] --> B[Ende]\n' }, makeToolContext())
check("an unquoted parenthesis is rejected", unquotedLabel.metadata.ok === false, JSON.stringify(unquotedLabel.metadata.errors))
check(
  "the rejection names the quoting fix",
  unquotedLabel.metadata.warnings.some((warning) => warning.message.startsWith("Quote label text")),
  JSON.stringify(unquotedLabel.metadata.warnings),
)

const vegaOk = await inlineVega.execute({ spec: VEGA_LITE_OK }, makeToolContext())
includes("inline_vega names the exact fence language", vegaOk.content[0].text, "`vega-chart`")
check("inline_vega keeps the block out of the tool result", !vegaOk.content[0].text.includes("```vega-chart"))
equal("inline_vega detects the Vega-Lite grammar", vegaOk.metadata.kind, "vega-lite")

const vegaObject = await inlineVega.execute({ spec: JSON.parse(VEGA_LITE_OK) }, makeToolContext())
check("inline_vega accepts the specification as an object", vegaObject.metadata.ok === true, JSON.stringify(vegaObject.metadata.errors ?? null))
check(
  "the tool result tells the model where to draw it",
  vegaOk.content[0].text.includes("Draw it in your answer") && vegaOk.content[0].text.includes("Not in the reasoning"),
  vegaOk.content[0].text.split("\n").pop(),
)

const vegaBad = await inlineVega.execute({ spec: VEGA_LITE_BROKEN }, makeToolContext())
check("inline_vega refuses an invalid spec", vegaBad.metadata.ok === false, vegaBad.content[0].text.slice(0, 120))

const vegaRemote = JSON.stringify({
  data: [{ name: "t", url: "https://example.com/data.json" }],
  marks: [{ type: "rect", from: { data: "t" } }],
})
const vegaRemoteResult = await inlineVega.execute({ spec: vegaRemote }, makeToolContext())
check("inline_vega reports remote data", vegaRemoteResult.metadata.warnings.some((warning) => warning.message.includes("example.com")), JSON.stringify(vegaRemoteResult.metadata.warnings))

const served = await serveMermaid.execute({ code: MERMAID_OK, format: "svg", download: false }, makeToolContext())
const servedNames = served.metadata.files.map((file) => file.name)
const mmdName = servedNames.find((name) => name.endsWith(".mmd"))
check("serve_mermaid writes the source file", Boolean(mmdName), JSON.stringify(servedNames))
check("serve_mermaid writes a meta sidecar", servedNames.some((name) => name.endsWith(".meta.json")), JSON.stringify(servedNames))
check("serve_mermaid reports the directory", typeof served.metadata.directory === "string" && served.metadata.directory.includes(".opencode"), served.metadata.directory)
check("serve_mermaid emitted exactly one saved event", events.length === 1, JSON.stringify(events.map((event) => event.name)))
equal("the saved event asks for an SVG", events[0]?.payload?.wanted, "svg")
check("the saved event is JSON serializable", typeof JSON.stringify(events[0]?.payload) === "string")
const servedSource = await readFile(join(served.metadata.directory, mmdName), "utf8")
equal("the written .mmd holds the source", servedSource, MERMAID_OK)

const vegaServed = await serveVega.execute({ specObject: JSON.parse(VEGA_LITE_OK), filename: "../../evil name", format: "source" }, makeToolContext())
const vegaFile = vegaServed.metadata.files.map((file) => file.name)[0]
check("serve_vega sanitizes the file name", vegaFile.startsWith("evil-name") && !vegaFile.includes("/") && !vegaFile.includes(".."), vegaFile)
check("serve_vega writes a .vl.json", vegaFile.endsWith(".vl.json"), vegaFile)

const rpc = stub.rpc()
check("the RPC contract has persist and describe", Boolean(rpc.handlers?.persist && rpc.handlers?.describe))

const svgData = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>'
const persisted = await rpc.handlers.persist(
  { id: api.contentId(MERMAID_OK), kind: "mermaid", source: MERMAID_OK, format: "svg", data: svgData, filename: "", exportDir: "" },
  { signal: new AbortController().signal, error: (type, message, data) => ({ type, message, data }) },
)
check("persist writes the rendered SVG next to the source", persisted.files?.[0]?.name?.endsWith(".svg") === true, JSON.stringify(persisted))
const storedSvg = await readFile(persisted.files[0].path, "utf8")
equal("the stored SVG is exactly what the desktop rendered", storedSvg, svgData)

const mismatched = await rpc.handlers.persist(
  { id: api.contentId("other source"), kind: "mermaid", source: MERMAID_OK, format: "svg", data: svgData, filename: "", exportDir: "" },
  { signal: new AbortController().signal, error: (type, message, data) => ({ type, message, data }) },
)
equal("persist rejects a mismatched content id", mismatched.type, "write_failed")

const badPng = await rpc.handlers.persist(
  { id: api.contentId(MERMAID_OK), kind: "mermaid", source: MERMAID_OK, format: "png", data: "not base64!!", filename: "", exportDir: "" },
  { signal: new AbortController().signal, error: (type, message, data) => ({ type, message, data }) },
)
equal("persist rejects non-base64 PNG data", badPng.type, "write_failed")

const listed = await api.listChartFiles(served.metadata.directory)
check("listChartFiles lists the written charts", listed.length >= 2, JSON.stringify(listed.map((file) => file.name)))

// ----------------------------------------------------------------- 4. the measurements the docs promise

await step("mermaid validation", async () => {
  const valid = await api.validateMermaid(MERMAID_OK)
  check("a valid diagram validates", valid.ok === true, JSON.stringify(valid))
  check("the checker is named honestly", valid.checker !== undefined, valid.checker)

  const broken = await api.validateMermaid(MERMAID_BROKEN)
  check("a broken diagram is rejected", broken.ok === false, JSON.stringify(broken.errors))
  check("the parse error carries a line number", typeof broken.errors[0]?.line === "number", JSON.stringify(broken.errors[0]))

  const garbage = await api.validateMermaid("this is not a diagram at all")
  check("an unknown diagram type is rejected", garbage.ok === false, JSON.stringify(garbage.errors))
})

await step("vega validation", async () => {
  const unknownTransform = await api.validateVegaSpec({
    spec: { data: [{ name: "t", values: [{ x: 1 }], transform: [{ type: "no-such-transform" }] }] },
    grammar: "vega",
  })
  check("vega.parse rejects an unknown transform", unknownTransform.ok === false, JSON.stringify(unknownTransform.errors))

  const unknownMark = await api.validateVegaSpec({
    spec: { data: [{ name: "t", values: [{ x: 1 }] }], marks: [{ type: "no-such-mark", from: { data: "t" } }] },
    grammar: "vega",
  })
  check(
    "vega.parse does NOT resolve mark types (documented limitation)",
    unknownMark.ok === true,
    "If this ever fails, specs.md's coverage table must be updated.",
  )

  const badExpression = await api.validateVegaSpec({ spec: { signals: [{ name: "s", update: "1 +" }] }, grammar: "vega" })
  check("vega.parse rejects a broken expression", badExpression.ok === false, JSON.stringify(badExpression.errors))

  const notAnObject = await api.validateVegaSpec({ spec: "hello", grammar: "vega" })
  check("vega.parse rejects a non-object spec", notAnObject.ok === false, JSON.stringify(notAnObject.errors))

  const liteBroken = await api.validateVegaSpec({ spec: JSON.parse(VEGA_LITE_BROKEN), grammar: "vega-lite" })
  check("vega-lite compile rejects an invalid field type", liteBroken.ok === false, JSON.stringify(liteBroken.errors))

  const liteOk = await api.validateVegaSpec({ spec: JSON.parse(VEGA_LITE_OK), grammar: "vega-lite" })
  check("vega-lite compile accepts a valid spec", liteOk.ok === true, JSON.stringify(liteOk.errors))

  const detected = api.detectGrammar(JSON.parse(VEGA_LITE_OK))
  equal("$schema decides the grammar", detected.grammar, "vega-lite")
  check("a $schema result is confident", detected.confident === true, JSON.stringify(detected))

  const urls = api.collectRemoteUrls(JSON.parse(vegaRemote))
  equal("remote data URLs are found", urls.length, 1)
})

await step("offline vega loader", async () => {
  const loader = await api.offlineVegaLoader()
  equal("the loader keeps the documented option", loader.options.http, false)

  let refused = ""
  try {
    await loader.http("http://127.0.0.1:9/probe")
  } catch (error) {
    refused = String(error?.message ?? error)
  }
  includes("a remote URL is refused before anything is fetched", refused, "offline")

  let inline = ""
  try {
    await loader.http("data:application/json,%7B%22a%22%3A1%7D")
  } catch (error) {
    inline = String(error?.message ?? error)
  }
  check("inline data: URLs are handed to Vega's own loader", !inline.includes("offline"), inline)

  // The measurement behind the deviation: Vega's own option does not stop a request.
  const vega = await import("vega")
  const plain = vega.loader({ http: false })
  equal("vega.loader({http:false}) still exposes an http function", typeof plain.http, "function")
})

await step("mermaid hardening", async () => {
  let refused = false
  try {
    api.assertSafeMermaidSource('%%{init: {"securityLevel": "loose"}}%%\ngraph TD\n A-->B\n')
  } catch {
    refused = true
  }
  check("a source that lowers securityLevel is refused", refused)

  let allowed = true
  try {
    api.assertSafeMermaidSource('%%{init: {"theme": "dark"}}%%\ngraph TD\n A-->B\n')
  } catch {
    allowed = false
  }
  check("a source that only sets the theme is allowed", allowed)
})

await step("helpers", async () => {
  equal("contentId is stable across runs", api.contentId("graph TD\n A-->B\n"), api.contentId("graph TD\n A-->B\n"))
  equal("contentId is 16 hex characters", api.contentId("x").length, 16)
  check("contentId distinguishes sources", api.contentId("a") !== api.contentId("b"))

  const fenced = api.fence(api.CHART_LANGUAGE_MERMAID, "a\n```\nb")
  check("the fence grows past backticks in the source", fenced.startsWith("````mermaid-chart"), fenced.split("\n")[0])

  equal("sanitizeBaseName strips directories", api.sanitizeBaseName("../../evil", "fallback"), "evil")
  equal("sanitizeBaseName protects reserved names", api.sanitizeBaseName("con", "fallback"), "_con")
  equal("sanitizeBaseName falls back on unusable input", api.sanitizeBaseName("///", "fallback"), "fallback")
  check("sanitizeBaseName limits the length", api.sanitizeBaseName("x".repeat(200), "fallback").length <= 80)
  equal("defaultBaseName uses the kind as prefix", api.defaultBaseName("vega-lite", MERMAID_OK, 8).slice(0, 10), "vega-lite-")
  equal("resolveExportDir keeps absolute paths", api.resolveExportDir("C:/work", "C:/charts").replace(/\\/g, "/"), "C:/charts")
  equal("readOptions clamps baseNameLength", api.readOptions({ baseNameLength: 99 }).baseNameLength, 16)
  equal("readOptions rejects an unknown theme", api.readOptions({ mermaidTheme: "neon" }).mermaidTheme, "auto")
})

await step("interactivity", async () => {
  equal("zoom stops at the top of the range", api.clampZoom(99), api.MAX_ZOOM)
  equal("zoom stops at the bottom of the range", api.clampZoom(0.01), api.MIN_ZOOM)
  equal("a non-number falls back to 100 %", api.clampZoom(Number.NaN), 1)
  equal("a fraction is rounded to whole percents", api.clampZoom(1.234), 1.23)
  check("a wheel step up zooms in", api.nextZoom(1, -100) > 1, String(api.nextZoom(1, -100)))
  check("a wheel step down zooms out", api.nextZoom(1, 100) < 1, String(api.nextZoom(1, 100)))
  equal("zooming out cannot leave the range", api.nextZoom(api.MIN_ZOOM, 100), api.MIN_ZOOM)

  const unchanged = api.zoomStyles({ width: 400, height: 200 }, 1)
  equal("at 100 % nothing is transformed", unchanged.innerTransform, "")
  equal("at 100 % the scroller keeps its own size", unchanged.stageWidth, "")
  const zoomed = api.zoomStyles({ width: 400, height: 200 }, 2)
  equal("zooming scales the chart", zoomed.innerTransform, "scale(2)")
  equal("zooming reserves the scaled width", zoomed.stageWidth, "800px")
  equal("zooming reserves the scaled height", zoomed.stageHeight, "400px")
  equal("the chart keeps its natural width while zoomed", zoomed.innerWidth, "400px")
  equal("an unmeasured chart is never transformed", api.zoomStyles({ width: 0, height: 0 }, 2).innerTransform, "")

  check(
    "the interaction stylesheet targets Mermaid's own classes",
    ["node", "cluster", "edgePath"].every((name) => api.MERMAID_INTERACTION_CSS.includes(`.${name}`)) &&
      api.MERMAID_INTERACTION_CSS.includes(`.${api.INTERACTIVE_CLASS}`),
    `${api.MERMAID_INTERACTION_CSS.trim().split("\n").length} lines`,
  )

  check(
    "reduced motion is respected in the stylesheet",
    /@media \(prefers-reduced-motion: reduce\)[\s\S]*transition: none/.test(api.MERMAID_INTERACTION_CSS),
    "the hover transition is removed inside the media query",
  )

  const simple = { data: { values: [] }, mark: "bar", encoding: { x: { field: "a" } } }
  const withTooltip = api.withAutoTooltip(simple, "vega-lite")
  equal("a simple Vega-Lite chart gets a tooltip", withTooltip.mark.tooltip, true)
  equal("the original specification is not mutated", simple.mark, "bar")
  equal("a mark object keeps its other properties", api.withAutoTooltip({ mark: { type: "point", color: "red" } }, "vega-lite").mark.color, "red")

  const withParams = { mark: "bar", params: [{ name: "zoom" }] }
  equal("a specification with params is left alone", api.withAutoTooltip(withParams, "vega-lite"), withParams)
  const withSelection = { mark: "bar", selection: { a: {} } }
  equal("a specification with a selection is left alone", api.withAutoTooltip(withSelection, "vega-lite"), withSelection)
  const withOwnTooltip = { mark: { type: "bar", tooltip: true } }
  equal("a mark that already asks for a tooltip is left alone", api.withAutoTooltip(withOwnTooltip, "vega-lite"), withOwnTooltip)
  const withTooltipEncoding = { mark: "bar", encoding: { tooltip: { field: "a" } } }
  equal("a tooltip encoding is left alone", api.withAutoTooltip(withTooltipEncoding, "vega-lite"), withTooltipEncoding)
  const layered = { layer: [{ mark: "bar" }] }
  equal("a multi-view specification is left alone", api.withAutoTooltip(layered, "vega-lite"), layered)
  const vegaSpec = { marks: [{}] }
  equal("a Vega specification is left alone", api.withAutoTooltip(vegaSpec, "vega"), vegaSpec)
  equal("a non-object is left alone", api.withAutoTooltip("nope", "vega-lite"), "nope")

  equal("interactivity defaults to on", api.readOptions({}).interactive, true)
  equal("interactivity can be switched off", api.readOptions({ interactive: false }).interactive, false)
  equal("a non-boolean is ignored", api.readOptions({ interactive: "yes" }).interactive, true)
})

await step("documented recipes", async () => {
  // The plugin's own recipe file plus any external doc directories (for example the global skill),
  // so a copied example cannot rot silently.
  const files = [join(root, "docs", "rezepte.md")]
  for (const directory of (process.env.SELFCHECK_DOC_DIRS ?? "").split(";").filter(Boolean)) {
    const entries = await readdir(directory, { recursive: true, withFileTypes: true }).catch(() => [])
    for (const entry of entries) {
      if (entry.isFile() && entry.name.endsWith(".md")) files.push(join(entry.parentPath ?? directory, entry.name))
    }
  }

  let blocks = 0
  let skipped = 0

  for (const file of files) {
    const markdown = await readFile(file, "utf8").catch(() => "")
    if (markdown === "") continue
    const label = file.startsWith(root) ? file.slice(root.length + 1) : file
    const found = [...markdown.matchAll(/```(mermaid|json)\r?\n([\s\S]*?)```/g)].map((match) => ({ kind: match[1], body: match[2] }))

    for (const [index, block] of found.entries()) {
      const name = `${label} block ${index + 1} (${block.kind})`

      if (block.kind === "mermaid") {
        blocks += 1
        const result = await api.validateMermaid(block.body)
        check(`${name} validates`, result.ok, result.errors.map((error) => error.message).join(" | ").slice(0, 240))
        continue
      }

      // Only complete specifications carry `$schema`; short field fragments are documentation, not code.
      if (!block.body.includes('"$schema"')) {
        skipped += 1
        continue
      }

      blocks += 1
      const parsed = api.parseSpecText(block.body)
      if (!parsed.ok) {
        check(`${name} is valid JSON`, false, parsed.error.message)
        continue
      }
      const result = await api.validateVegaSpec({ spec: parsed.value })
      check(`${name} validates`, result.ok, `${result.checker}: ${result.errors.map((error) => error.message).join(" | ").slice(0, 240)}`)
    }
  }

  check("every documented example was checked", blocks >= 20, `${blocks} blocks checked, ${skipped} fragments skipped`)
})

await step("cleanup", async () => {
  await cleanup()
  check("setup's cleanup disposes both registrations", stub.disposeCount() === 2, String(stub.disposeCount()))
})

// ----------------------------------------------------------------- 5. the built GUI bundle

await step("built bundle", async () => {
  const distDir = join(root, "dist")
  const files = await readdir(distDir)
  const chunks = files.filter((file) => file.endsWith(".cjs") || file.endsWith(".js"))
  equal("the GUI is a single CommonJS file", chunks.length, 1)
  check("the single file is gui-experimental.cjs", chunks[0] === "gui-experimental.cjs", chunks.join(", "))

  const bundle = await readFile(join(distDir, "gui-experimental.cjs"), "utf8")
  for (const external of ["@opencode/plugin/gui", "@opencode/plugin/rpc", "solid-js", "effect", "electron"]) {
    includes(`the bundle treats ${external} as shared`, bundle, `require("${external}")`)
  }
  for (const bundled of ["mermaid", "vega", "vega-lite", "vega-embed"]) {
    check(`${bundled} is bundled, not required at runtime`, !bundle.includes(`require("${bundled}")`))
  }
  const dynamicImports = (bundle.match(/[^\w.$]import\s*\(/g) ?? []).length
  equal("no dynamic import survived the build", dynamicImports, 0)
  check(
    "no CDN host appears in the bundle",
    !/cdn\.jsdelivr|unpkg\.com|cdnjs\.cloudflare|esm\.sh\/|jspm\.io/.test(bundle),
  )
  const size = (await stat(join(distDir, "gui-experimental.cjs"))).size
  check("the bundle is not suspiciously small", size > 1_000_000, `${(size / 1024 / 1024).toFixed(2)} MB`)
  check("the plugin's own copy is in the bundle", bundle.includes("chart.rendering"), "i18n string found")
})

// ----------------------------------------------------------------- report

if (!process.env.SELFCHECK_DIR) {
  await rm(workspace, { recursive: true, force: true }).catch(() => {})
}
await rm(bundleDir, { recursive: true, force: true }).catch(() => {})

const failed = results.filter((result) => !result.ok)
for (const result of results) {
  if (!result.ok) console.log(`FAIL  ${result.name}\n      ${result.detail}`)
}
console.log(`\n${results.length - failed.length}/${results.length} checks passed`)
if (existsSync(join(root, "dist", "gui-experimental.cjs"))) console.log(`GUI bundle: dist/gui-experimental.cjs`)
console.log(`workspace:  ${process.env.SELFCHECK_DIR ? workspace : "(removed)"}`)

process.exit(failed.length === 0 ? 0 : 1)
