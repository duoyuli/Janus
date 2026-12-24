// The tests of what Janus serves to the browser on this Mac, run by browser.py (beside it) against
// a server it started (docs/operations/20261206-e2e_tests.md#browser_e2e). JANUS_BROWSER_CHROME is the
// browser of the virtual machine they run in; without it, the Chrome installed on this Mac. Results and pictures go to the run's report directory,
// never the repository.

import { defineConfig } from "@playwright/test";
import { tmpdir } from "node:os";
import { join } from "node:path";

const report = process.env.JANUS_BROWSER_REPORT ?? join(tmpdir(), "janus-browser-e2e");

export default defineConfig({
  testDir: ".",
  outputDir: join(report, "results"),
  reporter: [["list"], ["html", { outputFolder: join(report, "playwright"), open: "never" }]],
  workers: 1,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: process.env.JANUS_BROWSER_URL,
    ...(process.env.JANUS_BROWSER_CHROME ? { launchOptions: { executablePath: process.env.JANUS_BROWSER_CHROME } } : { channel: "chrome" }),
    locale: "zh-CN",
    trace: "retain-on-failure",
    viewport: { width: 1280, height: 820 },
  },
});
