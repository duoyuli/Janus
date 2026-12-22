// A published page in the frame Janus serves around it (docs/domains/20261209-artifacts.md#page_frame),
// opened at the address the Mac app opens in the browser. The person comments on an element and on
// some words, fills in the page's form, writes a comment on the whole page, and sends it all; the agent
// gets one message saying where each comment is. What the page keeps with janus.save is there after
// a reload, and so are the comments not yet sent.

import { expect, test, type Page } from "@playwright/test";
import { data, service, shot } from "./helpers.ts";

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
  const { path } = await service(request, `/api/solos/${data.artifactChat}/artifacts/${data.artifact}/1/link`);
  expect(path).toMatch(/\/$/);
  await page.goto(path);
  await expect(page).toHaveTitle("季度报告 · v1");
  await expect(page.locator(".title")).toHaveText("季度报告");
  const inner = page.frameLocator("iframe");
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  await expect(inner.locator("#js")).toHaveText("跑了");

  // What the page keeps lasts across a reload, kept by the frame for the page.
  await inner.locator("#more").click();
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await page.reload();
  await expect(inner.locator("#clicks")).toHaveText("2");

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

test("answer the unresolved issues of a delivery one by one on the page Janus lists them on", async ({ page, request }) => {
  const { path } = await service(request, `/api/runs/${data.run}/artifacts/${data.issues}/1/link`);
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
