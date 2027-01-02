// A published page in the frame Janus serves around it, opened at the address the app opens in the browser:
// what the person writes on it, what the agent gets of it and answers there, the versions, the looks into them,
// and what the page's own scripts, another site and another device cannot do.

import { expect, test, type Locator, type Page } from "@playwright/test";
import { copyFileSync, readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { comeBack, data, frame, goOn, linkOf, openPage, publish, publishPage, reached, service, settled, shot, told } from "./helpers.ts";

const tool = (page: Page, name: string) => page.getByRole("toolbar").getByRole("button", { name });
const drawer = (page: Page) => page.getByRole("complementary", { name: "评论" });
// One that was closed stays a moment, inert, while it fades.
const card = (page: Page) => page.locator('[role=dialog][aria-label="添加评论"]:not([inert])');
const more = async (page: Page, name: string) => {
  await tool(page, "更多").click();
  await settled(page);
  await page.getByRole("menuitem", { name }).click();
};

test("comment on spots, an area and the whole of a page, fill its form and send it all to the agent", async ({ page, request, browser }) => {
  const at = data.comments;
  const path = await linkOf(request, at);
  const inner = await openPage(page, path);
  await expect(page).toHaveTitle("季度报告 · v1");
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  await expect(inner.locator("#js")).toHaveText("跑了");
  const [window, held] = [page.viewportSize()!, (await page.locator("iframe:not([inert])").boundingBox())!];
  expect([held.x, held.y, held.width, held.height], "the page fills the window").toEqual([0, 0, window.width, window.height]);
  await expect(tool(page, "版本"), "one version: nothing to switch").toHaveCount(0);

  // What the page keeps lasts across a reload, kept by the frame for the page.
  await inner.locator("#more").click();
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await page.reload();
  await expect(inner.locator("#clicks")).toHaveText("2");

  // Kept before versions had their own, and too much for the browser to hold twice: still there. And what was
  // written before comments were kept on the server, and not sent, goes there.
  const together = await page.evaluate(() => {
    const own = Object.keys(localStorage).find((k) => k.endsWith(":v1:state"))!;
    const before = own.replace(":v1:", ":");
    const kept = localStorage.getItem(own)! + " ".repeat(3_000_000);
    localStorage.removeItem(own);
    localStorage.setItem(before, kept);
    localStorage.setItem(own.replace(":state", ":comments"), JSON.stringify({ comments: [{ id: 1, kind: "comment", text: "以前写的", anchor: { selector: "#summary", quote: "同比增长 12%", html: "", label: "" } }], whole: "" }));
    return before;
  });
  await page.reload();
  await expect(inner.locator("#clicks")).toHaveText("2");
  expect(await page.evaluate((k) => localStorage.getItem(k), together)).toBeNull();
  await expect.poll(async () => (await frame(page)).threads.map((t) => t.entries[0].text)).toEqual(["以前写的"]);
  await tool(page, "评论").last().click();
  await drawer(page).locator(".item").click();
  await card(page).getByRole("button", { name: "删除" }).click();
  await card(page).getByRole("button", { name: "确定删除？" }).click();
  await expect.poll(async () => (await frame(page)).threads.length).toBe(0);
  await expect(card(page)).toBeHidden();

  // Comment mode: a click on the heading is a comment on it, not a click on the page.
  await tool(page, "添加评论").click();
  await expect(page.locator(".toast")).toContainText("点一处，或拖出一块区域写评论");
  await inner.locator("#more").hover();
  await expect(page.locator(".hover")).toBeVisible();
  await shot(page, "comment-mode");
  await inner.locator("#t").click({ position: { x: 60, y: 10 } });
  await expect(card(page).locator(".where")).toHaveText("季度报告 v1");
  await expect(card(page).getByRole("button", { name: "评论", exact: true }), "nothing to keep yet").toBeDisabled();
  await card(page).getByRole("textbox").fill("标题再大一点");
  await shot(page, "comment-write");
  await card(page).getByRole("button", { name: "评论", exact: true }).click();
  await expect(page.locator(".pin")).toHaveText(["2"]);

  // An area dragged out.
  const spot = (await inner.locator("#summary").boundingBox())!;
  await page.mouse.move(spot.x + 40, spot.y + 2);
  await page.mouse.down();
  await page.mouse.move(spot.x + 120, spot.y + 8);
  await page.mouse.move(spot.x + 200, spot.y + 15);
  await expect(page.locator(".dragbox")).toBeVisible();
  await shot(page, "comment-area");
  await page.mouse.up();
  await expect(card(page).locator(".where")).toContainText("框出的区域");
  await card(page).getByRole("textbox").fill("这个数字核对一下");
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect.poll(async () => (await frame(page)).pins.sort()).toEqual([2, 3]);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await frame(page)).commenting).toBe(false);

  // Words selected before are what the next comment is on.
  await inner.locator("#summary").evaluate((el) => {
    const range = document.createRange();
    range.setStart(el.firstChild!, 5);
    range.setEnd(el.firstChild!, 13);
    document.getSelection()!.removeAllRanges();
    document.getSelection()!.addRange(range);
  });
  await tool(page, "添加评论").click();
  await expect(card(page).locator(".quote")).toHaveText("同比增长 12%");
  await page.keyboard.press("Escape");
  await expect(card(page)).toBeHidden();
  await page.keyboard.press("Escape");

  // The page's form waits in the browser, the page stays where it is. And the whole page.
  await inner.locator("input[name=owner]").fill("王五");
  await inner.locator("select[name=plan]").selectOption("B");
  await inner.getByRole("button", { name: "提交" }).click();
  await expect(drawer(page).locator(".item.form dd")).toHaveText(["王五", "B"]);
  expect((await frame(page)).forms).toEqual([{ label: "确认", data: { owner: "王五", plan: "B" } }]);
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  await drawer(page).getByPlaceholder("评论整个页面").fill("整体再简洁些");
  await drawer(page).getByRole("button", { name: "评论", exact: true }).click();
  await expect(drawer(page).getByRole("button", { name: "（4）" })).toBeVisible();
  await expect(drawer(page).getByRole("tab", { name: "未解决" })).toHaveText("未解决 4");
  await shot(page, "comments-unsent");

  // Another browser has them too, and what is only in this one stays here.
  const other = await (await browser.newContext({ locale: "zh-CN" })).newPage();
  await openPage(other, path);
  await expect.poll(async () => (await frame(other)).threads.length).toBe(3);
  expect((await frame(other)).forms).toEqual([]);
  // Changed there, it is changed here, without being asked for.
  await other.locator(".pin", { hasText: "2" }).click();
  await card(other).locator(".msg").hover();
  await card(other).getByRole("button", { name: "编辑" }).click();
  await card(other).getByRole("textbox", { name: "编辑" }).fill("标题再大一点，用深绿");
  await card(other).getByRole("button", { name: "保存" }).click();
  await expect(drawer(page).locator(".item[data-thread='2'] .first")).toHaveText("标题再大一点，用深绿");
  await other.context().close();

  // By who wrote it, and by its words.
  await drawer(page).getByPlaceholder("搜索评论").fill("数字");
  await expect(drawer(page).locator(".item")).toHaveCount(1);
  await expect(drawer(page).locator(".item .first")).toHaveText("这个数字核对一下");
  await drawer(page).getByPlaceholder("搜索评论").fill("");
  await drawer(page).locator(".chips button").last().click();
  await expect(drawer(page).locator(".empty")).toHaveText("没有符合的评论。");
  await drawer(page).getByRole("button", { name: "所有人" }).click();

  await drawer(page).getByRole("button", { name: "（4）" }).dblclick();
  await expect(page.locator(".toast")).toContainText("已发给");
  await expect(inner.locator("#sent")).toHaveText("已发送");
  await expect.poll(async () => [(await frame(page)).unsent, (await frame(page)).forms.length]).toEqual([0, 0]);
  await expect(drawer(page).locator(".err:not(:empty)")).toHaveCount(0);
  const message = (await told(request, at)).find((t) => t.includes("的页面上发来")) ?? "";
  expect(message).toContain(`用户在你发布的 Artifact「季度报告」（${at.artifact} v1）的页面上发来 3 条评论和 1 份表单：`);
  expect(message).toContain("评论 #2 · 在 `#t` 上，那里写着「季度报告 v1」\n元素：`<h1 id=\"t\">季度报告 v1</h1>`\n标题再大一点，用深绿");
  expect(message).toContain("评论 #3 · 在 `#summary` 里框出的一块");
  expect(message).toContain("评论 #4 · 整个页面\n整体再简洁些");
  expect(message).toContain('表单 #5「确认」\n```json\n{\n  "owner": "王五",\n  "plan": "B"\n}\n```');
  // It said something and answered nothing here: the frame says so, and a comment can go again.
  await expect(drawer(page).locator(".item[data-thread='2'] .note")).toContainText("没有在这里回答");
  await drawer(page).locator(".item[data-thread='2']").click();
  await expect(card(page).getByRole("button", { name: "再发一次" })).toBeVisible();

  // Resolved by the person, and open again.
  await card(page).getByRole("button", { name: "标为已解决" }).click();
  await drawer(page).getByRole("tab", { name: "已解决" }).click();
  await expect(drawer(page).locator(".item")).toHaveCount(1);
  await expect(page.locator(".pin.resolved")).toHaveText("2");
  await shot(page, "comments-resolved");
  await drawer(page).locator(".item").click();
  await card(page).getByRole("button", { name: "重新打开" }).click();
  await expect(drawer(page).getByRole("tab", { name: "已解决" })).toHaveText("已解决 0");
});

