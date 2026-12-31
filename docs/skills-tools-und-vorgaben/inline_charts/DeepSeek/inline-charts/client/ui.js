/**
 * inline-charts — shared browser helpers for the two inline chart cards.
 *
 * Everything in this file is JSX-free and built only from `React.createElement`,
 * because a hand-written client bundle receives no JSX transform. `React` is
 * declared once by the build prelude (`require('react')`) in the shared factory
 * scope; the client sources never contain a module statement (see
 * `build/build-client.mjs`).
 *
 * Contents, in order:
 *   - theme tokens: the page's own CSS custom properties, with neutral
 *     fallbacks, so the card follows the UI theme instead of guessing colors;
 *   - theme detection: `props.useTheme` when the owner supplies one, otherwise
 *     the page's dark-mode signals plus `prefers-color-scheme` (subscribed in an
 *     effect, with cleanup);
 *   - one ref-counted `<style data-inline-charts>` element for the rules that
 *     inline styles cannot express (hover, scrollbars, SVG sizing);
 *   - total readers for the Tool call contract: `block.args` via
 *     `PartialArguments`, and the canonical result JSON from the result content;
 *   - small DOM utilities: error text, unique render ids, SVG sanitizing,
 *     serializing and the SVG/PNG downloads.
 */

/* ------------------------------------------------------------------ *
 * Theme tokens
 * ------------------------------------------------------------------ */

/**
 * The card no longer carries a token table of its own.
 *
 * It used to hold a small map of `--dsw-alias-*` page tokens and inline them
 * into every element, which is why the chrome, the tooltip and the two renderers
 * could drift apart. The design system now lives in `client/chart.css`, where the
 * same host tokens are the FALLBACK of the chart tokens:
 *
 *     --chart-surface: var(--dsw-alias-card-fill, var(--dsw-alias-bg-layer-1, …))
 *
 * So a host theme change still flows through, and the chart colours are defined
 * once, next to the eight-step palette `chart-theme.js` publishes.
 */

/* ------------------------------------------------------------------ *
 * Theme detection
 * ------------------------------------------------------------------ */

/**
 * Read the page's dark-mode signal from the DOM.
 *
 * The shipped Web Client projects its resolved theme onto the document in
 * `dsh-client-ui-layout`'s `ThemePresenter`:
 *   - `body[data-ds-dark-theme]` present  -> the dark token palette is active;
 *   - `html[data-ds-theme-source]`        -> `'dark'` | `'light'` | `'system'`;
 *   - `html.style.color-scheme`           -> the resolved scheme, for UA chrome.
 * The first of those is the palette selector and therefore the primary signal;
 * generic `data-theme`/`dark`-class shells and the media query remain as
 * fallbacks for a page built without that presenter.
 * @returns whether the page currently looks dark.
 */
function detectDarkNow() {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const document_ = page === null ? undefined : page.document
  if (document_ === undefined || document_ === null) return false
  const body = document_.body
  const root = document_.documentElement
  const attribute = (element, name) => {
    if (element === undefined || element === null || typeof element.getAttribute !== 'function') return null
    return element.getAttribute(name)
  }
  // `body[data-ds-dark-theme]` is a bare attribute; presence is the signal.
  if (attribute(body, 'data-ds-dark-theme') !== null) return true
  if (attribute(root, 'data-ds-dark-theme') !== null) return true
  // The theme source publishes the resolved scheme (`light`, `dark`, `system`).
  const source = String(attribute(root, 'data-ds-theme-source') ?? '').toLowerCase()
  if (source === 'dark') return true
  if (source === 'light') return false
  // The presenter also mirrors the scheme into `color-scheme`.
  if (root !== undefined && root !== null && root.style !== undefined && root.style !== null) {
    const inlineScheme = String(root.style.colorScheme ?? '').toLowerCase()
    if (inlineScheme.includes('dark')) return true
    if (inlineScheme.includes('light')) return false
  }
  const named = attribute(root, 'data-theme') ?? attribute(body, 'data-theme') ?? ''
  if (String(named).toLowerCase() === 'dark') return true
  if (String(named).toLowerCase() === 'light') return false
  const hasClass = (element, name) => {
    if (element === undefined || element === null || element.classList === undefined) return false
    return element.classList.contains(name) === true
  }
  if (hasClass(root, 'dark') || hasClass(body, 'dark')) return true
  const query = matchMediaValue('(prefers-color-scheme: dark)')
  return query === null ? false : query.matches === true
}

/**
 * Look up `matchMedia` defensively.
 * @param mediaQuery - CSS media query text.
 * @returns the MediaQueryList, or null when the page has no `matchMedia`.
 */
function matchMediaValue(mediaQuery) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  if (page === null) return null
  if (typeof page.matchMedia !== 'function') return null
  try {
    return page.matchMedia(mediaQuery)
  } catch (_error) {
    return null
  }
}

/**
 * Parse a CSS colour into its RGB channels.
 * @param text - any computed colour value.
 * @returns `[r, g, b, a]` with 0-255 channels and a 0-1 alpha, or null.
 */
