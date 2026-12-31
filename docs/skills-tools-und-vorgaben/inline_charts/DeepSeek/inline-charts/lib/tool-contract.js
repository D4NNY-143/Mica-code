/**
 * Local tool contract for `inline-charts`.
 *
 * The plugin must activate in a desktop profile without any runtime import of
 * the Harness packages: a profile installs the bundle as a pnpm `link:` and only
 * the plugin's OWN dependencies land in `inline-charts/node_modules`, while the
 * Harness packages live inside `resources/app.asar` and are not on the plugin's
 * resolution path. `ctx.tools.register()` only needs a plain `ToolDefinition`
 * object, so this module supplies the two helpers the Host half used to import:
 *
 * - {@link ToolArgsError} — the exact error shape the registry records as
 *   `INVALID_ARGS`;
 * - {@link defineTool} — the authoring form (`required: true` per property,
 *   `oneOf` unions) compiled to the raw JSON Schema subset the registry checks
 *   with `assertSupportedJsonSchema`, plus model-argument validation.
 *
 * `validateValue` mirrors the shipped validator's diagnostics for the subset of
 * JSON Schema this plugin authors, so the model sees the same wording either way.
 *
 * @module inline-charts/tool-contract
 */

/** Invalid model-generated arguments for a typed tool. Mirrors the shipped class. */
export class ToolArgsError extends Error {
  /**
   * @param violations - individual violations in schema-walk order.
   */
  constructor(violations) {
    super(`invalid arguments: ${violations.join('; ')}`)
    this.name = 'ToolArgsError'
    this.code = 'INVALID_ARGS'
    this.violations = violations
  }
}

/** Annotation keywords accepted on any authoring node. */
const ANNOTATION_KEYS = ['description', 'title', 'default', 'examples']

/** Scalar type keywords accepted by the subset. */
const SCALAR_TYPES = new Set(['string', 'number', 'integer', 'boolean', 'null'])

/**
 * Throw one author-schema violation (a programming error, not a model error).
 * @param message - violation text.
 */
function authorError(message) {
  throw new Error(`unsupported value schema: ${message}`)
}

/**
 * Copy the annotation keywords of one authoring node onto a compiled node.
 * @param source - authoring node.
 * @param target - compiled node.
 */
function copyAnnotations(source, target) {
  for (const key of ANNOTATION_KEYS) {
    if (Object.hasOwn(source, key)) target[key] = source[key]
  }
}

/**
 * Reject authoring keys outside one node's vocabulary.
 * @param source - authoring node.
 * @param path - diagnostic path.
 * @param allowed - accepted keys.
 */
function assertAuthorKeys(source, path, allowed) {
  for (const key of Object.keys(source)) {
    if (!allowed.includes(key)) authorError(`${path}.${key} is not supported by the value schema DSL`)
  }
}

/**
 * Define one own property without `__proto__` assignment semantics.
 * @param target - object receiving the property.
 * @param key - property name.
 * @param value - compiled node.
 */
function defineProperty(target, key, value) {
  Object.defineProperty(target, key, { value, enumerable: true, configurable: true, writable: true })
}

/**
 * Compile one authoring node to a raw JSON Schema node.
 * @param spec - authoring node.
 * @param path - diagnostic path.
 * @param allowRequired - whether this node is a property-map entry (only there is `required: true` legal).
 * @returns the raw schema node.
 */
