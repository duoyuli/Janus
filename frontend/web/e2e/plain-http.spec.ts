// A phone at a LAN or Tailscale address opens the page over plain HTTP, where the browser leaves
// out what only secure contexts have (`crypto.randomUUID` among them): pairing and sending must
// still work there.

import { expect, test } from "@playwright/test";
import { data, pair, service } from "./helpers.ts";

test("over plain HTTP a phone pairs and talks to the lead", async ({ page, request }) => {
  await page.goto("/");
  expect(await page.evaluate(() => window.isSecureContext)).toBe(false);
  await pair(page, request);
  await page.goto(`/runs/${data.goal}`);
  await page.locator("section", { hasText: "负责人" }).locator("textarea").last().fill("从手机发的");
  await page.getByRole("button", { name: "发给负责人" }).click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.goal}`)).events.some((e: any) => e.type === "user.message" && e.data?.text === "从手机发的"))
    .toBe(true);
});