test("the agent answers on the page, with a new version, while the person goes on writing", async ({ page, request }) => {
  const at = data.answers;
  const first = await linkOf(request, at);
  let inner = await openPage(page, first);
  await tool(page, "添加评论").click();
  await inner.locator("#t").click({ position: { x: 60, y: 10 } });
  await card(page).getByRole("textbox").fill("[hold] [artifact] [answer] [done] 标题再大一点");
  await card(page).getByRole("button", { name: /^发给/ }).click();
  await expect(page.locator(".pin.working")).toHaveText("1");
  await page.keyboard.press("Escape");
  await page.locator(".pin").click();
  await expect(card(page).locator(".run")).toContainText("正在处理");
  await shot(page, "answer-working");
  // Words being written, and a field of the page half filled in.
  await inner.locator("input[name=owner]").fill("王五");
  await card(page).getByPlaceholder("回复…").fill("再问一句");
  expect((await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).shown, "it is in front of the person: the app opens no second one").toBe(true);
  goOn();
  await expect(page).toHaveTitle("季度报告 · v2");
  await expect(inner.locator("#t")).toHaveText("季度报告 v2");
  expect(new URL(page.url()).pathname).toBe(await linkOf(request, at));
  await expect(inner.locator("input[name=owner]")).toHaveValue("王五");
  await expect(card(page).getByPlaceholder("回复…")).toHaveValue("再问一句");
  await expect(card(page).locator(".msg[data-by=agent] .text")).toHaveText("改好了：#1");
  await expect(page.locator(".pin.resolved")).toHaveText("1");
  await shot(page, "answer-came");
  // Written on: open again, and answered with no new version. What is kept meanwhile comes after that answer, which
  // is not to it, and before its own.
  await card(page).getByPlaceholder("回复…").fill("[hold] [answer] 再问一句");
  await card(page).getByRole("button", { name: /^发给/ }).click();
  await expect(card(page).locator(".run")).toContainText("正在处理");
  await card(page).getByPlaceholder("回复…").fill("[answer] 那就注明示例数据");
  await card(page).getByRole("button", { name: "回复", exact: true }).click();
  const said = ["[hold] [artifact] [answer] [done] 标题再大一点", "改好了：#1", "[hold] [answer] 再问一句"];
  await expect(card(page).locator(".msg .text")).toHaveText([...said, "[answer] 那就注明示例数据"]);
  goOn();
  await expect(card(page).locator(".msg .text")).toHaveText([...said, "收到：#1", "[answer] 那就注明示例数据"]);
  await expect(card(page).locator(".msg").last().locator(".tag")).toHaveText("未发送");
  await shot(page, "answer-before-unsent");
  await card(page).locator(".run").getByRole("button").click();
  await expect(card(page).locator(".msg .text")).toHaveText([...said, "收到：#1", "[answer] 那就注明示例数据", "收到：#1"]);
  await expect(card(page).locator(".run")).toBeHidden();
  expect((await told(request, at)).at(-1)).toContain("评论 #1");
  expect((await frame(page)).version).toBe(2);
  await page.keyboard.press("Escape");

  // One more, written on v2 and kept.
  await tool(page, "评论").last().click();
  await drawer(page).getByPlaceholder("评论整个页面").fill("换个配色");
  await drawer(page).getByRole("button", { name: "评论", exact: true }).click();
  await expect(drawer(page).locator(".item[data-thread='2']")).toContainText("换个配色");

  // An old version stays where it is when a newer one comes, and says so.
  inner = await openPage(page, first);
  await expect(page.locator(".older")).toContainText("正在看 v1，最新的是 v2");
  expect((await service(request, `/api/solos/${at.chat}/artifacts/${at.artifact}/link`)).shown, "nobody has the newest open").toBe(false);
  await publish(request, at, 3);
  await expect(page.locator(".older")).toContainText("正在看 v1，最新的是 v3");
  await expect(inner.locator("#t")).toHaveText("季度报告 v1");
  // A thread of another version opens there.
  await tool(page, "评论").last().click();
  await drawer(page).getByRole("button", { name: "其他版本（1）" }).click();
  await drawer(page).locator(".item[data-thread='2']").click();
  await expect(page).toHaveTitle("季度报告 · v3");
  await expect(card(page).locator(".text")).toHaveText("换个配色");
  await page.goBack();
  await expect(page).toHaveTitle("季度报告 · v1");

  // One that did not come to an end says so, and can be sent again.
  await openPage(page, await linkOf(request, at));
  await tool(page, "评论").last().click();
  await drawer(page).getByPlaceholder("评论整个页面").fill("[fail] 配色再深一点");
  await drawer(page).getByRole("button", { name: /^发给/ }).last().click();
  await expect(drawer(page).locator(".item[data-thread='3'] .note.bad")).toContainText("没处理成");
  await drawer(page).locator(".item[data-thread='3']").click();
  await expect(card(page).getByRole("button", { name: "再发一次" })).toBeEnabled();
  await shot(page, "answer-failed");
});

