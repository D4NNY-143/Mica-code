/**
 * Test bootstrap for the Host half.
 *
 * `index.js` imports `@deepseek-ai/dsh-tools`, which ships inside the desktop
 * installation's Electron ASAR (`.../DeepSeek Harness/resources/app.asar/dsh/
 * node_modules/@deepseek-ai/...`). A plain Node process cannot read through an
 * ASAR, so this helper materializes the module closure it needs into a cache
 * directory under the OS temp directory and then imports a byte-identical copy of
 * `index.js` from that tree, where normal Node resolution finds both
 * `@deepseek-ai/dsh-tools` and the plugin's own chart dependencies.
 *
 * Resolution order:
 *  1. `@deepseek-ai/dsh-tools` resolvable from the plugin directory
 *     (a future devDependency) → import `index.js` in place.
 *  2. The ASAR closure cache → extract once, then import the mirrored copy.
 *
 * Environment overrides:
 *  - `DSH_APP_ASAR`          path of `app.asar` when it is not in the default
 *                            desktop install location
 *  - `DSH_INLINE_CHARTS_CACHE` cache root (defaults to `<tmp>/inline-charts-tests`)
 *
 * @module test/helpers/harness
 */
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const HERE = path.dirname(fileURLToPath(import.meta.url))
/** Absolute package root (`inline-charts/`). */
export const PLUGIN_ROOT = path.resolve(HERE, '..', '..')
/** Absolute fixtures directory. */
export const FIXTURE_ROOT = path.resolve(HERE, '..', 'fixtures')

const pluginRequire = createRequire(path.join(PLUGIN_ROOT, 'index.js'))

/** Cache root for extracted harness modules and plugin mirrors. */
const CACHE_ROOT = process.env.DSH_INLINE_CHARTS_CACHE ?? path.join(tmpdir(), 'inline-charts-tests')

/**
 * Candidate `app.asar` locations of the desktop installation.
 * @returns every existing candidate path.
 */
function asarCandidates() {
  const candidates = []
  if (process.env.DSH_APP_ASAR) candidates.push(process.env.DSH_APP_ASAR)
  const local = process.env.LOCALAPPDATA
  if (local) candidates.push(path.join(local, 'Programs', 'DeepSeek Harness', 'resources', 'app.asar'))
  if (process.env.PROGRAMFILES) candidates.push(path.join(process.env.PROGRAMFILES, 'DeepSeek Harness', 'resources', 'app.asar'))
  candidates.push('/Applications/DeepSeek Harness.app/Contents/Resources/app.asar')
  return candidates.filter(candidate => existsSync(candidate))
}

// --- minimal ASAR reader ---------------------------------------------------

/**
 * Read the ASAR index.
 * @param asar - absolute path of the archive.
 * @returns `{ buffer, header, contentStart }`.
 */
function readAsarIndex(asar) {
  const buffer = readFileSync(asar)
  const headerSize = buffer.readUInt32LE(4)
  const jsonSize = buffer.readUInt32LE(12)
  const header = JSON.parse(buffer.subarray(16, 16 + jsonSize).toString('utf8'))
  return { buffer, header, contentStart: 8 + headerSize }
}

/**
 * Resolve one inner path to an ASAR index node.
 * @param header - ASAR root index node.
 * @param inner - slash-separated path inside the archive.
 * @returns the node, or undefined.
 */
function asarNodeAt(header, inner) {
  let node = header
  for (const part of inner.split('/').filter(Boolean)) {
    if (node.files === undefined || node.files[part] === undefined) return undefined
    node = node.files[part]
  }
  return node
}

/**
 * Read one file out of the ASAR.
 * @param index - value returned by {@link readAsarIndex}.
 * @param inner - slash-separated path inside the archive.
 * @returns the file contents, or undefined.
 */
function asarReadFile(index, inner) {
  const node = asarNodeAt(index.header, inner)
  if (node === undefined || node.files !== undefined) return undefined
  const start = index.contentStart + Number(node.offset)
  return index.buffer.subarray(start, start + node.size)
}

