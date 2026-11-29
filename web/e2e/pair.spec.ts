// Pairing: without a cookie the page says how to pair and the service refuses its requests; the
// link in the Mac app's QR code pairs the browser, and the cookie is kept for the projects after.

import { expect, test } from "@playwright/test";
import { PAIRED } from "./playwright.config.ts";
import { pair } from "./helpers.ts";

test("an unpaired browser is told to pair, then pairs with the QR code's link", async ({ page, request }) => {
  await page.goto("/");
  await expect(page.getByText("这个浏览器还没有和 Janus 配对")).toBeVisible();
  const refused = await page.evaluate(() => fetch("/api/inbox").then((r) => r.status));
  expect(refused).toBe(401);
  await page.goto("/pair/WRONGCODE1");
  await expect(page.locator(".empty")).not.toHaveText("正在配对…");
  await pair(page, request);
  await page.context().storageState({ path: PAIRED });
});