test("switch between the versions of a page and look into them", async ({ page, request }) => {
  const at = data.versions;
  const first = await linkOf(request, at);
  const inner = await openPage(page, first);
  const button = page.locator(".ver");
  const rows = page.getByRole("menu", { name: "版本" }).getByRole("menuitemradio");
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("1");

  // Published while the page is open: it goes on to it, and starts from what the one before kept. From then on they
  // are apart: v1 looked at again and clicked on changes nothing of v2's.
  await publish(request, at, 2);
  await expect(page).toHaveTitle("季度报告 · v2");
  await expect(page.locator(".toast")).toHaveText("已更新到 v2");
  await expect(inner.locator("#clicks")).toHaveText("1");
  await reached(page, inner);
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("2");
  await publish(request, at, 3);
  await expect(page).toHaveTitle("季度报告 · v3");
  await expect(inner.locator("#t")).toHaveText("季度报告 v3");
  await button.click();
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0)).toContainText(/v3最新第 3 版今天 \d\d:\d\d/);
  await expect(rows.nth(0)).toBeFocused();
  await shot(page, "versions-menu");
  // A click in the page closes it. By the keyboard: down to the oldest and there.
  await settled(page);
  await inner.locator("#summary").click();
  await expect(rows).toHaveCount(0);
  await button.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(page).toHaveTitle("季度报告 · v1");
  await expect(page.locator(".older")).toContainText("正在看 v1，最新的是 v3");
  await shot(page, "versions-old");
  await inner.locator("#more").click();
  await inner.locator("#more").click();
  await expect(inner.locator("#clicks")).toHaveText("3");
  await page.goBack();
  await expect(page).toHaveTitle("季度报告 · v3");
  await expect(inner.locator("#clicks"), "v3 started from v2's").toHaveText("2");
  await page.goForward();
  await page.getByRole("button", { name: "看最新版" }).click();
  await expect(page).toHaveTitle("季度报告 · v3");

  // The source, and what changed.
  const side = page.getByRole("complementary");
  await more(page, "查看源代码");
  await expect(side.getByRole("tab")).toHaveText(["index.html", "site.css"]);
  await expect(side.locator(".src-code")).toContainText('<h1 id="t">季度报告 v3</h1>');
  expect(await side.locator(".src-code").textContent(), "as it was published").not.toContain("window.janus");
  await side.getByRole("tab", { name: "site.css" }).click();
  await expect(side.locator(".src-code")).toHaveText("h1 { color: #11845a }");
  await shot(page, "source");
  await page.keyboard.press("Escape");
  await expect(side).toHaveCount(0);
  await more(page, "对比两个版本");
  await expect(side.locator(".dl.added")).toContainText("季度报告 v3");
  await expect(side.locator(".dl.removed")).toContainText("季度报告 v2");
  await side.getByRole("combobox", { name: "从" }).selectOption("1");
  await expect(side.locator(".dl.removed")).toContainText("季度报告 v1");
  await shot(page, "compare");
  await side.getByRole("combobox", { name: "从" }).selectOption("3");
  await expect(side.locator(".empty")).toHaveText("这两个版本没有不同");
  await page.keyboard.press("Escape");
  await expect(side).toHaveCount(0);

  // Words in the page.
  await more(page, "页面内查找");
  await page.getByRole("searchbox", { name: "页面内查找" }).fill("季度");
  await expect(page.locator(".fcnt")).toHaveText("1 / 2");
  await page.keyboard.press("Enter");
  await expect(page.locator(".fcnt")).toHaveText("2 / 2");
  await shot(page, "find");
  await page.getByRole("searchbox", { name: "页面内查找" }).fill("没有这个");
  await expect(page.locator(".fcnt")).toHaveText("没找到");
  await page.keyboard.press("Escape");

  // Its looks and its width.
  await tool(page, "更多").click();
  for (const width of [1280, 700, 400]) {
    await page.locator(`[data-choice=width] [data-value="${width}"]`).click();
    expect((await page.locator("iframe:not([inert])").boundingBox())!.width).toBe(width);
    await shot(page, `width-${width}`);
  }
  await page.locator('[data-choice=width] [data-value="0"]').click();
  await page.getByRole("button", { name: "深色" }).click();
  await expect.poll(() => inner.locator("html").evaluate((el) => [el.dataset.theme, matchMedia("(prefers-color-scheme: dark)").matches])).toEqual(["dark", true]);
  await shot(page, "dark");
  await page.reload();
  await expect(page.locator("html"), "kept").toHaveAttribute("data-theme", "dark");
  await tool(page, "更多").click();
  await page.getByRole("button", { name: "跟随系统" }).click();
  await expect.poll(() => inner.locator("html").evaluate((el) => el.dataset.theme ?? "")).toBe("");
  await page.keyboard.press("Escape");

  // Kept as files.
  for (const [name, ends] of [["导出 HTML", ".html"], ["导出 ZIP", ".zip"]] as const) {
    const coming = page.waitForEvent("download");
    await more(page, name);
    const file = await coming;
    expect(file.suggestedFilename()).toMatch(new RegExp(`^季度报告.*\\${ends}$`));
    const bytes = readFileSync(await file.path());
    if (ends === ".html") expect(bytes.toString(), "its style is in it").toContain(Buffer.from("h1 { color: #11845a }").toString("base64"));
    else expect(bytes.subarray(0, 2).toString()).toBe("PK");
  }

  // The bar gets out of the way of what lies under it.
  await tool(page, "收起工具条").click();
  expect((await page.locator(".bar").boundingBox())!.width).toBeLessThan(20);
  await shot(page, "bar-away");
  await page.reload();
  await tool(page, "展开工具条").click();
  await expect(tool(page, "更多")).toBeVisible();
});

