"""A chat whose digital employee hands work out: what it handed out, what of it waits on the person, and what comes back."""

import host_windows
from app import drawn
from lib import git_repo, handed_out, wait
from scenarios import fits, leave, scenario, served
from talking import lead

HUB = "项目主控"
# The Agent of `ctx.hire`, which 小周 is on too: work goes to it as itself.
AGENT, AGENT_NAME = "claude-e2e", "Claude Code"


def give(board, goal, title, who):
    """The scripted agent of the chat hands `goal` out under `title`, its first line, to `who`, an Agent or a team, by id or name; the id of the record it became."""
    return handed_out(board, to=who, goal=f"{title}\n\n{goal}")


def work(ctx, hub, lang="zh"):
    """What the chat handed out, as the service says it stands: by title."""
    page = ctx.api("GET", f"{ctx.at(hub)}/view?lang={lang}")["page"]["dispatched"]
    return {} if page is None else {i["title"]: i for i in page["items"]}


@scenario("dispatch")
def dispatch(ctx, c):
    """项目主控派活：一件事一张卡片，顶部一行写着几件在做、几件等你；在右侧打开、铺满、直接说话；它的审批在主控的对话里答；右上角不能拉人；停一件先确认；交回的结果收成一行；侧栏收在主控下面；深色、英文、小窗口"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    ctx.api("POST", "/api/setup/employees", {**served(ctx, "employees")["project-hub"], "agent": "claude-e2e"})
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    folder = git_repo(ctx.path("work", "chats", "账本"), {"README.md": "ledger\n"})
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    hub = ctx.api("POST", "/api/start", {"who": {"employee": "project-hub"}, "project": project, "text": "把发票合计和依赖都弄好"})["id"]
    chat = ctx.run(hub)
    wait(lambda: any("把发票合计" in e["data"].get("text", "") for e in chat.has("member.message")), "主控回复了", 60)
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: s["run"] and s["run"]["loaded"], "主控的对话打开了", "appearance light", f"open solo:{hub}")
    note = ctx.api("GET", f"/api/solos/{hub}/view?lang=zh")["page"]["note"]
    c(note and note in st["texts"] and not st["run"]["dispatched"]["items"], f"输入框旁边写着它自己不改（{note}）；没派过活，没有顶部那一行")
    c("拉人一起做" not in st["clickable"] and "拉人" not in st["texts"], "右上角只有头像，不能拉人进来")
    # A team that could start: only whom the chat is with is in the way.
    ctx.api("POST", "/api/setup/employees", {"id": "qin", "name": "秦越", "duty": "拆任务", "agent": "claude-e2e", "lead": True})
    team = {"lead": {"employee": "qin"}, "seats": [{"employee": "qin"}, {"employee": "zhou"}]}
    code, why = ctx.api_error("POST", f"/api/solos/{hub}/actions", {"type": "crew", "team": team})
    c(code == 400 and "不能拉人进来" in why, f"服务端也拒绝（{code}：{why[:80]}）")

    board = ctx.fake.board(hub, "lead")
    fix = give(board, "[slow] 合计先舍入再相加", "修正合计", AGENT)
    up = give(board, "[ask-diff] 把依赖升到最新", "升级依赖", AGENT_NAME)
    st = app.until(lambda s: [r["kind"] for r in lead(s)["rows"]].count("dispatched") == 2 and [r for r in lead(s)["requests"] if r["of"]], "两张卡片，一件等审批", show=lambda s: (s["run"]["dispatched"], lead(s)["requests"]))
    now = work(ctx, hub)
    given = st["run"]["dispatched"]
    c({"修正合计", "升级依赖", given["line"], given["waitingLine"], now["修正合计"]["state"]["text"]} <= set(st["texts"]) and given["waitingLine"], f"卡片和顶部一行跟服务端说的一样（{given['line']}，{given['waitingLine']}）")
    c(given["items"][0]["title"] == "升级依赖", "等用户的排在最前面")
    whose = {(i["who"], tuple((p["name"], p.get("agentKind")) for p in i["people"])) for i in now.values()}
    c(whose == {(AGENT_NAME, ((AGENT_NAME, "claude"),))}, f"两件都写着是 Agent 自己在做，头像用它的图标，不是用它的数字员工（{whose}）")
    c("来自：升级依赖" in st["texts"] and "打开这件活" in st["clickable"], "审批写着来自哪件活")
    c({f"{HUB}看过了，留给你决定", f"原因：{AGENT_NAME} 的权限模式要求这一步由你决定"} <= set(st["texts"]), "写着为什么轮到用户、是谁的权限模式要求的")
    asking = st["asking"][0]
    c("来自：升级依赖" in asking["read"] and "打开这件活" in asking["whole"], f"不滚动就看得到来自哪件活，也打得开（{asking}）")
    label = next(r for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] for r in p["records"] if r["id"] == hub)["under"]["label"]
    c(label and app.until(lambda s: label in s["texts"], "侧栏收起时，主控那一行写着有事等你", show=lambda s: s["texts"]), f"侧栏行尾是「{label}」")
    app.do("shot dispatch", "appearance dark", "shot dispatch-dark", "appearance light")
    c(drawn(app.picture("dispatch")) and drawn(app.picture("dispatch-dark")), "卡片、顶部一行和审批，浅色、深色（dispatch.png、dispatch-dark.png）")
    fits(app, c, "派活的卡片、顶部一行和审批")

    line = "，".join((given["line"], given["waitingLine"]))
    each = [f"{i['title']} · {i['who']} · {i['state']['text']}" for i in now.values()]
    st = app.until(lambda s: set(each) <= set(s["clickable"]), "顶部一行点开，列出全部", f"click {line}", show=lambda s: s["clickable"])
    app.do("shot dispatch-all")
    c(drawn(app.picture("dispatch-all")), "每件一行：谁在做、到哪一步（dispatch-all.png）")

    app.do("draft member:lead 等会儿说", f"click {next(e for e in each if e.startswith('修正合计'))}")
    st = app.until(lambda s: (s["run"]["dispatched"]["open"] or {}).get("id") == fix and s["run"]["dispatched"]["open"]["loaded"], "右边是修正合计那件活", show=lambda s: s["run"]["dispatched"])
    c(st["screen"] == f"solo:{hub}" and st["run"]["panel"] == f"work:{fix}" and st["run"]["dispatched"]["open"]["panel"] == "talk", "页面还是主控的对话，那件活在右侧打开")
    app.do("shot dispatch-beside")
    st = app.do("click 铺满页面，收起对话", "shot dispatch-full")
    c("还原，和对话并排" in st["clickable"] and st["screen"] == f"solo:{hub}", "铺满页面，还能还原（dispatch-beside.png、dispatch-full.png）")
    app.do("click 还原，和对话并排", "size 1024x768", "shot dispatch-small", "size 1100x720")
    c(all(drawn(app.picture(p)) for p in ("dispatch-beside", "dispatch-full", "dispatch-small")), "并排、铺满、小窗口都有内容（dispatch-small.png）")
    st = app.do("click 关闭面板")
    c(st["run"]["panel"] is None and st["run"]["dispatched"]["open"] is None and lead(st)["draft"] == "等会儿说", "关上以后回到主控的对话，写了一半的还在")

    # Its answer goes to the work and not to the chat.
    app.until(lambda s: not lead(s)["requests"], "在主控的对话里允许，审批消失", "click 允许一次", show=lambda s: lead(s)["requests"])
    wait(lambda: ctx.run(up).has("approval.granted"), "那件活收到了批准", 30)
    c(not chat.has("approval.granted"), "主控自己的记录里没有这次审批")

    app.do("answer no", "click 停止「修正合计」")
    st = app.until(lambda s: s["asked"], "停下之前先问")
    c("停下「修正合计」？" in str(st["asked"]) and work(ctx, hub)["修正合计"]["canStop"], f"答「不」，它还在做（{st['asked']}）")
    app.do("answer yes", "click 停止「修正合计」")
    wait(lambda: not work(ctx, hub)["修正合计"]["canStop"], "答「是」，那件活停下", 30)

    back = lambda s: [r for r in lead(s)["rows"] if r["kind"] == "handedBack"]  # noqa: E731
    st = app.until(lambda s: any(r["work"] == up and not r["drawn"] for r in back(s)), "升级依赖交回来，是一行", show=lambda s: lead(s)["rows"][-6:])
    row = next(r for r in back(st) if r["work"] == up and not r["drawn"])
    asked = [r["drawn"] for r in back(st) if r["work"] == up and r["drawn"]]
    c(len(asked) == 1 and asked[0]["answer"].startswith("你") and not asked[0]["you"], f"问过的审批是一张卡片，写着用户怎么答的（{asked}）")
    st = app.do("shot dispatch-back", f"click {row['line']}", "shot dispatch-back-open")
    c(f"{AGENT_NAME}：升级依赖" in st["texts"] and row["line"] not in st["texts"] and "打开这件活" in st["clickable"], f"收成一行，点开写着是哪件活、看全文，也能打开那件活（{row['line']}，dispatch-back.png、dispatch-back-open.png）")
    c([b["text"] for b in lead(st)["bubbles"]] == ["把发票合计和依赖都弄好"], f"气泡只有用户自己说的：交回的结果、Janus 告诉它用户怎么答的都不是（{[b['text'][:40] for b in lead(st)['bubbles']]}）")

    rows = {r["id"]: r for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] for r in p["records"]}
    c(hub in rows and not {fix, up} & set(rows) and {fix, up} == {r["id"] for r in rows[hub]["under"]["records"]}, "派出的活不单独列在项目下，收在主控下面")
    title = rows[hub]["title"]
    st = app.do()
    c(f"展开派出的活「{title}」" in st["clickable"] and "升级依赖" not in st["clickable"], "侧栏里默认收起")
    given = rows[hub]["under"]
    count = f"{len(given['records']) + given['more']} 件"
    c(count in st["texts"] and rows[hub]["time"] in st["texts"] and not {count, rows[hub]["time"]} & set(st["beyond"]), f"行尾写着派出了几件，时间也在（{count}，{rows[hub]['time']}）")
    # A real pointer and the keyboard: the count is in the row, which opens the chat.
    app.do("size 900x600", "open inbox", f"mouse-down 展开派出的活「{title}」")
    st = app.until(lambda s: f"收起派出的活「{title}」" in s["clickable"] and "升级依赖" in s["clickable"], "点「几件」展开", "mouse-up", show=lambda s: s["sidebar"])
    c(st["screen"] == "inbox" and st["focused"] == f"收起派出的活「{title}」", f"只展开，没有打开那个对话，键盘还在这个标签上（{st['screen']}，{st['focused']}）")
    st = app.do("key enter")
    c(f"展开派出的活「{title}」" in st["clickable"] and st["screen"] == "inbox" and st["focused"] == f"展开派出的活「{title}」", f"按 Enter 收起，键盘还在（{st['focused']}）")
    app.do("key enter", "size 1100x720", "shot dispatch-sidebar", "appearance dark", "shot dispatch-sidebar-dark", "appearance light")
    app.until(lambda s: s["screen"] == f"solo:{up}", "点一件就打开它自己的页面", "click 升级依赖", show=lambda s: s["screen"])
    st = app.until(lambda s: s["run"]["loaded"] and s["run"]["dispatched"]["from"] == hub, "它自己的页面写着是谁派的", "shot dispatch-own-page", show=lambda s: s["run"]["dispatched"])
    told = lead(st)["bubbles"][0]
    c(told["by"] and told["by"] in st["clickable"], f"交代的话写着是谁派的，不画成用户说的（{told['by']}）")
    c(HUB in told["by"] and AGENT_NAME in told["by"] and AGENT_NAME in st["texts"] and not any("小周" in t for t in st["texts"]), "它自己的页面上，做的人是 Agent，没有写成小周")
    app.do(f"click 收起派出的活「{title}」", "shot dispatch-folded")
    c(drawn(app.picture("dispatch-folded")), "收起以后，主控那一行亮着（dispatch-folded.png）")
    app.do(f"click 展开派出的活「{title}」")
    st = app.until(lambda s: s["screen"] == f"solo:{hub}", "回到主控的对话", f"click {told['by']}", show=lambda s: s["screen"])
    c(all(drawn(app.picture(p)) for p in ("dispatch-sidebar", "dispatch-sidebar-dark", "dispatch-own-page")), "展开的侧栏和它自己的页面（dispatch-sidebar.png、dispatch-sidebar-dark.png、dispatch-own-page.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，也没出错（{st['unknown']}，{st['problems']}）")
    leave(app)

    # Opened again with the settings it left, as the person's own app is.
    app = ctx.open(**{**host_windows.kept_settings(app.home, app.suite), "janus.language": "en"})
    app.ready("英文界面连上服务")
    states = {i["state"]["text"] for i in work(ctx, hub, "en").values()}
    st = app.until(lambda s: s["run"] and s["run"]["loaded"] and states <= set(s["texts"]), "英文的卡片", f"open solo:{hub}", show=lambda s: s["texts"])
    c("Open “升级依赖”" in st["clickable"], f"按钮和状态都是英文（{states}，{[b for b in st['clickable'] if '升级依赖' in b]}）")
    c(hub in st["sidebar"]["unfolded"] and "升级依赖" in st["clickable"], f"重新打开后，侧栏上次展开的还开着（{st['sidebar']['unfolded']}）")
    app.do("shot dispatch-english")
    c(drawn(app.picture("dispatch-english")), "英文（dispatch-english.png）")

    # Past the ten latest, a click lists the rest where it is.
    for n in range(1, 12):
        give(board, "看一眼就行", f"小事 {n}", AGENT)
    side = lambda s: [r["title"] for r in s["sidebar"]["whole"].get(hub, [])]
    st = app.until(lambda s: "3 more" in s["clickable"] and "小事 11" in s["clickable"], "侧栏列最近十件，其余的写着有几件", "open inbox", show=lambda s: s["sidebar"])
    c("小事 2" in st["clickable"] and not {"小事 1", "升级依赖", "修正合计"} & set(st["clickable"]), "第十一件起先不列")
    st = app.until(lambda s: "修正合计" in s["clickable"], "点一下，其余的都列出来", "shot dispatch-more", "click 3 more", show=lambda s: s["sidebar"])
    c(st["screen"] == "inbox" and side(st)[-3:] == ["小事 1", "升级依赖", "修正合计"] and "3 more" not in st["clickable"], f"还在原来的页面，多出来的三件接在后面（{st['screen']}，{side(st)}）")
    c(st["focused"] == "小事 1", f"键盘在多出来的第一件上（{st['focused']}）")
    app.do("shot dispatch-more-open")
    c(drawn(app.picture("dispatch-more")) and drawn(app.picture("dispatch-more-open")), "列出其余的之前和之后（dispatch-more.png、dispatch-more-open.png）")
    give(board, "看一眼就行", "小事 12", AGENT)
    st = app.until(lambda s: side(s)[:1] == ["小事 12"], "又派出的一件出现在最上面", show=side)
    c(len(side(st)) == 14 == len(set(side(st))), f"每件一行，不多不少（{side(st)}）")
    st = app.do(f"sidebar unfold {hub}", f"sidebar unfold {hub}")
    c("4 more" in st["clickable"] and "修正合计" not in st["clickable"], "收起再展开，回到最近十件")


@scenario("may-dispatch", beside=True)
def may_dispatch(ctx, c):
    """只有项目主控能派活、只有招聘顾问能提议数字员工：谁的设置里都没有这两个开关；设置接口里给别人写上也不认，他在项目的对话里没有派活的工具"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    gone = {"canDispatch", "proposeEmployees"}
    app = ctx.open()
    app.ready()
    for name, shot in (("小周", "may-dispatch-other"), (HUB, "may-dispatch-hub"), ("招聘顾问", "may-dispatch-recruiter")):
        st = app.until(lambda s: "可以担任负责人" in s["texts"] and s["employeeEdit"]["draft"].get("name") == name, f"{name}的设置", "appearance light", "open settings:employees", f"click {name}", show=lambda s: s["texts"])
        app.do("bring 可以担任负责人", f"shot {shot}")
        c(not {"可以派活", "可以在对话里提议数字员工"} & set(st["texts"]) and not gone & set(st["employeeEdit"]["draft"]), f"{name}的设置里没有这两个开关（{shot}.png）")
        c(drawn(app.picture(shot)), "表单画出来了")

    ctx.api("POST", "/api/setup/employees", served(ctx, "employees")["zhou"] | dict.fromkeys(gone, True))
    c(not gone & set(served(ctx, "employees")["zhou"]), "设置接口不认这两个字段")
    folder = git_repo(ctx.path("work", "chats", "账本"), {"README.md": "ledger\n"})
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"agent": "claude-e2e"}})["id"]
    chat = ctx.api("POST", "/api/start", {"who": {"employee": "zhou"}, "project": project, "text": "你来派"})["id"]
    wait(lambda: ctx.run(chat).has("member.message"), "小周回复了", 60)
    said, refused = ctx.fake.board(chat, "lead").call("dispatch", {"to": AGENT, "goal": "x"})
    c(refused and "没有这个工具" in said, f"小周没有派活的工具（{said}）")
    c(not app.do()["unknown"], "没有不认的命令")
    leave(app)
