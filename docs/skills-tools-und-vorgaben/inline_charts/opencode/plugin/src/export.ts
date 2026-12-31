import { mkdir, readdir, stat, writeFile } from "node:fs/promises"
import { isAbsolute, join, resolve, sep } from "node:path"

/**
 * Server-side chart file storage.
 *
 * Everything is a plain, awaited filesystem call inside the tool's `execute`: no daemon, no watcher,
 * no child process and no open port. Files land in the workspace (or in a directory the user
 * configured), so the desktop can offer them for download or reveal them in the file manager.
 */

export interface SavedFile {
  /** File name without a directory. */
  readonly name: string
  readonly path: string
  readonly mime: string
  readonly bytes: number
}

/** Where charts land when no `exportDir` option is set. Relative to the workspace. */
export const DEFAULT_EXPORT_DIR = join(".opencode", "charts")

const WINDOWS_RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i
const UNSAFE_CHARACTERS = /[<>:"|?*\u0000-\u001f]/g
const MAX_BASE_NAME = 80

/** Extensions this plugin manages. Used to keep a base name free of an extension the caller passed. */
const OWN_EXTENSIONS = [".mmd", ".svg", ".png", ".vl.json", ".vg.json", ".json", ".txt"]

export function resolveExportDir(workspaceDir: string, configured?: unknown): string {
  const value = typeof configured === "string" ? configured.trim() : ""
  const dir = value.length > 0 ? value : DEFAULT_EXPORT_DIR
  return isAbsolute(dir) ? resolve(dir) : resolve(workspaceDir, dir)
}

/**
 * Reduce caller input to one safe file name.
 *
 * Only the last path segment survives, so a caller cannot escape the export directory; anything
 * Windows or POSIX treats specially is replaced; reserved device names are prefixed.
 */
export function sanitizeBaseName(input: unknown, fallback: string): string {
  const raw = typeof input === "string" ? input : ""
  let name = (raw.replace(/\\/g, "/").split("/").pop() ?? "").trim()
  name = name.replace(UNSAFE_CHARACTERS, "").replace(/\s+/g, "-").replace(/\.+$/, "").replace(/^\.+/, "")

  for (const extension of OWN_EXTENSIONS) {
    if (name.toLowerCase().endsWith(extension)) {
      name = name.slice(0, -extension.length)
      break
    }
  }

  name = name.trim().slice(0, MAX_BASE_NAME).replace(/[-.]+$/, "")
  if (name.length === 0) return fallback
  if (WINDOWS_RESERVED.test(name)) return `_${name}`
  return name
}

function assertInside(directory: string, path: string): void {
  const normalizedDir = resolve(directory)
  const normalizedPath = resolve(path)
  if (normalizedPath !== normalizedDir && !normalizedPath.startsWith(normalizedDir.endsWith(sep) ? normalizedDir : normalizedDir + sep)) {
    throw new Error(`Refusing to write outside the export directory: ${normalizedPath}`)
  }
}

/** Write one file into the export directory and report what was written. */
export async function writeChartFile(
  directory: string,
  fileName: string,
  content: string | Uint8Array,
  mime: string,
): Promise<SavedFile> {
  const path = join(directory, fileName)
  assertInside(directory, path)
  await mkdir(directory, { recursive: true })
  await writeFile(path, content)
  const info = await stat(path)
  return { name: fileName, path, mime, bytes: info.size }
}

/**
 * Find a chart that was already written, by its content id.
 *
 * `serve_mermaid` and `serve_vega` name files `<kind>-<id>.<extension>`, so the desktop can persist a
 * rendered SVG/PNG next to the source even after the server restarted and lost its in-memory index.
 */
export async function findByContentId(directory: string, id: string): Promise<string | undefined> {
  try {
    const entries = await readdir(directory)
    const match = entries.find((entry) => entry.includes(`-${id}.`))
    if (!match) return undefined
    return match.slice(0, match.indexOf(`-${id}.`))
  } catch {
    return undefined
  }
}

/** Every chart file currently in the export directory, sidecars excluded. */
export async function listChartFiles(directory: string): Promise<SavedFile[]> {
  const files: SavedFile[] = []
  try {
    for (const name of await readdir(directory)) {
      if (name.endsWith(".meta.json")) continue
      const info = await stat(join(directory, name))
      if (!info.isFile()) continue
      files.push({ name, path: join(directory, name), mime: mimeOf(name), bytes: info.size })
    }
  } catch {
    return []
  }
  return files.sort((left, right) => left.name.localeCompare(right.name))
}

function mimeOf(name: string): string {
  if (name.endsWith(".svg")) return "image/svg+xml"
  if (name.endsWith(".png")) return "image/png"
  if (name.endsWith(".mmd")) return "text/plain"
  return "application/json"
}

/** Absolute `file://` URL for a path, for links and file content entries. */
export function fileUrl(path: string): string {
  const normalized = path.replace(/\\/g, "/")
  const prefixed = normalized.startsWith("/") ? normalized : `/${normalized}`
  return `file://${encodeURI(prefixed)}`
}
