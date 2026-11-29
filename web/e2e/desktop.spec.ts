// The same pages in a wide window: one column, nothing wider than the window.

import { expect, test } from "@playwright/test";
import { data, drawn, fits, shot } from "./helpers.ts";

for (const [name, path] of [["inbox", "/"], ["tasks", "/tasks"], ["run", `/runs/${data.goal}`]] as const) {
  test(`${name} in a wide window`, async ({ page }, info) => {
    await page.goto(path);
    await expect.poll(async () => (await drawn(page)).pages[name]).toBeTruthy();
    await fits(page);
    await shot(page, info, name);
  });
}
