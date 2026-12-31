// A published page in the frame Janus serves around it, opened at the address the Mac app opens in
// the browser. The person comments on an element and on
// some words, fills in the page's form, writes a comment on the whole page, and sends it all; the agent
// gets one message saying where each comment is. What the page keeps with janus.save is there after
// a reload, and so are the comments not yet sent.

import { expect, test, type Page } from "@playwright/test";
import { comeBack, data, publish, service, settled, shot } from "./helpers.ts";

type Frame = {
  commenting: boolean;
  panel: boolean;
  comments: { n: number; kind: string; text: string; label: string; anchor: { selector: string; quote: string } | null; data: any }[];
  whole: string;
  ready: number;
  status: string;
};

async function frame(page: Page): Promise<Frame> {
  return page.evaluate(() => (window as any).__janusFrame.state());
}

test("comment on a published page, fill its form and send it all to the agent", async ({ page, request }) => {
  const { path } = await service(request, `/api/solos/${data.artifactChat}/artifacts/${data.artifact}/link`);
  expect(path).toMatch(/\/$/);
  await page.goto(path);
  await expect(page).toHaveTitle("季度报告 · v1");
  await expect(page.locator(".title")).toHaveText("季度报告");
  await expect(page.locator("span.version")).toHaveText("v1");
  await expect(page.locator(".version-btn"), "one version: nothing to switch").toBeHidden();
  const inner = page.frameLocator("iframe");
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  await expect(inner.locator("#js")).toHaveText("跑了");

  // What the page keeps lasts across a reload, kept by the frame for the page.
  await inner.locator("#more").click();
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await page.reload();
  await expect(inner.locator("#clicks")).toHaveText("2");

  // Kept before versions had their own, and too much for the browser to hold twice: still there.
  const together = await page.evaluate(() => {
    const own = Object.keys(localStorage).find((k) => k.endsWith(":v1:state"))!;
    const before = own.replace(":v1:", ":");
    const kept = localStorage.getItem(own)! + " ".repeat(3_000_000);
    localStorage.removeItem(own);
    localStorage.setItem(before, kept);
    return before;
  });
  await page.reload();
  await expect(inner.locator("#clicks")).toHaveText("2");
  expect(await page.evaluate((k) => localStorage.getItem(k), together)).toBeNull();

  // Comment mode: a click on the heading is a comment on it, not a click on the page.
  await page.getByRole("button", { name: "评论" }).click();
  await expect(page.locator(".hint")).toBeVisible();
  await inner.locator("#t").click();
  await expect.poll(async () => (await frame(page)).comments.length).toBe(1);
  let f = await frame(page);
  expect(f.panel).toBe(true);
  expect(f.comments[0]?.anchor?.selector).toBe("#t");
  await page.locator("[data-comment]").first().fill("标题再大一点");

  // Words selected on the page: a comment on them.
  await inner.locator("#summary").evaluate((el) => {
    const range = document.createRange();
    range.setStart(el.firstChild!, 5);
    range.setEnd(el.firstChild!, 13);
    const sel = document.getSelection()!;
    sel.removeAllRanges();
    sel.addRange(range);
    el.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
  });
  await expect.poll(async () => (await frame(page)).comments.length).toBe(2);
  f = await frame(page);
  expect(f.comments[1]?.anchor).toMatchObject({ selector: "#summary", quote: "同比增长 12%" });
  await page.locator("[data-comment]").nth(1).fill("这个数字核对一下");
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await frame(page)).commenting).toBe(false);

  // The page's form is handed in to the frame, the page stays where it is.
  await inner.locator("input[name=owner]").fill("王五");
  await inner.locator("select[name=plan]").selectOption("B");
  await inner.getByRole("button", { name: "提交" }).click();
  await expect.poll(async () => (await frame(page)).comments.length).toBe(3);
  f = await frame(page);
  expect(f.comments[2]).toMatchObject({ kind: "form", label: "确认", data: { owner: "王五", plan: "B" } });
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  await page.locator("#janus-whole").fill("整体再简洁些");
  await expect.poll(async () => (await frame(page)).ready).toBe(4);

  // Not sent yet: still there after a reload, numbered on the page.
  await page.reload();
  await expect.poll(async () => (await frame(page)).ready).toBe(4);
  await expect(page.locator(".comment")).toHaveCount(3);
  await expect(page.locator(".where")).toHaveText(["季度报告 v1", "「同比增长 12%」", "表单「确认」"]);
  await expect(page.locator(".comment").nth(2).locator("dd")).toHaveText(["王五", "B"]);
  await shot(page, "artifact-comments");

  await page.getByRole("button", { name: "发给 Agent" }).click();
  await expect(page.locator(".status")).toHaveText(/已发给 Agent/);
  await expect(inner.locator("#sent")).toHaveText("已发送");
  f = await frame(page);
  expect([f.ready, f.comments.length, f.whole]).toEqual([0, 0, ""]);

  const said = (await service(request, `/api/solos/${data.artifactChat}`)).events.filter((e: any) => e.type === "user.message").map((e: any) => e.data?.text ?? "");
  const message = said.find((t: string) => t.includes("的页面上发来")) ?? "";
  expect(message).toContain(`用户在你发布的 Artifact「季度报告」（${data.artifact} v1）的页面上发来 3 条评论和 1 份表单：`);
  expect(message).toContain("评论 1 · 在 `#t` 上\n元素：`<h1 id=\"t\">季度报告 v1</h1>`\n标题再大一点");
  expect(message).toContain("评论 2 · 在 `#summary` 上，选中了「同比增长 12%」");
  expect(message).toContain("评论 3 · 整个页面\n整体再简洁些");
  expect(message).toContain('表单「确认」\n```json\n{\n  "owner": "王五",\n  "plan": "B"\n}\n```');
});

