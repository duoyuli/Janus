"""What a project keeps going by itself: its Loops, and its memory."""

from app import drawn
from lib import handed_out, wait
from project_hub import put
from overview import texts
from scenarios import fits, leave, scenario


@scenario("loops")
def loops(ctx, c):
    """值班：写时间表时由服务端核对；新建、修改、暂停、继续、现在看一次、删除都到服务端；一天的时间线和每次开工的记录与服务端一致，派出的活点得开；谁来值班、交给谁不用选；项目主控用不了时写明值班都停了，恢复后照常；深浅色、英文、小窗口"""
    ctx.serve()
    t = ctx.team("ledger", lead="claude", members=("m1",))

    t.project_hub()

    def served():
        return ctx.api("GET", "/api/loops?lang=zh")["loops"]

    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "项目主控按时间来看一眼，有事再派出去。" in texts(s), "还没有值班", "open loops:ledger")
    c(st["screen"] == "loops:ledger" and "新建值班" in st["clickable"], "没有值班时说它是做什么的，能新建")
    app.do("appearance light", "shot loops-empty")

    # A new one, its schedule checked by the server as it is written.
    st = app.do("click 新建值班", "shot loop-new")
    c(st["sheet"] == "loop:new" and "创建并马上看一次" not in st["clickable"] and "只创建" not in st["clickable"], "什么都没写时不能创建")
    c(not {"谁来值班", "发现要改的，交给", "只告诉我"} & {*st["texts"], *st["clickable"]}, "不用选谁来值班、交给谁：都是主控")
    app.do("fill 名字 看对账", "fill 看什么，遇到什么情况怎么办 看看有没有对不上的账", "click 什么时候", "shot-screen loop-when", "click 自定义", "fill cron 表达式 0 9 * *")
    _, why = ctx.api_error("GET", "/api/loops/schedule?cron=0+9+*+*&lang=zh")
    st = app.until(lambda s: "5 段" in texts(s), "写错的时间说明原因")
    c("5 段" in str(why) and "只创建" not in st["clickable"], "写错时不能创建，原因是服务端说的")
    app.do("shot loop-wrong", "fill cron 表达式 0 9 * * 1-5")
    comes = ctx.api("GET", "/api/loops/schedule?cron=0+9+*+*+1-5&lang=zh")["upcoming"]
    st = app.until(lambda s: comes and set(comes) <= set(s["texts"]) and "只创建" in s["clickable"], "写对了，接下来几次是服务端算的")
    app.do("shot loop-right", "size 1024x768", "shot loop-new-small", "size 1100x720", "click 只创建")
    st = app.until(lambda s: s["sheet"] is None and len(s["loops"]) == 1, "新建后关上表单")
    made = served()[0]
    c((made["name"], made["prompt"], made["schedule"]) == ("看对账", "看看有没有对不上的账", {"cron": "0 9 * * 1-5"}), "写的都到了服务端")
    shown = texts(st)
    c(st["screen"] == "loops:ledger" and "看对账" in shown and made["scheduleText"] in shown and "还没看过。" in shown, "页面是这条值班，只创建时没有看过")

    # Looked at once, now.
    app.do("click 现在看一次")
    log = f"/api/loops/{made['id']}/log?limit=20&lang=zh"
    said = wait(lambda: next((w["summary"] for w in ctx.api("GET", log) if w["state"] != "awake"), None), "看完一次", 60)
    st = app.until(lambda s: s["loopLog"] == {"loop": made["id"], "wakes": ctx.api("GET", log)} and said in texts(s), "记录里多了这一次，和服务端一致")
    c(True, f"记录写着它说了什么（{said}）")

    # Changed.
    st = app.do("click 修改")
    c(st["sheet"] == f"loop:{made['id']}" and "保存" in st["clickable"] and "只创建" not in st["clickable"], "修改用同一张表单")
    app.do("fill 名字 看每天的账", "fill 看什么，遇到什么情况怎么办 看看今天的账 [hold]", "shot loop-edit", "click 保存")
    app.until(lambda s: s["sheet"] is None and "看每天的账" in texts(s), "改完关上，页面换成新的")
    now = served()[0]
    c((now["name"], now["prompt"], now["schedule"]) == ("看每天的账", "看看今天的账 [hold]", made["schedule"]), "改的到了服务端，没改的不动")
    app.do("click 现在看一次")
    app.until(lambda s: s["loops"][0]["label"] == "干活中" and "干活中" in texts(s), "页面写着干活中")
    # At work a moment before the wake is on record, and what is handed out counts from then on.
    wait(lambda: ctx.api("GET", log)[0]["state"] == "awake", "开工记下了")
    handed_out(t.fake.board(made["solo"], "lead"), goal="修复对账时的四舍五入", to=t.preset["id"])
    t.fake.touch("loop-go")
    # What it handed out may end soon, which wakes the Loop again: that wake would be the newest.
    wait(lambda: any(w["state"] == "dispatched" for w in ctx.api("GET", log)), "这一次看完", 60)
    st = app.until(lambda s: (s["loopLog"] or {}).get("wakes") == ctx.api("GET", log) and "修复对账时的四舍五入" in texts(s), "记录里有派出的活")
    app.do("appearance light", "shot loops-light", "size 1024x768", "shot loops-small", "appearance dark", "shot loops-dark", "appearance light", "size 1440x900", "shot loops-wide",
           "size 1100x720")
    c(all(drawn(app.picture(f"loops-{x}")) for x in ("light", "small", "dark", "wide")), "浅色、1024×768、深色，宽窗口里两栏（loops-light/small/dark/wide.png）")
    fits(app, c, "值班页")
    sent = next(d for w in ctx.api("GET", log) for d in w["dispatched"])
    st = app.do(f"click {next(w['summary'] for w in ctx.api('GET', log) if w['dispatched'])}")
    c(st["screen"] == f"{sent['owner']}:{sent['id']}", "点那一次打开派出的活")

    # Its own conversation: each wake in a line, and not what Janus told it then as if the person had said it.
    st = app.until(lambda s: s["run"] and s["run"]["id"] == made["solo"] and s["run"]["loaded"] and "次开工" in texts(s), "值班的对话里写着第几次开工", f"open solo:{made['solo']}", "shot loop-talk")
    said = st["run"]["conversations"]["member:lead"]["bubbles"]
    field = st["run"]["conversations"]["member:lead"]["placeholder"]
    c("项目主控" in field and "看每天的账" not in field, f"输入框写着发给主控，不是值班的名字（{field}）")
    c(not said and drawn(app.picture("loop-talk")), f"没有人对它说过话，就没有气泡（{[b['text'][:40] for b in said]}，loop-talk.png）")

    def beside(s):
        return next(p["loops"]["line"] for p in s["sidebar"]["projects"] if p["id"] == "ledger")

    app.do("open loops:ledger", "click 暂停")
    st = app.until(lambda s: "继续" in s["clickable"] and "已暂停" in texts(s), "暂停后写着已暂停")
    c(served()[0]["state"] == "paused" and "现在看一次" in st["clickable"], "暂停记在服务端，仍能叫它看一次")
    app.do("shot loops-paused", "click 继续")
    planned = beside(app.until(lambda s: "暂停" in s["clickable"] and beside(s) not in ("已暂停", "进行中"), "继续后按时间来", show=beside))
    c(served()[0]["state"] == "active", "继续也记在服务端")

    # 项目主控 on no Agent: no Loop of any project works, and the page says so and why.
    put(ctx, agent="")
    st = app.until(lambda s: s["loopsStopped"] and beside(s) == "停了", "主控用不了，值班都停了，侧栏也写着", show=lambda s: (s["loopsStopped"], beside(s)))
    stopped = served()[0]["stopped"]
    c(stopped["title"] in st["texts"] and "现在看一次" not in st["clickable"] and not served()[0]["canWake"], f"写明值班都停了、为什么，叫不醒（{stopped['title']}：{stopped['fix']}）")
    app.do("shot loops-stopped")
    fits(app, c, "值班都停了的页面")
    t.project_hub()
    st = app.until(lambda s: not s["loopsStopped"] and "现在看一次" in s["clickable"] and beside(s) == planned, f"主控又能用了，值班照常，侧栏又写着下次开工（{planned}）")
    c(drawn(app.picture("loops-stopped")), "主控用不了时的值班页（loops-stopped.png）")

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


