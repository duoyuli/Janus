"""A team's task for who sees little or uses no mouse, from what waits on the person to what was delivered: `accessible` has a chat's."""

from accessible import contrast_theme
from app import drawn
from lib import subtask
from reviewing import readable, reasoned
from scenarios import left_to_person, scenario, tab_to
from teaming import served, team


def at_work(ctx, c):
    """A task whose T1 waits for the person's leave and whose T2 wrote a file, in the window."""
    t = team(ctx, {"T1": ["permission"], "T2": ["write:notes.md"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    lead = run.lead()
    work = (("T1", "表结构和导出", "han", {}), ("T2", "记账页面", "su", {"owns": ["notes.md"]}))
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in work]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    asked = left_to_person(run, "T1")["T1"]["data"]["key"]
    run.wait_event("subtask.succeeded", subtask="T2")
    return app, run, asked


def allowing(ctx, run, asked):
    """What the button that lets it go on is called."""
    card = next(x for x in served(ctx, run.id)["cards"] if x["key"] == asked)
    return next(a["label"] for a in card["actions"] if a["prominent"])


def answers(ctx, run, asked):
    return {a["label"] for x in served(ctx, run.id)["cards"] if x["key"] == asked for a in x["actions"]}


def deliver(app, run):
    run.wait_event("subtask.succeeded", subtask="T1")
    run.finish("## 结论\n账本能用了，能导出。")
    return app.until(lambda s: s["run"] and (s["run"]["delivery"] or {}).get("n") == 1 and "看改动" in s["clickable"], "交付出现在页面上", show=lambda s: s["run"] and s["run"]["delivery"])


# Alone: a contrast theme is the whole desktop's, so the windows beside it would change too.
@scenario("reach-task")
def reach_task(ctx, c):
    """任务页放大和对比度主题：等审批、子任务、验收标准、交付、看改动、产出和新建项目，在 150%（1280×720）和 200%（960×540）的大小里没有被切掉的字和按钮；对比度主题下每一处都画出来"""
    app, run, asked = at_work(ctx, c)
    app.do("appearance light", f"open run:{run.id}")
    allow = allowing(ctx, run, asked)
    app.until(lambda s: allow in s["clickable"], "等审批的卡片", show=lambda s: s["clickable"])

    offered = answers(ctx, run, asked)

    def look(pages):
        for size, name in (("1280x720", "150"), ("960x540", "200")):
            app.do(f"size {size}")
            for page, opens in pages.items():
                st = app.do(*opens, f"shot reach-{name}-{page}")
                if page == "subtask":
                    readable(c, st, offered, f"子任务会话，{name}%")
                    # At twice the size three lines fit: what would run comes before who asks and why.
                    if name == "150":
                        reasoned(c, st, f"子任务会话，{name}%")
                    else:
                        c(any("rm -rf build" in t for asking in st["asking"] for t in asking["read"]), f"子任务会话，{name}%：不滚动就看得到要运行的命令（{st['asking']}）")
                    # Its own piece at the end of the line: cut with what the call runs, the narrow panel lost it.
                    c("· 等你审批" in st["texts"], f"子任务会话，{name}%：开头那行放不下时先截命令，留着「等你审批」（{[t for t in st['texts'] if '正在工作' in t or '等你审批' in t]}）")
                    # The card under it has it out of the picture until it is scrolled back to.
                    app.do("wheel 30 beside", f"shot reach-{name}-waits")
                    c(drawn(app.picture(f"reach-{name}-waits")), f"子任务会话，{name}%：滚回开头，看得见那一行（reach-{name}-waits.png）")
                c(not st["beyond"] and drawn(app.picture(f"reach-{name}-{page}")), f"{page} 没有被切掉的字和按钮（reach-{name}-{page}.png）" + (f"（切掉了 {st['beyond'][:8]}）" if st["beyond"] else ""))
        app.do("size 1280x720")
        with contrast_theme("High Contrast Black"):
            for page, opens in pages.items():
                st = app.do(*opens, f"shot reach-contrast-{page}")
                if page == "subtask":
                    readable(c, st, offered, "子任务会话，对比度主题")
                    reasoned(c, st, "子任务会话，对比度主题")
                c(not st["beyond"] and drawn(app.picture(f"reach-contrast-{page}")), f"对比度主题下的 {page}（reach-contrast-{page}.png，切掉了 {st['beyond'][:8]}）")
        app.do("page talk")

    # 20 seconds into a turn that says nothing, its line has that beside what the agent is at.
    app.until(lambda s: any(t.startswith("没有新输出 · ") for t in s["texts"]), "写着多久没有新输出")
    look({"asked": ["page talk"], "subtask": ["page subtask:T1"], "plan": ["page plan"]})
    app.do("page talk", f"click {allow}")
    deliver(app, run)
    look({"delivered": ["page talk"], "changes": ["page changes"], "files": ["page files"]})
    look({"new-project": ["new-project"]})
    st = app.do("close-sheet")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")


@scenario("reach-delivery")
def reach_delivery(ctx, c):
    """只用键盘看完一次交付：从侧栏打开任务，走到卡片上批准，交付后走到「看改动」打开旁边的改动，Esc 关上，键盘还在看得见的控件上"""
    app, run, asked = at_work(ctx, c)
    app.do("appearance light", "open inbox")
    title = served(ctx, run.id)["title"]
    tab_to(app, title)
    app.do("key enter")
    app.until(lambda s: s["screen"] == f"run:{run.id}" and s["run"]["loaded"], "Enter 打开任务")
    allow = allowing(ctx, run, asked)
    app.until(lambda s: allow in s["clickable"], "等审批的卡片", show=lambda s: s["clickable"])
    # From the field to write in, where opening it left the keyboard: what waits on the person is right before it.
    tab_to(app, allow, "shift-tab")
    app.do("shot reach-allow", "key enter")
    c(run.wait_event("approval.granted")["data"]["key"] == asked, f"Shift+Tab 走到「{allow}」，Enter 批准（reach-allow.png）")
    st = deliver(app, run)
    c(st["focused"], f"审批消失、交付出现以后，键盘还在一个控件上（{st['focused']}）")
    app.do("focus member:lead")
    tab_to(app, "看改动", "shift-tab")
    app.do("shot reach-review", "key enter")
    st = app.until(lambda s: s["run"]["panel"] == "changes" and any("notes.md" in x for x in s["texts"] + s["clickable"]), "旁边打开了改动", show=lambda s: s["run"]["panel"])
    c(st["focused"], f"打开以后键盘还在一个控件上（{st['focused']}，reach-review.png）")
    for _ in range(40):
        st = app.do("key tab")
        if "notes.md" in (st["focused"] or ""):
            break
    c("notes.md" in (st["focused"] or ""), f"Tab 走得到改动里的文件（{st['focused']}）")
    app.do("shot reach-file", "key escape")
    st = app.until(lambda s: s["run"]["panel"] is None, "Esc 关上改动", show=lambda s: s["run"]["panel"])
    c(st["focused"] == "看改动", f"关上以后键盘回到「看改动」（{st['focused']}）")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")
