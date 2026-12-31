/**
 * Turning a rendered chart into bytes, without any dependency on the OpenCode app SDK.
 *
 * Kept apart from `save.ts` so that the browser harness in `scripts/` can load the rasterizer and
 * the renderer on their own, and so that the DOM-only work stays separate from the app-plumbing work.
 */

const MAX_PIXELS = 16_000_000

/** The size of an SVG, from its `width`/`height` attributes or, failing those, its `viewBox`. */
export function svgSize(svg: string): { width: number; height: number } {
  const tag = /<svg\b[^>]*>/i.exec(svg)?.[0] ?? ""

  const attribute = (name: string): number | undefined => {
    const match = new RegExp(`${name}\\s*=\\s*"([^"]*)"`, "i").exec(tag)
    if (!match) return undefined
    const value = Number.parseFloat(match[1])
    return Number.isFinite(value) && value > 0 ? value : undefined
  }

  const width = attribute("width")
  const height = attribute("height")
  if (width !== undefined && height !== undefined) return { width, height }

  const viewBox = /viewBox\s*=\s*"([^"]*)"/i.exec(tag)?.[1]
  if (viewBox) {
    const parts = viewBox.trim().split(/[\s,]+/).map(Number)
    if (parts.length === 4 && parts[2] > 0 && parts[3] > 0) {
      return { width: parts[2], height: parts[3] }
    }
  }

  return { width: width ?? 720, height: height ?? 420 }
}

/**
 * Rasterize SVG markup into PNG bytes, base64 encoded.
 *
 * The SVG is handed to an `Image` through a `data:` URL and drawn on a canvas, so nothing is fetched
 * and the canvas is never tainted. Charts are drawn on a transparent background, so the PNG gets a
 * background that matches the theme the user sees.
 */
export async function rasterizeSvg(
  svg: string,
  options: { dark: boolean; scale?: number },
): Promise<{ base64: string; width: number; height: number; bytes: number }> {
  const size = svgSize(svg)
  const scale = options.scale ?? 2

  let width = Math.max(1, Math.round(size.width * scale))
  let height = Math.max(1, Math.round(size.height * scale))
  if (width * height > MAX_PIXELS) {
    const shrink = Math.sqrt(MAX_PIXELS / (width * height))
    width = Math.max(1, Math.floor(width * shrink))
    height = Math.max(1, Math.floor(height * shrink))
  }

  const image = new Image()
  image.decoding = "sync"
  const source = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve()
    image.onerror = () => reject(new Error("The rendered SVG could not be decoded for the PNG export."))
    image.src = source
  })

  const canvas = document.createElement("canvas")
  canvas.width = width
  canvas.height = height
  const context = canvas.getContext("2d")
  if (!context) throw new Error("This window does not provide a 2d canvas context.")

  context.fillStyle = options.dark ? "#141414" : "#ffffff"
  context.fillRect(0, 0, width, height)
  context.drawImage(image, 0, 0, width, height)

  const dataUrl = canvas.toDataURL("image/png")
  const base64 = dataUrl.slice(dataUrl.indexOf(",") + 1)
  return { base64, width, height, bytes: Math.floor((base64.length * 3) / 4) }
}

/** The browser download a web page is allowed to trigger, without a dialog. */
export function downloadBase64(name: string, mime: string, base64: string): void {
  const link = document.createElement("a")
  link.href = `data:${mime};base64,${base64}`
  link.download = name
  link.rel = "noopener"
  link.style.display = "none"
  document.body.append(link)
  link.click()
  link.remove()
}
