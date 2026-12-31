/**
 * inline-charts — the `inline_mermaid` tool card.
 *
 * CONTRACT (specs.md sections 1.2, 4.2, 5)
 *   - Arguments come from the block's lazy reader only: `code`, `theme`,
 *     `title`. During `preparing` they may be missing, in which case the card
 *     renders one compact row and nothing else.
 *   - The canonical result JSON (same value as `output.schema`) is preferred
 *     when it parses; the arguments alone are enough to draw the chart, which
 *     is what a replay without metadata needs.
 *   - Rendering is `mermaid.initialize(...)` with `securityLevel: 'strict'`,
 *     then `mermaid.parse(code)` as the real syntax check, then
 *     `mermaid.render(uniqueId, code)`. The returned SVG is sanitized once more
 *     and injected with `dangerouslySetInnerHTML`.
 *   - Every hook runs before the first conditional return: the same component
 *     instance sees `preparing`, `start` and `result`, and a different hook
 *     count between those renders would abort the React render.
 */

/**
 * Build the card model from the current Tool stage.
 * @param props - the toolview owner props.
 * @returns title/code/theme/detail plus the render gates.
 */
function mermaidCardModel(props) {
  const block = props === null || props === undefined ? null : props.block
  const phase = toolPhase(props)
  const preparing = phase === 'preparing'
  const settled = phase === 'result'
  const data = settled ? resultJson(block) : null
  const code = firstString(
    objectString(data, 'code'),
    argString(block, 'code'),
    rawArgsString(block, 'code'),
  )
  const theme = firstString(
    objectString(data, 'theme'),
    argString(block, 'theme'),
    rawArgsString(block, 'theme'),
  )
  const title = firstString(
    objectString(data, 'title'),
    argString(block, 'title'),
    rawArgsString(block, 'title'),
  )
  const diagramType = firstString(objectString(data, 'diagramType'), rawArgsString(block, 'diagramType'))
  const bytes = objectNumber(data, 'bytes')
  const isError = settled && block !== null && block.isError === true
  const canRender = !preparing && !isError && typeof code === 'string' && code.trim().length > 0
  const detailParts = []
  if (diagramType !== undefined) detailParts.push(diagramType)
  if (bytes !== null) detailParts.push(String(bytes) + ' B')
  if (theme !== undefined) detailParts.push('theme ' + theme)
  return {
    phase,
    preparing,
    settled,
    isError,
    code,
    theme,
    title,
    detail: detailParts.join(' · '),
    canRender,
    source: typeof code === 'string' ? code : '',
    // The effect key: any change here must re-render the diagram.
    renderKey: String(phase) + '|' + String(theme) + '|' + (typeof code === 'string' ? code.length + ':' + code : ''),
  }
}

/**
 * Run Mermaid and return sanitized SVG markup.
 * @param mermaid - the loaded mermaid module.
 * @param code - complete Mermaid source.
 * @param theme - configured Mermaid theme name.
 * @param callId - Tool call id used to mint a unique render id.
 * @returns a promise of sanitized SVG markup.
 */
function renderMermaidSvg(mermaid, code, theme, callId) {
  const palette = readChartPalette(theme === 'dark')
  return Promise.resolve()
    .then(() => {
      // One shared palette and geometry (`chart-theme.js`) for every card, so a
      // Mermaid diagram and a Vega chart in the same answer read as one family
      // instead of two library defaults.
      mermaid.initialize(mermaidInitializeOptions(palette, theme))
      // `parse` is the authoritative syntax check (section 3.1: the Host only
      // validates basics). A rejected promise becomes the card error.
      if (typeof mermaid.parse === 'function') return mermaid.parse(code)
      return undefined
    })
    .then(() => mermaid.render(nextRenderId(callId), code))
    .then((output) => {
      const svg = output === null || output === undefined ? '' : output.svg
      if (typeof svg !== 'string' || svg.length === 0) throw new Error('Mermaid produced no SVG output.')
      return sanitizeSvgText(svg)
    })
}

/**
 * The `inline_mermaid` toolview component.
 * @param props - `ToolCallOwnerProps` for the current stage.
 * @returns the card element.
 */