function parseCssColor(text) {
  if (typeof text !== 'string' || text.length === 0) return null
  const value = text.trim().toLowerCase()
  if (value === 'transparent') return null
  const rgb = /^rgba?\(\s*([0-9.]+)[,\s]+([0-9.]+)[,\s]+([0-9.]+)(?:[,\s/]+([0-9.]+%?))?\s*\)$/u.exec(value)
  if (rgb !== null) {
    const alpha = rgb[4] === undefined
      ? 1
      : (rgb[4].endsWith('%') ? Number.parseFloat(rgb[4]) / 100 : Number.parseFloat(rgb[4]))
    return [Number.parseFloat(rgb[1]), Number.parseFloat(rgb[2]), Number.parseFloat(rgb[3]), Number.isFinite(alpha) ? alpha : 1]
  }
  const hex = /^#([0-9a-f]{3,8})$/u.exec(value)
  if (hex !== null) {
    const digits = hex[1]
    const expand = (part) => Number.parseInt(part.length === 1 ? part + part : part, 16)
    if (digits.length === 3 || digits.length === 4) {
      return [expand(digits[0]), expand(digits[1]), expand(digits[2]), digits.length === 4 ? expand(digits[3]) / 255 : 1]
    }
    if (digits.length === 6 || digits.length === 8) {
      return [
        expand(digits.slice(0, 2)), expand(digits.slice(2, 4)), expand(digits.slice(4, 6)),
        digits.length === 8 ? expand(digits.slice(6, 8)) / 255 : 1,
      ]
    }
  }
  return null
}

/**
 * Relative luminance of a colour, so "is this surface dark?" is a measurement
 * instead of a guess.
 * @param rgb - `[r, g, b, a]`.
 * @returns luminance in 0-1.
 */
function colorLuminance(rgb) {
  const channel = (value) => {
    const scaled = value / 255
    return scaled <= 0.03928 ? scaled / 12.92 : Math.pow((scaled + 0.055) / 1.055, 2.4)
  }
  return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/**
 * Classify a resolved colour pair as a dark or light surface.
 *
 * Two signals, because either can be inconclusive on its own:
 *   - the surface luminance answers directly when the background is opaque;
 *   - the TEXT colour answers indirectly: on a dark surface the text is light.
 * The second matters because a themed card often paints a translucent or
 * very-low-alpha surface over the page, in which case the first is unusable and
 * the text is the only honest evidence.
 * @param surfaceRgb - parsed background colour, or null.
 * @param textRgb - parsed text colour, or null.
 * @returns true/false when a signal is usable, otherwise null.
 */
function classifySurface(surfaceRgb, textRgb) {
  if (surfaceRgb !== null && surfaceRgb[3] !== undefined && surfaceRgb[3] >= 0.5) {
    return colorLuminance(surfaceRgb) < 0.35
  }
  if (textRgb !== null) {
    // Light text can only sit on a dark surface.
    return colorLuminance(textRgb) > 0.55
  }
  return null
}

/**
 * Measure the surface behind the card by walking up from the diagram body.
 *
 * WHY MEASURE INSTEAD OF GUESS: the shipped page does not always publish the
 * `body[data-ds-dark-theme]` attribute that `detectDarkNow` prefers, and
 * `prefers-color-scheme` can disagree with the app's own theme. When that guess
 * was wrong, a light chart was painted onto a dark card — a hard, visible defect
 * (observed in a live session). The card's real colours are the authoritative
 * answer, and the chart palette must follow them.
 * @param element - the card's body node (or anything inside it).
 * @returns true/false when the surface was classifiable, otherwise null.
 */
function dominantSurfaceIsDark(element) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  if (page === null || typeof page.getComputedStyle !== 'function') return null
  let node = element
  let depth = 0
  while (node !== null && node !== undefined && depth < 14) {
    let style = null
    try {
      style = page.getComputedStyle(node)
    } catch (_error) {
      return null
    }
    if (style !== null) {
      const verdict = classifySurface(parseCssColor(style.backgroundColor), parseCssColor(style.color))
      if (verdict !== null) return verdict
    }
    node = node.parentElement
    depth += 1
  }
  return null
}

/**
 * Interpret an optional owner-provided theme value (a snapshot, an object or a
 * hook result) as light/dark.
 * @param candidate - value read from `props.useTheme`.
 * @returns true/false when the value carries a usable scheme, otherwise null.
 */
function themeHintFromValue(candidate) {
  if (candidate === null || candidate === undefined) return null
  let value = candidate
  if (typeof value === 'object' && value.snapshot !== undefined && value.snapshot !== null) {
    value = value.snapshot
  }
  if (value === null || typeof value !== 'object') return null
  const scheme = value.colorScheme ?? value.scheme ?? value.appearance ?? value.theme
  if (scheme === 'dark') return true
  if (scheme === 'light') return false
  if (value.dark === true) return true
  if (value.dark === false) return false
  return null
}

/**
 * Resolve the UI theme for one card render, reactively.
 *
 * `props.useTheme` does not exist in the shipped `tool.call.toolview` contract
 * (the slot's standard props carry session/chat hooks only), so this hook is
 * defensive: when the owner does pass a plain snapshot or a zero-argument hook
 * it wins, and otherwise the DOM and the media query decide. All React hooks are
 * called unconditionally, before any early return in the card body.
 * @param props - the toolview owner props.
 * @returns whether the UI is currently dark.
 */
