/**
 * inline-charts — the `inline_vega` tool card.
 *
 * CONTRACT (specs.md sections 1.2, 4.2, 5)
 *   - Arguments: `spec` (JSON object or JSON string) and `title`. Read through
 *     the block reader, with the recorded `argsRaw` as the replay fallback.
 *   - The Host already normalized and validated the spec, so the card renders
 *     the RAW spec with vega-embed: vega-embed compiles Vega-Lite itself, which
 *     makes a second `vegaLite.compile` call in the browser unnecessary. This is
 *     the documented preference of the task brief.
 *   - The embed promise is kept in a ref and its view is finalized on unmount;
 *     a failure is card text, never a throw out of the effect.
 *   - The vega mount node is rendered on every stage (hidden while there is
 *     nothing to draw) so the effect always owns a stable element and never has
 *     to fight React over the same DOM subtree.
 */

/**
 * Build the card model from the current Tool stage.
 * @param props - the toolview owner props.
 * @returns spec/title/detail plus the render gates.
 */
function vegaCardModel(props) {
  const block = props === null || props === undefined ? null : props.block
  const phase = toolPhase(props)
  const preparing = phase === 'preparing'
  const settled = phase === 'result'
  const data = settled ? resultJson(block) : null
  const resultSpec = data !== null && data.spec !== null && typeof data.spec === 'object' && !Array.isArray(data.spec) ? data.spec : undefined
  const argumentSpec = argObject(block, 'spec')
  const raw = rawArgsObject(block)
  const rawSpec = raw !== null && raw.spec !== null && typeof raw.spec === 'object' && !Array.isArray(raw.spec) ? raw.spec : undefined
  // The canonical result value wins; the arguments keep a replay working.
  const spec = resultSpec === undefined ? (argumentSpec === undefined ? rawSpec : argumentSpec) : resultSpec
  const title = firstString(
    objectString(data, 'title'),
    argString(block, 'title'),
    rawArgsString(block, 'title'),
  )
  const specFormat = objectString(data, 'specFormat')
  const bytes = objectNumber(data, 'bytes')
  const isError = settled && block !== null && block.isError === true
  const canRender = !preparing && !isError && spec !== undefined && spec !== null
  const detailParts = []
  if (specFormat !== undefined) detailParts.push(specFormat)
  if (bytes !== null) detailParts.push(String(bytes) + ' B')
  let specKey = 'none'
  if (spec !== undefined && spec !== null) {
    try {
      specKey = JSON.stringify(spec)
    } catch (_error) {
      // A cyclic spec cannot be rendered either; the key only gates the effect.
      specKey = 'unserializable'
    }
  }
  return {
    phase,
    preparing,
    settled,
    isError,
    spec,
    title,
    detail: detailParts.join(' · '),
    canRender,
    renderKey: String(phase) + '|' + specKey,
  }
}

/**
 * Serialize a spec for the error body.
 * @param spec - the parsed spec, if any.
 * @returns pretty JSON, or an empty string.
 */
function specText(spec) {
  if (spec === undefined || spec === null) return ''
  try {
    return JSON.stringify(spec, null, 2)
  } catch (_error) {
    return ''
  }
}

/**
 * Finalize one vega view without ever throwing.
 * @param embedded - the vega-embed result, if it arrived.
 * @returns nothing.
 */
function finalizeVegaView(embedded) {
  if (embedded === null || embedded === undefined) return
  const view = embedded.view
  if (view === null || view === undefined || typeof view.finalize !== 'function') return
  try {
    view.finalize()
  } catch (_error) {
    // The view may already be finalized by a page teardown.
  }
}

/**
 * The `inline_vega` toolview component.
 * @param props - `ToolCallOwnerProps` for the current stage.
 * @returns the card element.
 */
