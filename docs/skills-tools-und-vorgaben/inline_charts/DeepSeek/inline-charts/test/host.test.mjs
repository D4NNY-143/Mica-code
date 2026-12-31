/**
 * Host contract tests: tool registration, argument validation, both host
 * pipelines, the canonical value shape, presentation metadata, abort handling
 * and the `serve_*` write path.
 *
 * The tests drive the real `defineTool` objects (schema compilation, argument
 * validation, output validation) through a collecting fake context and validate
 * every successful canonical value against `output.schema` with the harness's
 * own `validateJsonSchemaValue`. The real `ToolRunContext` key set is observed
 * at runtime through the shipped `ToolExecutionPipeline`.
 *
 * Run with the bundled Node:
 *   node --test test/
 *
 * @module test/host.test
 */
import assert from 'node:assert/strict'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, describe, it } from 'node:test'
import { pathToFileURL } from 'node:url'
import {
  EXPECTED_EXEC_KEYS,
  PLUGIN_ROOT,
  collectTools,
  loadHarnessTools,
  loadHarnessUtilValues,
  loadPlugin,
  makeExec,
  observeRealExec,
  readFixture,
  sessionAgent,
  vendorAvailability,
  withWorkingDirectoryService,
} from './helpers/harness.mjs'
import { ToolArgsError, compileOutputSchema, compileParameters, defineTool, validateArgs } from '../lib/tool-contract.js'

const plugin = await loadPlugin()
const harness = await loadHarnessTools()
const { snapshotJsonValue } = await loadHarnessUtilValues()
const tools = await collectTools()
const vendors = vendorAvailability()
const missingVendorSkip = vendors.mermaid && vendors.vega
  ? false
  : `vendor bundles not built yet (mermaid: ${vendors.mermaid}, vega: ${vendors.vega})`

/** Temporary directories created by this suite. */
const temporaryDirectories = []
after(() => {
  for (const directory of temporaryDirectories) rmSync(directory, { recursive: true, force: true })
})

/**
 * Create a throwaway directory that is removed after the suite.
 * @returns absolute directory path.
 */
function makeTemporaryDirectory() {
  const directory = mkdtempSync(path.join(tmpdir(), 'inline-charts-host-'))
  temporaryDirectories.push(directory)
  return directory
}

/**
 * Assert that a canonical value satisfies its declared output schema.
 * @param definition - registered tool definition.
 * @param value - canonical value returned by `execute`.
 */
function assertOutputValid(definition, value) {
  assert.deepEqual(harness.validateJsonSchemaValue(definition.output.schema, value, ''), [], `${definition.name} returned an invalid value`)
}

/**
 * Call one registered tool.
 * @param name - tool name.
 * @param args - model arguments.
 * @param options - `makeExec` options.
 * @returns the canonical value.
 */
async function call(name, args, options = {}) {
  const definition = tools.get(name)
  assert.ok(definition, `tool ${name} is not registered`)
  const value = await definition.execute(args, makeExec({ name, ...options }))
  assertOutputValid(definition, value)
  return value
}

/**
 * Assert that a call fails with the harness argument error.
 * @param name - tool name.
 * @param args - model arguments.
 * @param pattern - regular expression the message must match.
 * @param options - `makeExec` options.
 */
async function assertRejects(name, args, pattern, options = {}) {
  const definition = tools.get(name)
  await assert.rejects(
    () => definition.execute(args, makeExec({ name, ...options })),
    (error) => {
      assert.equal(error.name, 'ToolArgsError', `expected ToolArgsError, received ${error.name}: ${error.message}`)
      assert.match(error.message, pattern)
      return true
    },
  )
}

// ---------------------------------------------------------------------------
// self-containment: no runtime import outside node: and ./
// ---------------------------------------------------------------------------

