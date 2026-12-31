"""A chat that hands work out: what the person sees of it without leaving the chat. What the work itself
does with the repository is in chat_copies.py and worktrees.py."""

import json

from app import drawn
from lib import git_repo, handed_out, wait
from scenarios import listed, scenario

# What the settings of a digital employee once held, and nobody's do.
GONE = {"canDispatch", "proposeEmployees"}


def hand_out(desk_board, who, title, text):
    """The chat's agent hands a piece of work out to Agent `who`, called `title`; the record it became."""
    return handed_out(desk_board, to=who, goal=f"{title}\n{text}")


def desk_project(ctx, name, agent):
    """A project of a repository with nothing uncommitted, whose chats are the stand-in agent's to
    answer (it knows one by its folder)."""
    repo = git_repo(ctx.path(name, "chats", "ledger"), {"README.md": "ledger\n"})
    return ctx.api("POST", "/api/setup/projects", {"name": "ledger", "path": repo, "who": {"agent": agent}, "readCommits": False})["id"]


@scenario("hub-chats", own=True, budget=120)
def hub_chats(ctx, c):
    """项目主控对话把活派出去：别的数字员工在同一个项目里没有派活的工具，设置接口里写了也没有；主控的设置里没有派活的开关；它的对话不能拉人进来，右上角只有头像；输入框写着只看不改；派出的每件活在对话里是一张卡片，状态在原卡片上更新，侧栏收在主控下面；那件活的审批显示在主控的对话里，在哪处答掉两处都收；做完的结果收成一行，点开看全文；侧栏在它下面列最近十件，点「还有几件」就地列出其余的；对话顶部一行写着几件在做、几件等你，都做完就没有；「打开」在右侧看那件活，能铺满、能直接说话，Esc 一层层回到原处；停止先确认"""
    with ctx.private("hub-chats") as ctx:
        t = ctx.team("hub-chats", members=("m1",))
        desk, worker = t.project_hub(), t.agent()
        if ctx.app:
            st = ctx.app.until(lambda s: s["employeeEdit"] and s["employeeEdit"]["id"] == desk, "数字员工的设置", "reload", "size 1280x1060", f"employee {desk}", "shot hub-employee", "size 1280x860")
            c(not GONE & set(st["employeeEdit"]["draft"]) and drawn(ctx.app.picture("hub-employee")), "应用：项目主控的设置里没有派活和提议的开关（hub-employee.png）")
        pid = desk_project(ctx, "hub-chats", t.member_agent["id"])

        # Anyone else, whatever the settings are told of them.
        other = t.member("m1")
        saved = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == other)
        c(not GONE & set(ctx.api("POST", "/api/setup/employees", saved | dict.fromkeys(GONE, True))), "设置接口不认这两个字段")
        theirs = ctx.api("POST", "/api/start", {"who": {"employee": other}, "project": pid, "text": "你来派"})["id"]
        wait(lambda: ctx.replied(theirs, "你来派"), "别的数字员工回复", 60)
        for tool in ("dispatch", "propose_employees"):
            said, refused = t.fake.board(theirs, "lead").call(tool, {"to": worker, "goal": "x"})
            c(refused and "没有这个工具" in said, f"别的数字员工没有 {tool}（{said}）")
        ctx.api("DELETE", ctx.at(theirs))

        chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": "对账的两个问题"})["id"])
        wait(lambda: ctx.replied(chat.id, "对账的两个问题"), "项目主控回复", 60)
        board = t.fake.board(chat.id, "lead")

        def page():
            return ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["page"]

        def item(id_):
            return next((i for i in (page()["dispatched"] or {"items": []})["items"] if i["id"] == id_), None)

        def shown(r, id_):
            return next((i for i in (r["dispatched"] or {"items": []})["items"] if i["id"] == id_), None)

        c(page()["dispatched"] is None and page()["note"], f"没派过活时没有顶部那一行，输入框旁写着「{page()['note']}」")
        opens = next(line["sub"] for line in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["lines"].values() if line["kind"] == "divider")
        c("要改的派出去" in opens and "直接改" not in opens, f"对话开头也写着不改（{opens}）")
        ctx.ui(c, chat.id, lambda r, s: r["dispatched"] is None and r["note"] == page()["note"], "输入框旁写着只看不改，顶部没有那一行")

        # Idle, with nothing handed out yet.
        team = {"lead": {"employee": "hub-chats-lead"}, "seats": [{"employee": "hub-chats-lead"}, {"employee": other}]}
        code, why = chat.act_error("crew", team=team)
        c(code == 400 and "不能拉人进来" in why and ctx.owner(chat.id) == "solo" and page()["dispatched"] is None, f"项目主控的对话不能拉人进来，还是原来的对话（{code}：{why[:80]}）")
        ctx.ui(c, chat.id, lambda r, s: r["allowed"]["crew"] is False, "右上角没有拉人，只有头像", pages=("talk",))

        # Two at once: one waits for the person's word before it writes, one keeps going.
        asks = hand_out(board, worker, "写团队说明", "[ask-diff]")
        goes = hand_out(board, worker, "改 CSV 导出", "[slow]")
        wait(lambda: (item(asks) or {}).get("waiting") and item(goes), "两件都派出去了，一件在等审批", 60)
        wait(lambda: ctx.run(goes).has("message.routed", data__delivery="prompt"), "另一件开始做了", 60)
        # What tells the agent whose words these are is not shown to the person.
        seen = ctx.api("GET", f"{ctx.at(goes)}/view?lang=zh")
        at_work = seen["sessions"]["member:lead"]
        told, box = [seen["lines"][str(r["seq"])] for r in at_work["rows"] if str(r.get("seq")) in seen["lines"]], at_work["mode"]["placeholder"]
        bubbles = [b for line in told if line["kind"] == "bubbles" for b in line["items"]]
        c([b["text"] for b in bubbles] == ["改 CSV 导出\n[slow]"] and [b["by"] and b["by"]["line"] for b in bubbles] == ["项目主控派给 hub-chats fake"], f"那件活的气泡里只有项目主控说的话，上面写着谁派给谁（{bubbles}）")
        c(box == "直接和 hub-chats fake 说，说了就由你接手", f"它自己的页面，输入框里写着在和哪个 Agent 说话（{box}）")
        now = page()
        c([i["id"] for i in now["dispatched"]["items"]] == [asks, goes] and now["dispatched"]["running"] == 1 and now["dispatched"]["waiting"] == 1,
          f"等用户的排最前，顶部写着「{now['dispatched']['line']}」")
        c(ctx.owner(asks) == "solo" and [x["id"] for x in ctx.api("GET", "/api/sidebar?lang=zh")["loose"]] == [], "派出的活不单独列在侧栏")
        card = next(x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if (x.get("of") or {}).get("id") == asks)
        c(card["of"]["title"] == "写团队说明" and card["kind"] == "approval", "审批显示在项目主控的对话里，写着来自哪件活")
        # The Agent by its name and mark wherever the work shows.
        own = {"id": worker, "name": t.member_agent["name"], "agentKind": "claude"}
        faces = {"卡片": item(asks)["people"], "审批": [card["of"]["by"]],
                 "侧栏": next(r for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] for x in p["records"] if x["id"] == chat.id for r in x["under"]["records"] if r["id"] == asks)["people"]}
        c(item(asks)["who"] == own["name"] and all([{k: f.get(k) for k in own} for f in who] == [own] for who in faces.values()), f"派给的是 Agent 自己：每一处都是它的名字和图标（{faces}）")

        if ctx.app:
            in_app(ctx, c, pid, chat, asks, goes, page, item, shown)
        else:
            key = card["key"].split("/", 1)[1]
            ctx.run(asks).act("approve", key=key, member="lead", allow=True, option="a1", label="Allow once")
            ctx.run(goes).act("interrupt", member="lead")
        wait(lambda: not item(asks)["waiting"] and not [x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if x.get("of")], "答掉以后，两处都收", 60)
        wait(lambda: page()["dispatched"]["line"] == "", "都停下以后，顶部那一行没有了", 60)
        c(True, "都停下以后，顶部那一行没有了")
        # The approval it asked for was put to the chat first, on a line of its own.
        handed = lambda: [e for _, e in sorted(ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["lines"].items(), key=lambda x: int(x[0]))
                          if e["kind"] == "handedBack" and e["id"] == asks]
        back = wait(lambda: len(handed()) == 2 and handed(), "先问过的审批和做完的都送来了", 60)
        seen = ctx.api("GET", f"{ctx.at(chat.id)}/view?session=member:lead&lang=zh")
        drawn_rows = [seen["lines"].get(str(r.get("seq"))) for r in seen["sessions"]["member:lead"]["rows"]]
        c(any((x or {}).get("kind") == "handedBack" for x in drawn_rows) and "Janus 送来的" not in json.dumps(drawn_rows, ensure_ascii=False), "写给项目主控的 Agent 的开头，对话里看不到")
        c(all("\n" not in b["line"] for b in back) and "Write team.md" in back[0]["line"] and "回复" in back[1]["text"], f"送来的各收成一行（{[b['line'] for b in back]}）")
        ctx.ui(c, chat.id, lambda r, s: [b["line"] for b in r["dispatched"]["handedBack"] if b["id"] == asks] == [b["line"] for b in back] and not r["dispatched"]["line"],
               "交回来的各是一行，顶部那一行没有了", pages=("talk",))
        if ctx.app:
            ctx.app.do(f"click {back[1]['line']}", "shot hub-back-open")
            c(drawn(ctx.app.picture("hub-back-open")), "应用：点开看全文（hub-back-open.png）")

        # The chat stops it: its own page says who did and why, and the chat's line opens to a reason too long for it.
        why = "先不改了，等表头定下来再说，免得做两遍；金额和日期怎么写也还没有定，定了以后一起改，现在写好的先放着"
        turns = len(ctx.run(asks).has("message.routed", data__delivery="prompt"))
        said, refused = board.call("send", {"to": asks, "text": "[slow] 再补一段"})
        c(not refused, f"接着让它做（{said}）")
        wait(lambda: len(ctx.run(asks).has("message.routed", data__delivery="prompt")) > turns, "它接着做了", 60)
        said, refused = board.call("stop", {"id": asks, "reason": why})
        c(not refused, f"项目主控停下它（{said}）")
        own = lambda: [x["text"] for x in ctx.api("GET", f"{ctx.at(asks)}/view?lang=zh")["lines"].values() if x["kind"] == "note" and x["text"].startswith("‖")]
        c(wait(own, "那件活自己的页上写着停下", 30) == [f"‖ 项目主控停下了这一轮：{why}"], f"那件活自己的页上写明是项目主控停的和原因（{own()}）")
        if ctx.app:
            line = next(x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["lines"].values() if x["kind"] == "act" and why in x["said"])
            words = "".join(x["text"] for x in line["spans"]) + line["said"] + (f" · {line['tail']}" if line.get("tail") else "")
            ctx.app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["loaded"], "项目主控的对话", f"open solo:{chat.id}", "size 820x700", "shot hub-stop-line", f"click {words}", "shot hub-stop-open", "size 1280x860")
            ctx.app.until(lambda s: s["run"]["id"] == asks and s["run"]["loaded"], "那件活自己的页", f"open solo:{asks}", "shot hub-stopped-own")
            c(all(drawn(ctx.app.picture(p)) for p in ("hub-stop-line", "hub-stop-open", "hub-stopped-own")), "应用：停下的原因一行放不下，点箭头看全文（hub-stop-line.png、hub-stop-open.png、hub-stopped-own.png）")
            rest_in_app(ctx, c, chat, board, worker, [asks, goes])