// --- extraction ------------------------------------------------------------

/** Inner root of the harness `node_modules` inside `dsh/`. */
const HARNESS_NODE_MODULES = 'dsh/node_modules'

/**
 * Materialize `@deepseek-ai/dsh-tools` and its complete dependency closure.
 * @param asar - absolute path of `app.asar`.
 * @param targetNodeModules - directory that becomes `node_modules`.
 * @returns the number of extracted files.
 */
function extractHarnessClosure(asar, targetNodeModules) {
  const index = readAsarIndex(asar)
  const queue = ['@deepseek-ai/dsh-tools']
  const seen = new Set()
  let files = 0

  while (queue.length > 0) {
    const packageName = queue.shift()
    if (seen.has(packageName)) continue
    seen.add(packageName)
    const manifestRaw = asarReadFile(index, `${HARNESS_NODE_MODULES}/${packageName}/package.json`)
    if (manifestRaw === undefined) {
      throw new Error(`harness module closure is incomplete: ${packageName} is not inside ${asar}`)
    }
    const manifest = JSON.parse(manifestRaw.toString('utf8'))
    const packageRoot = `${HARNESS_NODE_MODULES}/${packageName}`
    const rootNode = asarNodeAt(index.header, packageRoot)
    const walk = (node, relative) => {
      for (const [entryName, child] of Object.entries(node.files ?? {})) {
        const childRelative = relative.length === 0 ? entryName : `${relative}/${entryName}`
        if (child.files !== undefined) {
          walk(child, childRelative)
          continue
        }
        const target = path.join(targetNodeModules, packageName, ...childRelative.split('/'))
        mkdirSync(path.dirname(target), { recursive: true })
        writeFileSync(target, asarReadFile(index, `${packageRoot}/${childRelative}`))
        files += 1
      }
    }
    walk(rootNode, '')
    const dependencies = { ...manifest.dependencies, ...manifest.peerDependencies }
    for (const dependency of Object.keys(dependencies)) {
      if (seen.has(dependency) || queue.includes(dependency)) continue
      if (asarNodeAt(index.header, `${HARNESS_NODE_MODULES}/${dependency}`) !== undefined) queue.push(dependency)
    }
  }
  return files
}

/**
 * Extract the harness closure once per ASAR identity and return the cache tree.
 *
 * `node --test` runs test files in concurrent processes, so the shared cache is
 * built in a private staging directory and moved into place atomically; a
 * process that loses the race reuses the winner's tree.
 * @returns `{ root, nodeModules }`.
 */
function ensureHarnessCache() {
  const asar = asarCandidates()[0]
  if (asar === undefined) {
    throw new Error(
      'cannot resolve @deepseek-ai/dsh-tools: no app.asar found. Install the desktop app, point DSH_APP_ASAR at '
      + 'its app.asar, or add @deepseek-ai/dsh-tools as a devDependency of the plugin.',
    )
  }
  const identity = `${statSync(asar).size}-${statSync(asar).mtimeMs}`
  const root = path.join(CACHE_ROOT, 'harness')
  const nodeModules = path.join(root, 'node_modules')
  const marker = path.join(root, '.asar-identity')
  if (isUsableCache(root, nodeModules, marker, identity)) return { root, nodeModules }

  const staging = `${root}.staging-${process.pid}-${Date.now()}`
  rmSync(staging, { recursive: true, force: true })
  mkdirSync(path.join(staging, 'node_modules'), { recursive: true })
  const files = extractHarnessClosure(asar, path.join(staging, 'node_modules'))
  writeFileSync(path.join(staging, '.asar-identity'), identity)
  try {
    rmSync(root, { recursive: true, force: true })
    renameSync(staging, root)
    process.stderr.write(`inline-charts tests: extracted ${files} harness module files from ${asar}\n`)
  } catch {
    // Another test process published the same cache first; its tree is equivalent.
    rmSync(staging, { recursive: true, force: true })
    if (!isUsableCache(root, nodeModules, marker, identity)) {
      throw new Error(`cannot prepare the harness module cache at ${root}`)
    }
  }
  return { root, nodeModules }
}

