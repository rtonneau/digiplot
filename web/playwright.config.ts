import { defineConfig, devices } from "@playwright/test";

// The e2e runs against the Vite dev server: the test hook (window.__digiplot) exists only in
// non-production builds.
export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  reporter: "list",
  use: { baseURL: "http://localhost:5173" },
  webServer: {
    command: "npx vite --port 5173 --strictPort",
    url: "http://localhost:5173",
    reuseExistingServer: false,
    timeout: 60_000,
  },
  projects: [
    { name: "chromium", testIgnore: /autotrace-perf/, use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", testIgnore: /autotrace-perf/, use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", testIgnore: /autotrace-perf/, use: { ...devices["Desktop Safari"] } },
    // The timing runs alone, after the others: it compares with a native time taken on an idle
    // machine, so parallel browsers would only add noise.
    {
      name: "perf",
      testMatch: /autotrace-perf/,
      dependencies: ["chromium", "firefox", "webkit"],
      use: { ...devices["Desktop Chrome"] },
    },
  ],
});