function useDarkTheme(props) {
  const [dark, setDark] = React.useState(detectDarkNow)
  const provided = props === null || props === undefined ? undefined : props.useTheme
  let hint = null
  if (typeof provided === 'function') {
    // A real page hook: called in a fixed position (its presence never changes
    // for a registration), guarded because the signature is not contractual.
    try {
      hint = themeHintFromValue(provided())
    } catch (_error) {
      hint = null
    }
  } else {
    hint = themeHintFromValue(provided)
  }
  React.useEffect(() => {
    const page = typeof globalThis === 'undefined' ? null : globalThis
    const document_ = page === null ? undefined : page.document
    let disposed = false
    const sync = () => {
      if (disposed) return
      setDark(detectDarkNow())
    }
    sync()
    const query = matchMediaValue('(prefers-color-scheme: dark)')
    if (query !== null && typeof query.addEventListener === 'function') {
      query.addEventListener('change', sync)
    } else if (query !== null && typeof query.addListener === 'function') {
      query.addListener(sync)
    }
    // The shell's ThemePresenter writes `data-ds-dark-theme` (and the resolved
    // source / inline color-scheme) without the media query changing, so watch
    // the two elements that carry those signals.
    const watched = ['data-ds-dark-theme', 'data-ds-theme-source', 'data-theme', 'class', 'style']
    let observer = null
    if (document_ !== undefined && document_ !== null && typeof page.MutationObserver === 'function') {
      try {
        observer = new page.MutationObserver(sync)
        if (document_.documentElement !== null && document_.documentElement !== undefined) {
          observer.observe(document_.documentElement, { attributes: true, attributeFilter: watched })
        }
        if (document_.body !== null && document_.body !== undefined) {
          observer.observe(document_.body, { attributes: true, attributeFilter: watched })
        }
      } catch (_error) {
        observer = null
      }
    }
    return () => {
      disposed = true
      if (query !== null && typeof query.removeEventListener === 'function') {
        query.removeEventListener('change', sync)
      } else if (query !== null && typeof query.removeListener === 'function') {
        query.removeListener(sync)
      }
      if (observer !== null) {
        try {
          observer.disconnect()
        } catch (_error) {
          // A page teardown may already have detached the observer.
        }
      }
    }
  }, [])
  if (hint !== null) return hint
  return dark
}

/* ------------------------------------------------------------------ *
 * Injected stylesheet
 * ------------------------------------------------------------------ */

/**
 * The design system of both chart kinds, injected as ONE `<style>` element.
 *
 * The rules themselves are CSS and live in `client/chart.css`; the build splices
 * that file into `client/chart-style.js`. Everything the cards used to express
 * with inline styles and a hand-built rule array — card chrome, radii, shadows,
 * the tooltip, hover and entrance motion — is defined there, once, next to the
 * design tokens it uses.
 */
const CARD_STYLESHEET = CHART_STYLESHEET

let cardStyleElement = null
let cardStyleRefCount = 0

/**
 * Add the shared stylesheet to the page once, counting the mounted cards.
 * @returns nothing.
 */
function acquireCardStyles() {
  cardStyleRefCount += 1
  if (cardStyleElement !== null) return
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const document_ = page === null ? undefined : page.document
  if (document_ === undefined || document_ === null || document_.head === undefined || document_.head === null) return
  try {
    const element = document_.createElement('style')
    element.setAttribute('data-inline-charts', '')
    element.textContent = CARD_STYLESHEET
    document_.head.appendChild(element)
    cardStyleElement = element
  } catch (_error) {
    cardStyleElement = null
  }
}

/**
 * Drop the shared stylesheet when the last card unmounts.
 * @returns nothing.
 */
function releaseCardStyles() {
  cardStyleRefCount = Math.max(0, cardStyleRefCount - 1)
  if (cardStyleRefCount > 0 || cardStyleElement === null) return
  const element = cardStyleElement
  cardStyleElement = null
  try {
    if (element.parentNode !== null && element.parentNode !== undefined) element.parentNode.removeChild(element)
  } catch (_error) {
    // The head may already be gone during a page teardown.
  }
}

/**
 * Mount the shared stylesheet for the lifetime of one card.
 * @returns nothing.
 */
function useCardStyles() {
  React.useEffect(() => {
    acquireCardStyles()
    return () => {
      releaseCardStyles()
    }
  }, [])
}

/* ------------------------------------------------------------------ *
 * Tool call contract readers
 * ------------------------------------------------------------------ */

/**
 * Resolve the current Tool call stage from the owner props.
 * The owner passes `phase` explicitly (`preparing` | `start` | `result`); a
 * result node additionally carries `kind: 'tool-result'`, which is used as a
 * cross-check for replay data that lost the discriminant.
 * @param props - the toolview owner props.
 * @returns `'preparing'`, `'start'` or `'result'`.
 */