/**
 * Whether a published cache tree is complete and matches the installed ASAR.
 * @param root - cache root.
 * @param nodeModules - cache `node_modules`.
 * @param marker - identity marker file.
 * @param identity - expected ASAR identity.
 * @returns whether the cache can be reused.
 */
function isUsableCache(root, nodeModules, marker, identity) {
  return existsSync(marker)
    && readFileSync(marker, 'utf8') === identity
    && existsSync(path.join(nodeModules, '@deepseek-ai', 'dsh-tools', 'package.json'))
}

/**
 * Mirror the plugin's own `node_modules` entries into the cache tree with
 * directory links, so the mirrored `index.js` resolves `vega`/`vega-lite`
 * exactly as the installed plugin does.
 * @param root - cache root that owns `node_modules`.
 */
function mirrorPluginDependencies(root) {
  const source = path.join(PLUGIN_ROOT, 'node_modules')
  if (!existsSync(source)) return
  const target = path.join(root, 'node_modules')
  const link = (name, targetPath) => {
    const destination = path.join(target, ...name.split('/'))
    if (existsSync(destination)) return
    try {
      mkdirSync(path.dirname(destination), { recursive: true })
      symlinkSync(targetPath, destination, process.platform === 'win32' ? 'junction' : 'dir')
    } catch {
      // A concurrent test process may have created the same link.
    }
  }
  for (const entry of readDirectory(source)) {
    if (entry === '.bin' || entry === '.pnpm' || entry.startsWith('.')) continue
    if (entry.startsWith('@')) {
      for (const scoped of readDirectory(path.join(source, entry))) {
        if (scoped === '@deepseek-ai') continue
        link(`${entry}/${scoped}`, path.join(source, entry, scoped))
      }
      continue
    }
    link(entry, path.join(source, entry))
  }
}

/**
 * List one directory, returning an empty array when it does not exist.
 * @param directory - directory to read.
 * @returns entry names.
 */
function readDirectory(directory) {
  try {
    return readdirSync(directory)
  } catch {
    return []
  }
}

/**
 * Mirror `index.js` and every `lib/*.js` module into a per-process directory and
 * link `vendor/` (the bundle tree is large; the plugin reads it as opaque text).
 * The directory is process-unique because `node --test` runs test files
 * concurrently.
 * @param root - cache root.
 * @returns absolute path of the mirrored plugin entry.
 */
function mirrorPluginSources(root) {
  const pluginDir = path.join(root, `plugin-${process.pid}`)
  rmSync(pluginDir, { recursive: true, force: true })
  mkdirSync(path.join(pluginDir, 'lib'), { recursive: true })
  copyFileSync(path.join(PLUGIN_ROOT, 'index.js'), path.join(pluginDir, 'index.js'))
  for (const entry of readdirSync(path.join(PLUGIN_ROOT, 'lib'))) {
    if (!entry.endsWith('.js')) continue
    copyFileSync(path.join(PLUGIN_ROOT, 'lib', entry), path.join(pluginDir, 'lib', entry))
  }
  const vendorLink = path.join(pluginDir, 'vendor')
  try {
    symlinkSync(path.join(PLUGIN_ROOT, 'vendor'), vendorLink, process.platform === 'win32' ? 'junction' : 'dir')
  } catch {
    // A missing vendor directory is fine: the serve_* tools report it clearly.
  }
  // The runtime chart libraries must stay resolvable from the MIRRORED entry:
  // `vega` is ESM and imports `vega-util` and friends relative to its own real
  // path, so the mirror needs the plugin's own `node_modules` in its lookup
  // chain. Without this link the plugin only works while its real location
  // happens to sit above that tree, which broke as soon as the bundle was
  // installed under the DSH profile instead of the source checkout.
  const modulesLink = path.join(pluginDir, 'node_modules')
  try {
    symlinkSync(path.join(PLUGIN_ROOT, 'node_modules'), modulesLink, process.platform === 'win32' ? 'junction' : 'dir')
  } catch {
    // No installed dependencies: the vega path reports that itself, clearly.
  }
  return path.join(pluginDir, 'index.js')
}

