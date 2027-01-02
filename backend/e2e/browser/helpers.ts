// What the browser tests share: the chat and the run browser.py made, the service read as the Mac app reads
// it, and pictures.

import { expect, type APIRequestContext, type FrameLocator, type Page } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { join } from "node:path";

export type Published = { chat: string; artifact: string };

export const data = JSON.parse(process.env.JANUS_BROWSER_DATA ?? "{}") as {
  /** The chat whose page is commented on, and the one whose agent answers there. */
  comments: Published;
  answers: Published;
  /** The chats that publish more versions, one in Chinese and one in English. */
  versions: Published;
  english: Published;
  /** The one whose page is opened on another device. */
  devices: Published;
  /** The one that publishes the pages a test writes (`publishPage`). */
  pages: Published;
  /** Where the stand-in agents of those chats look for what a test tells them. */
  fake: string;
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

/** The address of the page's newest version, as the app opens it. */
export async function linkOf(request: APIRequestContext, at: Published): Promise<string> {
  return (await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).path;
}

/** What the agent of chat `at` was sent. */
export async function told(request: APIRequestContext, at: Published): Promise<string[]> {
  const { events } = await service(request, `/api/solos/${at.chat}`);
  return events.filter((e: any) => e.type === "user.message").map((e: any) => e.data?.text ?? "");
}

/** Lets the agent that holds its turn (`[hold]`) go on. */
export function goOn() {
  writeFileSync(join(data.fake, "chat-go"), "");
}

/** What the frame says of itself (`window.__janusFrame`). */
export async function frame(page: Page): Promise<{ version: number; live: number; commenting: boolean; drawer: boolean; card: number | string | null; threads: any[]; unsent: number; forms: any[]; pins: number[]; scrolled: { x: number; y: number } }> {
  return page.evaluate(() => (window as any).__janusFrame.state());
}

/** Opens a page's frame and waits until it was told of the comments; the page inside it. */
export async function openPage(page: Page, path: string): Promise<FrameLocator> {
  await page.goto(path);
  await expect.poll(async () => (await frame(page)).live).toBeGreaterThan(0);
  // The version gone on from stays over the new one, inert, until that is there.
  const inner = page.frameLocator("iframe:not([inert])");
  await reached(page, inner);
  return inner;
}

/** Waits until the pointer reaches the page `inner`. It is a process of its own, and its scripts run before it is
 * first drawn: until then Chrome gives a click there to the frame around it. A person clicks what they see. */
export async function reached(page: Page, inner: FrameLocator) {
  let x = 0;
  await expect
    .poll(async () => {
      await page.mouse.move(2 + (x ^= 1), 2);
      // By its name: in a page without a doctype `:hover` alone is true of links only.
      return inner.locator("html").evaluate((e) => e.matches("html:hover"));
    })
    .toBe(true);
}

/** Has the agent of chat `data.pages` publish `html` as the next version of its artifact, and gives that. */
export async function publishPage(request: APIRequestContext, html: string): Promise<number> {
  writeFileSync(join(data.fake, "page.html"), html);
  const version = Number((await linkOf(request, data.pages)).split(`/${data.pages.artifact}/`)[1]!.split("/")[0]) + 1;
  await publish(request, data.pages, version, "[page] ");
  return version;
}

/** Has the agent of chat `at` publish the next version of its artifact, `version`. */
export async function publish(request: APIRequestContext, at: Published, version: number, what = "") {
  const headers = { authorization: `Bearer ${process.env.JANUS_BROWSER_TOKEN}` };
  const said = { type: "message", member: "lead", text: `[artifact] ${what}改出第 ${version} 版` };
  const res = await request.post(`/api/solos/${at.chat}/actions`, { headers, data: said });
  expect(res.ok(), `${res.status()} ${await res.text()}`).toBeTruthy();
  await expect
    .poll(() => linkOf(request, at))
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