function compileValueSchema(spec, path, allowRequired = false) {
  if (typeof spec !== 'object' || spec === null || Array.isArray(spec)) {
    authorError(`${path} must be a value schema object`)
  }
  const authorKeys = [...ANNOTATION_KEYS, ...(allowRequired ? ['required'] : [])]
  const node = {}
  copyAnnotations(spec, node)

  if (Object.hasOwn(spec, 'oneOf')) {
    assertAuthorKeys(spec, path, [...authorKeys, 'oneOf'])
    if (!Array.isArray(spec.oneOf) || spec.oneOf.length < 2) {
      authorError(`${path}.oneOf must be an array of at least two value schemas`)
    }
    node.oneOf = spec.oneOf.map((branch, index) => compileValueSchema(branch, `${path}.oneOf[${index}]`))
    return node
  }

  const type = spec.type
  if (type === undefined) authorError(`${path}.type must be string/number/integer/boolean/null/array/object, or use oneOf`)

  if (type === 'object') {
    assertAuthorKeys(spec, path, [...authorKeys, 'type', 'properties', 'additionalProperties'])
    if (typeof spec.additionalProperties !== 'boolean') {
      authorError(`${path}.additionalProperties must be explicitly true or false`)
    }
    node.type = 'object'
    node.additionalProperties = spec.additionalProperties
    if (Object.hasOwn(spec, 'properties')) {
      const compiled = compilePropertyMap(spec.properties, `${path}.properties`)
      node.properties = compiled.properties
      if (compiled.required !== undefined) node.required = compiled.required
    }
    return node
  }

  if (type === 'array') {
    assertAuthorKeys(spec, path, [...authorKeys, 'type', 'items'])
    node.type = 'array'
    if (Object.hasOwn(spec, 'items')) node.items = compileValueSchema(spec.items, `${path}.items`)
    return node
  }

  if (!SCALAR_TYPES.has(type)) {
    authorError(`${path}.type must be string/number/integer/boolean/null/array/object, or use oneOf`)
  }
  assertAuthorKeys(spec, path, [...authorKeys, 'type', 'enum', 'const'])
  node.type = type
  if (Object.hasOwn(spec, 'enum')) {
    if (!Array.isArray(spec.enum) || spec.enum.length === 0) authorError(`${path}.enum must be a non-empty array of scalar values`)
    node.enum = Array.from(spec.enum)
  }
  if (Object.hasOwn(spec, 'const')) node.const = spec.const
  return node
}

/**
 * Compile one implicit property map and collect its required names.
 * @param spec - property map in authoring form (`required: true` per property).
 * @param path - diagnostic path.
 * @returns `{ properties, required }`.
 */
function compilePropertyMap(spec, path) {
  if (typeof spec !== 'object' || spec === null || Array.isArray(spec)) {
    authorError(`${path} must be an object of value schemas`)
  }
  const properties = {}
  const required = []
  for (const [key, property] of Object.entries(spec)) {
    const propertyPath = `${path}.${key}`
    if (typeof property !== 'object' || property === null || Array.isArray(property)) {
      authorError(`${propertyPath} must be a value schema object`)
    }
    if (Object.hasOwn(property, 'required') && property.required !== true) {
      authorError(`${propertyPath}.required must be true when present`)
    }
    if (property.required === true) required.push(key)
    defineProperty(properties, key, compileValueSchema(property, propertyPath, true))
  }
  return required.length > 0 ? { properties, required } : { properties }
}

/**
 * Compile the implicit parameter root: an open object of declared properties.
 * @param spec - parameter map in authoring form.
 * @returns a raw object-rooted JSON Schema.
 */
export function compileParameters(spec) {
  const compiled = compilePropertyMap(spec, 'parameters')
  const schema = { type: 'object', properties: compiled.properties }
  if (compiled.required !== undefined) schema.required = compiled.required
  return schema
}

/**
 * Compile one output schema root in authoring form.
 * @param spec - authoring node.
 * @returns a raw JSON Schema node.
 */
export function compileOutputSchema(spec) {
  return compileValueSchema(spec, 'schema')
}

/** Maximum recursion depth for value validation; deeply nested input is rejected. */
const MAX_VALIDATION_DEPTH = 64

/**
 * Append one property segment to a diagnostic path.
 * @param path - current path.
 * @param key - property name.
 * @returns the extended path.
 */
function propertyPath(path, key) {
  return path.length === 0 ? key : `${path}.${key}`
}

/**
 * Validate one scalar node after its primitive type check.
 * @param node - raw schema node.
 * @param value - candidate value.
 * @param path - diagnostic path.
 * @returns violations.
 */
function checkScalar(node, value, path) {
  if (Object.hasOwn(node, 'enum') && !node.enum.includes(value)) {
    return [`"${path}" must be one of ${JSON.stringify(node.enum)}`]
  }
  if (Object.hasOwn(node, 'const') && value !== node.const) {
    return [`"${path}" must be ${JSON.stringify(node.const)}`]
  }
  return []
}

/**
 * Validate a candidate value against a compiled raw schema.
 *
 * Diagnostics match the shipped validator for the authored subset:
 * `missing required property "…"`, `"…" must be a string`, `"…" must be one of
 * [...]`, `"…" must match exactly one oneOf branch (matched N)`,
 * `"…" is not a declared property (additionalProperties: false)`.
 * @param schema - compiled raw schema node.
 * @param value - candidate value.
 * @param path - root diagnostic label (empty inside an implicit parameter root).
 * @param depth - current recursion depth.
 * @returns all violations; empty means valid.
 */
