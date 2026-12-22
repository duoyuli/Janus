// What the browser tests share: the chat and the run browser.py made, the service read as the Mac app reads
// it, and pictures.

import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { join } from "node:path";

export const data = JSON.parse(process.env.JANUS_BROWSER_DATA ?? "{}") as {
  artifactChat: string;
  artifact: string;
  run: string;
  issues: string;
};
const shots = join(process.env.JANUS_BROWSER_REPORT ?? "/tmp", "shots");

/** What the service answers, asked as the Mac app asks: Playwright's own requests carry no
 * `Origin`, and these carry the local token browser.py read from Janus home. */
export async function service(request: APIRequestContext, path: string): Promise<any> {
  const headers = { authorization: `Bearer ${process.env.JANUS_BROWSER_TOKEN}` };
  const res = await request.get(path, { headers });
  expect(res.ok(), `${path}: ${res.status()} ${await res.text()}`).toBeTruthy();
  return res.json();
}

export async function shot(page: Page, name: string) {
  await page.screenshot({ path: join(shots, `${name}.png`), fullPage: true });
}