// --- public API ------------------------------------------------------------

/** Cached plugin namespace. */
let pluginNamespace

/**
 * Import the Host half. The first call may extract the harness closure; later
 * calls reuse the cached module namespace.
 * @returns the plugin module namespace (`name`, `inject`, `apply`, helpers).
 */
export async function loadPlugin() {
  if (pluginNamespace !== undefined) return pluginNamespace
  try {
    pluginRequire.resolve('@deepseek-ai/dsh-tools')
    pluginNamespace = await import(pathToFileURL(path.join(PLUGIN_ROOT, 'index.js')).href)
    return pluginNamespace
  } catch {
    const { root } = ensureHarnessCache()
    mirrorPluginDependencies(root)
    const entry = mirrorPluginSources(root)
    pluginNamespace = await import(pathToFileURL(entry).href)
    return pluginNamespace
  }
}

/**
 * Import one Harness package from the extracted snapshot.
 *
 * Resolution follows the same chain as the plugin under test: the plugin's own
 * directory first, then the ASAR snapshot cache.
 * @param specifier - package name or subpath, e.g. `@deepseek-ai/dsh-util-values`.
 * @returns the module namespace.
 */
export async function loadHarnessModule(specifier) {
  try {
    return await import(pathToFileURL(pluginRequire.resolve(specifier)).href)
  } catch {
    const { nodeModules } = ensureHarnessCache()
    const entry = createRequire(path.join(nodeModules, 'probe.cjs')).resolve(specifier)
    return import(pathToFileURL(entry).href)
  }
}

/**
 * Import the harness tool API the plugin is compiled against.
 * @returns the `@deepseek-ai/dsh-tools` namespace.
 */
export async function loadHarnessTools() {
  return loadHarnessModule('@deepseek-ai/dsh-tools')
}

/**
 * Import the shipped lossless-JSON projector. `snapshotJsonValue` is what the
 * registry uses to materialize `output.presentationMeta`, and it returns
 * `undefined` (rather than throwing) for a value that is not lossless JSON.
 * @returns the `@deepseek-ai/dsh-util-values` namespace.
 */
export async function loadHarnessUtilValues() {
  return loadHarnessModule('@deepseek-ai/dsh-util-values')
}

/**
 * Import the shipped execution pipeline, used by the tests to observe the real
 * `ToolRunContext` shape instead of assuming it.
 * @returns the `@deepseek-ai/dsh-tools/pipeline` namespace.
 */
export async function loadHarnessPipeline() {
  return loadHarnessModule('@deepseek-ai/dsh-tools/pipeline')
}

/**
 * Register the plugin's tools against a collecting fake context.
 * @param config - plugin configuration (validated by `apply`).
 * @param extraContext - additional context members, such as a `get` service lookup.
 * @returns the collected tool definitions keyed by name.
 */
export async function collectTools(config, extraContext = {}) {
  const plugin = await loadPlugin()
  const collected = new Map()
  const ctx = {
    tools: { register: (definition) => { collected.set(definition.name, definition); return () => {} } },
    ...extraContext,
  }
  plugin.apply(ctx, config)
  return collected
}

/**
 * Context member that serves an optional `workingDirectory` service, so tests
 * can prove the service wins over `session.header.cwd` without mounting Cordis.
 * @param service - value returned by `ctx.get('workingDirectory')`.
 * @returns a `{ get }` member for {@link collectTools}.
 */
export function withWorkingDirectoryService(service) {
  return { get: name => (name === 'workingDirectory' ? service : undefined) }
}

/**
 * Build a tool-run context with the key shape the real executor constructs
 * (`dsh-tools/lib/pipeline.js` `createExecution`): identity keys plus
 * `deferContext`, `concludeTurn`, `arguments` and the optional `agent`.
 * @param options.cwd - working directory exposed through `agent.session.header.cwd`.
 * @param options.aborted - abort the signal before the call.
 * @param options.name - tool name recorded on the context.
 * @param options.arguments - parsed arguments recorded on the context.
 * @returns a fake `ToolRunContext`.
 */
