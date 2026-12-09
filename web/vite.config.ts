import { defineConfig } from "vite";

// `npm run build` expects web/pkg (bash scripts/build-wasm.sh) and writes web/dist.
export default defineConfig({
  build: { outDir: "dist", target: "es2022" },
  server: { port: 5173, strictPort: true },
});