test("neither the page's scripts nor another site read or write anything of the frame's", async ({ page, request, browser, baseURL }) => {
  const at = data.versions;
  const path = await linkOf(request, at);
  const inner = await openPage(page, path);
  const before = (await frame(page)).threads.length;

  // The page's own script: what the frame knows it cannot read, and what the frame asks for it is refused.
  const got = await inner.locator("#t").evaluate(async () => {
    const read = (path: string, init?: RequestInit) => fetch(path, init).then((r) => r.text(), () => "refused");
    const start = { method: "POST", body: JSON.stringify({ do: "start", text: "页面自己写的", send: true }) };
    let parent = "read";
    try {
      parent = window.parent.document.title;
    } catch {
      parent = "refused";
    }
    return [parent, await read("./"), await read(".versions"), await read(".live"), await read(".source"), await read(".comments", start), await read(".comments", { ...start, headers: { "x-janus-frame": "0".repeat(32), "content-type": "application/json" } }), (await read("site.css")).slice(0, 2)];
  });
  expect(got).toEqual([...Array(7).fill("refused"), "h1"]);
  // Nor does it get the frame to write for it: a spot picked while the person is not commenting is nothing, words
  // in it are not taken, and a form only waits for the person.
  await inner.locator("#t").evaluate(() => {
    const say = (m: object) => window.parent.postMessage({ janus: 1, ...m }, "*");
    say({ type: "pick", anchor: { path: "#t", label: "x", quote: "", html: "", x: 0, y: 0 }, text: "页面自己写的", at: { x: 1, y: 1 } });
    say({ type: "constructor" });
    say({ type: "send" });
    say({ type: "form", label: "页面交的", data: { a: 1 } });
  });
  await expect.poll(async () => (await frame(page)).forms.length).toBe(1);
  await expect(card(page)).toHaveCount(0);
  await drawer(page).getByRole("button", { name: "不要了" }).click();
  // Nor a frame within the page: only the page itself is heard.
  await inner.locator("body").evaluate(async (body) => {
    const child = document.createElement("iframe");
    child.srcdoc = `<script>top.postMessage({ janus: 1, type: "form", label: "里面的", data: 1 }, "*")</script>`;
    const loaded = new Promise((done) => (child.onload = done));
    body.append(child);
    await loaded;
  });
  // The page is told where the comments are, never what they say.
  await drawer(page).getByPlaceholder("评论整个页面").fill("只有用户看得到");
  await inner.locator("body").evaluate(() => {
    (window as any).heard = [];
    addEventListener("message", (e) => (window as any).heard.push(JSON.stringify(e.data)));
  });
  await drawer(page).getByRole("button", { name: "评论", exact: true }).click();
  await expect.poll(async () => (await frame(page)).threads.length).toBe(before + 1);
  await expect.poll(() => inner.locator("body").evaluate(() => (window as any).heard.length)).toBeGreaterThan(0);
  expect(await inner.locator("body").evaluate(() => (window as any).heard.join())).not.toContain("只有用户看得到");
  expect((await frame(page)).forms, "nothing of the frame within the page").toEqual([]);

  // Another site, with the right address and even the right key.
  const key = await page.evaluate(() => JSON.parse(document.getElementById("janus-page")!.textContent!).key as string);
  const elsewhere = await (await browser.newContext()).newPage();
  await elsewhere.route("http://evil.example/**", (r) => r.fulfill({ contentType: "text/html", body: "<p>另一个网站</p>" }));
  await elsewhere.goto("http://evil.example/");
  const site = await elsewhere.evaluate(
    async ([url, key]) => {
      const send = (headers: Record<string, string>) => fetch(`${url}.comments`, { method: "POST", headers, body: JSON.stringify({ do: "start", text: "别的网站写的" }) }).then((r) => r.status, () => "refused");
      return [await send({ "content-type": "application/json", "x-janus-frame": key! }), await send({})];
    },
    [new URL(path, baseURL).href, key],
  );
  expect(site.every((s) => s === "refused")).toBe(true);
  await elsewhere.context().close();
  // The frame's own window with a wrong key.
  const wrong = await page.evaluate(async () => (await fetch(".comments", { method: "POST", headers: { "content-type": "application/json", "x-janus-frame": "0".repeat(32) }, body: JSON.stringify({ do: "start", text: "钥匙不对" }) })).status);
  expect(wrong).toBe(403);
  expect((await frame(page)).threads.length).toBe(before + 1);
  expect((await told(request, at)).join()).not.toMatch(/页面自己写的|别的网站写的|钥匙不对/);
});

