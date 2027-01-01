"""The start page: a team put together for this once, and what is in the way."""

import json
import os
import re

from app import drawn
from lib import git_repo, read_file, wait
from overview import texts
from scenarios import fits, leave, scenario
from teaming import served, team

GOAL = "做一个账本，能导出"
LIN, HAN, SU, QIN = ({"employee": f"ledger-{x}"} for x in ("lead", "han", "su", "qin"))
GATHER = "临时拉一支队伍"


def crew(state):
    """The team the page holds: who leads it and everyone in it; None for one person."""
    now = (state["start"]["who"] or {}).get("team")
    return now and (now["lead"], {s.get("employee") or s["agent"]: s for s in now["seats"]})


def picking(state):
    """The list of people is open, and the one with the teams over them is not."""
    return "找人" in [f["name"] for f in state["fields"]] and GATHER not in state["clickable"]


@scenario("start-team")
def start_team(ctx, c):
    """开始页临时拉队伍：不选人关掉仍是一个人；没人能带队时不能开始；换负责人、开分身、写分工；去别的页再回来，写的话和队伍都在；开始后任务里就是这些人；改过的预设能还原；有事挡着时按钮打开对应的设置页；临时对话没有团队"""
    t = team(ctx, {})
    ctx.api("POST", "/api/setup/employees", {"id": QIN["employee"], "name": "秦越", "duty": "拆任务", "agent": t.lead_agent["id"], "lead": True})
    # An Agent nobody checked, and someone on it.
    ctx.api("POST", "/api/setup/agents", {"id": "unchecked", "name": "没检查过的", "kind": "claude", "auth": "apikey", "envText": "export ANTHROPIC_AUTH_TOKEN=e2e-token"})
    ctx.api("POST", "/api/setup/employees", {"id": "ledger-new", "name": "新来的", "duty": "写文档", "agent": "unchecked"})
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x720", "open start:ledger")
    usual = next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == "ledger")["who"]
    app.until(lambda s: "agent" in usual and s["start"]["who"] == usual, "没换人时交给项目的 Agent", show=lambda s: s["start"])
    app.do(f"start-who {json.dumps(HAN)}")
    st = app.until(lambda s: s["start"]["who"] == HAN and "拉人一起做" in s["clickable"], "这一次换成韩松", show=lambda s: s["start"])
    c("韩松一个人做，你们直接对话。" in st["texts"] and "移除韩松" not in st["clickable"], "一个人做时写明是对话，旁边能拉人")
    st = app.do(f"type {GOAL}")
    c(st["start"]["text"] == GOAL and st["start"]["hindrance"] is None, "写下目标")

    app.do("click 谁来做：韩松", f"click {GATHER}")
    app.until(picking, "选人的列表自己打开", show=lambda s: s["clickable"])
    st = app.do("key escape")
    c(st["start"]["who"] == HAN and "开始" in st["clickable"], "不选人就关掉，仍是韩松一个人，能开始")
    c(st["focused"] == "拉人一起做", f"键盘回到列表下面的按钮（「{st['focused']}」）")

    app.do("click 谁来做：韩松", f"click {GATHER}")
    app.until(picking, "列表又打开了")
    st = app.do("fill 找人 韩松", "click 韩松")
    c(st["start"]["who"] == HAN, "最后一个人去不掉")
    st = app.do("fill 找人 苏禾", "click 苏禾")
    c("找人" in [f["name"] for f in st["fields"]] and {"移除韩松", "移除苏禾"} <= set(st["clickable"]) and "谁来做：临时队伍" in st["clickable"], "加了苏禾，成了临时队伍，列表还开着")
    c(st["start"]["hindrance"] == "队伍里要有一位能当负责人的" and "队伍里要有一位能当负责人的" in st["texts"] and not {"开始", "设为负责人", "存为预设"} & set(st["clickable"]), "两位都不能带队：写明原因，不能开始")
    c(app.do("key escape")["focused"] == "加人", "关掉后键盘在「加人」，不因为换了队伍回到页首")
    st = app.do("start-go")
    c(st["screen"] == "start:ledger" and st["start"]["text"] == GOAL, "硬要开始也不会发出去，写的话还在")
    app.do("shot start-no-lead")

    st = app.do("click 加人", "fill 找人 秦越", "click 秦越", "fill 找人 林舟", "click 林舟", "fill 找人 ", "shot-screen start-gather", "appearance dark", "shot-screen start-gather-dark", "appearance light", "key escape")
    c(crew(st)[0] == QIN and "负责人" in st["texts"] and st["start"]["hindrance"] is None, f"先来的能带队的秦越当负责人（{crew(st)[0]}）")
    st = app.do("click 设为负责人")
    c(crew(st)[0] == LIN and len(crew(st)[1]) == 4, "换成林舟当负责人，四个人都在")
    st = app.do("click 移除林舟")
    c(crew(st)[0] == QIN, "移除负责人，秦越接上")
    st = app.do("click 加人", "fill 找人 林舟", "click 林舟", "key escape", "click 设为负责人", "click 移除秦越")
    c(crew(st)[0] == LIN and set(crew(st)[1]) == {x["employee"] for x in (LIN, HAN, SU)}, "林舟带韩松和苏禾")

    st = app.do("click 苏禾加一个分身", "click 加人", f"fill 找人 {t.member_agent['name']}", f"click {t.member_agent['name']}", "key escape", f"fill {t.member_agent['name']} 这次负责什么 对账")
    seats = crew(st)[1]
    c(seats[SU["employee"]].get("clones") == 2 and "×2" in st["texts"] and seats[t.member_agent["id"]].get("job") == "对账", f"苏禾两个分身，Agent 这次负责对账（{seats}）")
    before = st["start"]["who"]
    app.do("open inbox")
    app.until(lambda s: s["screen"] == "inbox", "去了收件箱")
    app.do("open start:ledger")
    st = app.until(lambda s: "移除苏禾" in s["clickable"], "回到开始页")
    c(st["start"]["text"] == GOAL and st["start"]["who"] == before and "对账" in [f.get("text") for f in st["fields"]], "写的话、队伍和分工都还在")
    app.do("shot start-team", "appearance dark", "shot start-team-dark", "appearance light")
    c(all(drawn(app.picture(p)) for p in ("start-no-lead", "start-gather", "start-gather-dark", "start-team", "start-team-dark")), "没有负责人、选人的列表、拼好的队伍，浅色和深色（start-no-lead.png、start-gather.png、start-gather-dark.png、start-team.png、start-team-dark.png）")
    fits(app, c, "有队伍的开始页")

    app.do("click 开始")
    st = app.until(lambda s: s["screen"].startswith("run:") and (s["run"] or {}).get("members"), "任务打开了", show=lambda s: [s["screen"], s["problems"]])
    run = st["run"]["id"]
    members = wait(lambda: ctx.run(run).detail()["run"]["snapshot"].get("members"), "服务端有成员", 30)
    lead = [m for m in members if m["lead"]]
    c([m.get("employee") for m in lead] == [LIN["employee"]] and sum(m.get("employee") == SU["employee"] for m in members) == 2 and len(members) == 5, f"任务由林舟带，苏禾有两个，共五位（{[m['id'] for m in members]}）")
    c(served(ctx, run)["run"]["goal"] == GOAL, "目标就是写的那句")
    ctx.run(run).act("cancel")

    app.do("open start:ledger")
    st = app.until(lambda s: s["start"]["who"] == usual and "拉人一起做" in s["clickable"], "回到开始页，人选回到项目的 Agent")
    c(st["start"]["text"] == "", "写的话发出去了，框里空了")

    app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}", "click 账本小组")
    st = app.do("click 移除苏禾")
    c("账本小组，这次改过" in st["texts"] and {"更新预设", "另存为新预设", "还原"} <= set(st["clickable"]), "从预设里去掉一个人，写着这次改过")
    st = app.do("click 还原")
    c(st["start"]["who"] == {"preset": "ledger"} and "移除苏禾" in st["clickable"] and "还原" not in st["clickable"], "还原后就是那个预设")

    app.do("click 谁来做：账本小组", f"click {GATHER}")
    st = app.until(lambda s: "临时队伍" in s["texts"] and picking(s), "预设的人留下，成了临时队伍")
    c(crew(st)[0] == LIN and "存为预设" in st["clickable"], "能存成新的预设")
    # The list goes first, and the panel comes once it has: a name filled in before finds no field.
    app.do("key escape", "click 存为预设")
    app.until(lambda s: "名字" in [f["name"] for f in s["fields"]], "存预设的面板打开", show=lambda s: (s["sheet"], s["unknown"]))
    app.do("fill 名字 对账小队", "click 保存")
    st = app.until(lambda s: s["sheet"] is None, "存好了，面板关上")
    kept = next((p["id"] for p in ctx.api("GET", "/api/setup")["presets"] if p["name"] == "对账小队"), None)
    c(kept and st["start"]["who"] == {"preset": kept}, "服务端有了这个预设，这次就交给它")

    # What is in the way: who cannot work is not in the list to pick from, but a preset may have them.
    app.do("start-text 写一页说明", 'start-who {"employee":"ledger-new"}')
    app.until(lambda s: "去检查" in s["clickable"], "写着 Agent 没通过检查，旁边有按钮", show=lambda s: s["start"])
    app.do("shot start-problem", "click 去检查")
    st = app.until(lambda s: s["settings"], "设置打开了")
    c(st["settingsTab"] == "agents", "落在设置的 Agent 页")
    st = app.do("back")
    c(not st["settings"] and st["start"]["text"] == "写一页说明" and st["start"]["who"] == {"employee": "ledger-new"}, "返回后写的话和人选都在")
    c(drawn(app.picture("start-problem")), "提示和按钮（start-problem.png）")

    app.do("open start", "start-project loose")
    st = app.until(lambda s: s["start"]["project"] is None and any(b.startswith("谁来做：") for b in s["clickable"]), "临时对话")
    st = app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}")
    c("找人" in [f["name"] for f in st["fields"]] and not {GATHER, "账本小组", "加人", "拉人一起做"} & set(st["clickable"]), "临时对话只能选一个人，没有团队")
    setup = ctx.api("GET", "/api/setup?lang=zh")
    fixed = next(e["name"] for g in setup["employeeGroups"] if g["fixed"] for e in setup["employees"] if e["id"] in g["employees"])
    st = app.do(f"fill 找人 {fixed}")
    c(fixed in st["texts"] and not any(b.startswith("全选") for b in st["clickable"]), f"选一个人时照旧有「对话」分组的 {fixed}，没有「全选」")
    app.do("key escape")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)