@scenario("memory")
def memory(ctx, c):
    """项目记忆：列表、分类和搜索与服务端一致；修改、历史版本、恢复、删除、加进共享资料都到服务端；谁来整理能选；整理一次，逐条看改了什么，整次撤销；深浅色、英文、小窗口"""
    ctx.serve()
    t = ctx.team("ledger", lead="claude", members=("m1",))
    where = "/api/projects/ledger/memories?lang=zh"

    def served():
        return ctx.api("GET", where)["memories"]

    def ids(memories):
        return [m["id"] for m in memories]

    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "还没有记忆。" in texts(s), "还没有记忆", "open memory:ledger")
    c("现在整理" not in st["clickable"] and "由谁整理" in st["clickable"], "没有新的事时不能整理，能选由谁整理")
    app.do("appearance light", "shot memory-empty")

    run = t.run("整理测试命令")
    lead = run.lead()
    for kind, title, hook, body in (("howto", "怎么跑测试", "先装依赖再跑测试", "先装依赖，再跑 just test。"), ("pitfall", "端口被占用", "别用 7878", "7878 常被占用，换一个。"),
                                    ("fact", "金额的单位", "都用分存", "数据库里的金额都用分存。")):
        _, err = lead.call("remember", {"kind": kind, "basis": "checked", "title": title, "hook": hook, "body": body, "refs": ["README.md"] if kind == "howto" else []})
        c(not err, f"记下「{title}」")
    run.finish("整理好了")
    server = served()
    howto, pitfall, fact = (next(m for m in server if m["title"] == x) for x in ("怎么跑测试", "端口被占用", "金额的单位"))
    st = app.until(lambda s: s["memory"]["listed"] == ids(served()) and len(s["memory"]["listed"]) == 3, "页面自己跟上新的记忆")
    shown = texts(st)
    c(all(m[k] in shown for m in server for k in ("title", "hook", "kindLabel")) and f"{howto['basisLabel']}，来自" in shown and "整理测试命令" in st["clickable"], "每条写着种类、摘要和从哪件事来，能点过去")
    app.do("shot memory-light", "size 1024x768", "shot memory-small", "appearance dark", "shot memory-dark", "appearance light", "size 1100x720", "click 项目记忆怎么工作", "shot-frame memory-how", "key escape")
    c(all(drawn(app.picture(f"memory-{x}")) for x in ("light", "small", "dark", "how")), "浅色、1024×768、深色，「怎么工作」（memory-light/small/dark/how.png）")
    fits(app, c, "记忆页")

    st = app.do(f"click {pitfall['kindLabel']}")
    c(st["memory"]["listed"] == [pitfall["id"]] and "怎么跑测试" not in st["texts"], "只看一类")
    st = app.do("click 全部 3", "fill 找记忆 金额 分存")
    c(st["memory"]["listed"] == [fact["id"]], "按几个词找")
    st = app.do("fill 找记忆 没有的词")
    c("没有这样的记忆。" in st["texts"], "找不到时写着没有")
    app.do("fill 找记忆 ")

    # Changed by the person; its earlier version comes back.
    st = app.do(f"memory {pitfall['id']}", "shot memory-edit")
    c(st["sheet"] == f"memory:{pitfall['id']}" and "保存" not in st["clickable"], "没改时不能保存")
    st = app.do("fill 标题 ")
    c("保存" not in st["clickable"] and "加进共享资料…" not in st["clickable"], "标题空着不能保存")
    app.do("fill 标题 端口被占用", "fill 一句话摘要 测试别用 7878", "click 保存")
    app.until(lambda s: s["sheet"] is None and "测试别用 7878" in texts(s), "保存后关上，列表换成新的")
    c(next(m for m in served() if m["id"] == pitfall["id"])["hook"] == "测试别用 7878", "改的到了服务端")
    app.do(f"memory {pitfall['id']}", "click 历史版本…")
    st = app.until(lambda s: "历史版本" in s["texts"] and "恢复" in s["clickable"], "历史版本读到了")
    app.do("shot memory-history", "click 恢复")
    app.until(lambda s: s["sheet"] is None, "恢复后关上")
    c(next(m for m in served() if m["id"] == pitfall["id"])["hook"] == "别用 7878", "恢复到了以前的那一版")

    st = app.do(f"memory {howto['id']}", "click 加进共享资料…")
    st = app.until(lambda s: s["sheet"] == "shared-context:ledger" and "保存" in s["clickable"], "接着打开共享资料，多了这一行")
    app.do("shot memory-shared", "click 保存")
    app.until(lambda s: s["sheet"] is None, "保存共享资料")
    line = next(m for m in served() if m["id"] == howto["id"])["sharedContextLine"]
    c(line in next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == "ledger")["sharedContext"], "这一行到了共享资料")

    app.do("answer no", f"memory {fact['id']}", "click 删除…")
    st = app.until(lambda s: s["asked"], "删除先问")
    c(st["asked"]["title"] == "删除记忆「金额的单位」？" and len(served()) == 3, "删除先问，答「取消」不删")
    app.do("answer yes", "click 删除…")
    app.until(lambda s: s["sheet"] is None and s["memory"]["listed"] == ids(served()) and len(served()) == 2, "答应后删掉")
    c(True, "删掉的离开列表，服务端也没有了")

    # One whose Agent is not checked yet cannot be picked.
    ctx.api("POST", f"/api/agents/{t.member_agent['id']}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(t.member_agent["id"]) == "ok", "成员的 Agent 检查通过", 90)
    app.do("reload", "click 由谁整理", "shot-frame memory-keeper", "fill 找人 ledger m1", "click ledger m1")
    wait(lambda: next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == "ledger").get("keeper") == {"employee": t.member("m1")}, "由谁整理到了服务端")
    c(True, "由谁整理到了服务端")

    # A consolidation, looked at and undone.
    app.until(lambda s: "现在整理" in s["clickable"], "能整理了")
    app.do("click 现在整理")
    solo = wait(lambda: ctx.api("GET", where)["consolidation"]["running"], "整理开始", 30)
    st = app.until(lambda s: "正在整理" in s["texts"] and "打开看看" in s["clickable"], "页面写着正在整理")
    c("现在整理" not in st["clickable"], "整理时不能再开始一次")
    app.do("shot memory-running", "click 打开看看")
    app.until(lambda s: "正在整理。改了什么会列在这里。" in s["texts"], "整理的页面")
    keeper = t.fake.board(solo, "lead")
    _, err = keeper.call("remember", {"id": howto["id"], "kind": "howto", "title": "怎么跑测试（合并后）", "hook": "先装依赖再跑测试", "body": "运行 just setup，再运行 just test。"})
    c(not err, "整理改写一条")
    _, err = keeper.call("forget", {"id": pitfall["id"], "reason": "已写进测试脚本"})
    t.fake.wait_call("consolidation prompt")
    t.fake.touch("consolidation-go", "改写 1 条")
    wait(lambda: ctx.api("GET", where)["consolidation"]["running"] is None, "整理结束", 60)
    changes = ctx.api("GET", f"/api/memories/consolidations/{solo}?lang=zh")
    st = app.until(lambda s: "改写 1 条" in s["texts"] and f"改了 {len(changes['changes'])} 条" in s["texts"], "页面写着做成了什么")
    c(st["screen"] == f"solo:{solo}" and all(x["did"] in s for s in [st["texts"]] for x in changes["changes"]) and "撤销这次整理…" in st["clickable"], "逐条列出改了什么，和服务端一致，能撤销")
    st = app.do("click 怎么跑测试（合并后）" if "怎么跑测试（合并后）" in st["clickable"] else f"click {changes['changes'][0]['title']}", "shot consolidation", "size 1024x768", "shot consolidation-small", "size 1100x720")
    c("之前" in st["texts"] and "先装依赖，再跑 just test。" in st["texts"] and "运行 just setup，再运行 just test。" in st["texts"], "展开后看得到改之前和之后")
    fits(app, c, "整理的页面")
    app.do("click 撤销这次整理…")
    st = app.until(lambda s: "撤销这次整理…" not in s["clickable"], "撤销后不能再撤销")
    c(next(m for m in served() if m["id"] == howto["id"])["title"] == "怎么跑测试" and st["asked"]["title"] == "撤销这次整理？", "撤销先问，之后记忆回到整理之前")
    app.do("shot consolidation-undone", "click 项目记忆")
    st = app.until(lambda s: s["screen"] == "memory:ledger" and "看改了什么" in s["clickable"], "记忆页写着上一次整理")
    app.do("shot memory-last")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    app.until(lambda s: "Project Memory" in s["texts"] and s["memory"], "英文的记忆页", "open memory:ledger")
    app.do("shot memory-english", f"memory {howto['id']}", "shot memory-edit-english")
    c(all(drawn(app.picture(x)) for x in ("memory-english", "memory-edit-english")), "英文（memory-english.png、memory-edit-english.png）")
