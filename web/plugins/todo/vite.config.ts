import { defineConfig } from "vite";
import solid from "vite-plugin-solid";

// A plugin UI is one ES module (doc 03). The shell provides solid-js,
// @solidjs/web and @stilla/sdk through its import map, so they stay external
// and the plugin shares the shell's runtime; everything else is bundled.
export default defineConfig({
  plugins: [solid()],
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    cssCodeSplit: false,
    lib: { entry: "src/index.tsx", formats: ["es"], fileName: () => "index.js" },
    rollupOptions: {
      external: ["solid-js", "@solidjs/web", "@stilla/sdk"],
    },
  },
});
