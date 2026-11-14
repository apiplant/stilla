import { defineConfig } from "vite";
import solid from "vite-plugin-solid";

// A plugin UI is one ES module (doc 03). The shell provides solid-js,
// @solidjs/web and @stilla/sdk through its import map, so they stay external
// and the plugin shares the shell's runtime; everything else is bundled.
export default defineConfig({
  plugins: [solid()],
  // Reachable from the LAN when a dev/preview server is run: bind every
  // interface, accept any host.
  server: { host: true, allowedHosts: true },
  preview: { host: true, allowedHosts: true },
  build: {
    target: "es2022",
    outDir: "dist",
    // dist/retroarch is the vendored WebRetro runtime, embedded by the Rust
    // plugin asset router. Preserve it when rebuilding the plugin UI.
    emptyOutDir: false,
    cssCodeSplit: false,
    lib: { entry: "src/index.tsx", formats: ["es"], fileName: () => "index.js" },
    rollupOptions: {
      external: ["solid-js", "@solidjs/web", "@stilla/sdk"],
    },
  },
});