def rest_in_app(ctx, c, chat, board, worker, first):
    """Past the ten latest under the chat in the sidebar, a click lists the rest where it is."""
    app, list_ = ctx.app, lambda s: [x["id"] for x in s["sidebar"]["whole"].get(f"under:{chat.id}", [])]
    all_ = [*first, *(hand_out(board, worker, f"小事 {n}", "看一眼就行") for n in range(1, 12))][::-1]
    if chat.id not in app.do("open inbox")["sidebar"]["unfolded"]:
        app.do(f"sidebar under {chat.id}")
    row = lambda s: next(x for p in s["sidebar"]["projects"] for x in p["records"] if x["id"] == chat.id)["under"]
    st = app.until(lambda s: [x["id"] for x in row(s)["records"]] == all_[:10] and row(s)["more"] == 3, "侧栏列最近十件，其余的写着有几件", "shot hub-side-more")
    st = app.until(lambda s: list_(s) == all_, "点一下，其余的都列出来", "click 还有 3 件", "shot hub-side-rest")
    c(st["screen"] == "inbox" and all(drawn(app.picture(p)) for p in ("hub-side-more", "hub-side-rest")), f"应用：点「还有 3 件」列出其余的，还在原来的页面（{st['screen']}，hub-side-more.png、hub-side-rest.png）")
    all_.insert(0, hand_out(board, worker, "小事 12", "看一眼就行"))
    app.until(lambda s: list_(s) == all_, "又派出的一件出现在最上面，每件一行")
    st = app.do(f"sidebar under {chat.id}", f"sidebar under {chat.id}")
    c(not list_(st) and chat.id in st["sidebar"]["unfolded"], "应用：收起再展开，回到最近十件")


