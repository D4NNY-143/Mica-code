/**
 * inline-charts — Markdown fence layers, so a chart can stand IN the answer.
 *
 * WHY THIS EXISTS
 *   A `tool.call.toolview` card lives inside the Tool-call row, and a completed
 *   Turn folds its process rows away (see the Chat presentation policy: every
 *   mode except `verbose` sets `foldCompletedTurns`). A user who wants the chart
 *   "in the answer" therefore cannot get it from the Tool card alone.
 *
 *   The Chat flow exposes a language-keyed HOC slot over every Markdown fence,
 *   `conversation.chat.markdown.fence`, whose owner props are
 *   `{ lang, code, streaming, meta?, children }`. `children` is the ordinary
 *   code block. Registering a layer for a language REPLACES that block with our
 *   renderer, exactly like the shipped `math` layer.
 *
 * CONTRACT NOTES
 *   - While `streaming` is true the fence body is still growing, so the inner
 *     code block is rendered unchanged: a half-written spec must never be
 *     parsed and reported as an error.
 *   - Once settled, the fence is treated like the tool result: the Host is not
 *     involved, so the safety scan for external data runs HERE as well (a fence
 *     is not validated by the Host).
 *   - A fence with no usable body falls back to the plain code block instead of
 *     showing an empty card.
 */
const FENCE_ID_MERMAID = '@local/inline-charts/fence/mermaid'
const FENCE_ID_VEGA = '@local/inline-charts/fence/vega'

/** Languages this layer claims, mapped to the renderer they select. */
const FENCE_LANGUAGES = Object.freeze({
  mermaid: 'mermaid',
  vega: 'vega',
  'vega-lite': 'vega',
  vegalite: 'vega',
})

/**
 * Recognize the fence language.
 * @param lang - the fence's language word, already lowercased by the owner.
 * @returns `'mermaid'`, `'vega'`, or null when this layer does not serve it.
 */
function fenceKind(lang) {
  if (typeof lang !== 'string') return null
  const kind = FENCE_LANGUAGES[lang.toLowerCase()]
  return kind === undefined ? null : kind
}

/**
 * Reject a fence body that could reach the network, mirroring the Host's guard.
 * A Markdown fence is written by the model and never passes the Host, so this
 * layer owns the check.
 * @param kind - `'mermaid'` or `'vega'`.
 * @param code - the fence body.
 * @returns an error message, or null when the body looks inline-only.
 */
