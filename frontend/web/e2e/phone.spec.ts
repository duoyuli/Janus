// A phone following runs: every page's drawn data is compared with what the service returns, and
// what the tests type and tap reaches the service.

import { expect, test } from "@playwright/test";
import { data, drawn, fits, service, shot } from "./helpers.ts";

test("the inbox lists what waits on the person and answers a plain choice in place", async ({ page, request }, info) => {
  await page.goto("/");
  const open = (await service(request, "/api/inbox?lang=zh")).pending;
  await expect.poll(async () => (await drawn(page)).pages.inbox?.map((e: any) => e.key)).toEqual(open.map((e: any) => e.key));
  const shown = (await drawn(page)).pages.inbox;
  for (const e of open) {
    const row = shown.find((x: any) => x.key === e.key);
    expect(row.title).toBe(e.title);
    expect(row.buttons).toEqual(e.actions.length ? e.actions.map((a: any) => a.label) : ["去处理"]);
  }
  await expect(page.locator(".tabs b")).toHaveText(String(open.length));
  await expect(page).toHaveTitle(`(${open.length}) Janus`);
  await fits(page);
  await shot(page, info, "inbox");

  await page.locator(`li[data-run="${data.asked}"]`).getByRole("button", { name: "测试" }).click();
  await expect.poll(async () => (await service(request, `/api/runs/${data.asked}`)).events.some((e: any) => e.type === "question.answered")).toBe(true);
  await expect(page.locator(`li[data-run="${data.asked}"]`)).toHaveCount(0);
});

test("a question without choices is answered on its run page", async ({ page, request }) => {
  // Whether a card can be answered now is the card's to say (`answerable`), not the run's being in
  // the service's memory: a lead's decision is answered on a run the service no longer holds (a
  // delivery whose lead gave its seat back), so the page is shown such a run.
  await page.route(`**/api/runs/${data.later}/view*`, async (route) => {
    const served = await (await route.fetch()).json();
    await route.fulfill({ json: { ...served, live: false } });
  });
  await page.goto("/");
  await page.locator(`li[data-run="${data.later}"]`).getByRole("link", { name: "去处理" }).click();
  await expect(page).toHaveURL(new RegExp(`/runs/${data.later}$`));
  // The service says how it is answered: the text alone is the answer, and it must be there.
  const served = (await service(request, `/api/runs/${data.later}/view?lang=zh`)).cards[0];
  expect([served.reply.free, served.reply.needs.map((n: any) => n.at)]).toEqual(["answer", [["answer"]]]);
  const card = page.locator("section.request").first();
  expect(served.answerable, "the lead's decision can be answered").toBe(true);
  const submit = card.getByRole("button", { name: "提交回答" });
  await expect(submit).toBeDisabled();
  await card.locator("textarea").fill("   ");
  await expect(submit, "blank text is no answer").toBeDisabled();
  await card.locator("textarea").fill("中文");
  await submit.click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.later}`)).events.find((e: any) => e.type === "question.answered")?.data)
    .toMatchObject({ key: served.key, answer: "中文", note: "" });
  // The view read again after the answer may still be on its way when the test ends.
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

test("a run page shows the service's view, approves, fills a form and talks to the lead", async ({ page, request }, info) => {
  await page.goto(`/runs/${data.goal}`);
  const view = await service(request, `/api/runs/${data.goal}/view?lang=zh&session=member:lead`);
  await expect.poll(async () => (await drawn(page)).pages.run?.cards).toEqual(view.cards.map((c: any) => c.key));
  const run = (await drawn(page)).pages.run;
  expect(run.title).toBe(view.title);
  expect(run.subtasks).toEqual(view.subtasks.map((t: any) => t.id));
  expect(run.reply).toBe(view.leadReply?.text ?? null);
  for (const m of view.members.filter((m: any) => !m.lead)) {
    const subtask = view.subtasks.find((t: any) => t.member === m.id);
    if (subtask) await expect(page.locator(".subtasks li", { hasText: subtask.title }).getByText(m.name)).toBeVisible();
  }
  await fits(page);
  await shot(page, info, "run");

  // The form's required field is the service's need: submitting waits until it is filled, and
  // what is sent is the service's body with the value under `content`.
  const served = view.cards.find((c: any) => c.kind === "form");
  expect(served.reply.needs.map((n: any) => n.at)).toEqual([["content", "name"]]);
  const form = page.locator("section.request", { hasText: "需要你填一张表" });
  await expect(form.getByRole("button", { name: "取消请求", exact: true })).toBeVisible();
  const submit = form.getByRole("button", { name: "提交", exact: true });
  await expect(submit).toBeDisabled();
  await form.locator("textarea, input").first().fill("Ada");
  await submit.click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.goal}`)).events.find((e: any) => e.type === "input.answered")?.data)
    .toMatchObject({ key: served.key, action: "accept", content: { name: "Ada" } });

  // The approval reads as the service words it, its edit drawn line by line from the service's diff.
  const approval = page.locator("section.request").filter({ has: page.locator(".pill", { hasText: "审批" }) });
  const asked = view.cards.find((c: any) => c.kind === "approval");
  await expect(approval.locator("strong")).toHaveText(asked.title);
  await expect(approval.locator(".text")).toHaveText(asked.text);
  const diff = view.diffs[asked.seq][0];
  await expect(approval.locator(".diff .path")).toHaveText(diff.path);
  await expect(approval.locator(".diff .add")).toHaveText(diff.lines.filter((l: any) => l.mark === "+").map((l: any) => `${l.mark}${l.text}`));
  const allow = asked.actions.find((a: any) => a.prominent);
  // Answered on the Mac first while the page still shows the card (its view held back): the page's
  // answer comes second, and the page shows the service's words for that, not a failure.
  await expect.poll(async () => (await drawn(page)).pages.run?.cards).not.toContain(served.key);
  const now = await service(request, `/api/runs/${data.goal}/view?lang=zh&session=member:lead`);
  await page.route(/\/api\/runs\/[^/]+\/view/, (r) => r.fulfill({ json: now }));
  const mac = await service(request, `/api/runs/${data.goal}/actions?lang=zh`, { ...allow.body, commandId: "e2e-mac-allow" });
  expect(mac.settled).toBeUndefined();
  await approval.getByRole("button", { name: allow.label }).click();
  await expect(page.locator(".notice")).toHaveText("这个请求已经在别处回答了");
  await page.unroute(/\/api\/runs\/[^/]+\/view/);
  await expect.poll(async () => (await service(request, `/api/runs/${data.goal}`)).events.filter((e: any) => e.type === "approval.granted").length).toBe(1);

  const box = page.locator("section", { hasText: "负责人" }).locator("textarea").last();
  await box.fill("先把 T2 做完");
  await page.getByRole("button", { name: "发给负责人" }).click();
  await expect
    .poll(async () => (await service(request, `/api/runs/${data.goal}`)).events.some((e: any) => e.type === "user.message" && e.data?.text === "先把 T2 做完"))
    .toBe(true);
});

