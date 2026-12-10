import { defineConfig } from "vite";

// `npm run build` expects web/pkg (bash scripts/build-wasm.sh) and writes web/dist.
export default defineConfig({
  // The build date (UTC) shown in About and on the Start page: set when the build or dev server starts.
  define: { __BUILD_DATE__: JSON.stringify(new Date().toISOString()) },
  build: { outDir: "dist", target: "es2022" },
  // The Auto-trace worker is an ES module that imports the binding.
  worker: { format: "es" },
  // The Toolbar imports the shared icons of ../assets/icons (outside the web root).
  server: { port: 5173, strictPort: true, fs: { allow: [".."] } },
});
