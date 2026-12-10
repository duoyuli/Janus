"""Chats with an Agent itself, in a project of the person's own
(docs/decisions/20261204-chats_with_agents_in_folders.md)."""

import os
from urllib.parse import quote

from app import drawn
from lib import git_repo, read_file, wait
from scenarios import scenario


@scenario("project-chats", budget=60)
def project_chats(ctx, c):
    """在项目里和 Agent 对话：新对话页只有输入框，选项目和 Agent 后看到服务端写的说明（直接改、分支、没提交的文件），输入框下是 Agent 的会话选项、开始前就能选，写下的话发出即开始、会话一开就用选的值；对话直接在项目文件夹里改，侧栏行尾写项目名；同一个文件夹再开对话时提醒；团队的「在这里对话」选好它的目录；设置里「试聊」直接进入和数字员工的对话；删除对话不碰项目文件夹"""
    t = ctx.team("project-chats", members=("m1",))
    agent = t.member_agent["id"]
    # The stand-in agent answers as in a chat in a directory whose path has `/chats/` in it.
    project = git_repo(ctx.path("project-chats", "chats", "notes"), {"README.md": "notes\n"})
    with open(os.path.join(project, "todo.md"), "w") as f:
        f.write("not committed\n")
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(agent) == "ok", "Agent 检查通过", 90)

    note = ctx.api("GET", f"/api/chats/project?path={quote(project)}")
    c("直接在这个文件夹里改" in note["line"] and "分支" in note["line"] and "1 个文件有没提交的改动" in note["line"] and note["warnings"] == [],
      f"选了项目：服务端说明直接改、分支和没提交的文件数（{note['line']}）")
    code, _ = ctx.api_error("POST", "/api/chats", {"agent": agent, "project": os.path.join(project, "nowhere")})
    c(code == 400, f"不存在的文件夹不能开对话（{code}）")
    code, _ = ctx.api_error("POST", "/api/chats", {"agent": agent, "employee": t.member("m1")})
    c(code == 400, f"只能选一个聊天对象（{code}）")

    drafted = ctx.api("POST", "/api/chats/draft", {"agent": agent, "controls": {"mode": "read-only"}})["controls"]
    c([x["label"] for x in drafted] == ["模式：Read-Only"], f"开始前选的会话选项按会话的写法标出（{[x['label'] for x in drafted]}）")

    text = "把 README 改短"
    if ctx.app:
        st = ctx.app.until(lambda s: s["newChat"]["line"] == note["line"], "新对话页选好 Agent 和项目，显示服务端写的说明",
                           "open new-chat", f"chat-with agent:{agent}", f"chat-project {project}", "shot new-chat-project")
        nc = st["newChat"]
        c(nc["with"] == f"agent:{agent}" and nc["name"] == t.member_agent["name"] and nc["permission"] and nc["project"] == project,
          f"应用：输入框下是 Agent 的名字、开始时的权限模式和选的项目（{nc['name']} · {nc['permission']} · {nc['project']}）")
        c(drawn(ctx.app.picture("new-chat-project")), "应用：新对话页只有输入框和下面一行（new-chat-project.png）")
        c(nc["controls"] and nc["controls"][0].startswith("模式："), f"应用：输入框下是 Agent 的会话选项（{nc['controls']}）")
        st = ctx.app.until(lambda s: s["newChat"]["controls"] == ["模式：Read-Only"], "选了模式后输入框下跟着变",
                           "chat-control mode read-only", "shot new-chat-controls")
        st = ctx.app.do(f"chat-draft {text}", "chat-send")
        c(st["newChat"]["draft"] == "" and st["newChat"]["project"] == "", "应用：发出后输入框和项目清空，进入对话")
    else:
        ctx.api("POST", "/api/chats", {"agent": agent, "project": project, "text": text, "controls": {"mode": "read-only"}})
    chat = wait(lambda: next((r["id"] for r in ctx.api("GET", "/api/runs?kind=chat")["runs"] if r["title"] == text), None), "对话以写下的话为标题", 30)
    wait(lambda: ctx.replied(chat, text), "Agent 回复写下的第一条消息", 60)
    row = ctx.api("GET", f"/api/runs/{chat}")["run"]
    c(os.path.realpath(row["workdir"]) == os.path.realpath(project) and row["snapshot"]["chat"] == {"with": "agent", "dir": "project"},
      f"对话直接在项目文件夹里，快照记下和 Agent、在项目里（{row['workdir']}，{row['snapshot']['chat']}）")
    c(not os.path.exists(os.path.join(ctx.home, "work", "chats", chat)), "在项目里的对话不另建自己的目录")
    c(row["snapshot"]["members"][0]["session"].get("mode") == "read-only" and 'set mode "read-only"' in t.fake.calls(),
      f"会话一开就用开始前选的模式（{row['snapshot']['members'][0]['session']}）")
    listed = next(r for r in ctx.api("GET", "/api/runs?kind=chat")["runs"] if r["id"] == chat)
    c(listed["project"] == "notes", f"对话列表带着项目名（{listed['project']}）")
    projects = [p["name"] for p in ctx.api("GET", "/api/chats/projects")["projects"]]
    c(projects and projects[0] == "notes", f"「选项目」先列最近开过对话的项目（{projects}）")
    again = ctx.api("GET", f"/api/chats/project?path={quote(project)}")
    c(len(again["warnings"]) == 1 and text in again["warnings"][0], f"同一个文件夹里再开对话时提醒开着的那个（{again['warnings']}）")
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: any(x["id"] == chat and x["project"] == "notes" for x in s["chats"]),
                    "对话打开，侧栏这一行的行尾写项目名", pages=("open run:" + chat,))
        ws = t.ws
        st = ctx.app.until(lambda s: s["newChat"]["project"] == ws["path"] and s["newChat"]["line"], "团队的「在这里对话」选好它的目录",
                           f"chat-in {ws['path']}")
        c("分支" in st["newChat"]["line"], f"应用：从团队进来时项目已选好，输入框下是它的说明（{st['newChat']['line']}）")
        ctx.app.do("chat-project ")
        # 试聊 in Settings › 数字员工: straight into a chat with the employee, in a directory of its own.
        employee = t.member("m1")
        ctx.app.do("open settings:employees", f"try-chat {employee}")
        tried = wait(lambda: next((r for r in ctx.api("GET", "/api/runs?kind=chat")["runs"]
                                   if r["snapshot"]["members"][0]["employee"] == employee and r["id"] != chat), None), "试聊开了和数字员工的对话", 30)
        ctx.wait_open(tried["id"])
        st = ctx.app.until(lambda s: tried["id"] in s["screen"], "应用打开试聊的对话")
        c(st["settings"] is False, "应用：从设置 › 数字员工试聊，跳到对话时设置浮层关上了")
        c(tried["snapshot"]["chat"] == {"with": "employee", "dir": "own"} and tried["project"] is None and tried["title"] != text,
          f"应用：试聊直接开了和数字员工的对话，在它自己的目录里，等用户先说（{tried['snapshot']['chat']}）")
        ctx.api("DELETE", f"/api/runs/{tried['id']}")

    ctx.api("DELETE", f"/api/runs/{chat}")
    c(read_file(os.path.join(project, "todo.md")) == "not committed\n" and read_file(os.path.join(project, "README.md")) == "notes\n",
      "删除对话不碰项目文件夹里的文件")
