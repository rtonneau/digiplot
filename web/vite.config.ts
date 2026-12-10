import { defineConfig } from "vite";

// `npm run build` expects web/pkg (bash scripts/build-wasm.sh) and writes web/dist.
export default defineConfig({
  build: { outDir: "dist", target: "es2022" },
  // The Auto-trace worker is an ES module that imports the binding.
  worker: { format: "es" },
  // The Toolbar imports the shared icons of ../assets/icons (outside the web root).
  server: { port: 5173, strictPort: true, fs: { allow: [".."] } },
});