function toolPhase(props) {
  if (props !== null && props !== undefined && typeof props.phase === 'string') return props.phase
  const block = props === null || props === undefined ? null : props.block
  if (block !== null && block !== undefined && block.kind === 'tool-result') return 'result'
  if (block !== null && block !== undefined && block.phase === 'preparing') return 'preparing'
  return 'start'
}

/**
 * Read a string field from a parsed result object without throwing.
 * @param value - parsed result object or null.
 * @param key - field name.
 * @returns the field when it is a non-empty string, otherwise undefined.
 */
function objectString(value, key) {
  if (value === null || value === undefined || typeof value !== 'object') return undefined
  const field = value[key]
  return typeof field === 'string' && field.length > 0 ? field : undefined
}

/**
 * Read a finite number field from a parsed result object without throwing.
 * @param value - parsed result object or null.
 * @param key - field name.
 * @returns the field when it is a finite number, otherwise null.
 */
function objectNumber(value, key) {
  if (value === null || value === undefined || typeof value !== 'object') return null
  const field = value[key]
  return typeof field === 'number' && Number.isFinite(field) ? field : null
}

/**
 * Read a value through the block's lazy argument reader without ever throwing.
 * IMPORTANT contract detail: `PartialArguments.value(key)` answers only
 * NON-string values and returns `undefined` for a string field, so every text
 * argument must be read with `text(key)`. The shipped tool arguments of this
 * plugin are strings (`code`, `theme`, `title`) plus a JSON value that may
 * arrive as an object OR as a JSON string (`spec`).
 * @param block - preparing/start/result block, or anything else.
 * @param key - argument name.
 * @returns the decoded string, or undefined when absent or not a string.
 */
function argString(block, key) {
  const args = block === null || block === undefined ? undefined : block.args
  if (args === null || args === undefined || typeof args !== 'object') return undefined
  try {
    if (typeof args.text === 'function') {
      const text = args.text(key)
      if (typeof text === 'string') return text
    }
  } catch (_error) {
    // A malformed streamed value must not break the render.
  }
  try {
    if (typeof args.value === 'function') {
      const value = args.value(key)
      if (typeof value === 'string') return value
    }
  } catch (_error) {
    // ignored on purpose; the fallbacks below still apply
  }
  return undefined
}

/**
 * Read an argument that may be an object or a JSON string.
 * @param block - the Tool block.
 * @param key - argument name.
 * @returns the parsed object, or undefined when absent or unparsable.
 */
function argObject(block, key) {
  const args = block === null || block === undefined ? undefined : block.args
  if (args !== null && args !== undefined && typeof args === 'object' && typeof args.value === 'function') {
    try {
      const value = args.value(key)
      if (value !== null && typeof value === 'object' && !Array.isArray(value)) return value
    } catch (_error) {
      // fall through to the text form
    }
  }
  const text = argString(block, key)
  if (typeof text !== 'string' || text.length === 0) return undefined
  try {
    const parsed = JSON.parse(text)
    if (parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed)) return parsed
  } catch (_error) {
    return undefined
  }
  return undefined
}

/**
 * Parse the recorded raw arguments of a call.
 * The result node keeps the call head (`block.call.argsRaw`) and a started block
 * keeps its own `argsRaw`; replay without a live argument reader can still fall
 * back to it.
 * @param block - the Tool block.
 * @returns the parsed argument object, or null.
 */
function rawArgsObject(block) {
  if (block === null || block === undefined) return null
  const call = block.call === undefined ? null : block.call
  const raw = typeof block.argsRaw === 'string' ? block.argsRaw : (call !== null && typeof call.argsRaw === 'string' ? call.argsRaw : null)
  if (raw === null || raw.length === 0) return null
  try {
    const parsed = JSON.parse(raw)
    return parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : null
  } catch (_error) {
    return null
  }
}

/**
 * Read the raw argument value from `argsRaw` as a string.
 * @param block - the Tool block.
 * @param key - argument name.
 * @returns the value when it is a string, otherwise undefined.
 */
function rawArgsString(block, key) {
  const raw = rawArgsObject(block)
  if (raw === null) return undefined
  const value = raw[key]
  return typeof value === 'string' ? value : undefined
}

/**
 * First defined, non-empty string wins.
 * @param candidates - candidate values.
 * @returns the chosen string, or undefined.
 */
function firstString(...candidates) {
  for (const candidate of candidates) {
    if (typeof candidate === 'string' && candidate.length > 0) return candidate
  }
  return undefined
}

/**
 * Read the first text block of a settled result.
 * @param block - the result block.
 * @returns its text, or undefined when the result carries no text block.
 */
function resultText(block) {
  if (block === null || block === undefined) return undefined
  const content = block.content
  if (!Array.isArray(content)) return undefined
  for (const item of content) {
    if (item !== null && typeof item === 'object' && item.type === 'text' && typeof item.text === 'string') {
      return item.text
    }
  }
  return undefined
}

/**
 * Parse the canonical result JSON (`output.schema` value, section 1.2).
 * @param block - the result block.
 * @returns the parsed object, or null when missing or unparsable.
 */