test("switch between the versions of a page, each keeping what was left on it", async ({ page, request }) => {
  const at = data.versions;
  const open = async () => (await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).path as string;
  const first = await open();
  await page.goto(first);
  const inner = page.frameLocator("iframe");
  const button = page.locator(".version-btn");
  const older = page.locator(".older");
  const menu = page.getByRole("menu", { name: "切换版本" });
  const rows = menu.getByRole("menuitem");
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("1");
  await page.getByRole("button", { name: "待发送" }).click();
  await page.locator("#janus-whole").fill("第一版的意见");

  // Published while the page is open: nothing moves; back at the tab, it says so and leads there.
  await publish(request, at, 2);
  await expect(older).toBeHidden();
  await comeBack(page);
  await expect(older).toContainText("正在看 v1，最新的是 v2");
  expect(new URL(page.url()).pathname).toBe(first);
  await expect(page.locator("#janus-whole")).toHaveValue("第一版的意见");
  await shot(page, "versions-came");
  await page.getByRole("link", { name: "看最新版" }).click();
  await expect(page).toHaveTitle("季度报告 · v2");
  await expect(inner.locator("#t")).toHaveText("季度报告 v2");
  await expect(older).toBeHidden();
  expect((await frame(page)).ready, "v1's comment stays with v1").toBe(0);

  // v2 starts from what v1 kept, and from then on they are apart: v1 looked at again and
  // clicked on changes nothing of v2's.
  await expect(inner.locator("#clicks")).toHaveText("1");
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await page.getByRole("button", { name: "待发送" }).click();
  await page.locator("#janus-whole").fill("第二版的意见");
  await page.locator("#janus-whole").blur();

  await publish(request, at, 3);
  await page.goto(await open());
  await expect(page).toHaveTitle("季度报告 · v3");
  await shot(page, "versions-newest-light");
  await button.click();
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0)).toContainText(/v3最新正在看今天 \d\d:\d\d第 3 版/);
  await expect(rows.nth(1)).toContainText(/v2待发送 1今天/);
  await expect(rows.nth(2)).toContainText(/v1待发送 1今天/);
  await shot(page, "versions-list-light");
  await page.emulateMedia({ colorScheme: "dark" });
  await shot(page, "versions-list-dark");
  // A click in the page closes it.
  await inner.locator("#summary").click();
  await expect(menu).toBeHidden();
  await shot(page, "versions-newest-dark");

  // By the keyboard: down to the oldest and there.
  await button.focus();
  await page.keyboard.press("ArrowDown");
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("ArrowDown");
  await expect(rows.nth(1)).toBeFocused();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(page).toHaveTitle("季度报告 · v1");
  await expect(older).toContainText("正在看 v1，最新的是 v3");
  await expect(page.locator("#janus-whole")).toHaveValue("第一版的意见");
  await expect(inner.locator("#clicks")).toHaveText("1");
  await shot(page, "versions-old-dark");
  await page.emulateMedia({ colorScheme: "light" });
  await shot(page, "versions-old-light");
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("3");

  // The page's own script knows its version's address alone: what the frame knows it cannot read.
  const got = await inner.locator("#t").evaluate(async () => {
    const read = (path: string) => fetch(path).then((r) => r.text(), () => "refused");
    return [await read("./"), await read(".versions"), (await read("site.css")).slice(0, 2)];
  });
  expect(got).toEqual(["refused", "refused", "h1"]);

  await page.setViewportSize({ width: 390, height: 760 });
  await button.click();
  const box = (await menu.boundingBox())!;
  expect(box.x >= 0 && box.x + box.width <= 390, "the list fits a narrow window").toBe(true);
  await shot(page, "versions-list-narrow");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await expect(page).toHaveTitle("季度报告 · v2");
  await expect(inner.locator("#clicks"), "v2's as it was").toHaveText("2");
  await expect(page.locator("#janus-whole")).toHaveValue("第二版的意见");
  await page.setViewportSize({ width: 1280, height: 820 });

  // Sent from an old version: the agent is told which, and that it is not the newest.
  await page.getByRole("button", { name: "发给 Agent" }).click();
  await expect(page.locator(".status")).toHaveText(/已发给 Agent/);
  const said = (await service(request, `/api/solos/${at.chat}`)).events.filter((e: any) => e.type === "user.message").map((e: any) => e.data?.text ?? "");
  expect(said.find((t: string) => t.includes("第二版的意见"))).toContain(`（${at.artifact} v2，最新的是 v3）的页面上发来 1 条评论`);
});

