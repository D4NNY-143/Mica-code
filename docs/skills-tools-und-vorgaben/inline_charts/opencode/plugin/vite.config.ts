import { gui } from "@opencode/plugin/gui/vite"
import { defineConfig } from "vite"

// Keep every pinned chart library together in one CommonJS bundle that OpenCode Desktop loads as a single file.
// The preset inlines dynamic imports, externalizes the app's shared modules (solid-js, effect, @opencode/*)
// and fails the build when the bundle needs a module the app does not provide.
export default defineConfig({
  plugins: [gui()],
  build: {
    sourcemap: false,
  },
})
