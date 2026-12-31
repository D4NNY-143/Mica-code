/**
 * inline-charts — browser-side storage, path display and download naming.
 *
 * SCOPE NOTE (documented deviation, see the report):
 * `specs.md` section 2 describes `client/storage.js` as the "workspace file
 * write path for serve_*". The real writing of `serve_mermaid` / `serve_vega`
 * HTML files happens in the HOST half (`index.js`, which this bundle cannot
 * reach): the browser cannot write into the session workspace. What a browser
 * module can honestly own is:
 *
 *   1. the session-relative DISPLAY of an absolute path the Host returned
 *      (`relativeWorkspacePath`) — used by the card chrome when it shows a
 *      `serve_*` result, and available to a future `serve_*` toolview;
 *   2. the DOWNLOAD file name sanitizer used by the "Save SVG" / "Save PNG"
 *      buttons (`downloadFileName`), which mirrors the Host sanitizer of
 *      `specs.md` section 3.5 so an exported file and a `serve_*` file look
 *      alike;
 *   3. tiny UI preferences (PNG scale, collapsed state) kept in
 *      `localStorage` under one namespace (`readPref` / `writePref`).
 *
 * Everything here is total: no reader throws, and a hostile or unavailable
 * storage backend degrades to the in-memory fallback instead of failing a
 * render.
 *
 * This file is a plain ESM fragment with no JSX and no imports; the build
 * concatenates it into one factory scope (see `build/build-client.mjs`).
 */

/** Namespace prefix for every key this plugin writes into localStorage. */
const PREFS_NAMESPACE = 'inline-charts:'

/** In-memory fallback used when localStorage is missing or refuses to answer. */
const memoryPrefs = new Map()

/** Windows device names that must never be used as a bare file base name. */
const RESERVED_WINDOWS_NAMES = [
  'con', 'prn', 'aux', 'nul',
  'com1', 'com2', 'com3', 'com4', 'com5', 'com6', 'com7', 'com8', 'com9',
  'lpt1', 'lpt2', 'lpt3', 'lpt4', 'lpt5', 'lpt6', 'lpt7', 'lpt8', 'lpt9',
]

/**
 * Reach the page `localStorage`, tolerating a denied or absent store.
 * @returns the Storage object, or null when the page denies access.
 */
function safeLocalStorage() {
  try {
    const page = typeof globalThis === 'undefined' ? null : globalThis
    const store = page === null ? undefined : page.localStorage
    // Touching a getter may itself throw in a locked-down frame.
    if (store === undefined || store === null) return null
    const probe = PREFS_NAMESPACE + 'probe'
    store.setItem(probe, '1')
    store.removeItem(probe)
    return store
  } catch (_error) {
    return null
  }
}

/**
 * Read one namespaced preference.
 * @param key - short preference name, e.g. `'pngScale'`.
 * @param fallback - value returned when nothing usable is stored.
 * @returns the stored string, or the fallback.
 */
export function readPref(key, fallback) {
  const name = PREFS_NAMESPACE + String(key)
  const store = safeLocalStorage()
  if (store !== null) {
    try {
      const value = store.getItem(name)
      return value === null || value === undefined ? fallback : value
    } catch (_error) {
      // fall through to the memory copy
    }
  }
  return memoryPrefs.has(name) ? memoryPrefs.get(name) : fallback
}

/**
 * Write one namespaced preference; failing to persist is never an error.
 * @param key - short preference name.
 * @param value - string to store.
 * @returns nothing.
 */
export function writePref(key, value) {
  const name = PREFS_NAMESPACE + String(key)
  const text = String(value)
  memoryPrefs.set(name, text)
  const store = safeLocalStorage()
  if (store === null) return
  try {
    store.setItem(name, text)
  } catch (_error) {
    // Quota or private mode: the in-memory copy still serves this page.
  }
}

/**
 * Turn an absolute Host path into the shortest session-relative display form.
 * Pure string handling: it never touches the file system and never throws.
 * @param absolutePath - path as returned by the Host (`serve_*`).
 * @param cwd - session working directory, when known.
 * @returns a relative path when it stays inside `cwd`, otherwise the input.
 */
export function relativeWorkspacePath(absolutePath, cwd) {
  if (typeof absolutePath !== 'string' || absolutePath.length === 0) return ''
  if (typeof cwd !== 'string' || cwd.length === 0) return absolutePath
  const normalize = (value) => value.replace(/\\/g, '/').replace(/\/+$/, '')
  const base = normalize(cwd)
  const target = normalize(absolutePath)
  const insensitive = /^[A-Za-z]:/.test(base) || /^[A-Za-z]:/.test(target)
  const left = insensitive ? base.toLowerCase() : base
  const right = insensitive ? target.toLowerCase() : target
  if (right === left) return '.'
  if (right.startsWith(left + '/')) return target.slice(base.length + 1)
  return absolutePath
}

/**
 * Sanitize a download base name the same way `specs.md` section 3.5 sanitizes
 * `serve_*` file names, so exported chart files look like written ones.
 * @param hint - preferred base name (card title, then kind).
 * @param fallbackBase - used when the hint cleans up to nothing.
 * @param extension - extension including the dot, e.g. `'.svg'`.
 * @returns a safe file name.
 */
export function downloadFileName(hint, fallbackBase, extension) {
  const ext = typeof extension === 'string' && extension.startsWith('.') ? extension : '.bin'
  const raw = typeof hint === 'string' ? hint : ''
  let base = raw.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^[.-]+/, '').replace(/[.-]+$/, '')
  if (base.length === 0) base = String(fallbackBase || 'chart').replace(/[^A-Za-z0-9._-]+/g, '-')
  if (base.length === 0) base = 'chart'
  base = base.slice(0, 80)
  if (RESERVED_WINDOWS_NAMES.includes(base.toLowerCase())) base = '-' + base
  return base + ext
}