@scenario("at-files")
def at_files(ctx, c):
    """输入 @ 引用项目里的文件：开始页选好项目，紧跟中文打 @ 和几个字母就列出文件，键盘选中后接着写，发出去 Agent 收到的链接指向那个文件；光标在句子中间也行；名字带空格的中文文件、不是 Git 仓库的文件夹一样；列表盖在下面的内容上，输入框不动；没选项目时不弹空菜单"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    name = "预算 终稿.md"
    repo = git_repo(os.path.join(ctx.path("chats"), "账本"), {"README.md": "账本\n", "src/main.rs": "fn main() {}\n", name: "100\n"})
    notes = os.path.join(ctx.path("chats"), "笔记")
    os.makedirs(os.path.join(notes, "2026"))
    with open(os.path.join(notes, "2026", "会议 纪要.md"), "w", encoding="utf-8") as f:
        f.write("x\n")
    made = {n: ctx.api("POST", "/api/setup/projects", {"name": n, "path": p, "who": {"agent": "claude-e2e"}, "readCommits": False})["id"] for n, p in (("账本", repo), ("笔记", notes))}
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x720")
    offered = lambda s: [r["label"] for r in s["start"]["suggestions"]]  # noqa: E731
    links = lambda: re.findall(r"^link (.+)$", ctx.fake.calls(), re.M)  # noqa: E731
    address = lambda *path: "file:///" + os.path.realpath(os.path.join(*path)).replace(os.sep, "/")  # noqa: E731

    def begin(project, typed, label, rest, want, shot):
        """Write `typed` on the start page of `project`, take `label` with the keys, go on with `rest` and send."""
        app.do(f"open start:{made[project]}")
        app.until(lambda s: s["start"]["project"] == made[project] and s["start"]["place"], f"开始页在「{project}」", show=lambda s: s["start"])
        app.do(f"type {typed}")
        st = app.until(lambda s: label in offered(s), f"打「{typed}」后列出 {label}", show=lambda s: s["start"])
        app.do(f"shot {shot}")
        at = offered(st).index(label)
        st = app.do(*[f"key down {at}"] * (at > 0), "key enter", f"letters {rest}")
        text = st["start"]["text"]
        c(st["screen"] == f"start:{made[project]}" and text.endswith(rest) and not text.startswith(typed + rest), f"选中后还在这一页，光标在引用后面，接着写（{text}）")
        before = len(links())
        app.do("click 开始")
        wait(lambda: len(links()) > before, "Agent 收到链接", 60)
        c(links()[before:] == [want], f"链接指向这个文件（{links()[before:]}，{shot}.png）")
        c(drawn(app.picture(shot)), f"输入框下面列出文件（{shot}.png）")
        return app.until(lambda s: s["screen"].startswith("solo:"), "对话打开了")

    begin("账本", "看一下@mai", "@src/main.rs", "的开头", address(repo, "src", "main.rs"), "at-start")
    begin("账本", "对一下@预", "@" + name, "，谢谢", address(repo, name), "at-spaces")
    begin("笔记", "整理@纪", "@2026/会议 纪要.md", "。", address(notes, "2026", "会议 纪要.md"), "at-folder")

    words = "和它对比"
    app.do(f"open start:{made['账本']}", f"type {words}", f"key left {len(words)}", "letters @READ")
    app.until(lambda s: offered(s) == ["@README.md"], "光标在句子开头时也列出文件", show=lambda s: s["start"])
    app.do("shot at-middle")
    st = app.do("key tab", "letters 先看，")
    c(st["start"]["text"] == "@README.md 先看，" + words, f"后面的话还在，光标在引用后面（{st['start']['text']}，at-middle.png）")
    c(drawn(app.picture("at-middle")), "写好的话前面也能引用（at-middle.png）")

    app.do("start-text ", "open start", "start-project loose", "type 看@")
    st = app.do("shot at-loose")
    c(st["start"]["project"] is None and st["start"]["text"] == "看@" and offered(st) == [], "没选项目时打 @ 不弹空菜单（at-loose.png）")
    app.do("start-text ")
    c(not app.do()["unknown"] and not app.do()["problems"], "没有不认的命令，没有出错")


@scenario("plan-mode")
def plan_mode(ctx, c):
    """对话里用 Agent 自己的计划模式：它交出计划时文件没动，对话里看得到全文；没写要改什么时交不回去，写了意见它重写计划；同意后才改文件，输入框下的模式跟着变；深浅色和小窗口"""
    ctx.serve()
    ctx.hire()
    ctx.fake.touch("plan-mode")
    ctx.checked()
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"), {"notes.txt": "hello\n"})
    notes = lambda: read_file(os.path.join(folder, "notes.txt"))  # noqa: E731
    pid = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}, "readCommits": False})["id"]
    ctx.api("POST", "/api/start", {"who": {"agent": "claude-e2e"}, "project": pid, "text": "[change:notes.txt]把它写成两行", "controls": {"mode": "plan"}})
    chat = wait(lambda: next((r["id"] for r in ctx.api("GET", f"/api/records?project={pid}")["records"]), None), "对话建好", 30)
    talk = lambda s: s["run"]["conversations"]["member:lead"]  # noqa: E731
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x720", f"open solo:{chat}")
    ways = {"同意，由它判断要不要问", "同意，改文件前问我", "不做"}
    st = app.until(lambda s: ways <= set(s["clickable"]), "输入框上方是它的几种同意方式", show=lambda s: s["clickable"])
    app.do("shot plan-light", "appearance dark", "shot plan-dark", "appearance light", "size 1024x768", "shot plan-small", "size 1100x720")
    c("把它写成两行" in texts(st) and "模式：plan" in talk(st)["controls"] and notes() == "hello\n", f"对话里看得到计划，文件没动（{talk(st)['controls']}，plan-light/dark/small.png）")
    c("让它改" not in st["clickable"] and all(drawn(app.picture(f"plan-{x}")) for x in ("light", "dark", "small")), "没写要改什么时交不回去")
    app.do("fill 要改什么 每行前面加上日期", "click 让它改")
    st = app.until(lambda s: ways <= set(s["clickable"]) and "要它改" in texts(s), "照意见重写了计划", show=lambda s: s["texts"])
    c(notes() == "hello\n", "第二份计划出来时文件还是没动")
    app.do("click 同意，改文件前问我")
    wait(lambda: "每行前面加上日期" in notes(), "同意后改了文件", 60)
    st = app.until(lambda s: "模式：default" in talk(s)["controls"] and "已同意" in texts(s), "模式跟着变，写着已同意", show=talk)
    c(not st["unknown"] and not st["problems"], "没有不认的命令，没有出错")