def in_app(ctx, c, pid, chat, asks, goes, page, item, shown):
    """The same work in the Mac app: every place it shows, and what the person does there."""
    app, here = ctx.app, f"open solo:{chat.id}"
    st = app.until(lambda s: s["run"]["loaded"] and s["run"]["dispatched"] and shown(s["run"], asks)["waiting"], "派出的活在对话里", here)
    d = st["run"]["dispatched"]
    c(sorted(d["cards"]) == sorted([asks, goes]) and all(shown(st["run"], i)["state"] == item(i)["state"]["text"] for i in (asks, goes)) and d["line"] == page()["dispatched"]["line"],
      f"应用：每件一张卡片，状态和顶部一行都是服务端写的（{d['line']}）")
    of = [x for x in st["run"]["cards"] if x["of"] == asks]
    c(len(of) == 1 and of[0]["from"] == "写团队说明", "应用：审批在项目主控的对话里，写着来自哪件活")

    row = listed(st, pid)
    c(asks not in row and [x["id"] for x in row[chat.id]["under"]["records"]] == [goes, asks] and row[chat.id]["under"]["label"] == "等你审批"
      and chat.id not in st["sidebar"]["unfolded"], "应用：侧栏收在项目主控下面，和侧栏别处一样新的在前，默认折叠，折着也看得出有事等你")
    app.do("shot hub-side-folded")
    st = app.until(lambda s: chat.id in s["sidebar"]["unfolded"], "展开派出的活", f"click 展开派出的活「{row[chat.id]['title']}」", "shot hub-side-open")
    c(all(not x["inCopy"] for x in listed(st, pid)[chat.id]["under"]["records"]), "应用：派出的活不放副本标记")

    for look, size in (("light", "1280x860"), ("dark", "1280x860"), ("light", "820x700")):
        name = f"hub-{look}-{size.split('x')[0]}"
        app.do(f"appearance {look}", f"size {size}", here, f"shot {name}", "click 派出的活", f"shot {name}-list", "click 派出的活",
               "click 打开「改 CSV 导出」")
        app.until(lambda s: s["run"]["id"] == chat.id and (s["run"]["work"] or {}).get("id") == goes and s["run"]["work"]["loaded"], "在右侧打开那件活")
        app.do(f"shot {name}-beside")
        c(all(drawn(app.picture(name + x)) for x in ("", "-list", "-beside")), f"应用：{look} {size} 画出来了（{name}.png、-list、-beside）")
        app.do("click 关闭面板（esc）")
    app.do("appearance system", "size 1280x860")

    # In the panel: full, the person's own words to the one doing it, and Esc back out.
    st = app.until(lambda s: s["run"]["panelFull"] and s["run"]["work"]["loaded"], "铺满", "click 打开「改 CSV 导出」", "page full", "shot hub-full")
    c(st["run"]["work"]["id"] == goes and drawn(app.picture("hub-full")), "应用：铺满看那件活（hub-full.png）")
    app.until(lambda s: not s["run"]["panelFull"] and s["run"]["work"], "Esc 先退出铺满", "press escape")
    st = app.until(lambda s: s["run"]["panel"] is None, "关掉回到原处", "press escape")
    c(st["run"]["id"] == chat.id and not [e for e in chat.events() if e["type"] == "message.retracted"], "应用：再按 Esc 关掉面板，还在项目主控的对话，没撤回说过的话")
    app.until(lambda s: (s["run"]["work"] or {}).get("loaded"), "再打开那件活", "click 打开「改 CSV 导出」")
    app.do("work text 列名也改成中文", "work return")
    wait(lambda: [e for e in ctx.run(goes).events() if "列名也改成中文" in e["text"]], "在面板里说的话到了那件活", 30)
    c(not [e for e in chat.events() if e["type"] == "member.message" and "列名也改成中文" in e["text"]], "在面板里说的话只到那件活，不进项目主控的对话")
    app.until(lambda s: s["run"]["panel"] is None, "用按钮关掉面板", "click 关闭面板（esc）")

    # From the sidebar the page changes instead.
    st = app.until(lambda s: s["run"]["id"] == asks and s["run"]["loaded"], "从侧栏打开换页面", f"open solo:{asks}", "shot hub-own-page")
    c([x["key"] for x in st["run"]["cards"]] and drawn(app.picture("hub-own-page")), "应用：那件活自己的页上也有这个审批（hub-own-page.png）")
    served = next(x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if x.get("of"))
    allow = next(a["label"] for a in served["actions"] if a.get("prominent"))
    app.until(lambda s: s["run"]["id"] == chat.id and not [x for x in s["run"]["cards"] if x["of"]], "在项目主控的对话里批准", here, f"click {allow}")
    wait(lambda: ctx.run(asks).has("member.message"), "批准以后接着做完", 60)
    app.until(lambda s: s["run"]["id"] == asks and not s["run"]["cards"], "那件活自己的页上也收了", f"open solo:{asks}")

    st = app.until(lambda s: s["asked"], "停止先确认", here, "answer no", "click 停止「改 CSV 导出」")
    c(item(goes)["canStop"], f"应用：停止先确认，取消就不停（{st['asked']['title']}）")
    app.do("answer yes", "click 停止「改 CSV 导出」")
    app.until(lambda s: not shown(s["run"], goes)["canStop"], "停下以后，原卡片写着停了", here)
    c(True, "应用：确认以后停下，状态在原卡片上更新")


