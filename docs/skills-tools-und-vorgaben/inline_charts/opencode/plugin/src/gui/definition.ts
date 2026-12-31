import { Plugin } from "@opencode/plugin/gui"
import { messages } from "./i18n"

/**
 * What the GUI plugin declares before either setup runs.
 *
 * There is no `os` limit: the plugin works on every desktop platform, and on the web target it
 * simply has no `main` process, so PNG export falls back to a browser download.
 */
export const definition = Plugin.define({ i18n: messages })
