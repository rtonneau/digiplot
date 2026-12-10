import { defineConfig } from "vitest/config";

export default defineConfig({
  // A fixed build date, so the tests can check the formatted text.
  define: { __BUILD_DATE__: JSON.stringify("2026-12-10T14:32:05.000Z") },
  test: { environment: "jsdom", include: ["src/**/*.test.ts"] },
});