test("copy a link for another device, and look at the page there", async ({ page, request, browser, baseURL }) => {
  const at = data.devices;
  await publish(request, at, 2);
  const path = await linkOf(request, at);
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await openPage(page, path);
  await tool(page, "评论").last().click();
  await drawer(page).getByPlaceholder("评论整个页面").fill("只在这台 Mac 上");
  await drawer(page).getByRole("button", { name: "评论", exact: true }).click();
  await drawer(page).getByRole("button", { name: "关闭" }).click();
  const open = tool(page, "在别的设备上打开");
  const box = page.getByRole("dialog", { name: "在别的设备上打开" });
  await open.click();
  // This Mac's own networks, whichever it is on: a link each, or why there is none.
  await expect(box.locator(".about")).toHaveText(/用浏览器打开对应的链接就能看|没有连上网络/);
  await page.keyboard.press("Escape");
  await expect(box).toHaveCount(0);
  await expect(open).toBeFocused();

  const links = [["局域网", "192.168.1.23"], ["Tailscale", "my-mac.tail1a2b3.ts.net"]].map(([network, host]) => ({ network, host, url: `http://${host}:7878${path}` }));
  await page.route("**/.devices", (r) => r.fulfill({ json: { about: "打开链接就能看。", list: links } }));
  await open.click();
  await expect(box.locator(".link")).toHaveCount(2);
  await expect(box.locator(".link").nth(1)).toContainText("Tailscalemy-mac.tail1a2b3.ts.net");
  await box.getByRole("button", { name: "复制链接 Tailscale" }).click();
  await expect(box.locator(".copy")).toHaveText(["复制链接", "已复制"]);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(links[1]!.url);
  await shot(page, "devices");
  await settled(page);
  await page.frameLocator("iframe").locator("#summary").click();
  await expect(box).toHaveCount(0);

  // A phone, on the listener for other devices, which the test keeps on this Mac.
  const there = new URL(baseURL!);
  there.hostname = "[::1]";
  const phone = await browser.newContext({ viewport: { width: 390, height: 760 }, isMobile: true, hasTouch: true, locale: "zh-CN" });
  const seen = await phone.newPage();
  await seen.goto(new URL(path, there).href);
  await expect(seen).toHaveTitle("季度报告 · v2");
  const inner = seen.frameLocator("iframe");
  await expect(inner.locator("#t")).toHaveText("季度报告 v2");
  await expect(seen.getByRole("toolbar").getByRole("button"), "nothing to comment or pass on with").toHaveCount(3);
  expect(await seen.content(), "nor a word of what is said on it").not.toContain("只在这台 Mac 上");
  await tool(seen, "更多").tap();
  await expect(seen.getByRole("menuitem")).toHaveText(["页面内查找", "打印"]);
  await shot(seen, "phone-more");
  await settled(seen);
  await inner.locator("#more").tap();
  await inner.locator("#more").tap();
  await inner.locator("form button").tap();
  await expect(seen.locator(".toast")).toHaveText("表单没有发出去。要填写，在装着 Janus 的 Mac 上打开这一页。");
  await shot(seen, "phone");
  // One published meanwhile is there once the person is back, and moves nothing.
  await publish(request, at, 3);
  await comeBack(seen);
  await expect(seen.locator(".older")).toContainText("正在看 v2，最新的是 v3");
  await seen.getByRole("button", { name: "看最新版" }).tap();
  await expect(seen).toHaveTitle("季度报告 · v3");
  const refused = await seen.evaluate(async () => {
    const start = { method: "POST", headers: { "content-type": "application/json", "x-janus-frame": "0".repeat(32) }, body: JSON.stringify({ do: "start", text: "手机上写的" }) };
    return [(await fetch(".comments", start)).status, (await fetch(".live")).status, (await fetch(".source")).status, (await fetch(".export?as=zip")).status];
  });
  expect(refused, "none of it is there").toEqual([405, 404, 404, 404]);
  await phone.close();
});

