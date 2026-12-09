import { defineConfig, devices } from "@playwright/test";

// Smoke check of the production build (web/dist), served by `vite preview`: the dev-only test
// hook (window.__digiplot) is absent here, so the page is driven through the UI alone.
export default defineConfig({
  testDir: "e2e-prod",
  reporter: "list",
  retries: process.env.CI ? 1 : 0,
  use: { baseURL: "http://localhost:4173" },
  webServer: {
    command: "npx vite preview --port 4173 --strictPort",
    url: "http://localhost:4173",
    reuseExistingServer: false,
    timeout: 60_000,
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
});