function resultJson(block) {
  const text = resultText(block)
  if (typeof text !== 'string' || text.length === 0) return null
  try {
    const parsed = JSON.parse(text)
    return parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : null
  } catch (_error) {
    return null
  }
}

/**
 * Human-readable failure text for one settled result.
 * @param block - the result block.
 * @returns the best available message.
 */
function resultErrorText(block) {
  if (block !== null && block !== undefined) {
    const error = block.error
    if (error !== null && typeof error === 'object') {
      const detail = firstString(error.reason, error.message, error.name)
      if (detail !== undefined) return detail
    }
    const text = resultText(block)
    if (typeof text === 'string' && text.length > 0) return text
  }
  return 'The tool call failed.'
}

/**
 * Normalize a thrown value into display text.
 * @param error - anything thrown or rejected.
 * @returns a one-line message.
 */
function describeError(error) {
  if (error === null || error === undefined) return 'Unknown error'
  if (typeof error === 'string') return error
  if (typeof error !== 'object') return String(error)
  const message = firstString(error.message, error.str, error.reason)
  const hash = error.hash !== null && typeof error.hash === 'object' ? error.hash : null
  const line = hash !== null && Number.isFinite(hash.line) ? ' (line ' + String(hash.line) + ')' : ''
  if (message !== undefined) return message + line
  try {
    return String(error)
  } catch (_error) {
    return 'Unknown error'
  }
}

/* ------------------------------------------------------------------ *
 * DOM and download utilities
 * ------------------------------------------------------------------ */

let renderNonce = 0

/**
 * Mint a render id that is unique for the whole page lifetime.
 * Mermaid keys its temporary DOM nodes by the id it is handed, so reusing one
 * across renders would let two cards collide.
 * @param callId - the stable Tool call id.
 * @returns a DOM-id-safe unique string.
 */
function nextRenderId(callId) {
  renderNonce += 1
  const base = typeof callId === 'string' ? callId.replace(/[^A-Za-z0-9_-]+/g, '') : ''
  return 'inline-charts-' + (base.length === 0 ? 'call' : base.slice(-24)) + '-' + String(renderNonce)
}

/** Elements that must never survive inside a rendered chart. */
const FORBIDDEN_SVG_ELEMENTS = ['script', 'foreignobject', 'iframe', 'embed', 'object']

/**
 * Remove scriptable content from rendered SVG before it is injected.
 * Mermaid already runs with `securityLevel: 'strict'` and `htmlLabels: false`;
 * this is the second line of defence and also strips every external reference,
 * which keeps the "no network" guarantee of section 5 visible in the DOM.
 * A parse failure falls back to a conservative tag strip.
 * @param svgText - serialized SVG markup.
 * @returns sanitized markup.
 */
function sanitizeSvgText(svgText) {
  if (typeof svgText !== 'string' || svgText.length === 0) return ''
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const Parser = page === null ? undefined : page.DOMParser
  let parsed = null
  if (typeof Parser === 'function') {
    try {
      parsed = new Parser().parseFromString(svgText, 'image/svg+xml')
    } catch (_error) {
      parsed = null
    }
  }
  if (parsed === null || parsed.documentElement === null || parsed.documentElement === undefined) {
    return stripScriptElements(svgText)
  }
  const root = parsed.documentElement
  if (String(root.nodeName).toLowerCase() === 'parsererror') return stripScriptElements(svgText)
  const queue = [root]
  while (queue.length > 0) {
    const node = queue.pop()
    if (node === null || node === undefined || node.nodeType !== 1) continue
    if (FORBIDDEN_SVG_ELEMENTS.includes(String(node.nodeName).toLowerCase())) {
      if (node.parentNode !== null && node.parentNode !== undefined) node.parentNode.removeChild(node)
      continue
    }
    if (node.attributes !== undefined && node.attributes !== null) {
      const attributes = Array.from(node.attributes)
      for (const attribute of attributes) {
        const name = String(attribute.name).toLowerCase()
        const value = String(attribute.value === undefined ? '' : attribute.value)
        const flattened = value.replace(/[\u0000-\u0020]+/g, '').toLowerCase()
        if (name.startsWith('on')) {
          node.removeAttribute(attribute.name)
          continue
        }
        if (name === 'href' || name === 'xlink:href' || name === 'src') {
          const internal = flattened.startsWith('#') || flattened.startsWith('data:image/')
          if (!internal) node.removeAttribute(attribute.name)
          continue
        }
        if (flattened.startsWith('javascript:')) node.removeAttribute(attribute.name)
      }
    }
    if (node.childNodes !== undefined && node.childNodes !== null) {
      for (const child of Array.from(node.childNodes)) queue.push(child)
    }
  }
  const Serializer = page === null ? undefined : page.XMLSerializer
  if (typeof Serializer === 'function') {
    try {
      return new Serializer().serializeToString(root)
    } catch (_error) {
      return stripScriptElements(svgText)
    }
  }
  return stripScriptElements(svgText)
}

/**
 * Conservative fallback used when the DOM parser is unavailable.
 * @param svgText - serialized SVG markup.
 * @returns markup without script elements.
 */