describe('self-contained host half', () => {
  /** Every First-party source file that must stay free of runtime dependencies. */
  const MODULES = ['index.js', 'lib/tool-contract.js', 'lib/chart-html.js']

  /**
   * Collect every import specifier of one ESM source file.
   * @param source - file text.
   * @returns import specifiers.
   */
  function importSpecifiers(source) {
    const specifiers = []
    const patterns = [
      /\bfrom\s+['"]([^'"]+)['"]/gu,
      /\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/gu,
      /\bimport\s+['"]([^'"]+)['"]/gu,
    ]
    for (const pattern of patterns) {
      let match
      while ((match = pattern.exec(source)) !== null) specifiers.push(match[1])
    }
    return specifiers
  }

  it('imports nothing but node: builtins and relative modules', () => {
    const seen = []
    for (const relative of MODULES) {
      const source = readFileSync(path.join(PLUGIN_ROOT, ...relative.split('/')), 'utf8')
      for (const specifier of importSpecifiers(source)) {
        seen.push(`${relative} -> ${specifier}`)
        assert.ok(
          specifier.startsWith('node:') || specifier.startsWith('./') || specifier.startsWith('../'),
          `${relative} imports "${specifier}", which is neither a node: builtin nor a relative module`,
        )
      }
    }
    assert.ok(seen.length >= 5, `expected several imports, saw ${JSON.stringify(seen)}`)
  })

  it('never mentions the Harness packages outside a comment', () => {    for (const relative of MODULES) {
      const source = readFileSync(path.join(PLUGIN_ROOT, ...relative.split('/')), 'utf8')
      for (const line of source.split('\n')) {
        if (!line.includes('@deepseek-ai')) continue
        assert.match(line, /^\s*(?:\*|\/\/|\/\*)/u, `${relative} mentions @deepseek-ai outside a comment: ${line.trim()}`)
      }
      assert.doesNotMatch(source, /(?:^|[^.\w-])@deepseek-ai\/dsh-tools['"]/u, `${relative} must not reference the package as a specifier`)
    }
  })

  it('loads and registers beside no node_modules at all', async () => {
    // Reproduces the live profile install: the package directory exists, its own
    // dependencies are absent, and the Harness packages are unreachable. Import
    // and activation must still work, because `vega`/`vega-lite` are only needed
    // at call time and nothing else is imported.
    const isolated = mkdtempSync(path.join(tmpdir(), 'inline-charts-isolated-'))
    temporaryDirectories.push(isolated)
    mkdirSync(path.join(isolated, 'lib'), { recursive: true })
    copyFileSync(path.join(PLUGIN_ROOT, 'index.js'), path.join(isolated, 'index.js'))
    for (const entry of readdirSync(path.join(PLUGIN_ROOT, 'lib'))) {
      if (entry.endsWith('.js')) copyFileSync(path.join(PLUGIN_ROOT, 'lib', entry), path.join(isolated, 'lib', entry))
    }
    assert.equal(readdirSync(isolated).includes('node_modules'), false)

    const namespace = await import(pathToFileURL(path.join(isolated, 'index.js')).href)
    assert.equal(namespace.name, 'inline-charts')
    assert.deepEqual(namespace.inject, ['tools'])
    const collected = new Map()
    namespace.apply({ tools: { register: (definition) => { collected.set(definition.name, definition); return () => {} } } }, undefined)
    assert.deepEqual([...collected.keys()].sort(), ['inline_mermaid', 'inline_vega', 'serve_mermaid', 'serve_vega'])
    for (const definition of collected.values()) {
      assert.doesNotThrow(() => harness.assertSupportedJsonSchema(definition.parameters))
      assert.doesNotThrow(() => harness.assertSupportedJsonSchema(definition.output.schema))
    }
  })

  it('registers through a plain ToolDefinition the shipped registry accepts', async () => {
    for (const definition of tools.values()) {
      assert.doesNotThrow(() => harness.assertSupportedJsonSchema(definition.parameters), `${definition.name}.parameters`)
      assert.doesNotThrow(() => harness.assertSupportedJsonSchema(definition.output.schema), `${definition.name}.output.schema`)
      // A raw parameter root: object with a properties map and no author-only keys.
      assert.equal(definition.parameters.type, 'object')
      assert.equal(typeof definition.parameters.properties, 'object')
      assert.equal(Object.hasOwn(definition.parameters, 'additionalProperties'), false)
      for (const node of Object.values(definition.parameters.properties)) {
        assert.equal(Object.hasOwn(node, 'required'), false, `${definition.name} leaked required: true into the raw schema`)
      }
      assert.equal(typeof definition.output.render, 'function')
      assert.ok(definition.output.presentationMeta === undefined || typeof definition.output.presentationMeta === 'function')
    }
  })
})

// ---------------------------------------------------------------------------
// local tool contract vs the shipped one
// ---------------------------------------------------------------------------

describe('local tool contract', () => {
  it('compiles the authoring form exactly like the shipped compiler', () => {
    const authorSpec = {
      code: { type: 'string', required: true, description: 'source' },
      theme: { type: 'string', enum: ['default', 'dark', 'neutral', 'forest'], description: 'theme' },
      limit: { type: 'integer' },
      flag: { type: 'boolean' },
      nothing: { type: 'null' },
      list: { type: 'array', items: { type: 'string' } },
      spec: { required: true, oneOf: [{ type: 'object', additionalProperties: true, properties: {} }, { type: 'string' }] },
      nested: { type: 'object', additionalProperties: false, properties: { inner: { type: 'string', required: true } } },
    }
    assert.deepEqual(compileParameters(authorSpec), harness.parameterSchemaSpecToJsonSchema(authorSpec))

    const outputSpec = {
      type: 'object',
      additionalProperties: false,
      properties: {
        kind: { type: 'string', required: true, enum: ['x'] },
        bytes: { type: 'number', required: true },
        spec: { type: 'object', required: true, additionalProperties: true, properties: {} },
        one: { oneOf: [{ type: 'string' }, { type: 'string' }], required: true },
      },
    }
    assert.deepEqual(compileOutputSchema(outputSpec), harness.valueSchemaSpecToJsonSchema(outputSpec))
  })

  it('validates arguments like the shipped validateArgs for the authored subset', () => {
    const authorSpec = {
      code: { type: 'string', required: true },
      theme: { type: 'string', enum: ['default', 'dark', 'neutral', 'forest'] },
      spec: { required: true, oneOf: [{ type: 'object', additionalProperties: true, properties: {} }, { type: 'string' }] },
    }
    const cases = [
      { code: 'flowchart TD', theme: 'dark' },
      { code: 'flowchart TD' },
      { code: 42 },
      { theme: 'dark' },
      { code: 'x', theme: 'solarized' },
      { code: 'x', extra: true },
      {},
    ]
    for (const args of cases) {
      assert.deepEqual(validateArgs(authorSpec, args), harness.validateArgs(authorSpec, args), JSON.stringify(args))
    }
    assert.deepEqual(validateArgs(authorSpec, { spec: [] }), harness.validateArgs(authorSpec, { spec: [] }))
    assert.deepEqual(validateArgs(authorSpec, { spec: '{"mark":"bar"}' }), harness.validateArgs(authorSpec, { spec: '{"mark":"bar"}' }))
  })

  it('mirrors the shipped ToolArgsError shape', () => {
    const error = new ToolArgsError(['a', 'b'])
    assert.equal(error.name, 'ToolArgsError')
    assert.equal(error.code, 'INVALID_ARGS')
    assert.deepEqual(error.violations, ['a', 'b'])
    assert.equal(error.message, 'invalid arguments: a; b')
    assert.ok(error instanceof Error)
    assert.deepEqual(Object.getOwnPropertyNames(error).sort(), ['code', 'message', 'name', 'stack', 'violations'])
  })

  it('detects an exact-one union that matches two branches', async () => {
    const definition = defineTool({
      name: 'two-branch-probe',
      description: 'probe',
      parameters: { value: { required: true, oneOf: [{ type: 'string' }, { type: 'string' }] } },
      output: { schema: { type: 'string' }, render: (_args, value) => [{ type: 'text', text: value }] },
      execute: async args => args.value,
    })
    await assert.rejects(
      () => definition.execute({ value: 'both' }, makeExec()),
      (error) => {
        assert.equal(error.name, 'ToolArgsError')
        assert.equal(error.code, 'INVALID_ARGS')
        assert.match(error.message, /"value" must match exactly one oneOf branch \(matched 2\)/)
        return true
      },
    )
  })

  it('rejects extra properties for closed objects', async () => {
    const definition = defineTool({
      name: 'closed-probe',
      description: 'probe',
      parameters: {
        inner: {
          required: true,
          type: 'object',
          additionalProperties: false,
          properties: { known: { type: 'string', required: true } },
        },
      },
      output: { schema: { type: 'string' }, render: (_args, value) => [{ type: 'text', text: value }] },
      execute: async args => args.inner.known,
    })
    await assert.rejects(
      () => definition.execute({ inner: { known: 'ok', extra: 1 } }, makeExec()),
      (error) => {
        assert.equal(error.code, 'INVALID_ARGS')
        assert.match(error.message, /"inner\.extra" is not a declared property \(additionalProperties: false\)/)
        return true
      },
    )
    assert.equal(await definition.execute({ inner: { known: 'ok' } }, makeExec()), 'ok')
  })

  it('agrees with the shipped validator on every registered tool and argument case', async () => {
    const mermaidCases = [
      { code: 'flowchart TD\nA-->B' },
      { code: 'flowchart TD\nA-->B', theme: 'forest', title: 't' },
      {},
      { code: 7 },
      { code: 'flowchart TD\nA-->B', theme: 'nope' },
      { code: 'flowchart TD\nA-->B', extra: 'x' },
    ]
    const vegaCases = [
      { spec: { mark: 'bar', data: { values: [{}] } } },
      { spec: '{"mark":"bar","data":{"values":[{}]}}' },
      {},
      { spec: [] },
      { spec: 3 },
    ]
    for (const [name, cases] of [['inline_mermaid', mermaidCases], ['inline_vega', vegaCases]]) {
      const definition = tools.get(name)
      for (const args of cases) {
        const expectedViolations = harness.validateJsonSchemaValue(definition.parameters, args, '')
        let raised
        try {
          await definition.execute(args, makeExec())
        } catch (error) {
          raised = error
        }
        if (expectedViolations.length === 0) {
          assert.equal(raised, undefined, `${name} rejected ${JSON.stringify(args)} although the raw schema accepts it`)
        } else {
          assert.equal(raised?.name, 'ToolArgsError', `${name} accepted ${JSON.stringify(args)} although the raw schema rejects it`)
          assert.equal(raised.code, 'INVALID_ARGS')
          assert.deepEqual(raised.violations, expectedViolations)
        }
      }
    }
  })

  it('names the four required argument failures with INVALID_ARGS', async () => {
    const cases = [
      ['inline_mermaid', {}, /missing required property "code"/],
      ['inline_mermaid', { code: 42 }, /"code" must be a string/],
      ['inline_mermaid', { code: 'flowchart TD\nA-->B', theme: 'solarized' }, /"theme" must be one of/],
      ['inline_vega', { spec: [] }, /"spec" must match exactly one oneOf branch \(matched 0\)/],
    ]
    for (const [name, args, pattern] of cases) {
      await assert.rejects(
        () => tools.get(name).execute(args, makeExec()),
        (error) => {
          assert.equal(error.name, 'ToolArgsError')
          assert.equal(error.code, 'INVALID_ARGS')
          assert.match(error.message, pattern)
          assert.ok(Array.isArray(error.violations) && error.violations.length > 0)
          return true
        },
      )
    }
  })

  it('keeps the local module importable without any Harness package', async () => {
    const localFiles = readdirSync(path.join(PLUGIN_ROOT, 'lib')).filter(entry => entry.endsWith('.js'))
    assert.ok(localFiles.includes('tool-contract.js'))
    assert.ok(localFiles.includes('chart-html.js'))
  })
})

// ---------------------------------------------------------------------------
// registration and schema contract
// ---------------------------------------------------------------------------

describe('plugin contract', () => {
  it('exports the Loader identity and injects only tools', () => {
    assert.equal(plugin.name, 'inline-charts')
    assert.deepEqual(plugin.inject, ['tools'])
    assert.equal(typeof plugin.apply, 'function')
  })

  it('registers exactly the four documented tools', () => {
    assert.deepEqual([...tools.keys()].sort(), ['inline_mermaid', 'inline_vega', 'serve_mermaid', 'serve_vega'])
  })

  it('describes every tool with the verbatim text plus the shared model guidance', () => {
    for (const definition of tools.values()) {
      assert.match(definition.description, /^Render a Mermaid diagram inline in the chat\.|^Render a Vega or Vega-Lite chart inline in the chat\.|^Write a self-contained, offline Mermaid HTML file|^Write a self-contained, offline Vega\/Vega-Lite HTML file/)
      assert.match(definition.description, /Usage guidance:/)
      assert.match(definition.description, /retry exactly once/)
      assert.match(definition.description, /data\.values/)
      assert.match(definition.description, /present tool/)
    }
  })

  it('declares closed object roots with additionalProperties false', () => {
    for (const definition of tools.values()) {
      assert.equal(definition.output.schema.type, 'object')
      assert.equal(definition.output.schema.additionalProperties, false)
      assert.ok(Array.isArray(definition.output.schema.required) && definition.output.schema.required.length > 2)
    }
  })

  it('compiles the spec parameter as an exact-one union of object and string', () => {
    for (const name of ['inline_vega', 'serve_vega']) {
      const spec = tools.get(name).parameters.properties.spec
      assert.equal(spec.oneOf.length, 2)
      assert.deepEqual(spec.oneOf[0], { type: 'object', additionalProperties: true, properties: {} })
      assert.deepEqual(spec.oneOf[1], { type: 'string' })
      assert.deepEqual(tools.get(name).parameters.required, ['spec'])
    }
  })

  it('keeps the spec property of the output schema open but typed', () => {
    const spec = tools.get('inline_vega').output.schema.properties.spec
    assert.equal(spec.type, 'object')
    assert.equal(spec.additionalProperties, true)
  })

  it('renders exactly one text block per tool', () => {
    const value = { kind: 'inline_mermaid', title: 't', code: 'flowchart TD\nA-->B', theme: 'default', diagramType: 'flowchart', bytes: 20 }
    const blocks = tools.get('inline_mermaid').output.render({}, value)
    assert.equal(blocks.length, 1)
    assert.equal(blocks[0].type, 'text')
    assert.equal(blocks[0].text, 'Mermaid diagram shown inline (flowchart, 20 B).')
  })

  it('renders the serve text with the absolute path and the present hint', () => {
    const value = {
      kind: 'serve_mermaid',
      path: 'C:\\work\\inline-charts\\demo.html',
      filename: 'demo.html',
      bytes: 4096,
      mermaidVersion: '12.3.0',
      theme: 'dark',
      title: 'Demo',
    }
    assert.deepEqual(tools.get('serve_mermaid').output.render({}, value), [{
      type: 'text',
      text: 'Wrote C:\\work\\inline-charts\\demo.html (4096 B, self-contained, offline). Use present to hand it to the user.',
    }])
  })

  it('projects bounded presentation metadata and stays pure', () => {
    const value = { kind: 'inline_vega', title: 'x', spec: {}, specFormat: 'vega-lite', bytes: 12 }
    const meta = tools.get('inline_vega').output.presentationMeta({}, value)
    assert.deepEqual(meta, { kind: 'inline_vega', title: 'x', chartKind: 'vega-lite', bytes: 12, path: null })
    assert.deepEqual(tools.get('inline_vega').output.presentationMeta({}, value), meta)
  })
})

// ---------------------------------------------------------------------------
// presentation metadata must be lossless JSON for every tool
// ---------------------------------------------------------------------------

describe('presentation metadata', () => {
  /**
   * One realistic valid call per tool plus the pipeline steps it must survive.
   * `serve: true` marks the two tools that write a file and therefore need the
   * vendor bundles.
   */
  const callCases = [
    {
      name: 'inline_mermaid',
      serve: false,
      args: () => ({ code: readFixture('mermaid/flowchart.mmd'), theme: 'dark', title: 'Meta Mermaid' }),
    },
    {
      name: 'inline_vega',
      serve: false,
      args: () => ({ spec: JSON.parse(readFixture('vega/bar.json')), title: 'Meta Vega' }),
    },
    {
      name: 'serve_mermaid',
      serve: true,
      args: () => ({ code: readFixture('mermaid/pie.mmd'), theme: 'dark', title: 'Meta Serve Mermaid' }),
    },
    {
      name: 'serve_vega',
      serve: true,
      args: () => ({ spec: JSON.parse(readFixture('vega/scatter.json')), title: 'Meta Serve Vega', filename: 'meta-vega' }),
    },
  ]

  /**
   * Assert that one projected metadata payload is lossless JSON with no holes.
   * @param name - tool name, for diagnostics.
   * @param meta - value returned by `output.presentationMeta`.
   */
  function assertLosslessMeta(name, meta) {
    const snapshot = snapshotJsonValue(meta)
    assert.notEqual(snapshot, undefined, `${name}: output.presentationMeta returned non-lossless JSON`)
    assert.deepEqual(snapshot, meta, `${name}: the lossless projection must preserve the payload`)
    assert.deepEqual(Object.keys(meta), ['kind', 'title', 'chartKind', 'bytes', 'path'], `${name}: metadata keys`)
    for (const [key, field] of Object.entries(meta)) {
      assert.notEqual(field, undefined, `${name}: metadata.${key} must not be undefined`)
      assert.notEqual(typeof field, 'function', `${name}: metadata.${key} must not be a function`)
    }
    assert.equal(meta.kind, name)
    assert.equal(typeof meta.title, 'string')
    assert.equal(typeof meta.bytes, 'number')
    assert.ok(meta.chartKind === null || typeof meta.chartKind === 'string', `${name}: chartKind must be a string or null`)
    assert.ok(meta.path === null || typeof meta.path === 'string', `${name}: path must be a string or null`)
  }

  it('would catch the pre-fix payload with the shipped projector', () => {
    // The shipped snapshotJsonValue is the function that failed in production;
    // this pins its rejecting behaviour so the assertions above stay meaningful.
    assert.equal(snapshotJsonValue({ kind: 'serve_mermaid', title: 'x', chartKind: undefined, bytes: 1, path: 'p' }), undefined)
    assert.deepEqual(
      snapshotJsonValue({ kind: 'serve_mermaid', title: 'x', chartKind: 'dark', bytes: 1, path: null }),
      { kind: 'serve_mermaid', title: 'x', chartKind: 'dark', bytes: 1, path: null },
    )
  })

  for (const testCase of callCases) {
    const skip = testCase.serve ? missingVendorSkip : false
    it(`projects lossless metadata for ${testCase.name}`, { skip }, async () => {
      const cwd = makeTemporaryDirectory()
      const definition = tools.get(testCase.name)
      const args = testCase.args()
      const value = await definition.execute(args, makeExec({ name: testCase.name, cwd }))
      assertOutputValid(definition, value)

      const blocks = definition.output.render(args, value)
      assert.equal(blocks.length, 1)
      assert.equal(blocks[0].type, 'text')
      assert.ok(blocks[0].text.length > 0)

      assertLosslessMeta(testCase.name, definition.output.presentationMeta(args, value))
    })
  }

  it('runs every tool through the real pipeline shape without throwing a step', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const steps = []
    for (const testCase of callCases) {
      const definition = tools.get(testCase.name)
      const args = testCase.args()
      const exec = makeExec({ name: testCase.name, cwd })
      const value = await definition.execute(args, exec)
      steps.push(`${testCase.name}:execute`)
      const blocks = definition.output.render(args, value)
      assert.equal(blocks.length, 1)
      steps.push(`${testCase.name}:render`)
      const meta = definition.output.presentationMeta(args, value)
      steps.push(`${testCase.name}:presentationMeta`)
      assert.notEqual(snapshotJsonValue(meta), undefined, `${testCase.name}: snapshotJsonValue returned undefined`)
      steps.push(`${testCase.name}:snapshotJsonValue`)
    }
    assert.equal(steps.length, callCases.length * 4, `incomplete pipeline: ${steps.join(' -> ')}`)
    for (const testCase of callCases) {
      assert.ok(steps.includes(`${testCase.name}:snapshotJsonValue`), `${testCase.name} never reached snapshotJsonValue`)
    }
  })

  it('demonstrates that the pre-fix projector fails this assertion', async () => {
    // Runs the ORIGINAL implementation from a patched copy of `index.js` (the
    // real file is never modified) so the regression check is proven to catch
    // the exact defect instead of merely documenting it.
    const isolated = mkdtempSync(path.join(tmpdir(), 'inline-charts-prefix-'))
    temporaryDirectories.push(isolated)
    mkdirSync(path.join(isolated, 'lib'), { recursive: true })
    const entry = path.join(isolated, 'index.js')
    copyFileSync(path.join(PLUGIN_ROOT, 'index.js'), entry)
    for (const name of readdirSync(path.join(PLUGIN_ROOT, 'lib'))) {
      if (name.endsWith('.js')) copyFileSync(path.join(PLUGIN_ROOT, 'lib', name), path.join(isolated, 'lib', name))
    }
    const current = readFileSync(entry, 'utf8')
    const preFix = current
      .replace('const chartKind = value.diagramType ?? value.specFormat ?? value.theme', 'const chartKind = value.diagramType ?? value.specFormat')
      .replace('chartKind: chartKind ?? null,', 'chartKind,')
    assert.notEqual(preFix, current, 'the pre-fix transform must apply to index.js')

    const value = {
      kind: 'serve_mermaid',
      path: 'C:\\workspace\\inline-charts\\x.html',
      filename: 'x.html',
      bytes: 4096,
      mermaidVersion: '12.3.0',
      theme: 'dark',
      title: 'x',
    }
    // The repaired implementation projects a lossless payload.
    assert.notEqual(snapshotJsonValue(tools.get('serve_mermaid').output.presentationMeta({}, value)), undefined)

    writeFileSync(entry, preFix)
    const namespace = await import(pathToFileURL(entry).href)
    const collected = new Map()
    namespace.apply({ tools: { register: (definition) => { collected.set(definition.name, definition); return () => {} } } }, undefined)
    const preFixMeta = collected.get('serve_mermaid').output.presentationMeta({}, value)
    assert.equal(preFixMeta.chartKind, undefined)
    assert.equal(snapshotJsonValue(preFixMeta), undefined, 'the shipped projector must reject the pre-fix payload')
    assert.throws(() => assertLosslessMeta('serve_mermaid', preFixMeta), /non-lossless JSON/)
  })

  it('keeps chartKind lossless when a canonical value carries neither kind field', () => {    const bareServeMermaid = {
      kind: 'serve_mermaid',
      path: 'C:\\workspace\\inline-charts\\x.html',
      filename: 'x.html',
      bytes: 4096,
      mermaidVersion: '12.3.0',
      theme: 'dark',
      title: 'x',
    }
    const meta = tools.get('serve_mermaid').output.presentationMeta({}, bareServeMermaid)
    assert.equal(meta.chartKind, 'dark')
    assertLosslessMeta('serve_mermaid', meta)

    const undecorated = {
      kind: 'serve_vega',
      path: 'C:\\workspace\\inline-charts\\y.html',
      filename: 'y.html',
      bytes: 12,
      specFormat: undefined,
      vegaVersion: '6.4.0',
      vegaLiteVersion: '6.5.0',
      vegaEmbedVersion: '7.3.0',
      title: 'y',
    }
    const undecoratedMeta = tools.get('serve_vega').output.presentationMeta({}, undecorated)
    assert.equal(undecoratedMeta.chartKind, null)
    assert.equal(undecoratedMeta.path, 'C:\\workspace\\inline-charts\\y.html')
    assert.notEqual(snapshotJsonValue(undecoratedMeta), undefined)

    const withoutPath = { kind: 'inline_mermaid', title: 't', code: 'flowchart TD\nA-->B', theme: 'default', diagramType: 'flowchart', bytes: 20 }
    const withoutPathMeta = tools.get('inline_mermaid').output.presentationMeta({}, withoutPath)
    assert.equal(withoutPathMeta.chartKind, 'flowchart')
    assert.equal(withoutPathMeta.path, null)
    assertLosslessMeta('inline_mermaid', withoutPathMeta)
  })
})

// ---------------------------------------------------------------------------
// runtime ToolRunContext shape (cwd discovery)
// ---------------------------------------------------------------------------

describe('tool-run context', () => {
  it('observes the real exec key set from the shipped pipeline', async () => {
    const exec = await observeRealExec({ agent: sessionAgent('C:\\work') })
    assert.deepEqual(Object.keys(exec), EXPECTED_EXEC_KEYS)
    assert.equal(Object.hasOwn(exec, 'cwd'), false, 'there is no exec.cwd on the real context')
    assert.equal(exec.agent.session.header.cwd, 'C:\\work')
  })

  it('omits agent for a context without a caller', async () => {
    const exec = await observeRealExec()
    assert.deepEqual(Object.keys(exec), EXPECTED_EXEC_KEYS.filter(key => key !== 'agent'))
    assert.equal(exec.agent, undefined)
  })

  it('reads the working directory from agent.session.header.cwd', async () => {
    const cwd = makeTemporaryDirectory()
    const exec = await observeRealExec({ agent: sessionAgent(cwd) })
    const value = await tools.get('serve_mermaid').execute({ code: readFixture('mermaid/pie.mmd'), title: 'real-exec' }, exec)
    assertOutputValid(tools.get('serve_mermaid'), value)
    assert.equal(path.dirname(value.path), path.join(cwd, 'inline-charts'))
  })

  it('prefers the optional workingDirectory service over the session header', { skip: missingVendorSkip }, async () => {
    const headerCwd = makeTemporaryDirectory()
    const effectiveCwd = makeTemporaryDirectory()
    const withService = await collectTools(undefined, withWorkingDirectoryService({ get: () => effectiveCwd }))
    const value = await withService.get('serve_mermaid').execute(
      { code: readFixture('mermaid/flowchart.mmd'), title: 'service-wins' },
      makeExec({ cwd: headerCwd }),
    )
    assert.equal(path.dirname(value.path), path.join(effectiveCwd, 'inline-charts'))
  })

  it('falls back to the session header when the service is absent or unusable', { skip: missingVendorSkip }, async () => {
    const headerCwd = makeTemporaryDirectory()
    const code = readFixture('mermaid/pie.mmd')
    const cases = [
      ['no get member', {}],
      ['unknown service', withWorkingDirectoryService(undefined)],
      ['service without get', withWorkingDirectoryService({})],
      ['service returns undefined', withWorkingDirectoryService({ get: () => undefined })],
      ['service returns a relative path', withWorkingDirectoryService({ get: () => 'relative/dir' })],
      ['service throws', withWorkingDirectoryService({ get: () => { throw new Error('WORKING_DIRECTORY_UNAVAILABLE') } })],
    ]
    for (const [label, extra] of cases) {
      const variant = await collectTools(undefined, extra)
      const value = await variant.get('serve_mermaid').execute({ code, title: `fallback-${label.replace(/\s+/gu, '-')}` }, makeExec({ cwd: headerCwd }))
      assert.equal(path.dirname(value.path), path.join(headerCwd, 'inline-charts'), label)
    }
  })

  it('matches the fake context used by the remaining tests', async () => {
    const real = await observeRealExec({ agent: sessionAgent('C:\\work') })
    assert.deepEqual(Object.keys(makeExec({ cwd: 'C:\\work' })), Object.keys(real))
  })
})

// ---------------------------------------------------------------------------
// configuration validation
// ---------------------------------------------------------------------------

describe('configuration', () => {
  it('applies documented defaults', () => {
    assert.deepEqual({ ...plugin.resolveConfig(undefined) }, {
      maxInputBytes: 262144,
      outputDir: 'inline-charts',
      openInBrowser: false,
      allowExternalData: [],
    })
  })

  it('accepts every supported key', () => {
    const config = plugin.resolveConfig({
      maxInputBytes: 4096,
      outputDir: 'charts/out',
      openInBrowser: true,
      allowExternalData: ['https://example.com', 'http://localhost:8123'],
    })
    assert.equal(config.maxInputBytes, 4096)
    assert.equal(config.outputDir, 'charts/out')
    assert.equal(config.openInBrowser, true)
    assert.deepEqual(config.allowExternalData, ['https://example.com', 'http://localhost:8123'])
  })

  it('rejects unknown keys', () => {
    assert.throws(() => plugin.resolveConfig({ outputdir: 'x' }), /unknown config key "outputdir"/)
  })

  it('rejects malformed maxInputBytes', () => {
    assert.throws(() => plugin.resolveConfig({ maxInputBytes: 1 }), /between 1024 and 16777216/)
    assert.throws(() => plugin.resolveConfig({ maxInputBytes: 16777217 }), /between 1024 and 16777216/)
    assert.throws(() => plugin.resolveConfig({ maxInputBytes: 1024.5 }), /must be an integer/)
    assert.throws(() => plugin.resolveConfig({ maxInputBytes: '4096' }), /must be an integer/)
  })

  it('rejects an outputDir that could escape the session directory', () => {
    assert.throws(() => plugin.resolveConfig({ outputDir: '..\\outside' }), /must not contain "\.\."/)
    assert.throws(() => plugin.resolveConfig({ outputDir: '/absolute' }), /must be relative/)
    assert.throws(() => plugin.resolveConfig({ outputDir: '\\\\server\\share' }), /must be relative/)
    assert.throws(() => plugin.resolveConfig({ outputDir: 'C:\\absolute' }), /must be relative/)
    assert.throws(() => plugin.resolveConfig({ outputDir: '   ' }), /must not be empty/)
    assert.throws(() => plugin.resolveConfig({ outputDir: 42 }), /must be a string/)
  })

  it('rejects malformed booleans and allowlists', () => {
    assert.throws(() => plugin.resolveConfig({ openInBrowser: 'yes' }), /must be a boolean/)
    assert.throws(() => plugin.resolveConfig({ allowExternalData: 'https://example.com' }), /must be an array/)
    assert.throws(() => plugin.resolveConfig({ allowExternalData: ['example.com'] }), /not an absolute origin/)
    assert.throws(() => plugin.resolveConfig({ allowExternalData: ['https://example.com/path'] }), /must be exactly an origin/)
    assert.throws(() => plugin.resolveConfig({ allowExternalData: ['file:///tmp'] }), /must be exactly an origin/)
    assert.throws(() => plugin.resolveConfig({ allowExternalData: ['https://example.com', 'https://example.com'] }), /lists/)
  })

  it('rejects a non-object config', () => {
    assert.throws(() => plugin.resolveConfig('inline-charts'), /must be an object/)
    assert.throws(() => plugin.resolveConfig([]), /must be an object/)
  })

  it('rejects an escaping output directory at call time as well', () => {
    assert.throws(
      () => plugin.resolveOutputDirectory({ cwd: makeTemporaryDirectory(), outputDir: '..\\elsewhere' }),
      /must not contain "\.\."/,
    )
    assert.throws(
      () => plugin.resolveOutputDirectory({ cwd: makeTemporaryDirectory(), outputDir: 'C:\\Windows' }),
      /must be relative/,
    )
  })
})

// ---------------------------------------------------------------------------
// inline_mermaid
// ---------------------------------------------------------------------------

describe('inline_mermaid', () => {
  it('rejects missing, mistyped, unknown-theme and oversized arguments', async () => {
    await assertRejects('inline_mermaid', {}, /missing required property "code"/)
    await assertRejects('inline_mermaid', { code: 42 }, /must be a string/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA-->B', theme: 'solarized' }, /must be one of/)
    await assertRejects('inline_mermaid', { code: `flowchart TD\nA-->B\n${'x'.repeat(262200)}` }, /limit is 262144 bytes \(inlineCharts\.maxInputBytes\)/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA-->B', title: 'x'.repeat(201) }, /limit is 200/)
  })

  it('rejects an empty source, NUL bytes and unknown diagram types', async () => {
    await assertRejects('inline_mermaid', { code: '   ' }, /code must not be empty/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA\u0000B' }, /must not contain NUL bytes/)
    await assertRejects('inline_mermaid', { code: 'C4Context\n  Person(a)' }, /unrecognized Mermaid diagram type/)
  })

  it('rejects click directives and init overrides with a position', async () => {
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA-->B\nclick A "https://example.com"' }, /click` directives are rejected \(line 3, column 1\)/)
    await assertRejects('inline_mermaid', { code: '%%{init: {"theme":"dark"}}%%\nflowchart TD\nA-->B' }, /init\}%%` directives are rejected \(line 1, column 1\)/)
  })

  it('rejects URL literals, includegraphics and image shapes', async () => {
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA[A] --> B[B]\nB --> C["see http://example.com/docs"]' }, /contains the URL "http:\/\/example\.com\/docs" \(line 3/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA-->B\nC["x"] --> D["y"]\nclick A href' }, /click` directives are rejected/)
    await assertRejects('inline_mermaid', { code: 'sequenceDiagram\nparticipant A\nA->>B: \\includegraphics{logo.png}' }, /includegraphics is rejected \(line 3/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA@{ img: "https://example.com/logo.png", label: "A" }' }, /image shape `@\{ img: \.\.\. \}` is rejected/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA@{ img: "./logo.png" }' }, /image shape/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA[A] --> B[B]\nB --> C["//cdn.example.com/x.js"]' }, /contains the URL "\/\/cdn\.example\.com/)
  })

  it('accepts an allowlisted origin and still rejects other hosts', async () => {
    const allowed = await collectTools({ allowExternalData: ['https://example.com'] })
    const definition = allowed.get('inline_mermaid')
    const value = await definition.execute({ code: 'flowchart TD\nA["see https://example.com/docs"] --> B' }, makeExec())
    assert.equal(value.diagramType, 'flowchart')
    await assert.rejects(
      () => definition.execute({ code: 'flowchart TD\nA["see https://evil.example/docs"] --> B' }, makeExec()),
      /contains the URL "https:\/\/evil\.example\/docs"/,
    )
    await assert.rejects(
      () => definition.execute({ code: 'flowchart TD\nA@{ img: "https://evil.example/logo.png" }' }, makeExec()),
      /image shape/,
    )
    const imageValue = await definition.execute({ code: 'flowchart TD\nA@{ img: "https://example.com/logo.png" }' }, makeExec())
    assert.equal(imageValue.diagramType, 'flowchart')
  })

  it('rejects unbalanced brackets and a bodyless diagram', async () => {
    await assertRejects('inline_mermaid', { code: 'flowchart TD\nA[unclosed --> B' }, /never closed/)
    await assertRejects('inline_mermaid', { code: 'flowchart TD' }, /no body after its header/)
  })

  const mermaidFixtures = [
    ['flowchart', 'flowchart'],
    ['sequence', 'sequenceDiagram'],
    ['class', 'classDiagram'],
    ['er', 'erDiagram'],
    ['gantt', 'gantt'],
    ['state', 'stateDiagram-v2'],
    ['pie', 'pie'],
  ]

  for (const [fixtureName, expectedType] of mermaidFixtures) {
    it(`accepts the ${fixtureName} fixture without a URL and detects ${expectedType}`, async () => {
      const code = readFixture(`mermaid/${fixtureName}.mmd`)
      assert.doesNotMatch(code, /https?:\/\/|\/\/|\bincludegraphics\b|\bimg\s*:/iu)
      const value = await call('inline_mermaid', { code, title: fixtureName })
      assert.equal(value.kind, 'inline_mermaid')
      assert.equal(value.diagramType, expectedType)
      assert.equal(value.theme, 'default')
      assert.equal(value.title, fixtureName)
      assert.equal(value.bytes, Buffer.byteLength(code, 'utf8'))
      assert.equal(value.code, code)
      assert.match(tools.get('inline_mermaid').output.render({}, value)[0].text, new RegExp(`^Mermaid diagram shown inline \\(${expectedType}, `))
    })
  }

  it('honours an explicit theme and an empty title', async () => {
    const value = await call('inline_mermaid', { code: readFixture('mermaid/pie.mmd'), theme: 'forest' })
    assert.equal(value.theme, 'forest')
    assert.equal(value.title, '')
  })

  it('enforces a lowered maxInputBytes at call time', async () => {
    const limited = await collectTools({ maxInputBytes: 1024 })
    const definition = limited.get('inline_mermaid')
    await assert.rejects(
      () => definition.execute({ code: `flowchart TD\nA-->B\n${'y'.repeat(1500)}` }, makeExec()),
      (error) => {
        assert.equal(error.name, 'ToolArgsError')
        assert.match(error.message, /limit is 1024 bytes \(inlineCharts\.maxInputBytes\)/)
        return true
      },
    )
  })

  it('runs the same guard for serve_mermaid', async () => {
    await assertRejects('serve_mermaid', { code: 'flowchart TD\nA-->B\nclick A "https://example.com"' }, /click` directives are rejected/)
    await assertRejects('serve_mermaid', { code: 'flowchart TD\nA["https://example.com"] --> B' }, /contains the URL/)
    await assertRejects('serve_mermaid', { code: 'flowchart TD\nA@{ img: "x.png" }' }, /image shape/)
  })
})

// ---------------------------------------------------------------------------
// inline_vega
// ---------------------------------------------------------------------------

describe('inline_vega', () => {
  it('rejects malformed JSON with the parser message', async () => {
    await assertRejects('inline_vega', { spec: '{"mark": "bar",}' }, /spec is not valid JSON/)
    await assertRejects('inline_vega', { spec: '  ' }, /spec must not be empty/)
    await assertRejects('inline_vega', { spec: '[]' }, /must be a JSON object/)
    await assertRejects('inline_vega', { spec: [] }, /must match exactly one oneOf branch/)
    await assertRejects('inline_vega', {}, /missing required property "spec"/)
  })

  it('rejects an undetectable format', async () => {
    await assertRejects('inline_vega', { spec: { description: 'nothing' } }, /cannot detect the spec format/)
  })

  const blockedSources = [
    ['https data url', { data: { url: 'https://example.com/data.json' }, mark: 'bar' }],
    ['http data url', { data: { url: 'http://example.com/data.json' }, mark: 'bar' }],
    ['file data url', { data: { url: 'file:///etc/passwd' }, mark: 'bar' }],
    ['protocol-relative data url', { data: { url: '//example.com/data.json' }, mark: 'bar' }],
    ['nested layer url', {
      $schema: 'https://vega.github.io/schema/vega-lite/v5.json',
      data: { values: [{}] },
      layer: [{ mark: 'bar', data: { url: 'https://example.com/x.json' } }],
    }],
  ]

  for (const [label, spec] of blockedSources) {
    it(`rejects ${label}`, async () => {
      await assertRejects('inline_vega', { spec }, /external data sources are blocked|external data is blocked|external URL/)
    })
  }

  it('rejects a custom loader, a file: $schema, a foreign schema host and a load() expression', async () => {
    await assertRejects('inline_vega', { spec: { $schema: 'https://vega.github.io/schema/vega/v5.json', data: { values: [{}], loader: {} }, marks: [] } }, /custom loader/)
    await assertRejects('inline_vega', { spec: { $schema: 'file:///tmp/schema.json', mark: 'bar', data: { values: [{}] } } }, /file: URL/)
    await assertRejects('inline_vega', { spec: { $schema: 'https://evil.example/schema.json', mark: 'bar', data: { values: [{}] } } }, /untrusted schema host/)
    await assertRejects('inline_vega', { spec: { $schema: 'https://vega.github.io/schema/vega/v5.json', signals: [{ name: 'x', update: 'load("https://example.com")' }], data: [{ name: 't', values: [{}] }] } }, /can reach data or the network/)
  })

  it('rejects a data definition without inline values', async () => {
    await assertRejects('inline_vega', { spec: { mark: 'bar', data: { bogus: true } } }, /needs inline data/)
  })

  it('accepts an allowed origin from the allowlist', async () => {
    const allowed = await collectTools({ allowExternalData: ['https://example.com'] })
    const value = await allowed.get('inline_vega').execute({
      spec: {
        $schema: 'https://vega.github.io/schema/vega-lite/v5.json',
        data: { url: 'https://example.com/data.json' },
        mark: 'bar',
      },
    }, makeExec())
    assert.equal(value.specFormat, 'vega-lite')
    assert.equal(value.spec.data.url, 'https://example.com/data.json')
  })

  const vegaFixtures = [
    ['bar', 'vega-lite'],
    ['line', 'vega-lite'],
    ['scatter', 'vega-lite'],
    ['layered', 'vega-lite'],
    ['native', 'vega'],
  ]

  for (const [fixtureName, expectedFormat] of vegaFixtures) {
    it(`compiles and parses the ${fixtureName} fixture (${expectedFormat})`, async () => {
      const spec = JSON.parse(readFixture(`vega/${fixtureName}.json`))
      const value = await call('inline_vega', { spec, title: fixtureName })
      assert.equal(value.specFormat, expectedFormat)
      assert.deepEqual(value.spec, spec)
      assert.equal(value.bytes, Buffer.byteLength(JSON.stringify(spec), 'utf8'))
      assert.equal(value.title, fixtureName)
      const text = tools.get('inline_vega').output.render({}, value)[0].text
      assert.match(text, expectedFormat === 'vega-lite' ? /^Vega-Lite chart shown inline \(/ : /^Vega chart shown inline \(/)
    })
  }

  it('accepts the same spec as a JSON string and normalizes it to an object', async () => {
    const value = await call('inline_vega', { spec: readFixture('vega/bar.json') })
    assert.equal(typeof value.spec, 'object')
    assert.equal(value.spec.mark, 'bar')
    assert.equal(value.specFormat, 'vega-lite')
  })

  it('reports a compile error with its message', async () => {
    await assertRejects('inline_vega', {
      spec: {
        $schema: 'https://vega.github.io/schema/vega-lite/v5.json',
        data: { values: [{}] },
        mark: 'bar',
        encoding: { x: { field: 'a', type: 'nope' } },
      },
    }, /vega-lite could not compile the spec: /)
  })

  it('reports a parse error with the vega message verbatim', async () => {
    await assertRejects('inline_vega', {
      spec: {
        $schema: 'https://vega.github.io/schema/vega/v5.json',
        marks: [{ type: 'rect', from: { data: 'missing' } }],
      },
    }, /vega could not parse the spec: Undefined data set name/)
  })

  it('enforces maxInputBytes for object specs as well', async () => {
    const limited = await collectTools({ maxInputBytes: 1024 })
    const big = {
      $schema: 'https://vega.github.io/schema/vega-lite/v5.json',
      data: { values: Array.from({ length: 60 }, (_, index) => ({ index, label: `row-${index}`, value: index * 3 })) },
      mark: 'bar',
    }
    await assert.rejects(
      () => limited.get('inline_vega').execute({ spec: big }, makeExec()),
      (error) => {
        assert.equal(error.name, 'ToolArgsError')
        assert.match(error.message, /limit is 1024 bytes/)
        return true
      },
    )
  })
})

// ---------------------------------------------------------------------------
// serve_* write path
// ---------------------------------------------------------------------------

describe('serve_mermaid / serve_vega', () => {
  it('writes one self-contained file and returns its absolute path', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const code = readFixture('mermaid/flowchart.mmd')
    const value = await call('serve_mermaid', { code, title: 'Release flow', theme: 'dark' }, { cwd })
    assert.equal(value.kind, 'serve_mermaid')
    assert.equal(value.theme, 'dark')
    assert.equal(value.title, 'Release flow')
    assert.equal(value.filename, 'Release-flow.html')
    assert.equal(path.basename(value.path), value.filename)
    assert.ok(path.isAbsolute(value.path))
    assert.equal(path.dirname(value.path), path.join(cwd, 'inline-charts'))
    const html = readFileSync(value.path, 'utf8')
    assert.equal(value.bytes, Buffer.byteLength(html, 'utf8'))
    assert.equal(value.bytes, statSync(value.path).size)
    assert.equal(value.mermaidVersion, '12.3.0')
    assert.ok(html.includes('__DSH_INLINE_CHARTS__'), 'the vendor bundle must be inlined')
    assert.ok(html.includes('globalThis.__DSH_INLINE_CHARTS__.mermaid') || html.includes('__DSH_INLINE_CHARTS__'))
    assert.equal(tools.get('serve_mermaid').output.render({}, value)[0].text, `Wrote ${value.path} (${value.bytes} B, self-contained, offline). Use present to hand it to the user.`)
  })

  it('writes a Vega-Lite page with embedded actions and vendor versions', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const spec = JSON.parse(readFixture('vega/layered.json'))
    const value = await call('serve_vega', { spec, filename: 'layers' }, { cwd })
    assert.equal(value.kind, 'serve_vega')
    assert.equal(value.filename, 'layers.html')
    assert.equal(value.specFormat, 'vega-lite')
    assert.equal(value.title, 'layers')
    assert.equal(value.vegaVersion, '6.4.0')
    assert.equal(value.vegaLiteVersion, '6.5.0')
    assert.equal(value.vegaEmbedVersion, '7.3.0')
    const html = readFileSync(value.path, 'utf8')
    assert.ok(html.includes('vegaEmbed'), 'the page must use vega-embed')
    assert.ok(html.includes('"layer"'))
    assert.ok(html.includes('__DSH_INLINE_CHARTS__'))
  })

  it('sanitizes traversal, reserved names and collisions', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const code = readFixture('mermaid/pie.mmd')
    const first = await call('serve_mermaid', { code, filename: '..\\..\\evil name' }, { cwd })
    const second = await call('serve_mermaid', { code, filename: '..\\..\\evil name' }, { cwd })
    assert.equal(first.filename, 'evil-name.html')
    assert.equal(second.filename, 'evil-name-2.html')
    assert.equal(path.dirname(first.path), path.join(cwd, 'inline-charts'))
    assert.equal(path.dirname(second.path), path.join(cwd, 'inline-charts'))

    const reserved = await call('serve_mermaid', { code, filename: 'con' }, { cwd })
    assert.equal(reserved.filename, '-con.html')

    const long = await call('serve_mermaid', { code, filename: 'a'.repeat(120) }, { cwd })
    assert.equal(long.filename.length, 85)

    const emptyish = await call('serve_mermaid', { code, filename: '***' }, { cwd })
    assert.match(emptyish.filename, /^serve_mermaid-\d{4}-\d{2}-\d{2}T[\d-]+Z\.html$/)
  })

  it('derives the file name from the title when no filename is given', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const value = await call('serve_mermaid', { code: readFixture('mermaid/state.mmd'), title: 'Zustandsübersicht' }, { cwd })
    assert.equal(value.filename, 'Zustands-bersicht.html')
    assert.equal(value.title, 'Zustandsübersicht')
  })

  it('keeps every file inside the configured output directory', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const nested = await collectTools({ outputDir: 'charts\\nested' })
    const value = await nested.get('serve_mermaid').execute({ code: readFixture('mermaid/gantt.mmd'), title: 'plan' }, makeExec({ cwd }))
    assert.equal(path.dirname(value.path), path.join(cwd, 'charts', 'nested'))
    assert.equal(path.basename(value.path), 'plan.html')
  })

  it('never overwrites an existing file', { skip: missingVendorSkip }, async () => {
    const cwd = makeTemporaryDirectory()
    const definition = tools.get('serve_mermaid')
    const args = { code: readFixture('mermaid/pie.mmd'), filename: 'same' }
    const first = await definition.execute(args, makeExec({ cwd }))
    const before = readFileSync(first.path, 'utf8')
    const second = await definition.execute(args, makeExec({ cwd }))
    assert.equal(second.filename, 'same-2.html')
    assert.equal(readFileSync(first.path, 'utf8'), before)
  })

  it('fails with a clear message when a vendor bundle is missing', async () => {
    if (vendors.mermaid && vendors.vega) return
    const cwd = makeTemporaryDirectory()
    const missing = vendors.mermaid ? 'vega.iife.js' : 'mermaid.iife.js'
    const definition = vendors.mermaid ? tools.get('serve_vega') : tools.get('serve_mermaid')
    const args = vendors.mermaid
      ? { spec: JSON.parse(readFixture('vega/bar.json')) }
      : { code: readFixture('mermaid/pie.mmd') }
    await assert.rejects(
      () => definition.execute(args, makeExec({ cwd })),
      (error) => {
        assert.match(error.message, new RegExp(`cannot read vendor/${missing.replace('.', '\\.')}`))
        assert.match(error.message, /build the vendor bundles first/)
        return true
      },
    )
  })

  it('falls back to process.cwd() when the context exposes no working directory', { skip: missingVendorSkip }, async () => {
    const sandbox = makeTemporaryDirectory()
    const previous = process.cwd()
    process.chdir(sandbox)
    try {
      const exec = makeExec()
      assert.equal(exec.agent, undefined)
      const value = await tools.get('serve_mermaid').execute({ code: readFixture('mermaid/pie.mmd'), title: 'fallback' }, exec)
      assert.equal(path.dirname(value.path), path.join(sandbox, 'inline-charts'))
    } finally {
      process.chdir(previous)
    }
  })
})

// ---------------------------------------------------------------------------
// cancellation
// ---------------------------------------------------------------------------

describe('cancellation', () => {
  it('honours a pre-aborted signal with an AbortError', async () => {
    for (const name of ['inline_mermaid', 'inline_vega', 'serve_mermaid', 'serve_vega']) {
      const definition = tools.get(name)
      const args = name.includes('mermaid') ? { code: 'flowchart TD\nA-->B' } : { spec: { mark: 'bar', data: { values: [{}] } } }
      await assert.rejects(
        () => definition.execute(args, makeExec({ aborted: true })),
        (error) => {
          assert.equal(error.name, 'AbortError')
          assert.match(error.message, /call aborted/)
          return true
        },
      )
    }
  })

  it('does not mutate frozen arguments', async () => {
    const definition = tools.get('inline_vega')
    const spec = JSON.parse(readFixture('vega/bar.json'))
    const args = Object.freeze({ spec: Object.freeze(spec) })
    const value = await definition.execute(args, makeExec())
    assert.equal(value.specFormat, 'vega-lite')
    assert.equal(args.spec.mark, 'bar')
  })
})