test("copy a link for another device, and look at the page there", async ({ page, request, browser, baseURL }) => {
  const at = data.devices;
  await publish(request, at, 2);
  const path = (await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).path as string;
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto(path);
  const open = page.getByRole("button", { name: "在别的设备上打开" });
  const box = page.getByRole("dialog", { name: "在别的设备上打开" });
  await open.click();
  // This Mac's own networks, whichever it is on: a link each, or why there is none.
  await expect(box.locator(".links-about")).toHaveText(/用浏览器打开对应的链接就能看|没有连上网络/);
  await page.keyboard.press("Escape");
  await expect(box).toBeHidden();
  await expect(open).toBeFocused();

  const links = [["局域网", "192.168.1.23"], ["Tailscale", "my-mac.tail1a2b3.ts.net"]].map(([network, host]) => ({ network, host, url: `http://${host}:7878${path}` }));
  await page.route("**/.devices", (r) => r.fulfill({ json: { about: "打开链接就能看。", list: links } }));
  await open.click();
  await expect(box.locator(".link")).toHaveCount(2);
  await expect(box.locator(".link").nth(1)).toContainText("Tailscalemy-mac.tail1a2b3.ts.net");
  await box.getByRole("button", { name: "复制链接 Tailscale" }).click();
  await expect(box.locator(".link-copy")).toHaveText(["复制链接", "已复制"]);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(links[1]!.url);
  await settled(page);
  await page.frameLocator("iframe").locator("#summary").click();
  await expect(box).toBeHidden();

  // A phone, on the listener for other devices, which the test keeps on this Mac.
  const there = new URL(baseURL!);
  there.hostname = "[::1]";
  const phone = await browser.newContext({ viewport: { width: 390, height: 760 }, isMobile: true, hasTouch: true, locale: "zh-CN" });
  const seen = await phone.newPage();
  await seen.goto(new URL(path, there).href);
  await expect(seen).toHaveTitle("季度报告 · v2");
  const inner = seen.frameLocator("iframe");
  await expect(inner.locator("#t")).toHaveText("季度报告 v2");
  await expect(seen.locator(".view-only")).toHaveText("这里只能看。要评论，在装着 Janus 的 Mac 上打开这一页。");
  await expect(seen.getByRole("button"), "nothing to comment or pass on with").toHaveCount(1);
  await shot(seen, "phone-newest");
  await inner.locator("#more").tap();
  await expect(inner.locator("#clicks")).toHaveText("1");
  await inner.locator("form button").tap();
  await expect(seen.locator(".view-only")).toHaveText("表单没有发出去。要填写，在装着 Janus 的 Mac 上打开这一页。");
  await expect(seen.locator(".panel")).toBeHidden();
  await seen.locator(".version-btn").tap();
  await settled(seen);
  await shot(seen, "phone-list");
  await seen.getByRole("menuitem").nth(1).tap();
  await expect(seen).toHaveTitle("季度报告 · v1");
  await expect(seen.locator(".older")).toContainText("正在看 v1，最新的是 v2");
  await shot(seen, "phone-old");
  const refused = await seen.evaluate(async () => (await fetch(location.pathname, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ comments: [{ kind: "comment", text: "手机上写的" }] }) })).status);
  expect(refused, "the frame's own request is refused there").toBe(403);
  await phone.close();
});

