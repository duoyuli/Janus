"""What a project keeps going by itself: its Loops, and its memory."""

from app import drawn
from lib import wait
from overview import texts
from scenarios import leave, scenario


@scenario("loops")
def loops(ctx, c):
    """值班：写时间表时由服务端核对；新建、修改、暂停、继续、现在看一次、删除都到服务端；一天的时间线和每次开工的记录与服务端一致，派出的活点得开；深浅色、英文、小窗口"""
    ctx.serve()
    t = ctx.team("ledger", lead="claude", members=("m1",))

    def served():
        return ctx.api("GET", "/api/loops?lang=zh")["loops"]

    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "让一个人按时间来看一眼，有事再派出去。" in texts(s), "还没有值班", "open loops:ledger")
    c(st["screen"] == "loops:ledger" and "新建值班" in st["clickable"], "没有值班时说它是做什么的，能新建")
    app.do("appearance light", "shot loops-empty")

    # A new one, its schedule checked by the server as it is written.
    st = app.do("click 新建值班", "shot loop-new")
    c(st["sheet"] == "loop:new" and "创建并马上看一次" not in st["clickable"] and "只创建" not in st["clickable"], "什么都没写时不能创建")
    app.do("fill 名字 看对账", "fill 看什么，遇到什么情况怎么办 看看有没有对不上的账", "click 什么时候", "shot-screen loop-when", "click 自定义", "fill cron 表达式 0 9 * *")
    _, why = ctx.api_error("GET", "/api/loops/schedule?cron=0+9+*+*&lang=zh")
    st = app.until(lambda s: "5 段" in texts(s), "写错的时间说明原因")
    c("5 段" in str(why) and "只创建" not in st["clickable"], "写错时不能创建，原因是服务端说的")
    app.do("shot loop-wrong", "fill cron 表达式 0 9 * * 1-5")
    comes = ctx.api("GET", "/api/loops/schedule?cron=0+9+*+*+1-5&lang=zh")["upcoming"]
    st = app.until(lambda s: comes in s["texts"] and "只创建" in s["clickable"], "写对了，接下来几次是服务端算的")
    app.do("shot loop-right", "size 1024x768", "shot loop-new-small", "size 1100x720", "click 只告诉我", "click 只创建")
    st = app.until(lambda s: s["sheet"] is None and len(s["loops"]) == 1, "新建后关上表单")
    made = served()[0]
    c((made["name"], made["prompt"], made["schedule"], made["to"]) == ("看对账", "看看有没有对不上的账", {"cron": "0 9 * * 1-5"}, None), "写的都到了服务端")
    shown = texts(st)
    c(st["screen"] == "loops:ledger" and "看对账" in shown and made["scheduleText"] in shown and "还没看过。" in shown, "页面是这条值班，只创建时没有看过")

    # Looked at once, now.
    app.do("click 现在看一次")
    log = f"/api/loops/{made['id']}/log?limit=20&lang=zh"
    said = wait(lambda: next((w["summary"] for w in ctx.api("GET", log) if w["summary"]), None), "看完一次", 60)
    st = app.until(lambda s: s["loopLog"] == {"loop": made["id"], "wakes": ctx.api("GET", log)} and said in texts(s), "记录里多了这一次，和服务端一致")
    c(True, f"记录写着它说了什么（{said}）")

    # Changed: what it finds goes to the team.
    st = app.do("click 修改")
    c(st["sheet"] == f"loop:{made['id']}" and "保存" in st["clickable"] and "只创建" not in st["clickable"], "修改用同一张表单")
    app.do("fill 名字 看每天的账", "fill 看什么，遇到什么情况怎么办 看看今天的账 [hold]", "click 另选人或团队", "click 发现要改的，交给", "shot-frame loop-who", f"click {t.preset['name']}", "click 保存")
    app.until(lambda s: s["sheet"] is None and "看每天的账" in texts(s), "改完关上，页面换成新的")
    now = served()[0]
    c((now["name"], now["to"], now["schedule"]) == ("看每天的账", {"preset": t.preset["id"]}, made["schedule"]), "改的到了服务端，没改的不动")
    # Whom it hands things to is what its session was told: the next look is in a new one.
    before = t.fake.board(made["solo"], "lead").url
    app.do("click 现在看一次")
    wait(lambda: t.fake.board(made["solo"], "lead").url != before, "换了会话再看一次", 60)
    app.until(lambda s: (s["loopLog"] or {}).get("wakes", [{}])[0].get("state") == "awake", "记录里写着正在看")
    text, err = t.fake.board(made["solo"], "lead").call("dispatch", {"goal": "修复对账时的四舍五入", "key": "ledger#7"})
    c(not err, f"值班派出一个任务（{text[:40]}）")
    t.fake.touch("loop-go")
    wait(lambda: ctx.api("GET", log)[0]["state"] == "dispatched", "这一次看完", 60)
    st = app.until(lambda s: (s["loopLog"] or {}).get("wakes") == ctx.api("GET", log) and "修复对账时的四舍五入" in texts(s), "记录里有派出的活")
    app.do("appearance light", "shot loops-light", "size 1024x768", "shot loops-small", "appearance dark", "shot loops-dark", "appearance light", "size 1440x900", "shot loops-wide",
           "size 1100x720")
    c(all(drawn(app.picture(f"loops-{x}")) for x in ("light", "small", "dark", "wide")), "浅色、1024×768、深色，宽窗口里两栏（loops-light/small/dark/wide.png）")
    sent = next(d for w in ctx.api("GET", log) for d in w["dispatched"])
    st = app.do(f"click {next(w['summary'] for w in ctx.api('GET', log) if w['dispatched'])}")
    c(st["screen"] == f"{sent['owner']}:{sent['id']}", "点那一次打开派出的活")

    app.do("open loops:ledger", "click 暂停")
    st = app.until(lambda s: "继续" in s["clickable"] and "已暂停" in texts(s), "暂停后写着已暂停")
    c(served()[0]["state"] == "paused" and "现在看一次" in st["clickable"], "暂停记在服务端，仍能叫它看一次")
    app.do("shot loops-paused", "click 继续")
    app.until(lambda s: "暂停" in s["clickable"], "继续后按时间来")
    c(served()[0]["state"] == "active", "继续也记在服务端")

    app.do("answer no", "click 删除…")
    st = app.do()
    c((st["asked"] or {}).get("title") == "删除值班「看每天的账」？" and len(served()) == 1, "删除先问，答「取消」不删")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    english = ctx.api("GET", "/api/loops?lang=en")["loops"][0]
    st = app.until(lambda s: english["scheduleText"] in texts(s), "英文的值班页", "open loops:ledger")
    app.do("shot loops-english", "click Change", "shot loop-edit-english", "close-sheet", "answer yes", "click Delete…")
    app.until(lambda s: not s["loops"], "答应后删掉")
    c(served() == [] and all(drawn(app.picture(x)) for x in ("loops-english", "loop-edit-english")), "英文（loops-english.png、loop-edit-english.png）；删掉的值班在服务端也没了")
    c(len(ctx.api("GET", "/api/records?project=ledger")["records"]) == 1, "派出去的任务留着")