export function makeExec(options = {}) {
  const controller = new AbortController()
  if (options.aborted === true) controller.abort()
  const cwd = options.cwd
  const agent = options.agent ?? (typeof cwd === 'string' ? sessionAgent(cwd) : undefined)
  // Key order mirrors the shipped executor's `createExecution` so that a fake
  // context is indistinguishable from a real one for shape assertions.
  return {
    token: Symbol('test-execution-token'),
    callId: 'call-test-1',
    rootCallId: 'call-test-1',
    name: options.name ?? 'inline_mermaid',
    signal: options.signal ?? controller.signal,
    ...(agent === undefined ? {} : { agent }),
    deferContext() {},
    concludeTurn() {},
    arguments: options.arguments ?? {},
  }
}

/**
 * The key shape the shipped executor produces for `Object.keys(exec)`.
 * Observed at runtime through {@link observeRealExec}; asserted by the tests so a
 * future harness change is noticed instead of silently breaking cwd discovery.
 */
export const EXPECTED_EXEC_KEYS = Object.freeze([
  'token',
  'callId',
  'rootCallId',
  'name',
  'signal',
  'agent',
  'deferContext',
  'concludeTurn',
  'arguments',
])

/**
 * Build the minimal agent stub the executor exposes as `exec.agent`, carrying
 * the session working directory where the real Agent does.
 * @param cwd - absolute session working directory.
 * @returns an agent-shaped object.
 */
export function sessionAgent(cwd) {
  return { session: { header: { cwd } } }
}

/**
 * Observe the REAL `ToolRunContext` the shipped executor hands to a tool body.
 *
 * `ToolExecutionPipeline.createExecution()` is the shipped factory that builds
 * the context; driving it with a stub registry entry yields the exact key set
 * without starting an agent. This is how the cwd discovery in `index.js` is
 * verified instead of assumed.
 * @param options.agent - value for `exec.agent`.
 * @param options.arguments - parsed arguments.
 * @param options.signal - caller signal.
 * @returns the prepared execution context.
 */
export async function observeRealExec(options = {}) {
  const pipelineModule = await loadHarnessPipeline()
  const definition = {
    name: 'inline-charts-context-probe',
    description: 'probe used to observe the real ToolRunContext shape',
    parameters: { type: 'object', properties: {} },
    output: {
      schema: { type: 'object', additionalProperties: false, properties: {} },
      render: () => [{ type: 'text', text: 'probe' }],
    },
    execute: async () => ({}),
  }
  const pipeline = new pipelineModule.ToolExecutionPipeline({ tools: {} }, { get: () => definition })
  const prepared = pipeline.createExecution({
    callId: options.callId ?? 'call-probe-1',
    name: definition.name,
    arguments: options.arguments ?? {},
    signal: options.signal ?? new AbortController().signal,
    ...(options.agent === undefined ? {} : { agent: options.agent }),
  })
  return prepared.exec
}

/**
 * Read a fixture file.
 * @param relative - path relative to `test/fixtures`.
 * @returns file contents as UTF-8 text.
 */
export function readFixture(relative) {
  return readFileSync(path.join(FIXTURE_ROOT, ...relative.split('/')), 'utf8')
}

/**
 * Absolute path of one vendor bundle.
 * @param fileName - `mermaid.iife.js` or `vega.iife.js`.
 * @returns absolute path (the file may not exist yet).
 */
export function vendorPath(fileName) {
  return path.join(PLUGIN_ROOT, 'vendor', fileName)
}

/**
 * Whether the vendor bundles exist (they are built by the vendor task).
 * @returns `{ mermaid, vega }`.
 */
export function vendorAvailability() {
  return { mermaid: existsSync(vendorPath('mermaid.iife.js')), vega: existsSync(vendorPath('vega.iife.js')) }
}
