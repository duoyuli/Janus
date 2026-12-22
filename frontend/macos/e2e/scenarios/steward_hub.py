"""The steward as the person's way into every project (docs/domains/20261206-steward_projects.md#teams):
what a run it did not dispatch waits for comes into the conversation, is answered there while its
project is on for the steward, says where to go once it is turned off, and stops coming with the switch off; a run
waiting long on the queue is told as a fact, in the conversation and the inbox."""

import time

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, press, same_view, shot, stand_in_sidecar


@scenario("steward_hub", own=True, budget=40)
def steward_hub(ctx, c):
    """管家看得到所有项目：「转交」页有「其他任务的动静也告诉我」的开关，默认打开；用户自己在项目里提的任务，负责人提问时 Janus 也写成团队消息进对话，结尾写「回复时带上 #1」，管家的概况列出这个任务，用户只问现在怎样时管家替用户回答被拒绝，回复里点到 #1 后管家把回答转给负责人；项目关掉后，新的提问写明去 Mac 上的 Janus 里处理，管家替用户回答被拒绝；概况里这个任务写「（没让你派活：只能看）」；在转交页关掉开关后，新的提问不再写进对话，已写的留着；打开的项目的值班提问时，概况里写它是「值班的会话：管家只看，不推进」，不写没让管家派活；名额满了、排队的目标等得太久时，对话里写一条「还在排队」的团队消息、收件箱里有一条「排队 N 秒还没开始」，只写事实，开始后收件箱里的这一条消失；应用显示的每一块都和服务端的视图一致"""
    # One slot, and a wait on the queue told after 3 seconds instead of half an hour.
    with ctx.private("steward-hub", JANUS_MAX_RUNNING_RUNS="1", JANUS_WAIT_NOTICE_AFTER_MS="3000") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    talk = ("open steward", "steward-page conversation")
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-hub-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("desk")
    ws = t.project["id"]
    said = lambda answer: next(m["text"] for m in server()["messages"] if m["id"] == answer["id"])

    # The switch on the handoffs page, on from the start.
    switch = lambda a: a["projects"]["otherRuns"]
    st = same_view(ctx, "应用的开关和服务端一致", switch, "open steward", "steward-page teams")
    c(switch(st["steward"])["on"] is True and switch(st["steward"])["label"] == "其他任务的动静也告诉我",
      "「转交」页有「其他任务的动静也告诉我」，默认打开")
    shot(ctx, c, "steward-hub-switch", "应用：转交页的开关画出来了（steward-hub-switch.png）", "open steward", "steward-page teams")

    # The person's own run asks: written into the conversation, answered there.
    r = t.run("把登录页的报错改清楚")
    lead = r.lead()
    text, err = lead.call("ask_user", {"question": "报错写中文还是英文？", "why": "看用户的习惯", "options": ["中文", "英文"]})
    c(not err, "用户自己提的任务，负责人用 ask_user 提问")
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = same_view(ctx, "应用的对话里有这个任务的提问", notes, *talk, want=bool)
    text, parts = notes(st["steward"])[0]
    c(parts["src"] == "提问 #1" and parts["run"] == r.id and "报错写中文还是英文？" in text and "回复时带上 #1" in text,
      f"不是管家派出的任务，提问也写成「提问 #1」的团队消息，回复时带上 #1（{text[-40:]}）")
    seen = said(ask(ctx, "现在有什么要我处理", call("overview", {})))
    c(r.id in seen and "把登录页的报错改清楚" in seen and "#1" in seen, f"管家的概况列出这个任务和它等着的提问（{seen[:60]}）")
    # The person's words must name #1: asking how things stand answers nothing.
    how = said(ask(ctx, "现在怎样", call("answer_run", {"n": 1, "choice": "A"})))
    c("没有点到 #1" in how and not r.has("question.answered"), f"用户没点到 #1，管家替用户回答被拒绝（{how[:50]}）")
    ask(ctx, "#1 中文", call("answer_run", {"n": 1, "answer": "中文"}))
    answered = r.wait_event("question.answered")
    c("中文" in str(answered.get("data")), "用户的回答经管家转给负责人")

    # Off: told where to go; not answered for the person.
    press(ctx, "steward-team " + ws + " off", "PUT", "/api/steward/settings", {"projects": {ws: False}})
    text, err = lead.call("ask_user", {"question": "要不要顺便改注册页？", "why": "范围要你定"})
    c(not err, "项目关掉后，负责人又提一个问题")
    st = same_view(ctx, "应用的对话里有第二个提问", notes, *talk, want=lambda n: len(n) == 2)
    text, parts = notes(st["steward"])[1]
    n = int(parts["src"].split("#")[1])
    c(text.rstrip().endswith("在 Mac 上的 Janus 里处理。") and "回复时带上" not in text,
      f"关掉的项目，提问的结尾写明去 Mac 处理（{text[-40:]}）")
    shot(ctx, c, "steward-hub-off", "应用：关掉的项目的提问卡片画出来了（steward-hub-off.png）", "open steward", "steward-page conversation")
    refused = said(ask(ctx, f"#{n} 改吧", call("answer_run", {"n": n, "answer": "改"})))
    c("没有让你在「desk」项目里派活和推进" in refused and len(r.has("question.answered")) == 1, f"管家不能替用户回答（{refused[:50]}）")
    # The overview says why it only looks: the project is turned off.
    line = lambda seen, id: next((l for l in seen.splitlines() if f"- {id} · " in l), "")
    off = line(said(ask(ctx, "现在怎样", call("overview", {}))), r.id)
    c("（没让你派活：只能看）" in off, f"概况里关掉的项目的任务写「（没让你派活：只能看）」（{off[:80]}）")

    # The switch off: nothing new comes; what came stays.
    press(ctx, ["steward-team " + ws + " ask", "steward-other-runs off"], "PUT", "/api/steward/settings", {"projects": {ws: True}, "otherRuns": False})
    c(switch(server())["on"] is False, "在转交页关掉开关，服务端存下了")
    text, err = lead.call("ask_user", {"question": "按钮用哪个颜色？", "why": "要看品牌"})
    c(not err, "关掉开关后，负责人又提一个问题")
    wait(lambda: len(r.has("question.escalated")) == 3, "第三个提问交给用户", 30)
    time.sleep(2)
    c(len(notes(server())) == 2, "关掉开关后新的提问不写进对话，已写的两条留着")
    press(ctx, "steward-other-runs on", "PUT", "/api/steward/settings", {"otherRuns": True})

    # A Loop's session of a project turned on is seen only for another reason: the steward does not
    # move Loops' sessions on. The overview says that, not that the project is off.
    made = ctx.api("POST", f"/api/projects/{ws}/loops", {"prompt": "巡检", "schedule": None, "by": {"employee": "desk-lead"}, "to": None, "wakeNow": True})
    text, err = t.fake.board(made["solo"], "lead").call("ask_user", {"question": "要不要关掉旧的 issue？", "why": "你定"})
    c(not err, f"值班用 ask_user 提问（{text[:40]}）")
    looped = line(said(ask(ctx, "现在怎样", call("overview", {}))), made["solo"])
    c("（值班的会话：管家只看，不推进）" in looped and "没让你派活" not in looped,
      f"概况里打开的项目的值班写「管家只看，不推进」，不写没让管家派活（{looped[:80]}）")
    ctx.api("DELETE", f"/api/loops/{made['id']}")

    # A run waiting long on the queue: told as a fact, in the conversation and in the inbox.
    q = t.run("排在后面的目标")
    c(q.status() == "queued", "唯一的名额被占着，第二个目标排队")
    queued = lambda a: [(text, parts) for text, parts in notes(a) if parts["run"] == q.id]
    st = same_view(ctx, "应用的对话里有排队太久的团队消息", queued, *talk, want=bool)
    text, parts = queued(st["steward"])[0]
    c(parts["src"] == "还在排队" and "还没开始" in text and "排在它前面的 0 个" in text and "卡住" not in text,
      f"排队太久写成「还在排队」的团队消息，只写事实（{text[-60:]}）")
    inbox = lambda: [e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == q.id]
    entry = inbox()[0]
    c(entry["kind"] == "queue_wait" and entry["title"].startswith("排队 ") and entry["title"].endswith("还没开始") and entry["canWait"],
      f"收件箱里有一条「{entry['title']}」，可以推迟")
    if app:
        app.until(lambda s: [(e["kind"], e["title"], e["sub"]) for e in s.get("pending", []) if e["run"] == q.id] == [(entry["kind"], entry["title"], entry["sub"])],
                  "应用的收件箱写着排队太久", "open inbox")
    shot(ctx, c, "steward-hub-queued", f"应用：收件箱写「{entry['title']}」和「{entry['text']}」（steward-hub-queued.png）", "open inbox")
    q.act("start")
    wait(lambda: q.status() == "running", "马上开工后排队的目标开始", 60)
    wait(lambda: not inbox(), "开始后收件箱里排队的这一条消失", 30)
    c(True, "开始后收件箱里排队的这一条消失")

    def stopped(h):
        return h.status() not in ("queued", "starting", "running") or h.act_error("cancel")[0] == 200
    for h in (r, q):
        wait(lambda: stopped(h), f"停下 {h.id}", 60)
