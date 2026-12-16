// What the web client's end-to-end tests share: the runs web.py made, the page's drawn state,
// the service read as the Mac app reads it, pairing, and pictures.

import { expect, type APIRequestContext, type Page, type TestInfo } from "@playwright/test";
import { join } from "node:path";

export const data = JSON.parse(process.env.JANUS_WEB_DATA ?? "{}") as {
  asked: string;
  later: string;
  picked: string;
  delivered: string;
  goal: string;
  newTeam: string;
  artifactChat: string;
  artifact: string;
  batch: [string, string];
};
const shots = join(process.env.JANUS_WEB_REPORT ?? "/tmp", "shots");

export type Drawn = { route: { page: string }; connected: boolean; zone?: string; pages: Record<string, any> };

export async function drawn(page: Page): Promise<Drawn> {
  return page.evaluate(() => window.__janus!.state() as unknown as Drawn);
}

/** What the service answers, asked as the Mac app asks: Playwright's own requests carry no
 * `Origin`, and these carry the local token web.py read from Janus home. */
export async function service(request: APIRequestContext, path: string, body?: unknown): Promise<any> {
  // The service's own address: a test project may open the page under another name.
  const url = `${process.env.JANUS_WEB_URL}${path}`;
  const headers = { authorization: `Bearer ${process.env.JANUS_WEB_TOKEN}` };
  const res = body === undefined ? await request.get(url, { headers }) : await request.post(url, { data: body, headers });
  expect(res.ok(), `${path}: ${res.status()} ${await res.text()}`).toBeTruthy();
  return res.json();
}

/** Pair this page's browser with a code taken as the Mac app takes it, through the page a QR code opens. */
export async function pair(page: Page, request: APIRequestContext) {
  const { code } = await service(request, "/api/devices/pairing", {});
  await page.goto(`/pair/${code}`);
  await expect(page).toHaveURL(/\/$/);
  await expect.poll(async () => (await drawn(page)).connected).toBe(true);
}

/** Nothing on the page is wider than the window. */
export async function fits(page: Page) {
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(wide, "the page scrolls sideways").toBeLessThanOrEqual(0);
}

export async function shot(page: Page, info: TestInfo, name: string) {
  await page.screenshot({ path: join(shots, `${name}-${info.project.name}.png`), fullPage: true });
}
