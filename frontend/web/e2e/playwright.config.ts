// The web client's end-to-end tests, run by web.py (beside it) against a server it started
// (docs/operations/20261206-e2e_tests.md#web_e2e). The Chrome installed on this Mac drives them;
// nothing is downloaded. Results and pictures go to the run's report directory, never the repository.
//
// The projects run one after another on one server: `pair` pairs Chrome the way a phone does and
// keeps its cookie, the phone reads and answers, the desktop looks, `artifact` uses a published page in
// the frame Janus serves around it, and `plain-http` opens the same
// server under a name Chrome does not count as secure, as a phone on the local network or
// Tailscale sees it, and pairs there itself.

import { defineConfig, devices } from "@playwright/test";
import { tmpdir } from "node:os";
import { join } from "node:path";

const report = process.env.JANUS_WEB_REPORT ?? join(tmpdir(), "janus-web-e2e");
/** The paired browser's cookie, written by `pair` for the projects after it. */
export const PAIRED = join(report, "paired.json");
const PLAIN_HOST = "janus.test";
const phone = { ...devices["iPhone 13"], channel: "chrome", defaultBrowserType: "chromium" as const, viewport: { width: 390, height: 844 } };

export default defineConfig({
  testDir: ".",
  outputDir: join(report, "results"),
  reporter: [["list"], ["html", { outputFolder: join(report, "playwright"), open: "never" }]],
  workers: 1,
  fullyParallel: false,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  use: { baseURL: process.env.JANUS_WEB_URL, channel: "chrome", locale: "zh-CN", trace: "retain-on-failure" },
  projects: [
    { name: "pair", testMatch: /\/pair\.spec\.ts$/, use: { viewport: { width: 1280, height: 820 } } },
    { name: "phone", testMatch: /\/phone\.spec\.ts$/, dependencies: ["pair"], use: { ...phone, storageState: PAIRED } },
    { name: "desktop", testMatch: /\/desktop\.spec\.ts$/, dependencies: ["phone"], use: { viewport: { width: 1280, height: 820 }, storageState: PAIRED } },
    // A published page in its frame, as the Mac app opens it in the browser: no pairing, the address is the key.
    { name: "artifact", testMatch: /\/artifact\.spec\.ts$/, dependencies: ["desktop"], use: { viewport: { width: 1280, height: 820 } } },
    {
      name: "plain-http",
      testMatch: /\/plain-http\.spec\.ts$/,
      dependencies: ["artifact"],
      use: {
        ...phone,
        baseURL: process.env.JANUS_WEB_URL?.replace("127.0.0.1", PLAIN_HOST),
        launchOptions: { args: [`--host-resolver-rules=MAP ${PLAIN_HOST} 127.0.0.1`] },
      },
    },
  ],
});