test("in English, in a narrow window", async ({ page, request }) => {
  const at = data.english;
  await page.setViewportSize({ width: 400, height: 760 });
  const inner = await openPage(page, await linkOf(request, at));
  await tool(page, "Add comments").click();
  await inner.locator("#t").click();
  const box = page.getByRole("dialog", { name: "Add comments" });
  await box.getByRole("textbox").fill("Make it bigger");
  const at400 = async (name: string, el = box) => {
    const b = (await el.boundingBox())!;
    expect(b.x >= 0 && b.x + b.width <= 400, `${name} fits`).toBe(true);
    await shot(page, `narrow-${name}`);
  };
  await at400("write");
  await box.getByRole("button", { name: "Comment", exact: true }).click();
  await page.keyboard.press("Escape");
  await tool(page, "Comments").last().click();
  await expect(page.getByRole("tab", { name: "Open" })).toHaveText("Open 1");
  await expect(page.getByRole("button", { name: /^Send to .*\(1\)$/ })).toBeVisible();
  await shot(page, "narrow-comments");
  await page.getByRole("complementary").getByRole("button", { name: "Close" }).click();
  await publish(request, at, 2);
  await expect(page).toHaveTitle("季度报告 · v2");
  await page.locator(".ver").click();
  const rows = page.getByRole("menu", { name: "Versions" }).getByRole("menuitemradio");
  await expect(rows.nth(0)).toContainText(/v2Latest.*Today at/);
  await at400("versions", page.getByRole("menu"));
  await settled(page);
  await rows.nth(1).click();
  await expect(page.locator(".older")).toHaveText("You are viewing v1. The latest is v2View latest");
  expect((await page.locator(".older").boundingBox())!.height, "on one line").toBeLessThan(50);
  await tool(page, "More").click();
  await at400("more", page.getByRole("menu"));
});

test("answer the unresolved issues of a delivery one by one on the page Janus lists them on", async ({ page, request }) => {
  const { path } = await service(request, `/api/runs/${data.run}/artifacts/${data.issues}/link`);
  const inner = await openPage(page, path);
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
  await expect.poll(async () => (await frame(page)).forms).toMatchObject([{ data: { [name]: ["要改", "写上单位"] } }]);
  await expect(drawer(page).locator(".item.form dd")).toHaveText("要改, 写上单位");
  await shot(page, "issues-answered");
  await drawer(page).getByRole("button", { name: "（1）" }).click();
  await expect(page.locator(".toast")).toContainText("已发给");
  await expect(add).toBeDisabled();

  const { events } = await service(request, `/api/runs/${data.run}`);
  const message = events.filter((e: any) => e.type === "user.message").map((e: any) => e.data?.text ?? "").find((t: string) => t.includes("写上单位")) ?? "";
  expect(message).toContain("用户在 Janus 列的「没解决的问题」");
  expect(message).toContain(name);
  expect(message).toContain("要改");
});

