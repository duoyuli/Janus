"""An agent's own plan mode in a chat, from the start page to the file it changes."""

import os

from app import drawn
from lib import git_repo, read_file, wait
from scenarios import scenario


@scenario("plan-mode", budget=90)
def plan_mode(ctx, c):
    """对话里用 Agent 自己的计划模式：开始页和输入框下都能选，叫法用 Agent 的；它交出计划时文件没动，对话里看得到全文，卡片给出它的几种同意方式；没写要改什么时交不回去，写了意见它重写计划，文件还是没动；同意后才改文件，模式按选的那种变；团队里选不到"""
    t = ctx.team("plan-mode", members=("m1",))
    t.fake.touch("plan-mode")
    agent = t.member_agent["id"]
    # The stand-in agent answers as in a chat in a directory whose path has `/chats/` in it.
    project = git_repo(ctx.path("plan-mode", "chats", "notes"), {"notes.txt": "hello\n"})
    notes = os.path.join(project, "notes.txt")
    pid = ctx.api("POST", "/api/setup/projects", {"path": project, "who": {"agent": agent}, "readCommits": False})["id"]
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(agent) == "ok", "Agent 检查通过", 90)

    def modes(controls):
        return next(([o["value"] for o in x["options"]] for x in controls if x["id"] == "mode"), [])

    drafted = ctx.api("POST", "/api/start/draft?lang=zh", {"project": pid})["controls"]
    c("plan" in modes(drafted) and next(x for x in drafted if x["id"] == "mode")["current"] != "plan", f"开始前能选计划模式，默认不是它（{modes(drafted)}）")

    text = "[change:notes.txt]把它写成两行"
    if ctx.app:
        ctx.app.until(lambda s: s["start"]["project"] == pid and s["start"]["controls"], "开始页选好项目", "open start", f"start-project {pid}")
        st = ctx.app.until(lambda s: "模式：plan" in s["start"]["controls"], "输入框下选好计划模式", "start-control mode plan", "shot plan-start")
        c(drawn(ctx.app.picture("plan-start")), f"应用：开始页选了计划模式（{st['start']['controls']}，plan-start.png）")
        ctx.app.do(f"start-text {text}", "start-go")
    else:
        ctx.api("POST", "/api/start", {"who": {"agent": agent}, "project": pid, "text": text, "controls": {"mode": "plan"}})
    chat = wait(lambda: next((r["id"] for r in ctx.api("GET", f"/api/records?project={pid}")["records"]), None), "对话建好", 30)

    def view():
        return ctx.api("GET", f"{ctx.at(chat)}/view?lang=zh&session=member:lead")

    def asks(other=None):
        return wait(lambda: next((x for x in view()["cards"] if x["kind"] == "plan" and x["key"] != other), None), "它交出计划", 60)

    first = asks()
    c("把它写成两行" in first["text"] and read_file(notes) == "hello\n", f"交出计划时文件没动（{first['text']!r}）")
    ways = [a["label"] for a in first["actions"]]
    c(ways == ["同意，由它判断要不要问", "同意，改文件前问我", "不做"], f"怎样接着做由用户选（{ways}）")
    c(view()["capsule"]["text"] not in ("执行中", "Running"), f"等用户定，不显示成还在做（{view()['capsule']['text']}）")
    change = "每行前面加上日期"

    def shown(s, key):
        r = s.get("run") or {}
        return r.get("id") == chat and any(x["key"] == key for x in r["cards"]) and r["conversations"]["member:lead"]["asked"]

    if ctx.app:
        st = ctx.app.until(lambda s: shown(s, first["key"]), "应用里出计划", f"open solo:{chat}", "shot plan-asks")
        said = st["run"]["conversations"]["member:lead"]["asked"][-1]
        c(said["text"] == first["text"] and said["you"] and drawn(ctx.app.picture("plan-asks")), f"应用：对话里是计划全文（{said['asked']}，plan-asks.png）")
        c(all(x in st["clickable"] for x in ways) and st["run"]["dock"] is None, "应用：输入框上方是几种答法，计划不用快捷键同意")
        c("让它改" not in st["clickable"], "应用：没写要改什么时交不回去")
        for look in ("light", "dark"):
            ctx.app.do(f"appearance {look}", f"card-note {first['key']} {change}", f"shot plan-change-{look}")
        ctx.app.do("size 900x620", "shot plan-narrow", "size 1280x860", "appearance system")
        ctx.app.do("click 让它改")
    else:
        code, _ = ctx.api_error("POST", f"{ctx.at(chat)}/actions", dict(first["reply"]["body"], note="", option="nope"))
        c(code == 400, f"计划没有的答法被拒绝（{code}）")
        ctx.api("POST", f"{ctx.at(chat)}/actions", dict(first["reply"]["body"], note=change))

    second = asks(first["key"])
    c(change in second["text"] and read_file(notes) == "hello\n", f"照意见重写了计划，文件还是没动（{second['text']!r}）")
    if ctx.app:
        st = ctx.app.until(lambda s: shown(s, second["key"]), "应用里出改过的计划", "shot plan-again")
        before = st["run"]["conversations"]["member:lead"]["asked"][-2]
        c(before["state"] == "要它改" and before["text"] == first["text"], f"应用：上一份计划留在对话里，写明要它改（{before['answer']}，plan-again.png）")
        ctx.app.do("click 同意，改文件前问我")
    else:
        ctx.api("POST", f"{ctx.at(chat)}/actions", second["actions"][1]["body"])
    wait(lambda: read_file(notes) != "hello\n", "同意后改了文件", 60)
    c(change in read_file(notes), f"同意后才改文件（{read_file(notes)!r}）")
    now = wait(lambda: next((x for x in view()["sessions"]["member:lead"]["controls"] if x["id"] == "mode" and x["current"] == "default"), None), "模式按选的变", 30)
    c("plan" in modes([now]), f"同意后回到选的那种模式，计划模式还能再选（{now['label']}）")
    if ctx.app:
        st = ctx.app.until(lambda s: s["run"]["conversations"]["member:lead"]["asked"][-1]["state"] == "已同意" and not s["run"]["cards"], "应用里计划已同意", "shot plan-done")
        c("模式：default" in st["run"]["conversations"]["member:lead"]["controls"], f"应用：输入框下的模式跟着变（{st['run']['conversations']['member:lead']['controls']}，plan-done.png）")

    # A team's agents answer to each other, not to the person: none of them plans.
    run = t.run("一起做一件事")
    run.wait_event("session.controls", actor="lead")
    lead = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=member:lead")["sessions"]["member:lead"]["controls"]
    c("plan" not in modes(lead), f"团队的负责人选不到计划模式（{[x['label'] for x in lead]}）")
    run.act("control", member="lead", id="mode", value="plan", via="config")
    refused = run.wait_event("session.control", actor="lead", data__failed=True)
    c(refused["data"]["error"] == "计划模式只在对话里用", f"直接发也换不过去，会话里写明原因（{refused['data']['error']}）")
    after = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh&session=member:lead")["sessions"]["member:lead"]["controls"]
    c([x["label"] for x in after] == [x["label"] for x in lead], f"负责人的模式没变（{[x['label'] for x in after]}）")
    run.finish("## 结论\n做完了")