export function validateValue(schema, value, path = '', depth = 0) {
  const label = path.length === 0 ? 'arguments' : path
  if (depth > MAX_VALIDATION_DEPTH) return [`"${label}" must be a lossless JSON value`]

  if (Object.hasOwn(schema, 'oneOf')) {
    let matches = 0
    for (const branch of schema.oneOf) {
      if (validateValue(branch, value, path, depth + 1).length === 0) matches += 1
    }
    return matches === 1 ? [] : [`"${label}" must match exactly one oneOf branch (matched ${matches})`]
  }

  switch (schema.type) {
    case 'object': {
      if (typeof value !== 'object' || value === null || Array.isArray(value)) return [`"${label}" must be an object`]
      const properties = schema.properties ?? {}
      const violations = []
      for (const key of schema.required ?? []) {
        if (!Object.hasOwn(value, key) || value[key] === undefined) violations.push(`missing required property "${propertyPath(path, key)}"`)
      }
      for (const [key, child] of Object.entries(properties)) {
        if (!Object.hasOwn(value, key) || value[key] === undefined) continue
        violations.push(...validateValue(child, value[key], propertyPath(path, key), depth + 1))
      }
      if (schema.additionalProperties === false) {
        for (const key of Object.keys(value)) {
          if (!Object.hasOwn(properties, key)) {
            violations.push(`"${propertyPath(path, key)}" is not a declared property (additionalProperties: false)`)
          }
        }
      }
      return violations
    }
    case 'array': {
      if (!Array.isArray(value)) return [`"${label}" must be an array`]
      if (schema.items === undefined) return []
      const violations = []
      for (let index = 0; index < value.length; index++) {
        violations.push(...validateValue(schema.items, value[index], path.length === 0 ? `[${index}]` : `${path}[${index}]`, depth + 1))
      }
      return violations
    }
    case 'string':
      return typeof value === 'string' ? checkScalar(schema, value, label) : [`"${label}" must be a string`]
    case 'number':
      if (typeof value !== 'number') return [`"${label}" must be a number`]
      return Number.isFinite(value) && !Object.is(value, -0) ? checkScalar(schema, value, label) : [`"${label}" must be a finite JSON number`]
    case 'integer':
      return Number.isInteger(value) && Number.isFinite(value) ? checkScalar(schema, value, label) : [`"${label}" must be an integer`]
    case 'boolean':
      return typeof value === 'boolean' ? checkScalar(schema, value, label) : [`"${label}" must be a boolean`]
    case 'null':
      return value === null ? checkScalar(schema, value, label) : [`"${label}" must be null`]
    default:
      return []
  }
}

/**
 * Validate model arguments against an authoring-form parameter map, the way the
 * shipped `validateArgs` does.
 * @param spec - parameter map in authoring form.
 * @param args - candidate arguments.
 * @returns path-qualified violations; empty means valid.
 */
export function validateArgs(spec, args) {
  return validateValue(compileParameters(spec), args, '')
}

/**
 * Define a tool with compiled parameters, strict argument validation, and one
 * canonical output declaration.
 *
 * The returned object is a plain `ToolDefinition`: the registry borrows it, reads
 * `name`/`description`/`parameters` for the model request, checks
 * `output.schema` with `assertSupportedJsonSchema`, and calls `execute`.
 * @param options.name - tool name.
 * @param options.description - model-facing description.
 * @param options.parameters - parameter map in authoring form.
 * @param options.output.schema - output schema in authoring form.
 * @param options.output.render - pure model-content projection.
 * @param options.output.presentationMeta - optional pure presentation projection.
 * @param options.timeoutMs - optional positive cooperative timeout budget.
 * @param options.execute - tool body; receives validated arguments.
 * @returns the registry-ready definition.
 */
export function defineTool(options) {
  if (options.timeoutMs !== undefined && (!Number.isFinite(options.timeoutMs) || options.timeoutMs <= 0)) {
    throw new Error(`defineTool(${options.name}): timeoutMs must be a positive finite number`)
  }
  const parameters = compileParameters(options.parameters)
  const outputSchema = compileOutputSchema(options.output.schema)
  const render = options.output.render
  const presentationMeta = options.output.presentationMeta
  const execute = options.execute

  const definition = {
    name: options.name,
    description: options.description,
    parameters,
    output: {
      schema: outputSchema,
      render(args, value) {
        return render(args, value)
      },
      ...(presentationMeta === undefined ? {} : {
        presentationMeta(args, value) {
          return presentationMeta(args, value)
        },
      }),
    },
    ...(options.timeoutMs === undefined ? {} : { timeoutMs: options.timeoutMs }),
    async execute(args, exec) {
      const violations = validateValue(parameters, args, '')
      if (violations.length > 0) throw new ToolArgsError(violations)
      return execute(args, exec)
    },
  }
  return definition
}