function fenceSafetyError(kind, code) {
  if (kind === 'mermaid') {
    if (/^\s*click\s/miu.test(code)) return 'Mermaid `click` directives are not rendered in the chat.'
    if (/%%\{/u.test(code)) return 'Mermaid `%%{init}%%` directives are not rendered in the chat.'
    if (/\\includegraphics/u.test(code)) return 'Mermaid `\\includegraphics` is not rendered in the chat.'
    if (/@\{[^}]*\bimg\s*:/iu.test(code)) return 'Mermaid image shapes are not rendered in the chat.'
    if (/(?:https?:\/\/|\/\/)[^\s"'`<>()[\]{}|]+/iu.test(code)) return 'External URLs are not loaded in the chat; keep the diagram offline.'
    return null
  }
  if (/"(?:url|loader)"\s*:/u.test(code) || /\burl\s*:/u.test(code)) return 'External data sources are not loaded in the chat; put the data inline in `data.values`.'
  if (/(?:https?:\/\/|file:\/\/|\/\/)[^\s"'`<>()[\]{}|]+/iu.test(code.replace(/"\$schema"\s*:\s*"[^"]*"/gu, ''))) {
    return 'External URLs are not loaded in the chat; keep the data inline in `data.values`.'
  }
  return null
}

/**
 * Build the block shape the two cards read their arguments from.
 *
 * The cards were written for `ToolCallOwnerProps`, where arguments arrive
 * through `props.block.args` (a `PartialArguments`-like reader). A Markdown
 * fence has no Tool call, so this adapter presents the fence body through the
 * same read-only surface — including `text()`/`value()`, because
 * `PartialArguments.value(key)` answers non-strings only.
 * @param args - the argument object.
 * @returns a block-shaped object for `MermaidCard`/`VegaCard`.
 */
function fenceBlock(args) {
  return {
    kind: 'tool-result',
    callId: 'fence',
    name: 'fence',
    phase: 'start',
    content: [],
    isError: false,
    subCalls: [],
    args: {
      keys: () => Object.keys(args),
      has: (key) => Object.hasOwn(args, key),
      text: (key) => (typeof args[key] === 'string' ? args[key] : undefined),
      value: (key) => (typeof args[key] === 'string' ? undefined : args[key]),
    },
  }
}

/**
 * Render one Mermaid fence as a chart, or the code block while it streams.
 * @param props - `{ code, streaming, children }` from the fence owner.
 * @returns the chart card, the plain block, or a fence-local error card.
 */
function MermaidFence(props) {
  const code = typeof props.code === 'string' ? props.code : ''
  // Streaming and empty bodies keep the shipped code block, so a partial
  // diagram never flashes an error.
  if (props.streaming === true || code.trim().length === 0) return props.children
  const problem = fenceSafetyError('mermaid', code)
  if (problem !== null) {
    return React.createElement(FenceError, { message: problem, source: code })
  }
  return React.createElement(MermaidCard, {
    callId: 'fence-mermaid',
    toolName: 'mermaid',
    block: fenceBlock({ code, theme: 'default' }),
  })
}

/**
 * Render one Vega/Vega-Lite fence as a chart, or the code block while it streams.
 * @param props - `{ lang, code, streaming, children }` from the fence owner.
 * @returns the chart card, the plain block, or a fence-local error card.
 */
function VegaFence(props) {
  const code = typeof props.code === 'string' ? props.code : ''
  if (props.streaming === true || code.trim().length === 0) return props.children
  const problem = fenceSafetyError('vega', code)
  if (problem !== null) {
    return React.createElement(FenceError, { message: problem, source: code })
  }
  let spec = null
  try {
    spec = JSON.parse(code)
  } catch (error) {
    return React.createElement(FenceError, {
      message: 'The fence body is not valid JSON: ' + describeError(error),
      source: code,
    })
  }
  if (spec === null || typeof spec !== 'object' || Array.isArray(spec)) {
    return React.createElement(FenceError, { message: 'The fence body must be a JSON object.', source: code })
  }
  return React.createElement(VegaCard, {
    callId: 'fence-vega',
    toolName: typeof props.lang === 'string' ? props.lang : 'vega',
    block: fenceBlock({ spec }),
  })
}

/**
 * A fence-local error: the friendly card, with the offending source one click
 * away. It shares the design system with the two chart cards (`ic-card`, the
 * error tokens) so a rejected fence does not look like a different product.
 * @param props - `{ message, source }`.
 * @returns the error element.
 */
function FenceError(props) {
  const dark = useDarkTheme({})
  useCardStyles()
  const palette = readChartPalette(dark)
  return React.createElement('div', {
    'data-inline-charts-card': 'error',
    'data-inline-charts-theme': dark ? 'dark' : 'light',
    'data-inline-charts-tone': 'error',
    className: 'ic-card',
    style: chartThemeCssVariables(palette, dark),
  },
  React.createElement('div', { className: 'ic-head' },
    React.createElement('span', { className: 'ic-badge' }, 'chart'),
    React.createElement('span', { className: 'ic-title' }, 'Not drawn')),
  React.createElement(ErrorBody, { message: props.message, source: props.source }))
}

/**
 * Register both fence layers on the client context.
 * @param ctx - the client root context.
 * @returns nothing.
 */
function registerFenceLayers(ctx) {
  if (ctx === null || ctx === undefined) return
  const slots = ctx.slots
  if (slots === null || slots === undefined || typeof slots.inject !== 'function') return
  const register = (key, id, component) => {
    slots.inject('conversation.chat.markdown.fence', () => slots.register({
      name: 'conversation.chat.markdown.fence',
      key,
      id,
    }, component))
  }
  register('mermaid', FENCE_ID_MERMAID, MermaidFence)
  // `vega-lite` carries a hyphen, and the owner cuts the language word only at a
  // character outside `[A-Za-z0-9_-]`, so it arrives intact as its own key.
  register('vega', FENCE_ID_VEGA, VegaFence)
  register('vega-lite', FENCE_ID_VEGA, VegaFence)
  register('vegalite', FENCE_ID_VEGA, VegaFence)
}