function stripScriptElements(svgText) {
  return svgText.replace(/<\s*script[\s\S]*?<\s*\/\s*script\s*>/gi, '')
}

/**
 * Read a usable pixel box from an SVG element.
 * @param svgElement - the rendered `<svg>`.
 * @returns `{ width, height }`, or null when neither viewBox nor size is usable.
 */
function readSvgBox(svgElement) {
  if (svgElement === null || svgElement === undefined) return null
  const rawViewBox = typeof svgElement.getAttribute === 'function' ? svgElement.getAttribute('viewBox') : null
  if (typeof rawViewBox === 'string' && rawViewBox.trim().length > 0) {
    const parts = rawViewBox.trim().split(/[\s,]+/).map(Number)
    if (parts.length === 4 && parts.every((part) => Number.isFinite(part)) && parts[2] > 0 && parts[3] > 0) {
      return { width: parts[2], height: parts[3] }
    }
  }
  const width = Number.parseFloat(String(svgElement.getAttribute('width')))
  const height = Number.parseFloat(String(svgElement.getAttribute('height')))
  if (Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0) return { width, height }
  return null
}

/**
 * Serialize a live `<svg>` into standalone markup.
 * The namespace is copied from the live node's own `namespaceURI`, so no URL
 * literal has to appear in this bundle.
 * @param svgElement - the rendered `<svg>`.
 * @returns standalone SVG text.
 */
function serializeSvg(svgElement) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const Serializer = page === null ? undefined : page.XMLSerializer
  if (typeof Serializer !== 'function') return ''
  const clone = svgElement.cloneNode(true)
  const namespace = svgElement.namespaceURI
  if (typeof namespace === 'string' && namespace.length > 0 && typeof clone.setAttribute === 'function') {
    if (clone.getAttribute('xmlns') === null) clone.setAttribute('xmlns', namespace)
  }
  const box = readSvgBox(svgElement)
  if (box !== null) {
    if (clone.getAttribute('width') === null) clone.setAttribute('width', String(box.width))
    if (clone.getAttribute('height') === null) clone.setAttribute('height', String(box.height))
  }
  try {
    return new Serializer().serializeToString(clone)
  } catch (_error) {
    return ''
  }
}

/**
 * Find the rendered chart SVG inside a card body.
 * @param container - the card body element.
 * @returns the `<svg>` element, or null.
 */
function findSvg(container) {
  if (container === null || container === undefined || typeof container.querySelector !== 'function') return null
  try {
    return container.querySelector('svg')
  } catch (_error) {
    return null
  }
}

/**
 * Click a temporary `<a download>` for one object URL.
 * @param objectUrl - blob object URL.
 * @param fileName - download file name.
 * @returns nothing.
 */
function triggerDownload(objectUrl, fileName) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const document_ = page === null ? undefined : page.document
  if (document_ === undefined || document_ === null || document_.body === undefined || document_.body === null) return
  try {
    const anchor = document_.createElement('a')
    anchor.href = objectUrl
    anchor.download = fileName
    anchor.rel = 'noopener'
    anchor.style.display = 'none'
    document_.body.appendChild(anchor)
    anchor.click()
    document_.body.removeChild(anchor)
  } catch (_error) {
    // A blocked download must not break the card.
  }
}

/**
 * Revoke an object URL once the browser has started the download.
 * Revoking synchronously can cancel it, so the release is deferred.
 * @param objectUrl - blob object URL.
 * @returns nothing.
 */
function releaseObjectUrl(objectUrl) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const url = page === null ? undefined : page.URL
  if (url === undefined || url === null || typeof url.revokeObjectURL !== 'function') return
  const revoke = () => {
    try {
      url.revokeObjectURL(objectUrl)
    } catch (_error) {
      // already revoked
    }
  }
  if (typeof page.setTimeout === 'function') page.setTimeout(revoke, 10000)
  else revoke()
}

/**
 * Download one rendered chart as a standalone `.svg` file.
 * @param svgElement - the rendered `<svg>`.
 * @param fileName - download file name.
 * @returns nothing.
 */
function saveSvgFile(svgElement, fileName) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  const url = page === null ? undefined : page.URL
  const BlobConstructor = page === null ? undefined : page.Blob
  const markup = serializeSvg(svgElement)
  if (markup.length === 0 || url === undefined || typeof url.createObjectURL !== 'function' || typeof BlobConstructor !== 'function') return
  const blob = new BlobConstructor([markup], { type: 'image/svg+xml;charset=utf-8' })
  const objectUrl = url.createObjectURL(blob)
  triggerDownload(objectUrl, fileName)
  releaseObjectUrl(objectUrl)
}

/**
 * Download one rendered chart as a `.png` file, rasterized at `scale` (2x by
 * default, `specs.md` section 4.2.5). The canvas is transparent: the card never
 * assumes a light UI.
 * @param svgElement - the rendered `<svg>`.
 * @param fileName - download file name.
 * @param scale - pixel scale factor, at least 1.
 * @returns nothing.
 */
