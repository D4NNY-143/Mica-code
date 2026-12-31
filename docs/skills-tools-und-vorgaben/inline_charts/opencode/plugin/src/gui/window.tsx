import { CodeBlock, CodeBlockAction, Command, LinkHandler, type Plugin } from "@opencode/plugin/gui"
import { CHART_LANGUAGES } from "../detect.js"
import { readOptions } from "../options.js"
import { chartActions } from "./actions.js"
import { ChartBlock } from "./code-block.js"
import { installChartStyles } from "./styles.js"
import type { definition } from "./definition.js"
import { installInteractionStyles } from "./interaction.js"
import { chartLinkHandler } from "./link-handler.js"
import { describeCharts } from "./rpc-client.js"
import { describeError, type GuiContext } from "./save.js"
import { subscribeToSaves } from "./saved-events.js"

/**
 * The window part of the plugin.
 *
 * It registers exactly four things: the inline renderer for the two chart fence languages, the three
 * export buttons beside every chart, the handler for chart file links, and one command that shows
 * where the charts go. The renderer runs through the app's own `CodeBlock` registry, so a fence is
 * only handed over once its closing line arrived and a block of any other language is untouched.
 */
export const setup: Plugin.Setup<typeof definition> = (ctx) => {
  const cleanups: (() => void)[] = []

  cleanups.push(
    ctx.add(CodeBlock, {
      languages: CHART_LANGUAGES,
      render: (props) => <ChartBlock code={props.code} language={props.language} />,
    }),
  )

  for (const action of chartActions(ctx)) {
    cleanups.push(ctx.add(CodeBlockAction, action))
  }

  cleanups.push(ctx.add(LinkHandler, chartLinkHandler(ctx)))

  cleanups.push(
    ctx.add(
      Command,
      (): Command => ({
        id: "showFolder",
        title: ctx.t("command.showFolder"),
        keywords: "chart mermaid vega export folder",
        run: () => {
          void showFolder(ctx)
        },
      }),
    ),
  )

  cleanups.push(subscribeToSaves(ctx))

  // Hover emphasis for Mermaid charts and the control panel; the stylesheets live in the document,
  // so each is added once per window and removed again with the plugin.
  if (readOptions(ctx.options).interactive) cleanups.push(installInteractionStyles())
  cleanups.push(installChartStyles())

  return () => {
    for (const cleanup of cleanups) cleanup()
  }
}

async function showFolder(ctx: GuiContext): Promise<void> {
  try {
    const result = await describeCharts(ctx, readOptions(ctx.options).exportDir ?? "")
    if (result.directory === "") return
    if (ctx.desktop) {
      await ctx.desktop.reveal(result.directory)
      return
    }
    await ctx.system.copy(result.directory)
  } catch (error) {
    ctx.toast.show({ title: ctx.t("toast.saved.failed"), description: describeError(error), variant: "error" })
  }
}