test("the runs tab lists the newest goals as the service names them", async ({ page, request }, info) => {
  await page.goto("/runs");
  const runs = (await service(request, "/api/runs?limit=30&lang=zh")).runs;
  await expect.poll(async () => (await drawn(page)).pages.runs?.map((r: any) => r.id)).toEqual(runs.map((r: any) => r.id));
  // Each row says what the service says: its state, or what waits in it while something does, and
  // its team by the name the service gives.
  const served = async () => {
    const waits = (await service(request, "/api/inbox?lang=zh")).byRun;
    return runs.map((r: any) => [r.title, (waits[r.id]?.label ?? r.label).text, r.teamName ?? ""]);
  };
  await expect.poll(async () => JSON.stringify((await drawn(page)).pages.runs.map((r: any) => [r.title, r.label, r.team])) === JSON.stringify(await served())).toBe(true);
  expect(runs.some((r: any) => r.teamName), "the goals name their team").toBe(true);
  // Dates past a day are written in Janus's time zone, as the Mac app writes them.
  const using = (await service(request, "/api/time-zone")).using;
  await expect.poll(async () => (await drawn(page)).zone).toBe(using);
  const delivered = (await drawn(page)).pages.runs.find((r: any) => r.id === data.delivered);
  expect(delivered.label, "a delivered goal waiting for acceptance says something waits in it").toMatch(/件待处理$/);
  await fits(page);
  await shot(page, info, "runs");
  await page.locator(`a[href="/runs/${data.delivered}"]`).click();
  const view = await service(request, `/api/runs/${data.delivered}/view?lang=zh&session=member:lead`);
  await expect(page.locator(".reply")).toHaveText(view.leadReply.text);
  await shot(page, info, "delivered");
});