function savePngFile(svgElement, fileName, scale) {
  const page = typeof globalThis === 'undefined' ? null : globalThis
  if (page === null) return
  const document_ = page.document
  const url = page.URL
  const BlobConstructor = page.Blob
  const ImageConstructor = page.Image
  if (document_ === undefined || document_ === null || url === undefined || BlobConstructor !== 'function' || typeof ImageConstructor !== 'function') return
  const markup = serializeSvg(svgElement)
  if (markup.length === 0) return
  const factor = Number.isFinite(scale) && scale >= 1 ? scale : 2
  const box = readSvgBox(svgElement)
  const svgUrl = url.createObjectURL(new BlobConstructor([markup], { type: 'image/svg+xml;charset=utf-8' }))
  const image = new ImageConstructor()
  image.onload = () => {
    try {
      const naturalWidth = box === null ? image.width : box.width
      const naturalHeight = box === null ? image.height : box.height
      const width = Math.max(1, Math.round((naturalWidth > 0 ? naturalWidth : 600) * factor))
      const height = Math.max(1, Math.round((naturalHeight > 0 ? naturalHeight : 400) * factor))
      const canvas = document_.createElement('canvas')
      canvas.width = width
      canvas.height = height
      const context = typeof canvas.getContext === 'function' ? canvas.getContext('2d') : null
      if (context === null || context === undefined) return
      context.drawImage(image, 0, 0, width, height)
      if (typeof canvas.toBlob === 'function') {
        canvas.toBlob((blob) => {
          if (blob === null || blob === undefined) return
          const pngUrl = url.createObjectURL(blob)
          triggerDownload(pngUrl, fileName)
          releaseObjectUrl(pngUrl)
        }, 'image/png')
      }
    } finally {
      url.revokeObjectURL(svgUrl)
    }
  }
  image.onerror = () => {
    try {
      url.revokeObjectURL(svgUrl)
    } catch (_error) {
      // already revoked
    }
  }
  image.src = svgUrl
}

/* ------------------------------------------------------------------ *
 * Card chrome
 * ------------------------------------------------------------------ */

/**
 * One small card button.
 * @param props - `{ label, onClick, disabled, title }`.
 * @returns the button element.
 */
function CardButton(props) {
  return React.createElement('button', {
    type: 'button',
    className: 'ic-btn',
    title: props.title === undefined ? props.label : props.title,
    disabled: props.disabled === true,
    onClick: props.onClick,
    'data-inline-charts-action': props.label,
  }, props.label)
}

/**
 * The compact row shown while the call is still preparing its arguments.
 * @param props - `{ label }`.
 * @returns the row element.
 */
function PreparingRow(props) {
  return React.createElement('div', {
    'data-inline-charts-card': 'preparing',
    className: 'ic-status',
    style: { display: 'flex', alignItems: 'center', gap: '6px', padding: '4px 2px' },
  },
  React.createElement('span', { className: 'ic-title' }, props.label),
  React.createElement('span', null, 'preparing arguments…'))
}

/**
 * The chart-shaped placeholder shown while an engine loads.
 *
 * WHY: an empty body collapses to zero height and the whole answer jumps when
 * the chart arrives. Five soft bars keep the card at its final height and say
 * "a chart is coming" without pretending to be data.
 * @returns the skeleton element.
 */
function ChartSkeleton() {
  return React.createElement('div', { className: 'ic-skeleton', 'data-inline-charts-skeleton': '', 'aria-hidden': 'true' },
    React.createElement('i', null),
    React.createElement('i', null),
    React.createElement('i', null),
    React.createElement('i', null),
    React.createElement('i', null))
}

/**
 * Shared card frame: header (kind badge, title, detail), action area, body.
 *
 * The frame carries the design tokens it needs as CSS custom properties and the
 * resolved theme as a data attribute, so the stylesheet can serve light and dark
 * from the same rules and the two renderers read the same palette.
 * @param props - `{ kind, title, detail, tone, actions, children, bodyRef, dark, pending }`.
 * @returns the frame element.
 */
function CardFrame(props) {
  const dark = props.dark === true
  const palette = readChartPalette(dark)
  const header = React.createElement('div', { className: 'ic-head' },
  // The kind badge: an accent-tinted pill that names the renderer, so the reader
  // knows at a glance whether this is a diagram or a data chart.
  React.createElement('span', { className: 'ic-badge' }, props.kind),
  React.createElement('span', { className: 'ic-title', title: props.title }, props.title),
  props.detail === undefined || props.detail === null || props.detail.length === 0
    ? null
    : React.createElement('span', { className: 'ic-detail' }, props.detail),
  React.createElement('span', { className: 'ic-spacer' }),
  props.actions === undefined || props.actions === null ? null : props.actions)
  const bodyClassName = props.pending === true ? 'ic-body ic-body--pending' : 'ic-body'
  return React.createElement('div', {
    'data-inline-charts-card': props.kind,
    'data-inline-charts-theme': dark ? 'dark' : 'light',
    'data-inline-charts-tone': props.tone,
    className: 'ic-card',
    style: chartThemeCssVariables(palette, dark),
  },
  header,
  React.createElement('div', {
    className: bodyClassName,
    ref: props.bodyRef,
    'data-inline-charts-body': '',
  }, props.pending === true ? React.createElement(ChartSkeleton, null) : null, props.children))
}

