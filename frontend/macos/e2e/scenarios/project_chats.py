"""One person at work in a project: a chat with an Agent itself in the project's folder
(docs/domains/20261120-chats.md)."""

import json
import os

from app import drawn
from lib import Mcp, git_repo, read_file, wait
from scenarios import listed, scenario


@scenario("project-chats", budget=60)
def project_chats(ctx, c):
    """一个人在项目里做：开始之前服务端说明在哪里做（直接改、分支、没提交的文件）、会用的会话选项，写下的话发出即开始、会话一开就用选的值；对话直接在项目文件夹里改，不另建副本，读得到项目的共享资料，能查也能记项目记忆；侧栏列在这个项目下；同一个文件夹再开一件事时提醒；设置里「试聊」直接进入和数字员工的对话；删除对话不碰项目文件夹"""
    t = ctx.team("project-chats", members=("m1",))
    agent = t.member_agent["id"]
    # The stand-in agent answers as in a chat in a directory whose path has `/chats/` in it.
    project = git_repo(ctx.path("project-chats", "chats", "notes"), {"README.md": "notes\n"})
    made = ctx.api("POST", "/api/setup/projects", {"path": project, "who": {"agent": agent}, "sharedContext": "一行只写一件事", "readCommits": False})
    pid = made["id"]
    c(made["name"] == "notes", f"没起名的项目用文件夹的名字（{made['name']}）")
    with open(os.path.join(project, "todo.md"), "w") as f:
        f.write("not committed\n")
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(agent) == "ok", "Agent 检查通过", 90)

    def draft(**body):
        return ctx.api("POST", "/api/start/draft?lang=zh", dict({"project": pid}, **body))

    note = draft()
    c(note["who"] == {"agent": agent} and note["team"] is False and note["problems"] == [], f"不选人时用项目默认交给的那个（{note['whoName']}）")
    c(note["place"]["folder"] == project and note["place"]["line"].startswith("直接改这个文件夹") and note["place"]["branch"]
      and len(note["uncommitted"]["files"]) == 1 and note["uncommitted"]["canCarry"] is False and note["warnings"] == [],
      f"开始之前：服务端说明直接改、分支和没提交的文件数（{note['place']}，{note['uncommitted']}）")
    code, _ = ctx.api_error("POST", "/api/start", {"who": {"agent": agent}, "project": "nowhere"})
    c(code == 400, f"不存在的项目不能开对话（{code}）")
    code, _ = ctx.api_error("POST", "/api/start", {"who": {"agent": agent, "employee": t.member("m1")}, "project": pid})
    c(code == 400, f"只能选一个聊天对象（{code}）")

    drafted = draft(controls={"mode": "read-only"})["controls"]
    c([x["label"] for x in drafted] == ["模式：Read-Only"], f"开始前选的会话选项按会话的写法标出（{[x['label'] for x in drafted]}）")

    text = "把 README 改短"
    if ctx.app:
        st = ctx.app.until(lambda s: s["start"]["project"] == pid and s["start"]["place"] == note["place"]["line"], "开始页选好项目，显示服务端写的说明",
                           "open start", f"start-project {pid}")
        page = st["start"]
        c(page["who"] == {"agent": agent} and page["whoName"] == t.member_agent["name"] and page["uncommitted"] == note["uncommitted"]["line"],
          f"应用：不选人时就是项目默认交给的那个，还有没提交的文件（{page['whoName']}，{page['uncommitted']}）")
        st = ctx.app.until(lambda s: s["start"]["who"] == {"agent": agent} and s["start"]["controls"], "选好 Agent，输入框下是它的会话选项",
                           f'start-who {json.dumps({"agent": agent})}', "shot start-project")
        c(st["start"]["controls"][0].startswith("模式：") and st["start"]["hindrance"] and drawn(ctx.app.picture("start-project")),
          f"应用：输入框下是 Agent 的会话选项，还没写要做什么时开始不了（{st['start']['controls']}，{st['start']['hindrance']}，start-project.png）")
        ctx.app.until(lambda s: s["start"]["controls"] == ["模式：Read-Only"], "选了模式后输入框下跟着变", "start-control mode read-only", "shot start-controls")
        st = ctx.app.do(f"start-text {text}", "start-go")
        c(st["start"]["text"] == "" and st["screen"].startswith("solo:"), f"应用：开始后输入框清空，进入对话（{st['screen']}）")
    else:
        ctx.api("POST", "/api/start", {"who": {"agent": agent}, "project": pid, "text": text, "controls": {"mode": "read-only"}})

    def records():
        return ctx.api("GET", f"/api/records?project={pid}")["records"]

    chat = wait(lambda: next((r["id"] for r in records() if r["title"] == text), None), "对话以写下的话为标题", 30)
    wait(lambda: ctx.replied(chat, text), "Agent 回复写下的第一条消息", 60)
    row = ctx.api("GET", ctx.at(chat))["run"]
    c(os.path.realpath(row["workdir"]) == os.path.realpath(project) and row["snapshot"]["project"]["id"] == pid
      and row["snapshot"]["members"][0]["agent"] == agent and row["snapshot"]["members"][0]["employee"] == "",
      f"对话直接在项目文件夹里，快照记下和 Agent 本身、在哪个项目里（{row['workdir']}，{row['snapshot']['project']['name']}）")
    c(not os.path.exists(os.path.join(ctx.home, "work", "chats", chat)), "在项目里的对话不另建自己的目录")
    c(row["snapshot"]["members"][0]["session"].get("mode") == "read-only" and 'set mode "read-only"' in t.fake.calls(),
      f"会话一开就用开始前选的模式（{row['snapshot']['members'][0]['session']}）")
    item = next(r for r in records() if r["id"] == chat)
    c((item["project"], item["projectName"]) == (pid, "notes") and item["people"][0]["agentKind"] == "claude",
      f"列表里它带着项目名，头像是 Agent 的（{item['projectName']}，{item['people'][0]['agentKind']}）")
    bar = next(p for p in ctx.api("GET", "/api/sidebar")["projects"] if p["id"] == pid)
    c([r["id"] for r in bar["records"]] == [chat], f"侧栏里它列在项目「{bar['name']}」下")
    # What goes with the project reaches one person as it reaches a team: its shared context and its memory.
    layer = "\n".join(e["data"]["prompt"] for e in ctx.run(chat).has("session.prompt"))
    c("一行只写一件事" in layer and "项目记忆：" in layer, "一个人做时也带上项目的共享资料，知道有项目记忆")
    janus = Mcp(t.fake.urls(chat)[-1])
    said, err = janus.call("remember", {"kind": "fact", "basis": "said", "title": "README 要短", "hook": "写 README 时", "body": "用户要 README 只留一屏。"})
    kept = ctx.api("GET", f"/api/projects/{pid}/memories?lang=zh")["memories"]
    c(not err and [m["title"] for m in kept] == ["README 要短"] and kept[0]["recordId"] == chat, f"一个人做时能记项目记忆，记着是哪个对话写的（{said[:40]}）")
    again = draft()
    c(len(again["warnings"]) == 1 and text in again["warnings"][0], f"同一个文件夹里再开一件事时提醒开着的那个（{again['warnings']}）")
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: listed(s, pid)[chat]["people"] == [t.member_agent["name"]] and chat not in [x["id"] for x in s["sidebar"]["loose"]],
               "对话打开，侧栏把它列在项目下，不在临时对话里", pages=("open solo:" + chat,))
        st = ctx.app.until(lambda s: s["start"]["project"] == pid and s["start"]["warnings"], "从项目页开始时项目已选好",
                           f"open project:{pid}", f"open start:{pid}", "shot start-warned")
        c(st["start"]["warnings"] == again["warnings"] and drawn(ctx.app.picture("start-warned")),
          f"应用：从项目页进来时项目已选好，提醒这里开着另一件事（{st['start']['warnings']}，start-warned.png）")
        # 试聊 in Settings › 数字员工: straight into a chat with the employee, in a directory of its own.
        employee = t.member("m1")
        ctx.app.do("open settings:employees", f"try-chat {employee}")
        tried = wait(lambda: next((r for r in ctx.api("GET", "/api/records?loose=1&limit=500")["records"]
                                   if r["people"][0]["id"] == employee), None), "试聊开了和数字员工的对话", 30)
        ctx.wait_open(tried["id"])
        st = ctx.app.until(lambda s: tried["id"] in s["screen"], "应用打开试聊的对话")
        c(st["settings"] is False, "应用：从设置 › 数字员工试聊，跳到对话时设置浮层关上了")
        c(tried["project"] is None and tried["title"] != text and os.path.join("work", "chats", tried["id"]) in tried["workdir"],
          f"应用：试聊直接开了和数字员工的临时对话，在它自己的目录里，等用户先说（{tried['workdir']}）")
        ctx.api("DELETE", ctx.at(tried['id']))

    ctx.api("DELETE", ctx.at(chat))
    c(read_file(os.path.join(project, "todo.md")) == "not committed\n" and read_file(os.path.join(project, "README.md")) == "notes\n",
      "删除对话不碰项目文件夹里的文件")