test("a published page draws with the libraries that come with Janus, and no network", async ({ page, request }) => {
  const outside: string[] = [];
  await page.route(/./, (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === "127.0.0.1" || ["data:", "blob:", "file:"].includes(url.protocol)) return route.continue();
    outside.push(url.href);
    return route.abort();
  });
  const chart = (await openPage(page, await linkOf(request, data.devices))).locator("#chart");
  await expect(chart).toBeVisible();
  // Something is drawn on it, in the page's own series color.
  const colors = (canvas: Locator) =>
    canvas.evaluate((el) => {
      const canvas = el as HTMLCanvasElement;
      const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
      return new Set(new Uint32Array(data.buffer)).size;
    });
  await expect.poll(() => colors(chart)).toBeGreaterThan(3);

  // The keys that move through a page are the page's before it was clicked: its own listener's, else they scroll it.
  await chart.evaluate(() => {
    document.body.style.minHeight = "3000px";
    addEventListener("keydown", (e) => e.key === "ArrowRight" && (e.preventDefault(), (document.title = "next")));
  });
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => chart.evaluate(() => document.title)).toBe("next");
  await page.keyboard.press("End");
  await expect.poll(async () => (await frame(page)).scrolled.y).toBeGreaterThan(1000);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await frame(page)).scrolled.y).toBe(0);

  // Light or dark as the frame is set, down to the lines behind the bars.
  const lines = () => chart.evaluate(() => (Object.values((window as any).Chart.instances)[0] as any).scales.y.options.grid.color);
  expect(await lines()).toBe("#e3e6ea");
  await tool(page, "更多").click();
  await page.getByRole("button", { name: "深色" }).click();
  await expect.poll(lines).toBe("#2d3138");

  // Kept as one file it draws as well, with no service there, and its scripts go on without the frame.
  const download = page.waitForEvent("download");
  await page.getByRole("menuitem", { name: "导出 HTML" }).click();
  const kept = `${await (await download).path()}.html`;
  copyFileSync(await (await download).path(), kept);
  await page.goto(pathToFileURL(kept).href);
  await expect.poll(() => colors(page.locator("#chart"))).toBeGreaterThan(3);
  await expect(page.locator("#clicks")).toHaveText("0");
  await page.locator("#more").click();
  await expect(page.locator("#clicks")).toHaveText("1");
  expect(outside).toEqual([]);
});

// A page an agent might write, with what it uses of the libraries in the ways it is usually written.
const HEAD = '<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>测试页</title><link rel="stylesheet" href="_lib/page.css">';
const LIBS = ["page", "chart", "mermaid", "react", "react-dom", "jsx"].map((n) => `<script src="_lib/${n}.js"></script>`).join("");
const PARTS = (app: string) => `${HEAD}${LIBS}</head><body><main class="page"><h1 id="t">测试页</h1>
<table class="sort"><thead><tr><th>日期</th><th>时间</th><th>金额</th><th>占比</th></tr></thead><tbody>
<tr><td>2026-03-05</td><td>10:45</td><td>¥1,200 万元</td><td>9.5%</td></tr>
<tr><td>2026-11-20</td><td>9:30</td><td>-¥30 万元</td><td>12%</td></tr>
<tr><td>2026-03-18</td><td>10:05</td><td>¥980 万元</td><td>—</td></tr></tbody></table>
<pre class="mermaid">flowchart LR
  a["第一行<br/>第二行"] --&gt; b["a &lt; b"]</pre>
<div id="root"></div></main><script type="text/babel">${app}</script></body></html>`;
const FORM = `
import React, { useEffect, useRef, useState } from "react";
import { Chart, registerables } from "chart.js";
import Auto from "chart.js/auto";
Chart.register(...registerables);
export default function App() {
  const [f, set] = useState({ name: "", note: "", plan: "A", agree: false, size: "小" });
  const [n, again] = useState(0);
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const chart = new Chart(canvas.current!, { type: "bar", data: { labels: ["一", "二"], datasets: [{ data: [1, 2] }] } });
    return () => chart.destroy();
  }, []);
  return <div>
    <input name="name" value={f.name} onChange={(e) => set({ ...f, name: e.target.value })} />
    <textarea name="note" value={f.note} onChange={(e) => set({ ...f, note: e.target.value })} />
    <select name="plan" value={f.plan} onChange={(e) => set({ ...f, plan: e.target.value })}><option>A</option><option>B</option></select>
    <input type="checkbox" name="agree" checked={f.agree} onChange={(e) => set({ ...f, agree: e.target.checked })} />
    {["小", "中", "大"].map((s) => <input key={s} type="radio" name="size" value={s} checked={f.size === s} onChange={() => set({ ...f, size: s })} />)}
    <button onClick={() => again(n + 1)}>再画一次 {n}</button>
    <p id="state">{JSON.stringify(f)}</p><p id="same">{String(Auto === Chart)}</p>
    <div style={{ width: 300 }}><canvas id="chart" ref={canvas} /></div>
  </div>;
}`;

