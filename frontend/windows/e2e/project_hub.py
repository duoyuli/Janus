"""Straight to a chat with 项目主控 from a project, and the default digital employees that always stay."""

from app import drawn
from lib import git_repo, wait
from scenarios import fits, leave, scenario, served

PROJECT_HUB, ADD = {"employee": "project-hub"}, "在账本里新建"
TEXT = "发票导出成 CSV"


def put(ctx, id_="project-hub", **changes):
    """One of the digital employees changed, as its page saves it."""
    now = served(ctx, "employees")[id_]
    ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in now.items() if k != "seedUpdates"}, **changes})


@scenario("project-hub-entry")
def project_hub_entry(ctx, c):
    """项目旁的「+」第一行是项目主控：点一下就在它的新对话里，项目和人都选好，光标在输入框，打字就能发并收到回复，发之前不建对话；主控旁边没有「拉人一起做」，换成别人就有；项目页旁边的按钮和对话的菜单一样；还没选 Agent 时说明缺什么；「对话或团队任务」和「值班」照旧；深色、英文、小窗口"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    folder = git_repo(ctx.path("work", "chats", "账本"), {"README.md": "ledger\n"})
    pid = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    records = lambda: ctx.api("GET", f"/api/records?project={pid}")["records"]  # noqa: E731
    put(ctx, name="小林")
    line = ctx.api("GET", "/api/setup?lang=zh")["projectHub"]["line"]
    app = ctx.open()
    app.ready()
    there = lambda s: s["screen"] == f"start:{pid}" and s["start"]["who"] == PROJECT_HUB and s["start"]["project"] == pid  # noqa: E731

    st = app.until(lambda s: {"小林", "对话或团队任务", "值班"} <= set(s["clickable"]), "「+」打开三行", "appearance light", "size 1100x720", "open inbox", f"click {ADD}", show=lambda s: s["clickable"])
    c(line in st["texts"], f"第一行是主控现在的名字和服务端写的说明（{line}）")
    app.do("shot-frame project-hub-add", "key escape", "appearance dark", "size 1024x768", f"click {ADD}", "shot-frame project-hub-add-dark", "key escape", "appearance light", "size 1100x720")
    c(drawn(app.picture("project-hub-add")) and drawn(app.picture("project-hub-add-dark")), "浅色和深色小窗口（project-hub-add.png、project-hub-add-dark.png）")
    app.until(lambda s: s["sheet"] == "loop:new", "「值班」打开新建值班", f"click {ADD}", "click 值班")
    app.do("close-sheet")

    # Not on an Agent yet: the page the person knows says so.
    st = app.until(lambda s: there(s) and s["start"]["problems"], "没选 Agent 时也进它的新对话", f"click {ADD}", "click 小林", show=lambda s: (s["screen"], s["start"]))
    app.do("shot project-hub-no-agent")
    c("开始" not in st["clickable"], f"说明缺什么，不能开始（{st['start']['problems']}，project-hub-no-agent.png）")
    put(ctx, agent="claude-e2e")

    # From another page, and on the start page itself with someone else picked.
    for where in ("inbox", f"start:{pid}"):
        app.until(lambda s: s["screen"] == where, "先在别处", f"open {where}")
        app.until(lambda s: there(s) and s["start"]["place"] and not s["start"]["problems"], "点一下，项目和人都选好", f"click {ADD}", "click 小林", show=lambda s: (s["screen"], s["start"]))
        st = app.do(f"letters {TEXT}")
        c(st["start"]["text"] == TEXT, f"光标就在输入框，直接打字（从 {where} 来，焦点在「{st['focused']}」，写了 {st['start']['text']!r}）")
        c("拉人一起做" not in st["clickable"] and "小林一个人做，你们直接对话。" in st["texts"], f"主控旁边没有「拉人一起做」（{st['clickable']}）")
        app.do("shot project-hub-ready", "start-text ")
    c(not records(), "发之前没有建对话（project-hub-ready.png）")
    app.do("click 谁来做：小林", "fill 找人 小周", "click 小周")
    app.until(lambda s: "拉人一起做" in s["clickable"], "换成别人，能拉人一起做", show=lambda s: s["clickable"])
    app.do(f"click {ADD}", "click 小林")
    app.do(f"letters {TEXT}", "key enter")
    chat = wait(records, "发出后有了对话", 60)[0]["id"]
    wait(lambda: any(TEXT in e["data"].get("text", "") for e in ctx.run(chat).has("member.message")), "主控回复", 60)
    app.until(lambda s: s["screen"] == f"solo:{chat}" and s["run"]["loaded"], "打开的就是这个对话")
    members = ctx.api("GET", ctx.at(chat))["run"]["snapshot"]["members"]
    c([m["employee"] for m in members] == ["project-hub"] and len(records()) == 1, "只有一个对话，是和主控的，收到了回复")

    # The same way beside the box on the project's page, and in a record's menu.
    app.until(lambda s: "和小林聊" in s["clickable"], "项目页上也有", f"open project:{pid}", "shot project-hub-project", show=lambda s: s["clickable"])
    fits(app, c, "有主控按钮的项目页")
    app.until(there, "点了也进它的新对话", "click 和小林聊")
    c(app.do(f"letters {TEXT}")["start"]["text"] == TEXT, "从项目页来，光标也在输入框（project-hub-project.png）")
    title = records()[0]["title"]
    app.do("start-text ", f"open project:{pid}")
    st = app.do(f"menu {title}")
    c({"在这个项目里新建", "和小林聊"} <= set(st["clickable"]), "对话的右键菜单里也有")
    app.until(there, "从菜单也进它的新对话", "click 和小林聊")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)

    put(ctx, name="Project Hub for the Ledger and Everything Around It")
    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    st = app.until(lambda s: "Chat or Team Task" in s["clickable"], "英文的「+」", "size 1024x768", f"open project:{pid}", "shot project-hub-project-english", "click New in 账本", "shot-frame project-hub-add-english")
    said = ctx.api("GET", "/api/setup?lang=en")["projectHub"]["line"]
    c(said in st["texts"] and said.isascii(), f"说明是英文，名字很长也放得下（{said}，project-hub-add-english.png、project-hub-project-english.png）")


@scenario("employees-fixed")
def employees_fixed(ctx, c):
    """「对话」组在最上面；老友、招聘顾问、项目主控能改，页面和菜单里没有归档、删除，分组只写着，这一组没有重命名；硬要归档、删除被服务端拒绝，改了名也一样；自己放进这一组的人照样能归档、删除"""
    ctx.serve()
    ctx.hire()
    put(ctx, ctx.employee, group="对话", name="小周")
    put(ctx, name="小林")
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: s["employeeEdit"] and "历史版本" in s["clickable"], "主控的设置", "appearance light", "size 1100x720", "open settings:employees", "click 小林", "shot employees-fixed")
    group = ctx.api("GET", "/api/setup?lang=zh")["employeeGroups"][0]
    c(group["title"] == "对话" and group["fixed"] and [t for t in st["texts"] if t in ("对话", "产品研发")][0] == "对话", "「对话」组排在最上面（employees-fixed.png）")
    # What stands beside each is there: 试聊, to read only (its Agent is not chosen, so it cannot be clicked), and 换头像 before the words 分组.
    c("试聊" in st["texts"] and "归档" not in st["clickable"], "页面上有试聊，没有归档")
    c("换头像" in st["clickable"] and "分组" in st["texts"] and "分组" not in st["clickable"], "分组只写着，不是按钮")
    st = app.do("click 小林的更多操作")
    c("导出为文件…" in st["clickable"] and not {"归档", "删除…"} & set(st["clickable"]), "它的菜单里没有归档和删除")
    st = app.do("key escape", "click 对话的整组操作")
    c("整组改用 Agent" in st["clickable"] and "重命名…" not in st["clickable"], "这一组不能重命名，照样能整组改用别的 Agent")
    st = app.do("key escape", "click 小周")
    c({"归档", "分组"} <= set(st["clickable"]), "同一组里自己的人照样能归档、换分组")
    st = app.do("click 小林", "fill 职责 管账本", "key ctrl-s")
    app.until(lambda s: not s["employeeEdit"]["dirty"], "保存好了")
    c(served(ctx, "employees")["project-hub"]["duty"] == "管账本", "改职责保存到服务端")
    for id_ in ("friend", "recruiter", "project-hub"):
        for what, method, path in (("删除", "DELETE", f"/api/setup/employees/{id_}"), ("归档", "POST", f"/api/employees/{id_}/archive")):
            code, said = ctx.api_error(method, path)
            c(code == 400 and "是 Janus 自带的" in said and id_ in served(ctx, "employees"), f"{id_} 不能{what}，写明原因（{code}）")
    app.do("appearance dark", "shot employees-fixed-dark", "appearance light")
    c(drawn(app.picture("employees-fixed")) and drawn(app.picture("employees-fixed-dark")), "浅色和深色（employees-fixed.png、employees-fixed-dark.png）")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
