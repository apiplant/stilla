import { defineConfig } from "vite";
import solid from "vite-plugin-solid";

// The shared modules (solid-js, @solidjs/web, @stilla/sdk) are extra entries
// with fixed names, so the import map can point plugin UIs at the very
// modules the shell itself runs.
const vendor: Record<string, string> = {
  "solid-js-v2": "src/vendor/solid-js-v2.ts",
  "solid-web-v2": "src/vendor/solid-web.ts",
  "sdk-v2": "src/vendor/sdk.ts",
};

const backend = process.env.STILLA_URL ?? "http://127.0.0.1:8640";

export default defineConfig({
  plugins: [solid()],
  build: {
    target: "es2022",
    rollupOptions: {
      input: { index: "index.html", ...vendor },
      preserveEntrySignatures: "strict",
      output: {
        entryFileNames: (chunk) =>
          chunk.name in vendor ? `assets/${chunk.name}.js` : "assets/[name]-[hash].js",
      },
    },
  },
  server: {
    // Reachable from the LAN (arch.internal.apiplant.com) when vite serves
    // the shell directly: bind every interface, accept any host.
    host: true,
    allowedHosts: true,
    proxy: Object.fromEntries(
      ["/api", "/p", "/plugins", "/admin", "/git"].map((prefix) => [prefix, { target: backend, changeOrigin: false }]),
    ),
  },
  preview: { host: true, allowedHosts: true },
});
