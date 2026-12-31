"""The steward handing the person's work off to a chat:
drafted with who it is with and where it works, sent from the app as the chat's sheet sends it, and
what each turn said written back into the conversation until the person speaks in the chat, with the
stand-in sidecar and agent."""

import json
import os
import time

import system
from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, press, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward_chats", own=True, budget=90)
def steward_chats(ctx, c):
    """管家把不属于任何项目的事交给临时对话：草稿写着和哪个 Agent，数字员工和团队都被拒；在应用里从草稿的卡片派出后，管家开的对话以目标和用户原话开头，侧栏标着来自管家；对话每答完一轮，Janus 把它最后说的写进管家的对话，按 Markdown 画，卡片能打开对话；管家在它说到一半时停下它，那半句不当成回复，编号对不上时不写出内部的编号；「今天」的「交出去的」列出它；用户在对话里自己说了话就算接手，之后不再写回；管家再说一句以后，用户早先那条不能再撤回，在空输入框按 Esc 也不停下这一轮；写了项目的草稿交给项目主控，写文件夹的路径被拒；在应用里不派的草稿不开对话；跟进页上的一条跟进可以交给一位数字员工：先看到 Janus 写好的目标，交出后开一个管家的对话，第一条就是这个目标，跟进写着交给了和谁的对话、它现在怎样，能打开对话，只能交一次；项目记忆整理按用户的纠正写了一条偏好后，跟进页多一条来源为「项目记忆整理」的跟进，主按钮建议交给招聘顾问，目标里有这条记忆，交出后和招聘顾问的对话以它开头；对话做到一半时 Janus 重启，管家的对话里写明没做完，再重启一次不重复，再说一句它就接着做；对话的 Agent 登录失效、额度用完时各写一条，写明先怎么处理，状况提醒不再说一遍，处理好再说一句就接着做；用户往这个对话里拉人以后，新目标不写成管家派的；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-chats") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    page = lambda name: ("open steward", "steward-tab " + name)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-chats-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("steward-chats", members=("m1",))
    m1 = t.member("m1")
    # A temporary chat is by default with an agent that passed its check.
    agent = t.member_agent["id"]
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: any(a["id"] == agent and a.get("phase") == "ok" for a in ctx.api("GET", "/api/setup")["agents"]), "Agent 的配置检查", 60)
    chats = lambda: [r for r in ctx.api("GET", "/api/records?limit=500")["records"] if r["kind"] == "chat" and r.get("origin") == "steward"]
    drafts = lambda a: a["projects"]["drafts"]

    # Work in no project is for an Agent alone, whoever the model names.
    for who, why in ((m1, "Agent"), (t.preset["name"], "团队要在项目里做")):
        ask(ctx, "调研一下 Safari 白屏", call("dispatch", {"goal": "调研 Safari 白屏的成因", "to": who}))
        refused = server()["messages"][-1]["text"]
        c("错误" in refused and why in refused and drafts(server()) == [], f"临时对话交给「{who}」被拒，没有草稿（{refused[:60]}）")

    # A draft for a chat: who it is with, in no project; nothing starts yet.
    ask(ctx, "调研一下 Safari 白屏", call("dispatch", {"goal": "调研 Safari 白屏的成因", "to": agent}))
    st = same_view(ctx, "应用的对话上方列出对话的草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])[0]
    c(d["to"].startswith("和 ") and d["to"].endswith("的临时对话") and d["who"] == {"agent": agent}
      and (d["project"], d["projectName"]) == ("", "临时对话") and chats() == [],
      f"没写项目就起草一个临时对话：和谁（{d['to']}），还没开始")
    for who, why in (({"preset": t.preset["id"]}, "团队要在项目里做"), ({"employee": m1}, "只能交给 Agent 或团队")):
        code, text = ctx.api_error("POST", f"/api/steward/dispatches/{d['id']}/send", {"who": who})
        c(code == 400 and why in text and [x["id"] for x in drafts(server())] == [d["id"]],
          f"派出时换成{'团队' if 'preset' in who else '数字员工'}也被拒，草稿原样等着（{text[:40]}）")
    if app:
        st = app.do("open steward", "steward-tab", f"steward-draft-show {d['id']}", "shot steward-chats-draft")
        mine = next(x for x in st["stewardDrafts"] if x["id"] == d["id"])
        c((mine["project"], mine["who"]) == (None, {"agent": agent}) and drawn(app.picture("steward-chats-draft")),
          "应用：对话里草稿的卡片画出来了，能改在哪里做和和哪个 Agent（steward-chats-draft.png）")

    # Sent from its card: a chat the steward started, opening with the goal and the person's words.
    press(ctx, f"steward-dispatch-draft {d['id']}",
          "POST", f"/api/steward/dispatches/{d['id']}/send", {"project": "", "who": {"agent": agent}})
    chat = wait(lambda: next((r["id"] for r in chats()), None), "从卡片派出后开了一个管家的对话", 30)
    first = next(e for e in ctx.api("GET", ctx.at(chat))["events"] if e["type"] == "user.message")
    said = first["data"].get("text", first["text"])
    c(said.startswith("调研 Safari 白屏的成因") and "用户的原话" in said and "调研一下 Safari 白屏" in said and drafts(server()) == [],
      "对话的第一条是管家写的目标和 Janus 抄入的用户原话，草稿没了")
    wait(lambda: ctx.replied(chat, "调研 Safari 白屏的成因"), "对话的 Agent 回复", 60)
    listed = next((r for r in ctx.api("GET", "/api/sidebar")["loose"] if r["id"] == chat), {})
    c(listed.get("origin") == "steward", "侧栏的临时对话里，管家开的这个标着来自管家")
    if app:
        app.until(lambda s: next(x for x in s["sidebar"]["loose"] if x["id"] == chat)["origin"] == "steward", "侧栏的临时对话标着来自管家")
        c(True, "应用：侧栏的临时对话里，管家开的这个标着来自管家")

    # Each turn's last words come back into the steward's conversation, with the chat to open.
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = same_view(ctx, "应用的对话里有对话的回复", notes, *page(""), want=bool)
    text, parts = notes(st["steward"])[0]
    c(parts["src"] == "回复" and parts["solo"] == chat and parts["open"] == "打开对话" and "回复：" in text and system.here("在 Mac 上") not in text,
      f"对话答完一轮，Janus 把它最后说的写成一条消息，能打开对话（{parts['head']}）")
    if app:
        app.until(lambda s: "打开对话" in s["clickable"], "回复的卡片上有「打开对话」")
        c(True, "应用：回复的卡片上有「打开对话」，不写全文在哪台电脑上")
    shot(ctx, c, "steward-chats-reply", "应用：对话回复的卡片画出来了（steward-chats-reply.png）", "open steward", "steward-tab")
    ask(ctx, "写一下结果", call("send", {"to": chat, "text": "写好\n\n## 打印预览做好了\n\n- **openpyxl** 读 `a.xlsx`\n- 改了 [说明](https://example.com/a)"}))
    wait(lambda: len(notes(server())) == 2, "写回第二条", 60)
    text, parts = notes(server())[-1]
    c(parts["markdown"] and "\n\n## 打印预览做好了" in parts["words"], "写回来的话标着是 Markdown")
    shot(ctx, c, "steward-chats-markdown", "应用：写回来的话画成标题和列表（steward-chats-markdown.png）", "open steward", "steward-tab")
    shot(ctx, c, "steward-chats-markdown-dark", "应用：深色也画出来了（steward-chats-markdown-dark.png）", "appearance dark")
    if app:
        app.do("appearance light")

    # Stopped by the steward in the middle of what it says, that is no reply; an id of nothing is not shown.
    said = lambda: len(ctx.run(chat).has("member.message"))
    had = said()
    ask(ctx, "升级依赖", call("send", {"to": chat, "text": "升级依赖 [work]"}))
    wait(lambda: said() > had, "它说了半句", 30)
    ask(ctx, "先停", call("stop", {"id": chat, "reason": "不需要了"}), call("stop", {"id": "r_no"}))
    wait(lambda: ctx.run(chat).has("session.interrupted"), "停下了", 30)
    time.sleep(3)
    acts = ["".join(s["text"] for s in a["spans"]) for a in server()["messages"][-1]["acts"]]
    c(len(notes(server())) == 2 and "没有停下那件活" in acts and not any("r_no" in a for a in acts), f"停下时说到一半的话不写成回复，没停成的不写内部编号（{acts}）")
    shot(ctx, c, "steward-chats-stopped", "应用：停下以后没有多一张回复（steward-chats-stopped.png）", "open steward", "steward-tab")
    pick = lambda a: a["projects"]["dispatched"]
    st = same_view(ctx, "「今天」列出开的对话", pick, *page("today"), want=bool)
    listed = pick(st["steward"])[0]
    c(listed["solo"] == chat and listed["run"] is None and listed["to"] == d["to"], f"「交出去的」列出这个对话（{listed['state']}）")
    shot(ctx, c, "steward-chats-page", "应用：「今天」画出来了（steward-chats-page.png）", "open steward", "steward-tab today")

    # The person speaks in the chat: theirs from now on, nothing more comes back.
    ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "我自己接着问"})
    wait(lambda: ctx.replied(chat, "我自己接着问"), "用户自己说的这一轮有回复", 60)
    time.sleep(2)
    c(len(notes(server())) == 2, "用户在对话里自己说了话，就算接手，这一轮不再写回管家的对话")

    # What the steward says after them is what the agent is at: Esc takes back nothing, and stops nothing.
    offer = lambda: ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["retract"]
    mine = offer()
    ask(ctx, "让它顺便看看 iOS", call("send", {"to": chat, "text": "[slow] 顺便看看 iOS"}))
    wait(lambda: any("顺便看看 iOS" in e["data"]["prompt"] for e in ctx.run(chat).has("session.prompt")), "管家的话成了新的一轮", 30)
    code, why = ctx.api_error("POST", f"{ctx.at(chat)}/actions", {"type": "retract", "member": "lead", "id": mine["id"]})
    c(mine["text"] == "我自己接着问" and offer() is None and code == 400, f"管家又说了一句以后，用户早先那条不能再撤回（{code}：{why[:40]}）")
    if app:
        app.until(lambda s: (s.get("run") or {}).get("id") == chat and s["run"]["conversations"]["member:lead"]["retract"] is None, "应用也没有可撤回的",
                  f"open solo:{chat}")
        stops = len(ctx.run(chat).has("session.interrupted"))
        app.do("draft member:lead ", "press escape")
        time.sleep(1)
        c(not ctx.run(chat).has("message.retracted") and len(ctx.run(chat).has("session.interrupted")) == stops, "应用：在空输入框按 Esc，管家交代的这一轮照常做")
    ctx.run(chat).act("interrupt", member="lead")

    # A project may be named, a folder's path is refused; its work is 项目主控's, not its default
    # Agent's. A draft declined in the app opens no chat.
    folder, desk = ctx.path("steward-chats", "chats", "notes"), t.project_hub()
    ctx.api("POST", "/api/setup/projects", {"id": "steward-chats-notes", "name": "笔记", "path": folder, "who": {"agent": agent}})
    ask(ctx, "整理笔记里的待办", call("dispatch", {"goal": "整理待办", "project": ctx.path("steward-chats", "elsewhere")}),
        call("dispatch", {"goal": "整理笔记里的待办", "project": "笔记"}))
    said = server()["messages"][-1]["text"]
    st = same_view(ctx, "应用的对话上方列出在项目里做的草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])
    c("的项目：不写 id 调用 status，看有哪些" in said and [(x["project"], x["who"]) for x in d] == [("steward-chats-notes", {"employee": desk})],
      f"管家只能写项目的名字，写文件夹的路径被拒；项目里的事交给项目主控（{d[0]['projectName']} · {d[0]['to']}）")
    press(ctx, f"steward-decline-draft {d[0]['id']}", "POST", f"/api/steward/dispatches/{d[0]['id']}/decline")
    same_view(ctx, "应用里不派这份草稿", drafts, want=lambda x: x == [])
    ctx.api("POST", f"/api/steward/dispatches/{d[0]['id']}/reopen")
    c([x["id"] for x in drafts(server())] == [d[0]["id"]], "点「还是要做」，草稿照原样放回来")
    ctx.api("POST", f"/api/steward/dispatches/{d[0]['id']}/decline")
    c([r["id"] for r in chats()] == [chat], "在应用里不派：草稿在应用和服务端都没了，没有开新的对话")

    # A follow-up passed on from its page to a digital employee: the goal Janus wrote is read
    # first, then it starts a chat of the steward's opening with that goal; the follow-up says
    # whose chat it is and how it stands, and it goes once.
    ask(ctx, "记一下", call("add_follow_up", {"text": "周五前整理好 Safari 白屏的结论", "due": "2099-01-01"}))
    open_ups = lambda a: a["followUps"]["open"]
    st = same_view(ctx, "应用的跟进和服务端一致", open_ups, *page("followUps"), want=bool)
    f = open_ups(st["steward"])[0]
    default = st["steward"]["followUps"]["temporaryWho"] or {}
    c(f["sent"] is None and f["sendable"] and f["project"] is None and st["steward"]["projects"]["temporary"] == "临时对话" and list(default) == ["agent"],
      f"跟进还没交出，没写项目时默认交给一个 Agent 的临时对话（{default}）")
    if app:
        st = app.do(f"steward-follow-up-send {f['id']}", f"steward-follow-up-to loose {json.dumps({'employee': m1})}", "shot steward-follow-up-chat")
        c(st["stewardSend"] == {"id": f["id"], "goal": f["goal"], "project": None, "who": {"employee": m1}}
          and drawn(app.picture("steward-follow-up-chat")),
          "应用：把跟进交给数字员工，先看到 Janus 写好的目标、在哪里做和和谁（steward-follow-up-chat.png）")
    before = [r["id"] for r in chats()]
    press(ctx, "steward-follow-up-confirm", "POST", f"/api/steward/follow-ups/{f['id']}/send", {"who": {"employee": m1}, "goal": f["goal"]})
    sent = wait(lambda: next((r["id"] for r in chats() if r["id"] not in before), None), "跟进交给数字员工，开了一个管家的对话", 30)
    first = next(e for e in ctx.api("GET", ctx.at(sent))["events"] if e["type"] == "user.message")
    c(first["data"].get("text", first["text"]) == f["goal"], "对话的第一条就是用户看过的目标")
    st = same_view(ctx, "应用的跟进写着交给的对话", open_ups, *page("followUps"), want=lambda fs: fs[0]["sent"])
    went = open_ups(st["steward"])[0]["sent"]
    c(went["solo"] == sent and went["to"].startswith("和 ") and went["to"].endswith("的临时对话") and went["open"] == "看对话" and went["line"],
      f"交出后跟进写着{went['to']}，现在{went['line']}，能打开对话")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"who": {"employee": m1}, "goal": f["goal"]})[0] == 400
      and len(chats()) == len(before) + 1, "一条跟进只交一次")
    shot(ctx, c, "steward-follow-up-chat-sent", "应用：交给对话后的跟进画出来了（steward-follow-up-chat-sent.png）", "open steward", "steward-tab followUps")

    # Project memory consolidated: the preference it wrote from the person's correction leaves a
    # follow-up from Janus, suggested to the recruiter; passed on as the page suggests, the
    # recruiter's chat opens with the goal, the memory in it.
    setup = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    recruiter = setup["recruiter"]
    ctx.api("POST", "/api/setup/employees", dict({k: v for k, v in recruiter.items() if k != "seedUpdates"}, agent=t.member_agent["id"]))
    ws = t.project["id"]
    text, err = t.run("整理一下首页").lead().call("remember", {"kind": "fact", "title": "首页用 Vite", "hook": "构建工具", "body": "首页用 Vite 构建。"})
    c(not err, f"负责人先记下一条记忆（{text[:30]}）")
    consolidation = ctx.api("POST", f"/api/projects/{ws}/memories/consolidate")["solo"]
    keeper = t.fake.board(consolidation, "lead")
    text, err = keeper.call("remember", {"kind": "preference", "title": "先给计划再动手", "hook": "用户要先看计划",
                                         "body": "动手之前先列计划，等用户确认。"})
    c(not err, f"整理按用户的纠正记下一条偏好（{text[:30]}）")
    t.fake.wait_call("consolidation prompt")
    t.fake.touch("consolidation-go", "新写 1 条偏好")
    from_memory = lambda a: [f for f in a["followUps"]["open"] if f["source"] == "consolidation"]
    f = wait(lambda: (from_memory(server()) or [None])[0], "整理结束后有一条来自整理的跟进", 60)
    c(f["text"] == f"看看要不要按「{t.project['name']}」项目最近的纠正调整数字员工的做法（1 条：先给计划再动手）"
      and f["sourceLabel"] == "项目记忆整理" and f["sendable"] and f["sent"] is None
      and f["suggest"] == {"employee": "recruiter", "name": recruiter["name"], "label": f"交给{recruiter['name']}"}
      and "先给计划再动手：用户要先看计划" in f["goal"] and "由用户确认后再保存" in f["goal"],
      f"跟进写着来源「项目记忆整理」，建议交给招聘顾问，目标里有这条记忆和请求（{f['text']}）")
    same_view(ctx, "应用的跟进页列出来自整理的跟进", from_memory, *page("followUps"), want=bool)
    if app:
        st = app.do(f"steward-follow-up-send {f['id']}", "shot steward-follow-up-consolidation")
        c(st["stewardSend"]["who"] == {"employee": "recruiter"} and st["stewardSend"]["goal"] == f["goal"]
          and drawn(app.picture("steward-follow-up-consolidation")),
          "应用：主按钮按建议交给招聘顾问，先看到 Janus 写好的目标（steward-follow-up-consolidation.png）")
    before = [r["id"] for r in chats()]
    press(ctx, "steward-follow-up-confirm", "POST", f"/api/steward/follow-ups/{f['id']}/send", {"who": {"employee": "recruiter"}, "goal": f["goal"]})
    sent = wait(lambda: next((r["id"] for r in chats() if r["id"] not in before), None), "交给招聘顾问，开了一个对话", 30)
    first = next(e for e in ctx.api("GET", ctx.at(sent))["events"] if e["type"] == "user.message")
    said = first["data"].get("text", first["text"])
    members = wait(lambda: ctx.api("GET", ctx.at(sent))["run"]["snapshot"].get("members"), "对话的成员准备好", 30)
    c(said == f["goal"] and "先给计划再动手" in said and [m["employee"] for m in members] == ["recruiter"],
      "和招聘顾问的对话第一条就是这个目标，里面有这条记忆")

    # Janus restarts while a chat is at work, twice: the conversation says so once, of that chat alone. More goes on.
    before = [r["id"] for r in chats()]
    ask(ctx, "再查一下首屏", call("dispatch", {"goal": "[slow] 查首屏为什么慢", "to": agent}))
    ctx.api("POST", f"/api/steward/dispatches/{drafts(server())[0]['id']}/send", {"project": "", "who": {"agent": agent}})
    cut = wait(lambda: next((r["id"] for r in chats() if r["id"] not in before), None), "开了一个对话", 30)
    wait(lambda: ctx.run(cut).has("session.prompt"), "它在做", 60)
    restarted = lambda a: [m for m in a["messages"] if m["kind"] == "team" and "Janus 重启了" in m["text"]]
    for _ in range(2):
        ctx.server.stop()
        ctx.server.start()
        wait(lambda: restarted(server()), "管家的对话写明被重启打断", 30)
    time.sleep(1)
    told = restarted(server())
    c(len(told) == 1 and told[0]["parts"]["solo"] == cut and "再说一句，它就接着做" in told[0]["text"],
      f"做到一半时重启两次，管家的对话只写一次，能打开那个对话；空闲的几个对话不写（{told[0]['text']}）")
    ask(ctx, "接着查", call("send", {"to": cut, "text": "接着查首屏"}))
    back = wait(lambda: [m for m in server()["messages"] if m["kind"] == "team" and m["parts"]["solo"] == cut and m not in told], "回复写回来", 60)
    c(len(back) == 1 and "回复：" in back[0]["text"] and "接着查首屏" in back[0]["text"], "跟管家再说一句，那个对话就接着做，回复写回管家的对话")
    same_view(ctx, "应用的对话里也写着被重启打断", restarted, *page(""), want=bool)

    # Its Agent signed out, then out of quota: one line each, with what to do first. Done, it goes on.
    of_cut = lambda a: [m for m in a["messages"] if m["kind"] == "team" and m["parts"]["solo"] == cut]
    for flag, says, todo in (("signed-out-fake", "没有登录，或凭据失效了", "处理好以后再说一句"), ("quota-fake", "的额度用完了", "额度恢复后再说一句")):
        had = len(of_cut(server()))
        t.fake.touch(flag)
        ask(ctx, "再查查", call("send", {"to": cut, "text": "再查查"}))
        wait(lambda: len(of_cut(server())) > had, "管家的对话写明为什么没做完", 60)
        time.sleep(5)  # Janus looks at itself meanwhile, twice.
        why = [m["text"] for m in of_cut(server())[had:]]
        c(len(why) == 1 and says in why[0] and todo in why[0] and "任务页" not in why[0], f"只写一条，写明原因和怎么接着做（{why}）")
        again = [m["text"] for m in server()["messages"] if m["kind"] == "trouble"]
        c(again == [], f"状况提醒不再说一遍（{again}）")
        shot(ctx, c, f"steward-chats-{flag}", f"应用：没做完的原因画出来了（steward-chats-{flag}.png）", "open steward", "steward-tab")
        os.remove(os.path.join(t.fake.dir, flag))
        ask(ctx, "好了", call("send", {"to": cut, "text": "好了，接着查"}))
        wait(lambda: "回复：" in of_cut(server())[-1]["text"], "处理好以后再说一句就接着做", 60)
    same_view(ctx, "应用的对话里也写着这两条", lambda a: [m["text"] for m in of_cut(a)], *page(""), want=bool)

    # The person brings another in: what they do from here on is the person's goal, below what the steward began with.
    said_by = lambda view: [b["by"]["line"] for line in view["lines"].values() if line["kind"] == "bubbles" for b in line["items"] if b["by"]]
    alone = said_by(ctx.api("GET", f"/api/solos/{cut}/view?lang=zh"))
    crew = {"lead": {"agent": agent}, "seats": [{"agent": agent}, {"employee": m1}]}
    chat_act = lambda **body: ctx.api_error("POST", f"/api/solos/{cut}/actions", body)[0] == 200
    wait(lambda: chat_act(type="project", project="steward-chats-notes"), "管家开的对话放进项目", 30)
    wait(lambda: chat_act(type="crew", team=crew), "拉一名数字员工进来", 30)
    ctx.owners.pop(cut, None)
    view = ctx.api("GET", f"/api/runs/{cut}/view?lang=zh")
    c(alone[0].startswith("管家派给") and said_by(view) == alone and view["page"].get("goalBy") is None and "把前面聊的这件事做完" in view["run"]["goal"],
      f"拉人以后，目标是用户自己的，不写管家派的；前面管家说的话照旧（{alone[0]}；{view['run']['goal'][:30]}）")
    if app:
        app.until(lambda s: (s.get("run") or {}).get("id") == cut and s["screen"] == f"run:{cut}", "应用打开变成任务的对话", f"open run:{cut}", "page talk",
                  "shot steward-chats-crew")
        c(drawn(app.picture("steward-chats-crew")), "应用：变成任务的对话画出来了（steward-chats-crew.png）")