test("a page's table, diagram and React component work as they are usually written, and a new version keeps what was filled in", async ({ page, request }) => {
  await publishPage(request, PARTS(FORM));
  const inner = await openPage(page, await linkOf(request, data.pages));
  await expect(inner.locator("#same"), "both names of Chart.js are the one that is loaded").toHaveText("true");
  await expect.poll(() => inner.locator("#chart").evaluate((el) => Object.keys((window as any).Chart.getChart(el)?.scales ?? {}))).toEqual(["x", "y"]);

  // A label in two lines, and `<` as it is written.
  const lines = inner.locator(".mermaid svg .nodeLabel").first();
  await expect(lines).toBeVisible();
  expect((await lines.innerText()).split("\n").map((l) => l.trim()).filter(Boolean)).toEqual(["第一行", "第二行"]);
  await expect(inner.locator(".mermaid svg .nodeLabel").last()).toHaveText("a < b");

  // Down first, then up: dates and times in their order, amounts and shares by their size.
  const sorts = async (heading: string, column: number, cells: string[]) => {
    await inner.getByRole("columnheader", { name: heading }).click();
    await expect(inner.locator(`.sort tbody td:nth-child(${column})`)).toHaveText(cells);
  };
  await sorts("日期", 1, ["2026-11-20", "2026-03-18", "2026-03-05"]);
  await sorts("日期", 1, ["2026-03-05", "2026-03-18", "2026-11-20"]);
  await sorts("时间", 2, ["10:45", "10:05", "9:30"]);
  await sorts("金额", 3, ["¥1,200 万元", "¥980 万元", "-¥30 万元"]);
  await sorts("占比", 4, ["12%", "9.5%", "—"]);
  await shot(page, "page-parts");

  // Filled in, and gone on from: the component on the new version has it too, not just its fields.
  await inner.locator("[name=name]").fill("王五");
  await inner.locator("[name=note]").fill("两行\n字");
  // By a key, as only what the person does is kept: `selectOption` is a script's doing.
  await inner.locator("[name=plan]").press("b");
  await inner.locator("[name=agree]").check();
  for (const size of ["大", "中", "大"]) await inner.locator(`[name=size][value=${size}]`).check();
  const next = await publishPage(request, PARTS(`${FORM}\n// 改了一处`));
  await expect(page).toHaveTitle(`测试页 · v${next}`);
  const filled = JSON.stringify({ name: "王五", note: "两行\n字", plan: "B", agree: true, size: "大" });
  await expect(inner.locator("#state")).toHaveText(filled);
  await reached(page, inner);
  await inner.getByRole("button", { name: "再画一次" }).click();
  await expect(inner.getByRole("button", { name: "再画一次" })).toHaveText("再画一次 1");
  await expect(inner.locator("[name=name]")).toHaveValue("王五");
  await expect(inner.locator("[name=agree]")).toBeChecked();
  await expect(inner.locator("#state")).toHaveText(filled);
});

test("a React component that cannot be drawn says so in its place", async ({ page, request }) => {
  const broken: [string, RegExp][] = [
    // It does not compile, takes what is not there, breaks as it is drawn, and later.
    ["export default () => <p>;", /^这一块没显示出来：./],
    ['import { Bar } from "react-chartjs-2"; export default () => <Bar />;', /^这一块没显示出来：import "react-chartjs-2"/],
    ["export default () => <p>{missing.name}</p>;", /^这一块没显示出来：missing is not defined$/],
    ['import { useState } from "react"; import { createRoot } from "react-dom/client"; const App = () => { const [n, set] = useState(0); if (n) throw new Error("点坏了"); return <button onClick={() => set(1)}>点</button>; }; createRoot(document.getElementById("root")).render(<App />);', /^这一块没显示出来：点坏了$/],
  ];
  for (const [app, says] of broken) {
    await publishPage(request, PARTS(app));
    const inner = await openPage(page, await linkOf(request, data.pages));
    const click = inner.locator("#root button");
    if (app.includes("点坏了")) await click.click();
    await expect(inner.locator("#root [role=alert]")).toHaveText(says);
    await expect(inner.locator("#root [role=alert]")).toHaveCount(1);
  }
  await shot(page, "page-broken");

  // One that does not draw in `#root`, with the one there drawn, says so where it is written.
  await publishPage(request, PARTS("export default () => <p>画好了</p>;").replace("</body>", '<script type="text/babel">throw new Error("另一段坏了")</script></body>'));
  const inner = await openPage(page, await linkOf(request, data.pages));
  await expect(inner.locator("#root")).toHaveText("画好了");
  await expect(inner.locator("body > [role=alert]")).toHaveText("这一块没显示出来：另一段坏了");
});

test("a comment's card stays as it is while its page moves", async ({ page, request }) => {
  await publishPage(request, `${HEAD}</head><body><h1 id="t">一直在动</h1><script>
    const t = document.getElementById("t");
    setInterval(() => { t.style.marginLeft = (Date.now() / 20) % 200 + "px"; }, 30);
  </script></body></html>`);
  const inner = await openPage(page, await linkOf(request, data.pages));
  await tool(page, "添加评论").click();
  await inner.locator("#t").click({ force: true });
  await card(page).getByRole("textbox").fill("停下来");
  await card(page).getByRole("button", { name: "评论", exact: true }).click();
  await page.keyboard.press("Escape");
  await page.locator(".pin").click();
  await settled(page);

  // Words selected stay so, and a button is pressed for as long as the person presses it, while the pin goes along.
  const pin = () => page.locator(".pin").evaluate((el) => (el as HTMLElement).style.left);
  const from = await pin();
  await card(page).locator(".msg .text").selectText();
  const button = card(page).getByRole("button", { name: "标为已解决" });
  const at = (await button.boundingBox())!;
  await page.waitForTimeout(400);
  expect(await pin()).not.toBe(from);
  expect(await page.evaluate(() => getSelection()!.toString())).toBe("停下来");
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.waitForTimeout(400);
  await expect(card(page).locator(".gone")).toBeHidden();
  // Its place going away is said in the card, with the button still held.
  await inner.locator("#t").evaluate((el) => el.remove());
  await expect(card(page).locator(".gone")).toBeVisible();
  await page.mouse.up();
  await expect.poll(async () => (await frame(page)).threads.at(-1).resolved).toBe(true);
});
