/**
 * Minimal ambient types for the Electron APIs the plugin's main-process part uses.
 *
 * The app provides `electron` at runtime (the GUI bundle keeps it external), but installing the
 * whole Electron package just for the save dialog would add hundreds of megabytes to the build
 * machine. Only the surface this plugin calls is declared here, and the peer dependency is not part
 * of the published plugin.
 */
declare module "electron" {
  export interface SaveDialogOptions {
    title?: string
    defaultPath?: string
    filters?: { name: string; extensions: string[] }[]
  }

  export interface SaveDialogReturnValue {
    canceled: boolean
    filePath?: string
  }

  export const dialog: {
    showSaveDialog(options: SaveDialogOptions): Promise<SaveDialogReturnValue>
  }
}