export function MermaidCard(props) {
  const themeDark = useDarkTheme(props)
  useCardStyles()
  const model = mermaidCardModel(props)
  const bodyRef = React.useRef(null)
  // The card's own background decides the diagram palette: measuring it is
  // reliable where a theme attribute may be missing or disagree.
  const sampledRef = React.useRef(null)
  if (sampledRef.current === null && bodyRef.current !== null && bodyRef.current !== undefined) {
    sampledRef.current = dominantSurfaceIsDark(bodyRef.current)
  }
  const dark = (sampledRef.current === null || sampledRef.current === undefined) ? themeDark : sampledRef.current
  const [render, setRender] = React.useState({ status: 'idle', svg: '', error: '' })
  const code = model.code
  const theme = dark ? 'dark' : (model.theme === undefined ? 'default' : model.theme)
  React.useEffect(() => {
    if (!model.canRender) {
      setRender({ status: 'idle', svg: '', error: '' })
      return undefined
    }
    let cancelled = false
    setRender((previous) => ({ status: 'pending', svg: previous.svg, error: '' }))
    const loaded = loadMermaid()
    if (!loaded.ok) {
      setRender({ status: 'error', svg: '', error: describeError(loaded.error) })
      return undefined
    }
    renderMermaidSvg(loaded.value, code, theme, props.callId).then(
      (svg) => {
        if (!cancelled) setRender({ status: 'ready', svg, error: '' })
      },
      (error) => {
        if (!cancelled) setRender({ status: 'error', svg: '', error: describeError(error) })
      },
    )
    return () => {
      cancelled = true
    }
  }, [model.renderKey, theme])

  if (model.preparing) return React.createElement(PreparingRow, { label: 'Mermaid diagram' })

  const title = model.title === undefined ? (props.toolName === undefined ? 'Mermaid diagram' : props.toolName) : model.title
  // While a re-render is in flight (theme switch, edited source) the previous
  // diagram stays on screen instead of flashing a placeholder, so the export
  // buttons stay live as long as any SVG is mounted.
  const hasSvg = typeof render.svg === 'string' && render.svg.length > 0
  const ready = render.status === 'ready'
  // The skeleton only stands in while nothing is on screen yet; a theme switch
  // keeps the previous diagram visible and must not flash a placeholder.
  const pending = model.canRender && !model.isError && !hasSvg && render.status !== 'error'
  const actions = React.createElement('span', { className: 'ic-actions' },
    React.createElement(CardButton, {
      label: 'Save SVG',
      disabled: !hasSvg,
      title: 'Download the rendered diagram as a standalone SVG file',
      onClick: () => {
        const svg = findSvg(bodyRef.current)
        if (svg === null) return
        saveSvgFile(svg, downloadFileName(title, 'mermaid-diagram', '.svg'))
      },
    }),
    React.createElement(CardButton, {
      label: 'Save PNG',
      disabled: !hasSvg,
      title: 'Download the rendered diagram as a 2x PNG image',
      onClick: () => {
        const svg = findSvg(bodyRef.current)
        if (svg === null) return
        const stored = Number.parseFloat(String(readPref('pngScale', '2')))
        savePngFile(svg, downloadFileName(title, 'mermaid-diagram', '.png'), Number.isFinite(stored) ? stored : 2)
      },
    }))

  if (model.isError) {
    return React.createElement(CardFrame, {
      kind: 'mermaid',
      title,
      detail: 'error',
      tone: 'error',
      actions,
      bodyRef,
      dark,
      pending: false,
    }, React.createElement(ErrorBody, {
      message: resultErrorText(props.block),
      source: model.source,
    }))
  }

  if (!model.canRender) {
    return React.createElement(CardFrame, {
      kind: 'mermaid',
      title,
      detail: 'waiting for arguments',
      actions,
      bodyRef,
      dark,
      pending: false,
    }, React.createElement('div', { className: 'ic-status' }, 'Waiting for the Mermaid source…'))
  }

  if (render.status === 'error') {
    return React.createElement(CardFrame, {
      kind: 'mermaid',
      title,
      detail: 'render failed',
      tone: 'error',
      actions,
      bodyRef,
      dark,
      pending: false,
    }, React.createElement(ErrorBody, { message: render.error, source: model.source }))
  }

  if (!hasSvg) {
    return React.createElement(CardFrame, {
      kind: 'mermaid',
      title,
      detail: model.detail,
      actions,
      bodyRef,
      dark,
      pending,
    }, React.createElement('div', { className: 'ic-status' }, 'Rendering diagram…'))
  }

  return React.createElement(CardFrame, {
    kind: 'mermaid',
    title,
    detail: render.status === 'ready' ? model.detail : 'rendering…',
    actions,
    bodyRef,
    dark,
    pending: false,
  }, React.createElement('div', {
    // The markup was produced by Mermaid with securityLevel 'strict',
    // htmlLabels disabled, and sanitized once more by sanitizeSvgText().
    dangerouslySetInnerHTML: { __html: render.svg },
  }))
}
