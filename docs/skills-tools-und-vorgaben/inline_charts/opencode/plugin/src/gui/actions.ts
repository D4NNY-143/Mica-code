import type { CodeBlockAction } from "@opencode/plugin/gui"
import { CHART_LANGUAGES } from "../detect.js"
import { baseName, resolveChart, savePngFile, saveSvgFile, storeRendered } from "./store.js"
import { describeError, type GuiContext } from "./save.js"

/**
 * The buttons that appear beside Copy on every inline chart.
 *
 * They act on the chart the user is looking at: the SVG comes straight from the rendered DOM (the
 * registry holds it, and a chart that is no longer mounted is rendered again offscreen), so no
 * server-side renderer is involved. "Store in the workspace" is the one action that talks to the
 * server part, through the RPC.
 */
export function chartActions(ctx: GuiContext): CodeBlockAction[] {
  const failed = (error: unknown) => {
    ctx.toast.show({ title: ctx.t("toast.save.failed"), description: describeError(error), variant: "error" })
  }

  const saveSvg: CodeBlockAction = {
    id: "save-svg",
    languages: CHART_LANGUAGES,
    icon: "download",
    get title() {
      return ctx.t("action.saveSvg")
    },
    order: 10,
    run: async (input) => {
      try {
        const chart = await resolveChart(ctx, input)
        const name = `${baseName(ctx, chart.kind, input.code)}.svg`
        const saved = await saveSvgFile(ctx, chart, input.code)
        if (ctx.signal.aborted) return
        ctx.toast.show(
          saved
            ? { title: ctx.t("toast.save.title"), description: name, variant: "success" }
            : { title: ctx.t("toast.save.cancelled") },
        )
      } catch (error) {
        failed(error)
      }
    },
  }

  const savePng: CodeBlockAction = {
    id: "save-png",
    languages: CHART_LANGUAGES,
    icon: "photo",
    get title() {
      return ctx.t("action.savePng")
    },
    order: 20,
    run: async (input) => {
      try {
        const chart = await resolveChart(ctx, input)
        const result = await savePngFile(ctx, chart, input.code)
        if (ctx.signal.aborted) return
        if (!result.saved) {
          ctx.toast.show({ title: ctx.t("toast.save.cancelled") })
          return
        }
        ctx.toast.show({
          title: ctx.t("toast.save.title"),
          description: result.path || `${baseName(ctx, chart.kind, input.code)}.png`,
          variant: "success",
        })
      } catch (error) {
        failed(error)
      }
    },
  }

  const store: CodeBlockAction = {
    id: "store",
    languages: CHART_LANGUAGES,
    icon: "folder",
    get title() {
      return ctx.t("action.store")
    },
    order: 30,
    run: async (input) => {
      try {
        const chart = await resolveChart(ctx, input)
        const result = await storeRendered(ctx, chart, input.code, "svg")
        if (ctx.signal.aborted) return
        const actions = ctx.desktop
          ? [
              {
                label: ctx.t("action.showFolder"),
                run: () => {
                  void ctx.desktop?.reveal(result.directory)
                },
              },
            ]
          : []
        ctx.toast.show({
          title: ctx.t("toast.stored.title"),
          description: result.files.map((file) => file.path).join(", "),
          variant: "success",
          actions,
        })
      } catch (error) {
        failed(error)
      }
    },
  }

  return [saveSvg, savePng, store]
}