@scenario("hub-english", own=True, app=True)
def hub_english(ctx, c):
    """英文界面里派活的卡片、顶部一行、项目主控的设置都是英文，窄窗口也放得下"""
    with ctx.private("hub-english", settings={"janus.language": "en"}) as ctx:
        t = ctx.team("hub-english")
        desk, worker = t.project_hub(), t.agent()
        pid = desk_project(ctx, "hub-english", t.member_agent["id"])
        chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": "Two things"})["id"])
        wait(lambda: ctx.replied(chat.id, "Two things"), "项目主控回复", 60)
        work = hand_out(t.fake.board(chat.id, "lead"), worker, "Write the team page", "[ask-diff]")
        st = ctx.app.until(lambda s: s["run"]["loaded"] and s["run"]["dispatched"] and s["run"]["dispatched"]["waiting"], "派出的活", f"open solo:{chat.id}",
                           "size 820x700", "shot hub-en", "click Open Write the team page", "shot hub-en-beside", "reload", f"employee {desk}", "shot hub-en-employee")
        d = st["run"]["dispatched"]
        words = [d["line"], d["waitingLine"] or "", st["run"]["note"], *(i["state"] for i in d["items"])]
        c([i["id"] for i in d["items"]] == [work] and all(w.isascii() for w in words), f"应用：都是英文（{words}）")
        c(all(drawn(ctx.app.picture(p)) for p in ("hub-en", "hub-en-beside", "hub-en-employee")), "应用：英文窄窗口画出来了（hub-en.png、hub-en-beside.png、hub-en-employee.png）")
