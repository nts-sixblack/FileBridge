import { defineConfig } from "@playwright/test";
export default defineConfig({
  testMatch: "**/*.pw.ts",
  testDir: "./tests/ui",
  outputDir: "target/browser-tests",
  use: {
    baseURL: "http://localhost:1420",
    channel: process.env.BROWSER_CHANNEL || undefined,
    viewport: { width: 620, height: 510 },
  },
  webServer: {
    command: "npm run dev",
    url: "http://localhost:1420",
    reuseExistingServer: false,
  },
});
