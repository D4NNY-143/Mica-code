import type { Cleanup, ToastAction } from "@opencode/plugin/gui"
import type { ChartKind } from "../detect.js"
import { Chart } from "../rpc.js"
import { rememberPending } from "./pending.js"
import { describeError, type GuiContext } from "./save.js"
import { completePending } from "./store.js"

/**
 * Reacting to `serve_mermaid` and `serve_vega`.
 *
 * The server writes the source and emits `saved`; this is where the desktop answers: it shows what
 * was written, offers the native save dialog when the call asked for one, reveals the directory when
 * asked, and renders plus stores the SVG/PNG the server cannot render itself.
 *
 * The subscription is live only and bound to the client the app has right now, so a message from a
 * restarted server does not reach a window that subscribed to the previous one. Everything the
 * viewer needs is therefore also available from the tool result itself: the file paths, the inline
 * chart and its action buttons.
 */

interface SavedFile {
  readonly name: string
  readonly path: string
}

interface SavedPayload {
  readonly id: string
  readonly kind: ChartKind
  readonly source: string
  readonly directory: string
  readonly files: readonly SavedFile[]
  readonly wanted: string
  readonly download: boolean
  readonly reveal: boolean
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {}
}

function readPayload(event: unknown): SavedPayload | undefined {
  const data = asRecord(asRecord(event).data)
  const id = typeof data.id === "string" ? data.id : ""
  const source = typeof data.source === "string" ? data.source : ""
  const kind = data.kind === "mermaid" || data.kind === "vega" || data.kind === "vega-lite" ? data.kind : undefined
  if (id === "" || source === "" || kind === undefined) return undefined

  const files = Array.isArray(data.files)
    ? data.files
        .map((entry) => asRecord(entry))
        .map((entry) => ({
          name: typeof entry.name === "string" ? entry.name : "",
          path: typeof entry.path === "string" ? entry.path : "",
        }))
        .filter((file) => file.name !== "")
    : []

  return {
    id,
    kind,
    source,
    directory: typeof data.directory === "string" ? data.directory : "",
    files,
    wanted: typeof data.wanted === "string" ? data.wanted : "",
    download: data.download === true,
    reveal: data.reveal === true,
  }
}

async function handle(ctx: GuiContext, payload: SavedPayload): Promise<void> {
  rememberPending({
    id: payload.id,
    kind: payload.kind,
    source: payload.source,
    directory: payload.directory,
    wanted: payload.wanted,
    title: "",
  })

  const sourceName = payload.files[0]?.name ?? "chart"
  const actions: ToastAction[] = [
    {
      label: ctx.t("action.saveCopy"),
      run: () => {
        void ctx.system.save({ name: sourceName, content: payload.source })
      },
    },
  ]
  if (ctx.desktop) {
    actions.unshift({
      label: ctx.t("action.showFolder"),
      run: () => {
        void ctx.desktop?.reveal(payload.directory)
      },
    })
  }

  ctx.toast.show({
    title: ctx.t("toast.saved.title"),
    description: payload.directory || payload.files.map((file) => file.path).join(", "),
    variant: "success",
    actions,
  })

  if (payload.reveal) void ctx.desktop?.reveal(payload.directory)

  try {
    const completion = await completePending(ctx, payload.id, payload.download)
    if (completion?.cancelled) ctx.toast.show({ title: ctx.t("toast.save.cancelled") })
  } catch (error) {
    ctx.toast.show({ title: ctx.t("toast.saved.failed"), description: describeError(error), variant: "error" })
  }
}

/** Subscribe to the server's `saved` event for the lifetime of the plugin in this window. */
export function subscribeToSaves(ctx: GuiContext): Cleanup {
  let unsubscribe: (() => void) | undefined
  try {
    unsubscribe = ctx.client.rpc(Chart).events.on("saved", (event: unknown) => {
      const payload = readPayload(event)
      if (payload) void handle(ctx, payload)
    })
  } catch {
    // A server that cannot be reached right now: the tool result still carries everything.
    unsubscribe = undefined
  }

  return () => {
    unsubscribe?.()
  }
}
