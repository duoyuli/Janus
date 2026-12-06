// The web version's pictures in the README, taken at a phone's width by frontend/macos/e2e/screenshots.py
// on the demonstration data it staged (docs/operations/20261206-e2e_tests.md#screenshots). The Chrome
// installed on this Mac draws them; nothing is downloaded.
//
// Usage: JANUS_WEB_TOKEN=<local token> node e2e/screenshots.ts <service URL> <lang zh|en> <run id> <out dir>
// Writes web-inbox-<lang>-<light|dark>.png and web-run-<lang>-<light|dark>.png into the out dir.

import { chromium, type Page } from "@playwright/test";
import { join } from "node:path";

const [url, lang, run, out] = process.argv.slice(2);
if (!url || !lang || !run || !out) throw new Error("usage: node e2e/screenshots.ts <url> <zh|en> <run id> <out dir>");

/** Wait until the page has drawn `name` with something in it (its list, or `field` of it), then a
 * moment for its fonts and layout. */
async function shown(page: Page, name: string, field?: string) {
  await page.waitForFunction(
    ([n, f]) => {
      const d = (window.__janus?.state().pages as Record<string, any> | undefined)?.[n!];
      const list = f ? d?.[f] : d;
      return Array.isArray(list) && list.length > 0;
    },
    [name, field],
    { timeout: 30_000 },
  );
  await page.waitForTimeout(800);
}

const browser = await chromium.launch({ channel: "chrome" });
try {
  const context = await browser.newContext({
    baseURL: url,
    locale: lang === "en" ? "en-US" : "zh-CN",
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 2,
    isMobile: true,
    hasTouch: true,
  });
  // Paired as a phone is, through the link of the Mac app's QR code. The code is asked for as the
  // Mac app asks: no `Origin`, and the local token screenshots.py read from Janus home.
  const asApp = { "content-type": "application/json", authorization: `Bearer ${process.env.JANUS_WEB_TOKEN}` };
  const { code } = await (await fetch(`${url}/api/devices/pairing`, { method: "POST", headers: asApp, body: "{}" })).json();
  const page = await context.newPage();
  await page.goto(`/pair/${code}`);
  await page.waitForURL(/\/$/);
  for (const look of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: look });
    await page.goto("/");
    await shown(page, "inbox");
    await page.screenshot({ path: join(out, `web-inbox-${lang}-${look}.png`) });
    await page.goto(`/runs/${encodeURIComponent(run)}`);
    await shown(page, "run", "cards");
    await page.screenshot({ path: join(out, `web-run-${lang}-${look}.png`) });
  }
} finally {
  await browser.close();
}