/**
 * Error body shared by both cards.
 *
 * A failure is a card, not a stack trace: one friendly line says what happened,
 * the raw message stays readable, and the source that caused it is one click
 * away instead of filling the answer.
 * @param props - `{ message, source }`.
 * @returns the error element.
 */
function ErrorBody(props) {
  const source = typeof props.source === 'string' ? props.source : ''
  return React.createElement('div', { className: 'ic-error', 'data-inline-charts-error': '' },
    React.createElement('div', { className: 'ic-error__head' }, 'This chart could not be drawn'),
    React.createElement('div', { className: 'ic-error__message' }, props.message),
    source.length === 0
      ? null
      : React.createElement('details', null,
        React.createElement('summary', null, 'Show the source'),
        React.createElement('pre', null, source)))
}

/* ------------------------------------------------------------------ *
 * Card-local error boundary
 * ------------------------------------------------------------------ */

/**
 * Catch a crash inside one card and show it IN the card.
 *
 * WHY THIS EXISTS: the Tool view slot wraps every registration in its own
 * error boundary and, on a crash, abdicates the entry so the cell falls back to
 * the generic Tool row (`SlotErrorBoundary` in the shell's
 * `ui-renderer/src/client/scoped-slots.tsx`, keyed branch -> `deadCell()` /
 * `opts.fallback`). A card that throws is therefore REMOVED and replaced by
 * plain result text, even though the tool call itself succeeded — and the only
 * trace is a `console.error`. This boundary keeps the crash inside the card and
 * renders the message, so the failure is readable in the chat instead of
 * silently degrading. It performs DOM-free work only.
 *
 * The base class is taken from `React.Component` and falls back to a minimal
 * local class: the shipped React always provides it, but a host that substitutes
 * a reduced React must not break the whole module at evaluation time.
 */
const CardBoundaryBase = typeof React.Component === 'function'
  ? React.Component
  : class {
    /**
     * @param props - component props.
     */
    constructor(props) {
      this.props = props
    }
  }

class CardBoundary extends CardBoundaryBase {
  /**
   * @param props - `{ children }`.
   */
  constructor(props) {
    super(props)
    this.state = { failed: false, message: '', stack: '' }
  }

  /**
   * Enter the failed state for any child render error.
   * @param error - the thrown value.
   * @returns the next state.
   */
  static getDerivedStateFromError(error) {
    let message = 'unknown error'
    let stack = ''
    try {
      message = error === null || error === undefined
        ? String(error)
        : (typeof error.message === 'string' && error.message.length > 0 ? error.message : String(error))
      stack = typeof error.stack === 'string' ? error.stack : ''
    } catch (_error) {
      message = 'unreadable error value'
    }
    return { failed: true, message, stack: stack.slice(0, 1200) }
  }

  /**
   * Log through the package-tagged console so the shell log keeps a trace.
   * @param error - the thrown value.
   * @returns nothing.
   */
  componentDidCatch(error) {
    try {
      console.error('inline-charts card crashed:', error)
    } catch (_error) {
      // A page-level console failure must not break the fallback render.
    }
  }

  /**
   * @returns the children, or the visible diagnostic card.
   */
  render() {
    if (this.state.failed !== true) return this.props.children
    // A class boundary cannot use the theme hook, so the crash card reads the
    // page signal directly and wears the same design system as every other card
    // (a crash is exactly when a consistent, calm surface matters most).
    const dark = detectDarkNow()
    const palette = readChartPalette(dark)
    return React.createElement('div', {
      'data-inline-charts-card': 'crash',
      'data-inline-charts-theme': dark ? 'dark' : 'light',
      'data-inline-charts-tone': 'error',
      className: 'ic-card',
      style: chartThemeCssVariables(palette, dark),
    },
    React.createElement('div', { className: 'ic-head' },
      React.createElement('span', { className: 'ic-badge' }, 'chart'),
      React.createElement('span', { className: 'ic-title' }, 'Card failed to render')),
    React.createElement('div', { className: 'ic-error' },
      React.createElement('div', { className: 'ic-error__head' }, 'The chart card broke, the tool call did not'),
      React.createElement('div', { className: 'ic-error__message' },
        'Only this card failed. Please report the lines below.'),
      React.createElement('details', null,
        React.createElement('summary', null, 'Show the diagnostic'),
        React.createElement('pre', null,
          this.state.message + (this.state.stack.length > 0 ? '\n\n' + this.state.stack : '')))))
  }
}

/**
 * Marker that survives bundler minification, unlike a function's `name`. It lets
 * the client test recognize the wrapper (and unwrap it) without string matching.
 */
const CARD_GUARD_MARK = typeof Symbol === 'function' ? Symbol.for('inline-charts.card-guard') : 'inline-charts.card-guard'

/**
 * Wrap one card component in the boundary above.
 * @param Component - the card component.
 * @returns a component with identical props that never throws.
 */
function guardCard(Component) {
  function Guarded(props) {
    return React.createElement(CardBoundary, null, React.createElement(Component, props))
  }
  Guarded[CARD_GUARD_MARK] = Component
  return Guarded
}
