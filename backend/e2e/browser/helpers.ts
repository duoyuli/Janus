// What the browser tests share: the chat and the run browser.py made, the service read as the Mac app reads
// it, and pictures.

import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { join } from "node:path";

type Published = { chat: string; artifact: string };

export const data = JSON.parse(process.env.JANUS_BROWSER_DATA ?? "{}") as {
  artifactChat: string;
  artifact: string;
  /** The chats that publish more versions, one in Chinese and one in English. */
  versions: Published;
  english: Published;
  /** The one whose page is opened on another device. */
  devices: Published;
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

/** Has the agent of chat `at` publish the next version of its artifact, `version`. */
export async function publish(request: APIRequestContext, at: Published, version: number) {
  const headers = { authorization: `Bearer ${process.env.JANUS_BROWSER_TOKEN}` };
  const said = { type: "message", member: "lead", text: `[artifact] 改出第 ${version} 版` };
  const res = await request.post(`/api/solos/${at.chat}/actions`, { headers, data: said });
  expect(res.ok(), `${res.status()} ${await res.text()}`).toBeTruthy();
  await expect
    .poll(async () => (await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).path)
    .toContain(`/${at.artifact}/${version}/`);
}

/** Leaves the page's tab for another one and comes back to it, as `document.hidden` and its event
 * say it: Chrome under test shows every page at once, so a real other tab hides nothing. */
export async function comeBack(page: Page) {
  await page.evaluate(() => {
    const hide = (hidden: boolean) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      document.dispatchEvent(new Event("visibilitychange"));
    };
    hide(true);
    hide(false);
  });
}

/** What was just drawn over the page is where Chrome sends a click: the page is a process of its own,
 * and gets a click made within a frame or two of a menu opening above it. */
export async function settled(page: Page) {
  await page.waitForTimeout(150);
}

export async function shot(page: Page, name: string) {
  await page.screenshot({ path: join(shots, `${name}.png`), fullPage: true });
}