export function VegaCard(props) {
  const themeDark = useDarkTheme(props)
  useCardStyles()
  const model = vegaCardModel(props)
  const bodyRef = React.useRef(null)
  const mountRef = React.useRef(null)
  const viewRef = React.useRef(null)
  // The card's own background is the authoritative answer for the chart
  // palette; the hook above stays the live signal for the document theme.
  const sampledRef = React.useRef(null)
  if (sampledRef.current === null && bodyRef.current !== null && bodyRef.current !== undefined) {
    sampledRef.current = dominantSurfaceIsDark(bodyRef.current)
  }
  let dark = themeDark
  if (sampledRef.current !== null && sampledRef.current !== undefined) dark = sampledRef.current
  const [render, setRender] = React.useState({ status: 'idle', error: '' })
  React.useEffect(() => {
    if (!model.canRender) {
      setRender({ status: 'idle', error: '' })
      return undefined
    }
    const node = mountRef.current
    if (node === null || node === undefined) return undefined
    let cancelled = false
    const loaded = loadVega()
    if (!loaded.ok) {
      setRender({ status: 'error', error: describeError(loaded.error) })
      return undefined
    }
    setRender({ status: 'pending', error: '' })
    // A transparent background keeps the card's own surface visible: a chart that
    // paints its own light rectangle onto a dark card is the defect this avoids.
    const palette = readChartPalette(dark)
    const options = vegaEmbedOptions(palette, dark)
    // Each effect run embeds into its own child element, so a promise that
    // settles after a theme switch can only ever clean up its OWN DOM and never
    // wipes the chart the newer run just mounted.
    const page = typeof globalThis === 'undefined' ? null : globalThis
    const document_ = page === null ? undefined : page.document
    if (document_ === undefined || document_ === null || typeof document_.createElement !== 'function') {
      setRender({ status: 'error', error: 'The page exposes no document to mount the chart into.' })
      return undefined
    }
    const holder = document_.createElement('div')
    holder.setAttribute('data-inline-charts-vega-holder', '')
    node.appendChild(holder)
    const disposeHolder = () => {
      try {
        if (holder.parentNode !== null && holder.parentNode !== undefined) holder.parentNode.removeChild(holder)
      } catch (_error) {
        // Already detached by a page teardown.
      }
    }
    let embedded = null
    try {
      // vega-embed compiles Vega-Lite when the spec carries a Vega-Lite $schema.
      embedded = loaded.value.vegaEmbed(holder, model.spec, options)
    } catch (error) {
      disposeHolder()
      setRender({ status: 'error', error: describeError(error) })
      return undefined
    }
    Promise.resolve(embedded).then(
      (result) => {
        if (cancelled) {
          finalizeVegaView(result)
          disposeHolder()
          return
        }
        viewRef.current = result
        // The chart exists now: measure its marks and hand the entrance over to
        // the stylesheet (growth axis per bar, dash length for the line, a
        // stagger index for everything else). Reduced motion and oversized
        // charts are decided inside, and a failure there never breaks the card.
        annotateChartSvg(bodyRef.current, palette, dark)
        setRender({ status: 'ready', error: '' })
      },
      (error) => {
        disposeHolder()
        if (!cancelled) setRender({ status: 'error', error: describeError(error) })
      },
    )
    return () => {
      cancelled = true
      const current = viewRef.current
      viewRef.current = null
      finalizeVegaView(current)
      disposeHolder()
    }
  }, [model.renderKey, dark])

  if (model.preparing) return React.createElement(PreparingRow, { label: 'Vega chart' })

  const title = model.title === undefined ? (props.toolName === undefined ? 'Vega chart' : props.toolName) : model.title
  const ready = render.status === 'ready'
  const actions = React.createElement('span', { className: 'ic-actions' },
    React.createElement(CardButton, {
      label: 'Save SVG',
      disabled: !ready,
      title: 'Download the rendered chart as a standalone SVG file',
      onClick: () => {
        const svg = findSvg(bodyRef.current)
        if (svg === null) return
        saveSvgFile(svg, downloadFileName(title, 'vega-chart', '.svg'))
      },
    }),
    React.createElement(CardButton, {
      label: 'Save PNG',
      disabled: !ready,
      title: 'Download the rendered chart as a 2x PNG image',
      onClick: () => {
        const svg = findSvg(bodyRef.current)
        if (svg === null) return
        const stored = Number.parseFloat(String(readPref('pngScale', '2')))
        savePngFile(svg, downloadFileName(title, 'vega-chart', '.png'), Number.isFinite(stored) ? stored : 2)
      },
    }))

  let status = null
  let detail = model.detail
  let tone = undefined
  // The mount node must be laid out (not display:none) while vega-embed
  // measures it, so it stays visible for every state that may still draw.
  let mountVisible = model.canRender && !model.isError && render.status !== 'error'
  if (model.isError) {
    tone = 'error'
    detail = 'error'
    status = React.createElement(ErrorBody, { message: resultErrorText(props.block), source: specText(model.spec) })
  } else if (!model.canRender) {
    detail = 'waiting for the spec'
    status = React.createElement('div', { className: 'ic-status' }, 'Waiting for the Vega spec…')
  } else if (render.status === 'error') {
    tone = 'error'
    detail = 'render failed'
    status = React.createElement(ErrorBody, { message: render.error, source: specText(model.spec) })
  } else if (!ready) {
    detail = 'rendering…'
    status = React.createElement('div', { className: 'ic-status' }, 'Rendering chart…')
  }

  return React.createElement(CardFrame, {
    kind: 'vega',
    title,
    detail,
    tone,
    actions,
    bodyRef,
    dark,
    // A fixed-height skeleton instead of an empty box: the answer must not jump
    // when the chart arrives.
    pending: model.canRender && !model.isError && render.status !== 'ready' && render.status !== 'error',
  },
  status,
  // vega-embed mounts into this div; React leaves it childless and never
  // re-renders its contents, so the two ownership domains stay separate.
  React.createElement('div', {
    ref: mountRef,
    'data-inline-charts-vega': '',
    style: { display: mountVisible ? 'block' : 'none' },
  }))
}
