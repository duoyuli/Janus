// The tests of what Janus serves to the browser on this Mac, run by browser.py (beside it) against
// a server it started (docs/operations/20261206-e2e_tests.md#browser_e2e). The Chrome installed on this
// Mac drives them; nothing is downloaded. Results and pictures go to the run's report directory,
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
    channel: "chrome",
    locale: "zh-CN",
    trace: "retain-on-failure",
    viewport: { width: 1280, height: 820 },
  },
});