test("switch versions in English", async ({ page, request }) => {
  const at = data.english;
  await publish(request, at, 2);
  await page.goto((await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).path);
  await page.locator(".version-btn").click();
  const rows = page.getByRole("menu", { name: "Switch version" }).getByRole("menuitem");
  await expect(rows.nth(0)).toContainText(/v2LatestViewingToday at/);
  await settled(page);
  await rows.nth(1).click();
  await expect(page.locator(".older")).toHaveText("You are viewing v1. The latest is v2View latest");
  await page.goBack();
  await expect(page).toHaveTitle("季度报告 · v2");
  await expect(page.getByRole("menu")).toBeHidden();
  await page.goForward();
  await page.locator(".version-btn").click();
  await shot(page, "versions-list-english");
});

test("answer the unresolved issues of a delivery one by one on the page Janus lists them on", async ({ page, request }) => {
  const { path } = await service(request, `/api/runs/${data.run}/artifacts/${data.issues}/link`);
  await page.goto(path);
  const inner = page.frameLocator("iframe");
  await expect(inner.locator("h1")).toHaveText("没解决的问题");
  const listed = inner.locator("fieldset");
  await expect(listed.first()).toContainText("I1");
  await expect(listed.first()).toContainText("用户要的就是这样");
  await expect(listed.last()).toContainText("T2");
  await shot(page, "issues-light");
  await page.emulateMedia({ colorScheme: "dark" });
  await shot(page, "issues-dark");
  await page.emulateMedia({ colorScheme: "light" });

  // Nothing filled, nothing to hand in; one of them answered is enough.
  const add = inner.locator("button[type=submit]");
  await expect(add).toBeDisabled();
  const first = listed.first();
  const name = (await first.locator("input[type=text]").getAttribute("name")) ?? "";
  expect(name).toMatch(/^I1 ./);
  await first.getByLabel("要改").first().check();
  await first.locator("input[type=text]").fill("写上单位");
  await add.click();
  await expect.poll(async () => (await frame(page)).comments.length).toBe(1);
  expect((await frame(page)).comments[0]).toMatchObject({ kind: "form", data: { [name]: ["要改", "写上单位"] } });
  await expect(page.locator(".comment dd")).toHaveText("要改 · 写上单位");
  await shot(page, "issues-answered");
  await page.getByRole("button", { name: "发给 Agent" }).click();
  await expect(page.locator(".status")).toHaveText(/已发给 Agent/);
  await expect(add).toBeDisabled();

  const said = (await service(request, `/api/runs/${data.run}`)).events.filter((e: any) => e.type === "user.message").map((e: any) => e.data?.text ?? "");
  const message = said.find((t: string) => t.includes("写上单位")) ?? "";
  expect(message).toContain("用户在 Janus 列的「没解决的问题」");
  expect(message).toContain(name);
  expect(message).toContain("要改");
});

test("a published page draws with the libraries that come with Janus, and no network", async ({ page, request }) => {
  const { path } = await service(request, `/api/solos/${data.artifactChat}/artifacts/${data.artifact}/link`);
  const outside: string[] = [];
  await page.route(/./, (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === "127.0.0.1" || url.protocol === "data:") return route.continue();
    outside.push(url.href);
    return route.abort();
  });
  await page.goto(path);
  const chart = page.frameLocator("iframe").locator("#chart");
  await expect(chart).toBeVisible();
  // Something is drawn on it, in the page's own series color.
  await expect
    .poll(() => chart.evaluate((el) => {
      const canvas = el as HTMLCanvasElement;
      const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
      return new Set(new Uint32Array(data.buffer)).size;
    }))
    .toBeGreaterThan(3);
  expect(outside).toEqual([]);
});