test("a new goal in one sentence goes to the lead", async ({ page, request }, info) => {
  await page.goto("/");
  await page.getByRole("link", { name: "新任务" }).click();
  await expect.poll(async () => (await drawn(page)).pages.newRun?.teams).toContain(data.newTeam);
  await page.locator("select").selectOption(data.newTeam);
  await page.locator("textarea").fill("网页上提的目标");
  await fits(page);
  await shot(page, info, "new-run");
  await page.getByRole("button", { name: "交给负责人" }).click();
  // The run's page, not the new-run page it was sent from (`/runs/new`).
  await expect(page).toHaveURL(/\/runs\/(?!new$)[^/]+$/);
  const id = decodeURIComponent(new URL(page.url()).pathname.split("/").pop()!);
  const run = (await service(request, `/api/runs/${id}`)).run;
  expect([run.goal, run.snapshot.team.id]).toEqual(["网页上提的目标", data.newTeam]);
});

test("a read that fails says so, and the page shown is read again when the stream comes back", async ({ page, request }) => {
  // The goals' first read fails, as when the service is gone for a moment: the page says why and
  // offers a retry, instead of saying there are no goals.
  const refused = { status: 503, json: { message: "Janus 暂时连不上" } };
  await page.route("**/api/runs?limit=30*", (r) => r.fulfill(refused));
  await page.goto("/runs");
  await expect(page.locator(".empty .error")).toHaveText("Janus 暂时连不上");
  await expect(page.getByText("还没有任务。")).toHaveCount(0);
  await page.unroute("**/api/runs?limit=30*");
  await page.getByRole("button", { name: "重试" }).click();
  const runs = (await service(request, "/api/runs?limit=30&lang=zh")).runs;
  await expect.poll(async () => (await drawn(page)).pages.runs?.map((r: any) => r.id)).toEqual(runs.map((r: any) => r.id));

  // Each time the stream opens again the run page shown is read again: what changed while it was
  // away was never told. Here every stream says it is open and ends, so the page reconnects every
  // two seconds. A read that fails then keeps the view shown and says why above it.
  await page.route("**/api/stream*", (r) => r.fulfill({ contentType: "text/event-stream", body: "event: ready\ndata: {}\n\n" }));
  await page.goto(`/runs/${data.delivered}`);
  const view = await service(request, `/api/runs/${data.delivered}/view?lang=zh&session=member:lead`);
  await expect(page.locator(".reply")).toHaveText(view.leadReply.text);
  await page.route(/\/api\/runs\/[^/]+\/view/, (r) => r.fulfill(refused));
  await expect(page.locator(".notice")).toContainText("Janus 暂时连不上");
  await expect(page.locator(".reply")).toHaveText(view.leadReply.text);
  // The next time the stream opens, the read goes through and the notice goes.
  await page.unroute(/\/api\/runs\/[^/]+\/view/);
  await expect(page.locator(".notice")).toHaveCount(0);
  await expect(page.locator(".reply")).toHaveText(view.leadReply.text);
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

test("the run page shown is read again when it changes in one batch with another run", async ({ page, request }) => {
  // Notices that come within 300 ms are read once (`lib/live.ts`): the page shown is read again
  // whether its run changed before or after the other one in the batch.
  const [shown, other] = data.batch;
  const say = (id: string, text: string) => service(request, `/api/solos/${id}/actions`, { type: "message", member: "lead", text });
  const served = async () => (await service(request, `/api/solos/${shown}/view?lang=zh&session=member:lead`)).leadReply?.text ?? null;
  await page.goto(`/solos/${shown}`);
  await expect.poll(async () => (await drawn(page)).pages.run?.title).toBeTruthy();
  const orders: [string, string, string][] = [
    [shown, other, "同一批里先改的"],
    [other, shown, "同一批里后改的"],
  ];
  for (const [first, second, text] of orders) {
    const sent = say(first, text);
    await page.waitForTimeout(30);
    await Promise.all([sent, say(second, text)]);
    await expect.poll(served).toBe(`回复：${text}`);
    await expect.poll(async () => (await drawn(page)).pages.run?.reply, text).toBe(`回复：${text}`);
  }
});
