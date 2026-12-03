// A phone at a LAN or Tailscale address opens the page over plain HTTP, where the browser leaves
// out what only secure contexts have (`crypto.randomUUID` among them): pairing and sending must
// still work there.

import { expect, test } from "@playwright/test";
import { data, pair, service } from "./helpers.ts";

test("over plain HTTP a phone pairs, talks to the lead and answers a decision", async ({ page, request }) => {
  await page.goto("/");
  expect(await page.evaluate(() => window.isSecureContext)).toBe(false);
  await pair(page, request);
  await page.goto(`/runs/${data.goal}`);
  await page.locator("section", { hasText: "负责人" }).locator("textarea").last().fill("从手机发的");
  await page.getByRole("button", { name: "发给负责人" }).click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.goal}`)).events.some((e: any) => e.type === "user.message" && e.data?.text === "从手机发的"))
    .toBe(true);

  // A decision with options: nothing to send until something is given; the option picked is the
  // answer and the text beside it its note.
  await page.goto(`/runs/${data.picked}`);
  const card = page.locator("section.request").first();
  const submit = card.getByRole("button", { name: "提交回答" });
  await expect(submit).toBeDisabled();
  await card.getByRole("button", { name: "2.0" }).click();
  await card.locator("textarea").fill("从手机选的");
  await submit.click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.picked}`)).events.find((e: any) => e.type === "question.answered")?.data)
    .toMatchObject({ answer: "2.0", note: "从手机选的" });
});
